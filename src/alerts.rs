//! Alerts on dedicated outputs, and a listen-only sound watcher (e.g. a fishing bobber splash).
//!
//! The watcher only *listens* to what an output device plays (WASAPI loopback); it never sends
//! anything to the game. When it hears the sound it flashes the overlay and fires the alerts:
//! a chime on a chosen audio device and/or a MIDI note on a chosen port, so the cue can go to
//! headphones, a speaker, a controller light or a DAW without mixing into the game audio.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Outs {
    audio_name: String,
    chime: Option<Arc<AtomicU32>>, // samples left to play; 0 = silent
    _stream: Option<SendStream>,
    midi: Option<midir::MidiOutputConnection>,
    midi_name: String,
    note: u8,
    channel: u8,
}

/// cpal streams aren't Send on every platform; we only keep it alive, never touch it.
struct SendStream(#[allow(dead_code)] cpal::Stream);
unsafe impl Send for SendStream {}

fn outs() -> &'static Mutex<Outs> {
    static O: OnceLock<Mutex<Outs>> = OnceLock::new();
    O.get_or_init(|| Mutex::new(Outs { note: 84, channel: 15, ..Default::default() }))
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct WatchState {
    pub listening_to: String,
    pub alert_audio: String,
    pub alert_midi: String,
    pub hits: u32,
    pub last_hit_secs_ago: Option<f32>,
    pub level: f32,
    pub baseline: f32,
}

static HITS: AtomicU32 = AtomicU32::new(0);
static PLAYING_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_HIT: Mutex<Option<Instant>> = Mutex::new(None);
static WATCHING: AtomicBool = AtomicBool::new(false);

fn watch_info() -> &'static Mutex<WatchState> {
    static W: OnceLock<Mutex<WatchState>> = OnceLock::new();
    W.get_or_init(|| Mutex::new(WatchState::default()))
}

pub fn state() -> WatchState {
    let mut s = watch_info().lock().unwrap().clone();
    let o = outs().lock().unwrap();
    s.alert_audio = if o.audio_name.is_empty() { "off".into() } else { o.audio_name.clone() };
    s.alert_midi = if o.midi_name.is_empty() { "off".into() } else { format!("{} (note {}, ch {})", o.midi_name, o.note, o.channel + 1) };
    s.hits = HITS.load(Ordering::Relaxed);
    s.last_hit_secs_ago = LAST_HIT.lock().unwrap().map(|t| t.elapsed().as_secs_f32());
    s
}

pub fn find_output(want: &str) -> anyhow::Result<cpal::Device> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    if want.is_empty() || want == "default" {
        return host.default_output_device().ok_or_else(|| anyhow::anyhow!("no default output"));
    }
    host.output_devices()?
        .find(|d| d.description().map(|x| x.name().to_lowercase().contains(&want.to_lowercase())).unwrap_or(false))
        .ok_or_else(|| anyhow::anyhow!("no audio output matching {want}"))
}

/// Set up the alert outputs. Either may be None.
pub fn setup(audio: Option<&str>, midi: Option<&str>, note: u8, channel: u8) -> anyhow::Result<()> {
    use cpal::traits::{DeviceTrait, StreamTrait};
    let mut o = outs().lock().unwrap();
    o.note = note.min(127);
    o.channel = channel.min(15);
    if let Some(want) = audio {
        let dev = find_output(want)?;
        let cfg = dev.default_output_config()?;
        let sr = cfg.sample_rate() as f32;
        let ch = cfg.channels() as usize;
        let left = Arc::new(AtomicU32::new(0));
        let l2 = left.clone();
        let total = (sr * 0.6) as u32;
        let stream = dev.build_output_stream(
            cfg.into(),
            move |d: &mut [f32], _| {
                for f in d.chunks_mut(ch) {
                    let n = l2.load(Ordering::Relaxed);
                    let v = if n > 0 {
                        l2.store(n - 1, Ordering::Relaxed);
                        let i = (total - n) as f32 / sr;
                        chime_sample(i)
                    } else {
                        0.0
                    };
                    for x in f.iter_mut() {
                        *x = v;
                    }
                }
            },
            |e| eprintln!("alert out: {e}"),
            None,
        )?;
        stream.play()?;
        o.audio_name = dev.description().map(|x| x.name().to_string()).unwrap_or_default();
        o.chime = Some(left);
        o._stream = Some(SendStream(stream));
        o.chime.as_ref().unwrap().store(0, Ordering::Relaxed);
        // remember the length for fire()
        CHIME_LEN.store(total, Ordering::Relaxed);
    }
    if let Some(want) = midi {
        let m = midir::MidiOutput::new("lookout-studio-alerts")?;
        let p = m
            .ports()
            .into_iter()
            .find(|p| m.port_name(p).map(|n| n.to_lowercase().contains(&want.to_lowercase())).unwrap_or(false))
            .ok_or_else(|| anyhow::anyhow!("no MIDI out matching {want}"))?;
        o.midi_name = m.port_name(&p).unwrap_or_default();
        o.midi = Some(m.connect(&p, "alerts").map_err(|e| anyhow::anyhow!("{e}"))?);
    }
    Ok(())
}

static CHIME_LEN: AtomicU32 = AtomicU32::new(0);

/// Two-tone bell: bright, short, easy to notice over game audio.
fn chime_sample(t: f32) -> f32 {
    let env = (-t * 7.0).exp() * (t * 400.0).min(1.0);
    let tau = std::f32::consts::TAU;
    let a = (tau * 1318.5 * t).sin() + 0.5 * (tau * 2637.0 * t).sin();
    let b = if t > 0.12 { (tau * 1760.0 * (t - 0.12)).sin() * (-(t - 0.12) * 7.0).exp() } else { 0.0 };
    0.22 * (a * env + b)
}

/// Fire all configured alerts (chime + MIDI note), plus an overlay flash if a shared state is given.
pub fn fire(what: &str) {
    let mut o = outs().lock().unwrap();
    if let Some(c) = &o.chime {
        c.store(CHIME_LEN.load(Ordering::Relaxed), Ordering::Relaxed);
        *PLAYING_UNTIL.lock().unwrap() = Some(Instant::now() + Duration::from_millis(900));
    }
    let (note, chan) = (o.note, o.channel);
    if let Some(m) = o.midi.as_mut() {
        let _ = m.send(&[0x90 | chan, note, 110]);
    }
    drop(o);
    if outs().lock().unwrap().midi.is_some() {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            if let Some(m) = outs().lock().unwrap().midi.as_mut() {
                let _ = m.send(&[0x80 | chan, note, 0]);
            }
        });
    }
    crate::control::bump(1.0);
    crate::control::set_alert(what);
}

/// Splash-like burst detector. Feeds on mono frames; returns true on a hit.
/// A splash is a short noisy burst: high-band energy jumps well above its recent baseline.
pub struct Burst {
    pub sensitivity: f32,
    baseline: f32,
    prev: f32,
    cool: u32,
    warm: u32,
    /// onset being checked: (hops since, peak level)
    pending: Option<(u32, f32)>,
    pub level: f32,
}

impl Burst {
    pub fn new(sensitivity: f32) -> Self {
        Burst { sensitivity, baseline: 0.002, prev: 0.0, cool: 0, warm: 0, pending: None, level: 0.0 }
    }
    /// `hop`: one block of mono samples (~10 ms). `cool_hops`: refractory after a hit.
    pub fn push(&mut self, hop: &[f32], cool_hops: u32) -> bool {
        // first difference = cheap high-pass; splashes are mostly above 1 kHz
        let mut e = 0.0;
        for &x in hop {
            let d = x - self.prev;
            self.prev = x;
            e += d * d;
        }
        let level = (e / hop.len().max(1) as f32).sqrt();
        self.level = level;
        // first second: just learn the room's level
        if self.warm < 100 {
            self.warm += 1;
            self.baseline += (level - self.baseline) * 0.2;
            return false;
        }
        // A splash is a burst that dies away. An onset only counts if, 200 ms later, the level has
        // fallen below half its peak; sound that keeps going (music, a new ambience) is ignored.
        let mut hit = false;
        if let Some((k, peak)) = self.pending {
            let peak = peak.max(level);
            if k + 1 >= 20 {
                self.pending = None;
                if level < peak * 0.5 {
                    hit = true;
                } else {
                    self.baseline = level; // sustained: that is the new normal
                    self.cool = 30;
                }
            } else {
                self.pending = Some((k + 1, peak));
            }
        } else if self.cool == 0 && level > self.baseline * self.sensitivity && level > 0.004 {
            self.pending = Some((0, level));
        }
        // the baseline follows the ambience slowly, and barely moves during a burst
        let rate = if level > self.baseline * 2.0 { 0.002 } else { 0.02 };
        self.baseline += (level - self.baseline) * rate;
        self.baseline = self.baseline.max(0.0005);
        if self.cool > 0 {
            self.cool -= 1;
        }
        if hit {
            self.cool = cool_hops;
        }
        hit
    }
}

/// Listen to what an output device plays (loopback) and alert on bursts. `device`: part of an
/// output device name, or "" for the default output.
pub fn watch(device: &str, sensitivity: f32) -> anyhow::Result<()> {
    use cpal::traits::{DeviceTrait, StreamTrait};
    let dev = find_output(device)?;
    let cfg = dev.default_output_config()?;
    let sr = cfg.sample_rate() as f32;
    let ch = cfg.channels() as usize;
    let name = dev.description().map(|x| x.name().to_string()).unwrap_or_default();
    {
        let mut w = watch_info().lock().unwrap();
        w.listening_to = format!("{name} (loopback)");
    }
    let (tx, rx) = std::sync::mpsc::channel::<Vec<f32>>();
    std::thread::spawn(move || {
        let hop_len = (sr * 0.01) as usize;
        let cool = 150; // 1.5 s
        let mut det = Burst::new(sensitivity);
        let mut buf: Vec<f32> = Vec::new();
        for data in rx {
            for f in data.chunks(ch) {
                buf.push(f.iter().sum::<f32>() / ch as f32);
            }
            while buf.len() >= hop_len {
                let hop: Vec<f32> = buf.drain(..hop_len).collect();
                // ignore our own chime if it plays on the device being listened to
                let own = PLAYING_UNTIL.lock().unwrap().map(|t| Instant::now() < t).unwrap_or(false);
                let hit = det.push(&hop, cool) && !own;
                {
                    let mut w = watch_info().lock().unwrap();
                    w.level = det.level;
                    w.baseline = det.baseline;
                }
                if hit {
                    HITS.fetch_add(1, Ordering::Relaxed);
                    *LAST_HIT.lock().unwrap() = Some(Instant::now());
                    fire("Splash!");
                }
            }
        }
    });
    let stream = dev.build_input_stream(
        cfg.into(),
        move |d: &[f32], _| {
            let _ = tx.send(d.to_vec());
        },
        |e| eprintln!("watch: {e}"),
        None,
    )?;
    stream.play()?;
    WATCHING.store(true, Ordering::Relaxed);
    std::mem::forget(stream); // runs for the life of the process
    Ok(())
}

/// Offline check of the detector: soft ambience with a few splash-like bursts and some music-like
/// tones that should NOT trigger.
pub fn self_test(sensitivity: f32) -> String {
    let sr = 48000.0f32;
    let mut rng = 12345u32;
    let mut noise = move || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        (rng as f32 / u32::MAX as f32) * 2.0 - 1.0
    };
    let secs = 20.0;
    let n = (sr * secs) as usize;
    let bursts = [3.0f32, 8.5, 14.0, 18.0];
    let tones = [5.5f32, 11.0];
    let mut sig = vec![0.0f32; n];
    for (i, s) in sig.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let mut v = 0.01 * noise();
        for &b in &bursts {
            if t >= b && t < b + 0.35 {
                let e = (-(t - b) * 9.0).exp();
                v += 0.25 * e * noise();
            }
        }
        for &b in &tones {
            if t >= b && t < b + 1.0 {
                v += 0.2 * (std::f32::consts::TAU * 220.0 * t).sin();
            }
        }
        *s = v;
    }
    let hop = (sr * 0.01) as usize;
    let mut det = Burst::new(sensitivity);
    let mut hits = Vec::new();
    for (k, h) in sig.chunks(hop).enumerate() {
        if det.push(h, 150) {
            hits.push(k as f32 * 0.01);
        }
    }
    let found = bursts.iter().filter(|b| hits.iter().any(|h| *h >= **b && *h < **b + 0.4)).count();
    let false_hits = hits.iter().filter(|h| !bursts.iter().any(|b| **h >= *b && **h < *b + 0.4)).count();
    let lat: Vec<f32> = bursts.iter().filter_map(|b| hits.iter().find(|h| **h >= *b && **h < *b + 0.4).map(|h| (h - b) * 1000.0)).collect();
    format!(
        "splash self-test (sensitivity {sensitivity}): {found}/{} bursts found, {false_hits} false alerts (2 tones + ambience), detect after {:?} ms",
        bursts.len(),
        lat.iter().map(|x| x.round() as i32).collect::<Vec<_>>()
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_splashes_not_tones() {
        let r = super::self_test(4.0);
        assert!(r.contains("4/4 bursts found, 0 false"), "{r}");
    }
}

/// Test helper: play `count` splash-like bursts into an output device, 3 s apart.
pub fn play_demo(device: &str, count: u32) -> anyhow::Result<()> {
    use cpal::traits::{DeviceTrait, StreamTrait};
    let dev = find_output(device)?;
    let cfg = dev.default_output_config()?;
    let sr = cfg.sample_rate() as f32;
    let ch = cfg.channels() as usize;
    let mut i = 0usize;
    let mut rng = 99u32;
    let period = (sr * 3.0) as usize;
    let stream = dev.build_output_stream(
        cfg.into(),
        move |d: &mut [f32], _| {
            for f in d.chunks_mut(ch) {
                rng ^= rng << 13;
                rng ^= rng >> 17;
                rng ^= rng << 5;
                let nz = (rng as f32 / u32::MAX as f32) * 2.0 - 1.0;
                let t = (i % period) as f32 / sr;
                let burst = if i >= period && t < 0.35 { 0.25 * (-t * 9.0).exp() * nz } else { 0.0 };
                let v = 0.01 * nz + burst;
                for x in f.iter_mut() {
                    *x = v;
                }
                i += 1;
            }
        },
        |e| eprintln!("demo: {e}"),
        None,
    )?;
    stream.play()?;
    std::thread::sleep(Duration::from_secs_f32(3.0 * (count as f32 + 1.0) + 0.5));
    Ok(())
}

/// Record what an output device plays (loopback) to a mono 16-bit WAV, for tuning.
pub fn record(device: &str, secs: f32, path: &str) -> anyhow::Result<String> {
    use cpal::traits::{DeviceTrait, StreamTrait};
    let dev = find_output(device)?;
    let cfg = dev.default_output_config()?;
    let sr = cfg.sample_rate();
    let ch = cfg.channels() as usize;
    let name = dev.description().map(|x| x.name().to_string()).unwrap_or_default();
    let buf: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
    let b2 = buf.clone();
    let stream = dev.build_input_stream(
        cfg.into(),
        move |d: &[f32], _| {
            let mut b = b2.lock().unwrap();
            for f in d.chunks(ch) {
                b.push(f.iter().sum::<f32>() / ch as f32);
            }
        },
        |e| eprintln!("record: {e}"),
        None,
    )?;
    stream.play()?;
    // label track: when the user right-clicks (they click the bobber after a bite). Read-only.
    let start = Instant::now();
    let mut clicks = Vec::new();
    let mut was = false;
    while start.elapsed().as_secs_f32() < secs {
        let down = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x02) } as u16 & 0x8000 != 0;
        if down && !was {
            clicks.push(format!("{:.2}", start.elapsed().as_secs_f32()));
        }
        was = down;
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(stream);
    let _ = std::fs::write(format!("{path}.clicks.txt"), clicks.join("\n"));
    let s = buf.lock().unwrap();
    write_wav(path, sr, &s)?;
    Ok(format!("recorded {:.1} s from {name} to {path}", s.len() as f32 / sr as f32))
}

fn write_wav(path: &str, sr: u32, s: &[f32]) -> std::io::Result<()> {
    let mut out = Vec::with_capacity(44 + s.len() * 2);
    let data = (s.len() * 2) as u32;
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sr.to_le_bytes());
    out.extend_from_slice(&(sr * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for x in s {
        out.extend_from_slice(&((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, out)
}

fn read_wav(path: &str) -> anyhow::Result<(f32, Vec<f32>)> {
    let b = std::fs::read(path)?;
    anyhow::ensure!(b.len() > 44 && &b[0..4] == b"RIFF", "not a wav");
    let sr = u32::from_le_bytes([b[24], b[25], b[26], b[27]]) as f32;
    let s = b[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
    Ok((sr, s))
}

/// Run the detector over a recording at several sensitivities; print hit times.
pub fn analyze(path: &str) -> anyhow::Result<String> {
    let (sr, s) = read_wav(path)?;
    let hop = (sr * 0.01) as usize;
    let mut out = format!("{path}: {:.1} s\n", s.len() as f32 / sr);
    for sens in [2.0f32, 3.0, 4.0, 6.0, 8.0, 12.0] {
        let mut det = Burst::new(sens);
        let mut hits = Vec::new();
        for (k, h) in s.chunks(hop).enumerate() {
            if det.push(h, 150) {
                hits.push(format!("{:.1}", k as f32 * 0.01 - 0.2));
            }
        }
        out.push_str(&format!("  sensitivity {sens:>4}: {:>3} hits  [{}]\n", hits.len(), hits.join(", ")));
    }
    // loudest high-band bursts, independent of the detector
    let mut prev = 0.0;
    let lv: Vec<f32> = s
        .chunks(hop)
        .map(|h| {
            let mut e = 0.0;
            for &x in h {
                let d = x - prev;
                prev = x;
                e += d * d;
            }
            (e / h.len() as f32).sqrt()
        })
        .collect();
    let mut med = lv.clone();
    med.sort_by(|a, b| a.total_cmp(b));
    let m = med[med.len() / 2].max(1e-6);
    let mut peaks: Vec<(usize, f32)> = (1..lv.len().saturating_sub(1)).filter(|&i| lv[i] >= lv[i - 1] && lv[i] >= lv[i + 1]).map(|i| (i, lv[i] / m)).collect();
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut kept: Vec<(usize, f32)> = Vec::new();
    for p in peaks {
        if kept.iter().all(|k| (k.0 as i64 - p.0 as i64).abs() > 100) {
            kept.push(p);
        }
        if kept.len() >= 15 {
            break;
        }
    }
    kept.sort_by_key(|k| k.0);
    out.push_str(&format!("  median high-band level {m:.4}; biggest bursts (time s / x median / decay to 200 ms):\n"));
    for (i, r) in kept {
        let after = lv.get(i + 20).copied().unwrap_or(0.0) / lv[i].max(1e-6);
        out.push_str(&format!("    {:6.1}  x{:5.1}  {:.2}\n", i as f32 * 0.01, r, after));
    }
    Ok(out)
}
