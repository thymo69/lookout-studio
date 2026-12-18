//! Chord lane: polyphonic notes from Basic Pitch (Spotify, Apache-2.0, see
//! models/basic-pitch-LICENSE.txt; the model loading follows NoiseNerd's melody.rs), run a few
//! times a second over the last 2 s of audio, then named as a chord.
//! Slower than the live lane (~0.3-0.6 s) because the model needs context.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use tract_onnx::prelude::*;

const MODEL: &[u8] = include_bytes!("../models/basic-pitch.onnx");
pub const RATE: f32 = 22_050.0;
pub const WINDOW: usize = 43_844;
const FRAMES: usize = 172;
const KEYS: usize = 88;
const MIDI_OFFSET: u8 = 21;
/// Frames looked at, just before the window's end (the last few frames are less sure).
const RECENT: std::ops::Range<usize> = (FRAMES - 16)..(FRAMES - 4);
const NOTE_ON: f32 = 0.35;
/// Also count quieter keys that reach this share of the strongest one (inner voices are weak).
const NOTE_REL: f32 = 0.45;
const NOTE_FLOOR: f32 = 0.2;

pub fn active(k: &[f32; KEYS]) -> Vec<u8> {
    let top = k.iter().cloned().fold(0.0, f32::max);
    let th = NOTE_ON.min((top * NOTE_REL).max(NOTE_FLOOR));
    (0..KEYS).filter(|i| k[*i] > th).map(|i| i as u8 + MIDI_OFFSET).collect()
}
/// MIDI channel for chord notes (0-based; the live lane uses channel 1 = 0).
const CHORD_CHANNEL: u8 = 1;

type Model = Arc<TypedRunnableModel>;

/// Panel toggle for the chord lane.
pub static CHORDS_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn model() -> Result<Model> {
    static CELL: OnceLock<Result<Model, String>> = OnceLock::new();
    CELL.get_or_init(|| load().map_err(|e| format!("{e:#}"))).clone().map_err(|e| anyhow!(e))
}

fn load() -> Result<Model> {
    let mut m = tract_onnx::onnx().model_for_read(&mut std::io::Cursor::new(MODEL)).context("cannot read the note model")?;
    let outs = m.output_outlets()?.to_vec();
    // only the note activations are needed here
    let o = outs
        .iter()
        .copied()
        .find(|o| m.outlet_label(*o) == Some("StatefulPartitionedCall:1") || m.node(o.node).name == "StatefulPartitionedCall:1")
        .ok_or_else(|| anyhow!("note model has no note output"))?;
    m.outputs = vec![o];
    Ok(m.with_input_fact(0, f32::fact([1, WINDOW, 1]).into())?.into_optimized().context("cannot prepare the note model")?.into_runnable()?)
}

/// Note activations (0..1) per piano key, averaged over the most recent frames.
pub fn recent_keys(x: &[f32]) -> Result<[f32; KEYS]> {
    anyhow::ensure!(x.len() == WINDOW);
    let out = model()?.run(tvec!(Tensor::from_shape(&[1, WINDOW, 1], x)?.into()))?;
    let n = out[0].try_as_plain_ram()?.as_slice::<f32>()?.to_vec();
    let mut k = [0f32; KEYS];
    for f in RECENT {
        for i in 0..KEYS {
            k[i] += n[f * KEYS + i];
        }
    }
    for v in k.iter_mut() {
        *v /= RECENT.len() as f32;
    }
    Ok(k)
}

const NAMES: [&str; 12] = crate::live::NOTE_NAMES;

/// Chord shapes: (suffix, intervals from the root). Order breaks ties (simpler first).
pub const SHAPES: &[(&str, &[u8])] = &[
    ("", &[0, 4, 7]),
    ("m", &[0, 3, 7]),
    ("5", &[0, 7]),
    ("7", &[0, 4, 7, 10]),
    ("maj7", &[0, 4, 7, 11]),
    ("m7", &[0, 3, 7, 10]),
    ("sus4", &[0, 5, 7]),
    ("sus2", &[0, 2, 7]),
    ("dim", &[0, 3, 6]),
    ("aug", &[0, 4, 8]),
    ("6", &[0, 4, 7, 9]),
    ("m6", &[0, 3, 7, 9]),
    ("m7b5", &[0, 3, 6, 10]),
    ("dim7", &[0, 3, 6, 9]),
    ("add9", &[0, 2, 4, 7]),
    ("madd9", &[0, 2, 3, 7]),
    ("9", &[0, 2, 4, 7, 10]),
    ("maj9", &[0, 2, 4, 7, 11]),
    ("m9", &[0, 2, 3, 7, 10]),
];

/// Name the chord in a set of MIDI notes. Returns e.g. "Am7", "C/E", or None for < 2 pitch classes.
pub fn name_chord(notes: &[u8]) -> Option<String> {
    let mut pcs = [false; 12];
    for n in notes {
        pcs[*n as usize % 12] = true;
    }
    let count = pcs.iter().filter(|x| **x).count();
    if count < 2 {
        return None;
    }
    let bass = *notes.iter().min()? % 12;
    let mut best: Option<(f32, String)> = None;
    for root in 0..12u8 {
        for (i, (suffix, iv)) in SHAPES.iter().enumerate() {
            let shape: Vec<u8> = iv.iter().map(|x| (root + x) % 12).collect();
            let hit = shape.iter().filter(|p| pcs[**p as usize]).count() as f32;
            let missing = shape.len() as f32 - hit;
            let extra = count as f32 - hit;
            if !pcs[root as usize] || missing > 1.0 || (missing > 0.0 && hit < 3.0) {
                continue; // the root has to be played, and at most one note (the 5th) may be missing
            }
            // fit, then prefer the bass as root, then simpler shapes
            let score = hit * 2.0 - missing * 2.5 - extra * 1.5 + if root == bass { 0.6 } else { 0.0 } - i as f32 * 0.01;
            if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
                let mut name = format!("{}{}", NAMES[root as usize], suffix);
                if root != bass {
                    name.push_str(&format!("/{}", NAMES[bass as usize]));
                }
                best = Some((score, name));
            }
        }
    }
    best.map(|b| b.1)
}

/// Scale notes of a key like "A minor" (natural minor / major).
pub fn scale_of(key: &str) -> Option<String> {
    let mut it = key.split_whitespace();
    let first = it.next()?;
    let tonic = NAMES.iter().position(|n| *n == first)? as u8;
    let steps: &[u8] = if it.next()? == "minor" { &[0, 2, 3, 5, 7, 8, 10] } else { &[0, 2, 4, 5, 7, 9, 11] };
    Some(steps.iter().map(|s| NAMES[((tonic + s) % 12) as usize]).collect::<Vec<_>>().join(" "))
}

#[derive(Debug, Clone, Default)]
pub struct ChordView {
    pub chord: Option<String>,
    pub notes: Vec<u8>,
    pub infer_ms: f32,
    pub running: bool,
    /// chords shown so far, newest last (for checks)
    pub recent: Vec<String>,
}

pub fn view() -> &'static Mutex<ChordView> {
    static V: OnceLock<Mutex<ChordView>> = OnceLock::new();
    V.get_or_init(|| Mutex::new(ChordView::default()))
}

struct Feed {
    ring: Vec<f32>,
    pos: f64,
    step: f64,
    prev: f32,
}

fn feed_state() -> &'static Mutex<Feed> {
    static F: OnceLock<Mutex<Feed>> = OnceLock::new();
    F.get_or_init(|| Mutex::new(Feed { ring: Vec::new(), pos: 0.0, step: 1.0, prev: 0.0 }))
}

/// Feed mono samples at `sr`; resampled to 22.05 kHz (linear, after a light low-pass).
pub fn feed(mono: &[f32], sr: f32) {
    let mut f = feed_state().lock().unwrap();
    f.step = sr as f64 / RATE as f64;
    for &x in mono {
        let y = 0.5 * (x + f.prev);
        f.prev = x;
        f.pos += 1.0;
        while f.pos >= f.step {
            f.pos -= f.step;
            f.ring.push(y);
        }
    }
    let n = f.ring.len();
    if n > WINDOW * 2 {
        f.ring.drain(..n - WINDOW);
    }
}

/// Start the chord worker: every `every` it runs the model on the last 2 s and updates the view
/// (and sends chord notes on MIDI channel 2 if the live lane has a MIDI port).
pub fn start(every: Duration) {
    std::thread::spawn(move || {
        if let Err(e) = model() {
            eprintln!("chords: {e}");
            return;
        }
        view().lock().unwrap().running = true;
        let mut sounding: Vec<u8> = Vec::new();
        let mut last_name: Option<String> = None;
        let mut same = 0;
        loop {
            std::thread::sleep(every);
            if !CHORDS_ON.load(std::sync::atomic::Ordering::Relaxed) {
                continue;
            }
            let win = {
                let f = feed_state().lock().unwrap();
                if f.ring.len() < WINDOW {
                    continue;
                }
                f.ring[f.ring.len() - WINDOW..].to_vec()
            };
            let t = Instant::now();
            let Ok(keys) = recent_keys(&win) else { continue };
            let ms = t.elapsed().as_secs_f32() * 1000.0;
            let notes = active(&keys);
            let name = name_chord(&notes);
            // a chord must be seen twice in a row before it's shown (no flicker)
            if name == last_name {
                same += 1;
            } else {
                same = 0;
                last_name = name.clone();
            }
            let mut v = view().lock().unwrap();
            v.infer_ms = ms;
            if same >= 1 || name.is_none() {
                if v.chord != name {
                    // MIDI: chord notes on channel 2
                    if let Some(c) = crate::live::MIDI.lock().unwrap().as_mut().filter(|_| crate::live::MIDI_SEND.load(std::sync::atomic::Ordering::Relaxed)) {
                        for n in &sounding {
                            let _ = c.send(&[0x80 | CHORD_CHANNEL, *n, 0]);
                        }
                        if name.is_some() {
                            for n in &notes {
                                let _ = c.send(&[0x90 | CHORD_CHANNEL, *n, 90]);
                            }
                        }
                    }
                    sounding = if name.is_some() { notes.clone() } else { Vec::new() };
                }
                if let Some(n) = &name {
                    if v.recent.last() != Some(n) {
                        v.recent.push(n.clone());
                        if v.recent.len() > 32 {
                            v.recent.remove(0);
                        }
                    }
                }
                v.chord = name;
                v.notes = notes;
            }
        }
    });
}

/// Offline check: synthesise chords (piano-ish tones) and see what the lane names them.
pub fn self_test() -> String {
    let chords: &[(&str, &[u8])] = &[("C", &[48, 60, 64, 67]), ("Am", &[45, 57, 60, 64]), ("F", &[41, 57, 60, 65]), ("G7", &[43, 59, 62, 65]), ("Em", &[40, 55, 59, 64]), ("Dm7", &[50, 57, 60, 65])];
    let mut out = String::from("chord lane self-test (synthetic tones, 2 s each):\n");
    let mut ok = 0;
    for (want, notes) in chords {
        let mut x = vec![0f32; WINDOW];
        for (i, s) in x.iter_mut().enumerate() {
            let t = i as f32 / RATE;
            let env = (-t * 0.8).exp();
            for n in notes.iter() {
                let hz = 440.0 * 2f32.powf((*n as f32 - 69.0) / 12.0);
                for h in 1..=4 {
                    *s += 0.08 / h as f32 * env * (std::f32::consts::TAU * hz * h as f32 * t).sin();
                }
            }
        }
        let t = Instant::now();
        match recent_keys(&x) {
            Ok(k) => {
                let got = active(&k);
                let name = name_chord(&got).unwrap_or_else(|| "-".into());
                let base = name.split('/').next().unwrap_or("").to_string();
                if base == *want {
                    ok += 1;
                }
                out.push_str(&format!("  {want:<4} -> {name:<7} notes {:?}  ({:.0} ms)\n", got.iter().map(|n| crate::live::note_name(*n)).collect::<Vec<_>>(), t.elapsed().as_secs_f32() * 1000.0));
            }
            Err(e) => out.push_str(&format!("  {want}: {e}\n")),
        }
    }
    out.push_str(&format!("{ok}/{} named right\n", chords.len()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_chords() {
        assert_eq!(name_chord(&[60, 64, 67]).as_deref(), Some("C"));
        assert_eq!(name_chord(&[57, 60, 64]).as_deref(), Some("Am"));
        assert_eq!(name_chord(&[52, 60, 67]).as_deref(), Some("C/E"));
        assert_eq!(name_chord(&[57, 60, 64, 67]).as_deref(), Some("Am7"));
        assert_eq!(name_chord(&[55, 59, 62, 65]).as_deref(), Some("G7"));
        assert_eq!(name_chord(&[60]), None);
        assert_eq!(scale_of("A minor").as_deref(), Some("A B C D E F G"));
    }
}
