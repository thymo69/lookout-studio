//! Live lane: audio in -> pitch (YIN) -> notes -> overlay + MIDI out, in a few milliseconds.
//! Monophonic (voice, hum, bass, lead). Chords come later from the Basic Pitch lane.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

pub const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
// Krumhansl-Kessler key profiles (as in NoiseNerd's key.rs)
const MAJOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

pub fn note_name(midi: u8) -> String {
    format!("{}{}", NOTE_NAMES[midi as usize % 12], midi as i32 / 12 - 1)
}

pub fn hz_to_midi(hz: f32) -> f32 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// YIN pitch estimate (de Cheveigne & Kawahara 2002). Returns (Hz, clarity 0..1).
pub fn yin(buf: &[f32], sr: f32, min_hz: f32, max_hz: f32) -> Option<(f32, f32)> {
    let n = buf.len() / 2;
    let tau_min = (sr / max_hz).floor().max(2.0) as usize;
    let tau_max = ((sr / min_hz).ceil() as usize).min(n - 1);
    if tau_max <= tau_min + 2 {
        return None;
    }
    let mut d = vec![0.0f32; tau_max + 1];
    for tau in 1..=tau_max {
        let mut s = 0.0;
        for j in 0..n {
            let x = buf[j] - buf[j + tau];
            s += x * x;
        }
        d[tau] = s;
    }
    // cumulative mean normalised difference
    let mut cm = vec![1.0f32; tau_max + 1];
    let mut run = 0.0;
    for tau in 1..=tau_max {
        run += d[tau];
        cm[tau] = if run > 0.0 { d[tau] * tau as f32 / run } else { 1.0 };
    }
    let thresh = 0.15;
    let mut tau = tau_min;
    let mut found = None;
    while tau < tau_max {
        if cm[tau] < thresh {
            while tau + 1 < tau_max && cm[tau + 1] < cm[tau] {
                tau += 1;
            }
            found = Some(tau);
            break;
        }
        tau += 1;
    }
    let tau = found?;
    // parabolic interpolation for sub-sample accuracy
    let (a, b, c) = (cm[tau - 1], cm[tau], cm[(tau + 1).min(tau_max)]);
    let denom = a + c - 2.0 * b;
    let shift = if denom.abs() > 1e-9 { 0.5 * (a - c) / denom } else { 0.0 };
    let period = tau as f32 + shift.clamp(-1.0, 1.0);
    Some((sr / period, (1.0 - b).clamp(0.0, 1.0)))
}

fn rms(buf: &[f32]) -> f32 {
    (buf.iter().map(|x| x * x).sum::<f32>() / buf.len().max(1) as f32).sqrt()
}

#[derive(Debug, Clone, PartialEq)]
pub enum NoteEvent {
    On(u8, u8),
    Off(u8),
}

/// Turns a stream of pitch frames into clean note on/off events: a note starts once the same
/// semitone is heard twice in a row, ends on silence or a different stable note.
pub struct Tracker {
    pub gate: f32,
    current: Option<u8>,
    candidate: Option<u8>,
    seen: u32,
    quiet: u32,
    /// loudest level heard during the current note
    peak: f32,
}

impl Tracker {
    pub fn new(gate: f32) -> Self {
        Tracker { gate, current: None, candidate: None, seen: 0, quiet: 0, peak: 0.0 }
    }

    pub fn current(&self) -> Option<u8> {
        self.current
    }

    pub fn push(&mut self, pitch: Option<(f32, f32)>, level: f32) -> Vec<NoteEvent> {
        let mut out = Vec::new();
        let heard = match pitch {
            Some((hz, clarity)) if level >= self.gate && clarity > 0.8 => Some(hz_to_midi(hz).round().clamp(0.0, 127.0) as u8),
            _ => None,
        };
        match heard {
            None => {
                self.candidate = None;
                self.seen = 0;
                self.quiet += 1;
                // a few quiet frames (~10 ms) before letting go, so a breath doesn't chop the note
                if self.quiet >= 3 {
                    if let Some(n) = self.current.take() {
                        out.push(NoteEvent::Off(n));
                    }
                }
            }
            // while a note dies away the detector often slips an octave (or a 12th) down; a
            // "new" note that quiet, that far below, is the old one's tail, not a new note
            Some(m) if self.current.map(|c| c >= m && [12, 19, 24].contains(&(c - m)) && level < self.peak * 0.6).unwrap_or(false) => {}
            Some(_) if self.current.is_some() && level < self.peak * 0.25 => {}
            Some(m) => {
                self.quiet = 0;
                if Some(m) == self.current {
                    self.peak = self.peak.max(level);
                    self.candidate = None;
                    self.seen = 0;
                } else {
                    if Some(m) == self.candidate {
                        self.seen += 1;
                    } else {
                        self.candidate = Some(m);
                        self.seen = 1;
                    }
                    if self.seen >= 2 {
                        if let Some(n) = self.current.take() {
                            out.push(NoteEvent::Off(n));
                        }
                        let vel = ((level / self.gate.max(1e-4)).log10() * 40.0 + 40.0).clamp(20.0, 127.0) as u8;
                        out.push(NoteEvent::On(m, vel));
                        self.current = Some(m);
                        self.peak = level;
                        self.candidate = None;
                        self.seen = 0;
                    }
                }
            }
        }
        out
    }
}

/// Rolling key from the notes played (each note adds weight to its pitch class; old notes fade).
pub struct KeyTracker {
    chroma: [f32; 12],
}

impl KeyTracker {
    pub fn new() -> Self {
        KeyTracker { chroma: [0.0; 12] }
    }
    /// From a whole recording's chroma (energy per pitch class, C first).
    pub fn from_chroma(chroma: [f32; 12]) -> Self {
        let m = chroma.iter().cloned().fold(1e-9f32, f32::max);
        KeyTracker { chroma: chroma.map(|c| c / m) }
    }
    pub fn add(&mut self, midi: u8, weight: f32) {
        for c in self.chroma.iter_mut() {
            *c *= 0.97;
        }
        self.chroma[midi as usize % 12] += weight;
    }
    pub fn key(&self) -> Option<String> {
        if self.chroma.iter().filter(|c| **c > 0.05).count() < 3 {
            return None;
        }
        let corr = |prof: &[f32; 12], tonic: usize| {
            let mc = self.chroma.iter().sum::<f32>() / 12.0;
            let mp = prof.iter().sum::<f32>() / 12.0;
            let (mut num, mut da, mut db) = (0.0, 0.0, 0.0);
            for pc in 0..12 {
                let x = self.chroma[pc] - mc;
                let y = prof[(pc + 12 - tonic) % 12] - mp;
                num += x * y;
                da += x * x;
                db += y * y;
            }
            num / (da * db).sqrt().max(1e-9)
        };
        let mut best = (0usize, false, f32::MIN);
        for t in 0..12 {
            for (minor, prof) in [(false, &MAJOR), (true, &MINOR)] {
                let r = corr(prof, t);
                if r > best.2 {
                    best = (t, minor, r);
                }
            }
        }
        Some(format!("{} {}", NOTE_NAMES[best.0], if best.1 { "minor" } else { "major" }))
    }
}

/// What the overlay shows.
#[derive(Debug, Clone, Default)]
pub struct LiveView {
    pub note: Option<u8>,
    pub hz: f32,
    pub cents: f32,
    pub level: f32,
    /// when `level` was last measured (a stale level means not listening)
    pub level_at: Option<Instant>,
    pub key: Option<String>,
    pub input: String,
    pub midi_out: String,
    pub latency_ms: f32,
    pub last_event: Option<Instant>,
    /// last note-ons, newest last (for checks)
    pub recent: Vec<u8>,
}

pub fn view() -> &'static Mutex<LiveView> {
    static V: OnceLock<Mutex<LiveView>> = OnceLock::new();
    V.get_or_init(|| Mutex::new(LiveView::default()))
}

pub fn list_devices() -> String {
    let mut out = format!("{}\n", crate::audio::list());
    out.push_str("MIDI outputs:\n");
    if let Ok(m) = midir::MidiOutput::new("lookout-studio") {
        for p in m.ports() {
            out.push_str(&format!("  {}\n", m.port_name(&p).unwrap_or_default()));
        }
    }
    out
}

/// Pitch work on/off, and whether notes and chords go out as MIDI (`/midi on|off`).
pub static LISTEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub static MIDI_SEND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// The MIDI port notes go to (shared with the chord lane).
pub static MIDI: Mutex<Option<midir::MidiOutputConnection>> = Mutex::new(None);

pub const WINDOW: usize = 1024;
/// Longer window, only used when the short one hears nothing: low bass (below ~95 Hz) needs it.
pub const WINDOW_LONG: usize = 2048;

/// Short window first (fast), long window as a fallback for low notes. `tail` ends at "now".
pub fn detect(tail: &[f32], sr: f32) -> Option<(f32, f32)> {
    let short = &tail[tail.len().saturating_sub(WINDOW)..];
    yin(short, sr, 90.0, 1500.0).or_else(|| if tail.len() >= WINDOW_LONG { yin(&tail[tail.len() - WINDOW_LONG..], sr, 38.0, 200.0) } else { None })
}
pub const HOP: usize = 128;

/// The device to listen to: its name, and whether it is an output (what the PC plays).
fn wanted(input: Option<&str>) -> anyhow::Result<(cpal::Device, bool)> {
    use cpal::traits::{DeviceTrait, HostTrait};
    // "loopback:NAME" (or "loopback:default") listens to what an output device plays, e.g. a DAW
    if let Some(w) = input.and_then(|w| w.strip_prefix("loopback:")) {
        return Ok((crate::alerts::find_output(w)?, true));
    }
    let host = cpal::default_host();
    let dev = match input {
        Some(want) => host
            .input_devices()?
            .find(|d| d.description().map(|x| x.name().to_lowercase().contains(&want.to_lowercase())).unwrap_or(false))
            .ok_or_else(|| anyhow::anyhow!("no audio input matching {want}"))?,
        None => {
            let main = host.default_input_device();
            let cable = main.as_ref().and_then(|d| d.description().ok()).is_none_or(|x| crate::audio::kind(x.name()) == crate::audio::Kind::Virtual);
            // a virtual cable hears nobody: rather a real microphone
            let real = cable.then(crate::audio::inputs).and_then(|v| crate::audio::best(&v).map(|d| d.name.clone()));
            real.and_then(|n| host.input_devices().ok()?.find(|d| d.description().is_ok_and(|x| x.name() == n))).or(main).ok_or_else(|| anyhow::anyhow!("no audio input"))?
        }
    };
    Ok((dev, false))
}

/// Start listening, and keep listening: when the device goes away or Windows switches to another
/// one, it opens again on what is there. `input`: part of a device name (None = the best one).
/// `midi`: part of a MIDI out port name (None = no MIDI). An error is about the first try only.
pub fn start(input: Option<String>, midi: Option<String>, gate: f32) -> anyhow::Result<()> {
    use cpal::traits::DeviceTrait;
    let mut midi_conn = None;
    let mut midi_name = String::from("off");
    if let Some(want) = &midi {
        // the jam's own port: make the loopback if it isn't there yet (no admin needed)
        if want.to_lowercase().contains("lookout jam") && !crate::midisetup::ports_exist() {
            match crate::midisetup::ensure(false) {
                Ok(r) => eprintln!("{r}"),
                Err(e) => eprintln!("midi: {e}"),
            }
        }
        let m = midir::MidiOutput::new("lookout-studio")?;
        if let Some(p) = m.ports().into_iter().find(|p| m.port_name(p).map(|n| n.to_lowercase().contains(&want.to_lowercase())).unwrap_or(false)) {
            midi_name = m.port_name(&p).unwrap_or_default();
            midi_conn = m.connect(&p, "lookout-studio-out").ok();
        } else {
            midi_name = format!("no port matching {want}");
        }
    }
    view().lock().unwrap().midi_out = midi_name;
    *MIDI.lock().unwrap() = midi_conn;
    crate::chords::start(std::time::Duration::from_millis(150));
    crate::jam::start();
    let first = open(input.as_deref(), gate);
    let (mut stream, failed) = match first {
        Ok(s) => (Some(s), Ok(())),
        Err(e) => (None, Err(e)),
    };
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let now = wanted(input.as_deref()).ok().and_then(|(d, _)| d.description().ok()).map(|x| x.name().to_string());
            let lost = LOST.swap(false, std::sync::atomic::Ordering::Relaxed);
            let same = stream.is_some() && now.as_deref() == Some(view().lock().unwrap().input.as_str());
            if same && !lost {
                continue;
            }
            stream = None;
            if now.is_none() {
                view().lock().unwrap().input = String::new();
                continue;
            }
            match open(input.as_deref(), gate) {
                Ok(s) => {
                    eprintln!("listening to {}", view().lock().unwrap().input);
                    stream = Some(s);
                }
                Err(e) => eprintln!("audio: {e}"),
            }
        }
    });
    failed
}

/// The device went away under the stream.
static LOST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn open(input: Option<&str>, gate: f32) -> anyhow::Result<cpal::Stream> {
    use cpal::traits::{DeviceTrait, StreamTrait};
    let (dev, loopback) = wanted(input)?;
    let cfg = if loopback { dev.default_output_config()? } else { dev.default_input_config()? };
    let fmt = cfg.sample_format();
    let sr = cfg.sample_rate() as f32;
    let ch = cfg.channels() as usize;
    {
        let mut v = view().lock().unwrap();
        v.input = dev.description().map(|x| x.name().to_string()).unwrap_or_default();
        // half a window (where YIN "hears" on average) + one hop + the device buffer (~10 ms)
        v.latency_ms = (WINDOW as f32 / 2.0 + HOP as f32) / sr * 1000.0 + 10.0;
    }
    // the audio callback only copies samples; pitch work runs on its own thread so the device
    // never waits on us (heavy work in the callback causes buffer overruns)
    let (tx, rx) = std::sync::mpsc::channel::<Vec<f32>>();
    let mut ring: Vec<f32> = Vec::with_capacity(WINDOW * 4);
    let mut tracker = Tracker::new(gate);
    let mut keys = KeyTracker::new();
    let mut since_hop = 0usize;
    std::thread::spawn(move || {
      for data in rx {
        let mono: Vec<f32> = data.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect();
        if LISTEN.load(std::sync::atomic::Ordering::Relaxed) {
            crate::chords::feed(&mono, sr);
            crate::jam::feed(&mono, sr);
            crate::bands::feed(&mono, sr);
        }
        for frame in data.chunks(ch) {
            ring.push(frame.iter().sum::<f32>() / ch as f32);
            since_hop += 1;
            if since_hop < HOP || ring.len() < WINDOW {
                continue;
            }
            since_hop = 0;
            let start = ring.len().saturating_sub(WINDOW_LONG);
            let tail = &ring[start..];
            let level = rms(&tail[tail.len() - WINDOW..]);
            // below the gate there is nothing to hear: skip the pitch search
            let on = LISTEN.load(std::sync::atomic::Ordering::Relaxed);
            let pitch = if on && level >= gate { detect(tail, sr) } else { None };
            let events = tracker.push(pitch, level);
            for e in &events {
                if let Some(c) = MIDI.lock().unwrap().as_mut().filter(|_| MIDI_SEND.load(std::sync::atomic::Ordering::Relaxed)) {
                    let _ = match e {
                        NoteEvent::On(n, v) => c.send(&[0x90, *n, *v]),
                        NoteEvent::Off(n) => c.send(&[0x80, *n, 0]),
                    };
                }
                if let NoteEvent::On(n, _) = e {
                    keys.add(*n, 1.0);
                    let mut v = view().lock().unwrap();
                    v.recent.push(*n);
                    if v.recent.len() > 32 {
                        v.recent.remove(0);
                    }
                }
            }
            let mut v = view().lock().unwrap();
            v.level = level;
            v.level_at = Some(Instant::now());
            v.note = tracker.current();
            if let Some((hz, _)) = pitch.filter(|_| tracker.current().is_some()) {
                v.hz = hz;
                v.cents = (hz_to_midi(hz) - hz_to_midi(hz).round()) * 100.0;
            }
            if !events.is_empty() {
                v.last_event = Some(Instant::now());
                v.key = keys.key();
            }
            if ring.len() > WINDOW_LONG * 3 {
                ring.drain(..ring.len() - WINDOW_LONG);
            }
        }
      }
    });
    let handle = move |data: &[f32]| {
        let _ = tx.send(data.to_vec());
    };
    let err = |e: cpal::Error| {
        eprintln!("audio error: {e}");
        if matches!(e.kind(), cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::StreamInvalidated) {
            LOST.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    };
    let stream = match fmt {
        cpal::SampleFormat::F32 => {
            let h = handle;
            dev.build_input_stream(cfg.clone().into(), move |d: &[f32], _| h(d), err, None)?
        }
        cpal::SampleFormat::I16 => {
            let h = handle;
            dev.build_input_stream(cfg.clone().into(), move |d: &[i16], _| h(&d.iter().map(|x| *x as f32 / 32768.0).collect::<Vec<_>>()), err, None)?
        }
        f => anyhow::bail!("unsupported sample format {f:?}"),
    };
    stream.play()?;
    Ok(stream)
}

/// Offline check: play synthetic notes through the same YIN + tracker and measure how long after
/// each note starts it is reported. Returns a report.
pub fn latency_test(sr: f32) -> String {
    let notes = [40u8, 45, 52, 57, 60, 64, 67, 72, 76, 81];
    let mut sig: Vec<f32> = Vec::new();
    let mut starts = Vec::new();
    for &n in &notes {
        let hz = 440.0 * 2f32.powf((n as f32 - 69.0) / 12.0);
        starts.push(sig.len());
        for i in 0..(sr * 0.4) as usize {
            let t = i as f32 / sr;
            // a little harmonic content like a real voice or instrument
            sig.push(0.3 * (std::f32::consts::TAU * hz * t).sin() + 0.1 * (std::f32::consts::TAU * 2.0 * hz * t).sin());
        }
        for _ in 0..(sr * 0.1) as usize {
            sig.push(0.0);
        }
    }
    let mut tracker = Tracker::new(0.01);
    let mut found: Vec<(u8, usize)> = Vec::new();
    let mut pos = WINDOW;
    while pos <= sig.len() {
        let tail = &sig[pos.saturating_sub(WINDOW_LONG)..pos];
        for e in tracker.push(detect(tail, sr), rms(&tail[tail.len() - WINDOW..])) {
            if let NoteEvent::On(n, _) = e {
                found.push((n, pos));
            }
        }
        pos += HOP;
    }
    let mut out = format!("latency test at {sr} Hz, window {WINDOW}, hop {HOP}\n");
    let mut total = 0.0;
    let mut hits = 0;
    for (i, &n) in notes.iter().enumerate() {
        match found.iter().find(|(m, p)| *m == n && *p >= starts[i]) {
            Some((_, p)) => {
                let ms = (*p - starts[i]) as f32 / sr * 1000.0;
                total += ms;
                hits += 1;
                out.push_str(&format!("  {:<4} detected after {ms:5.1} ms\n", note_name(n)));
            }
            None => out.push_str(&format!("  {:<4} MISSED\n", note_name(n))),
        }
    }
    out.push_str(&format!("{hits}/{} notes, mean {:.1} ms (+ device buffer)\n", notes.len(), total / hits.max(1) as f32));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// LOOKOUT_INPUT="part of an input's name" cargo test it_opens_again -- --ignored
    #[test]
    #[ignore]
    fn it_opens_again_when_the_device_drops_out() {
        let fresh = || view().lock().unwrap().level_at.is_some_and(|t| t.elapsed().as_millis() < 500);
        let wait = |s: f32| std::thread::sleep(std::time::Duration::from_secs_f32(s));
        start(std::env::var("LOOKOUT_INPUT").ok(), None, 0.01).unwrap();
        wait(1.0);
        assert!(fresh(), "never heard anything");
        let was = view().lock().unwrap().input.clone();
        // as if Windows had moved to another device, then as if this one had gone
        view().lock().unwrap().input = "something else".into();
        wait(3.5);
        assert!(fresh() && view().lock().unwrap().input == was);
        LOST.store(true, std::sync::atomic::Ordering::Relaxed);
        wait(3.5);
        assert!(fresh() && !LOST.load(std::sync::atomic::Ordering::Relaxed));
        // a name that isn't there is an error at first, not a crash
        assert!(start(Some("no such device".into()), None, 0.01).is_err());
    }
    fn sine(hz: f32, sr: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (std::f32::consts::TAU * hz * i as f32 / sr).sin() * 0.5).collect()
    }
    #[test]
    fn yin_finds_pitches() {
        for hz in [82.41f32, 110.0, 220.0, 440.0, 880.0] {
            let (f, c) = yin(&sine(hz, 48000.0, 2048), 48000.0, 40.0, 1500.0).unwrap();
            assert!((hz_to_midi(f) - hz_to_midi(hz)).abs() < 0.1, "{hz} -> {f}");
            assert!(c > 0.9);
        }
        assert!(yin(&vec![0.0; 2048], 48000.0, 40.0, 1500.0).is_none());
    }
    #[test]
    fn tracker_makes_clean_events() {
        let mut t = Tracker::new(0.01);
        let a = Some((440.0, 0.95));
        assert!(t.push(a, 0.2).is_empty());
        assert_eq!(t.push(a, 0.2), vec![NoteEvent::On(69, t_vel(0.2))]);
        assert!(t.push(a, 0.2).is_empty());
        for _ in 0..2 {
            assert!(t.push(None, 0.0).is_empty());
        }
        assert_eq!(t.push(None, 0.0), vec![NoteEvent::Off(69)]);
    }
    fn t_vel(level: f32) -> u8 {
        ((level / 0.01f32).log10() * 40.0 + 40.0).clamp(20.0, 127.0) as u8
    }
    #[test]
    fn key_of_c_major_scale() {
        let mut k = KeyTracker::new();
        for n in [60, 62, 64, 65, 67, 69, 71, 72, 67, 64, 60] {
            k.add(n, 1.0);
        }
        assert_eq!(k.key().as_deref(), Some("C major"));
    }
    #[test]
    fn latency_is_low() {
        let r = latency_test(48000.0);
        assert!(r.contains("10/10"), "{r}");
    }
}

/// Real-device check: play notes into one audio device (e.g. "CABLE Input") while listening on
/// another ("CABLE Output"), and time how long after each note is sent it is recognised.
/// Includes both device buffers, so it is an upper bound on what a player feels.
pub fn loop_test(out_name: &str, in_name: &str) -> anyhow::Result<String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let host = cpal::default_host();
    let find_out = host
        .output_devices()?
        .find(|d| d.description().map(|x| x.name().to_lowercase().contains(&out_name.to_lowercase())).unwrap_or(false))
        .ok_or_else(|| anyhow::anyhow!("no output device matching {out_name}"))?;
    let ocfg = find_out.default_output_config()?;
    let osr = ocfg.sample_rate() as f32;
    let och = ocfg.channels() as usize;
    let notes: Vec<u8> = vec![45, 52, 57, 60, 64, 67, 72, 76];
    let sent: Arc<Mutex<Vec<(u8, Instant)>>> = Arc::new(Mutex::new(Vec::new()));
    let heard: Arc<Mutex<Vec<(u8, Instant)>>> = Arc::new(Mutex::new(Vec::new()));

    // listener
    let _in = {
        let dev = host
            .input_devices()?
            .find(|d| d.description().map(|x| x.name().to_lowercase().contains(&in_name.to_lowercase())).unwrap_or(false))
            .ok_or_else(|| anyhow::anyhow!("no input device matching {in_name}"))?;
        let cfg = dev.default_input_config()?;
        let sr = cfg.sample_rate() as f32;
        let ch = cfg.channels() as usize;
        let heard = heard.clone();
        let mut ring: Vec<f32> = Vec::new();
        let mut tracker = Tracker::new(0.01);
        let mut since = 0usize;
        let s = dev.build_input_stream(
            cfg.into(),
            move |d: &[f32], _| {
                for f in d.chunks(ch) {
                    ring.push(f.iter().sum::<f32>() / ch as f32);
                    since += 1;
                    if since < HOP || ring.len() < WINDOW {
                        continue;
                    }
                    since = 0;
                    let tail = &ring[ring.len().saturating_sub(WINDOW_LONG)..];
                    for e in tracker.push(detect(tail, sr), rms(&tail[tail.len() - WINDOW..])) {
                        if let NoteEvent::On(n, _) = e {
                            heard.lock().unwrap().push((n, Instant::now()));
                        }
                    }
                    if ring.len() > WINDOW_LONG * 3 {
                        ring.drain(..ring.len() - WINDOW_LONG);
                    }
                }
            },
            |e| eprintln!("in: {e}"),
            None,
        )?;
        s.play()?;
        s
    };
    // player: 350 ms per note, 150 ms gap
    let per = (osr * 0.5) as usize;
    let on = (osr * 0.35) as usize;
    let total = per * notes.len();
    let mut i = 0usize;
    let sent2 = sent.clone();
    let notes2 = notes.clone();
    let out = find_out.build_output_stream(
        ocfg.into(),
        move |d: &mut [f32], _| {
            for f in d.chunks_mut(och) {
                let k = i / per;
                let pos = i % per;
                let v = if k < notes2.len() && pos < on {
                    if pos == 0 {
                        sent2.lock().unwrap().push((notes2[k], Instant::now()));
                    }
                    let hz = 440.0 * 2f32.powf((notes2[k] as f32 - 69.0) / 12.0);
                    let t = pos as f32 / osr;
                    0.3 * (std::f32::consts::TAU * hz * t).sin() + 0.1 * (std::f32::consts::TAU * 2.0 * hz * t).sin()
                } else {
                    0.0
                };
                for x in f.iter_mut() {
                    *x = v;
                }
                i += 1;
            }
        },
        |e| eprintln!("out: {e}"),
        None,
    )?;
    out.play()?;
    std::thread::sleep(std::time::Duration::from_secs_f32(total as f32 / osr + 0.8));
    drop(out);
    let sent = sent.lock().unwrap().clone();
    let heard = heard.lock().unwrap().clone();
    let mut rep = format!("loop test: {out_name} -> {in_name}\n");
    let mut lat = Vec::new();
    for (n, t0) in &sent {
        match heard.iter().find(|(m, t)| m == n && *t >= *t0) {
            Some((_, t)) => {
                let ms = t.duration_since(*t0).as_secs_f32() * 1000.0;
                lat.push(ms);
                rep.push_str(&format!("  {:<4} {ms:6.1} ms\n", note_name(*n)));
            }
            None => rep.push_str(&format!("  {:<4} MISSED\n", note_name(*n))),
        }
    }
    let extra = heard.len().saturating_sub(lat.len());
    lat.sort_by(|a, b| a.total_cmp(b));
    let med = lat.get(lat.len() / 2).copied().unwrap_or(0.0);
    rep.push_str(&format!("{}/{} notes, median {med:.1} ms (send to recognised, both buffers), {extra} extra notes\n", lat.len(), sent.len()));
    Ok(rep)
}
