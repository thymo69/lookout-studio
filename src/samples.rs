//! The artist's own samples: what each one is, read from its name where the name says, and by
//! listening where it doesn't. The samples whose names do say are what it learns from, so it
//! gets to know the drums, stabs and voices of this collection rather than a textbook's.
//!
//! The library is a folder (`Music/Lookout Samples`, or `LOOKOUT_SAMPLES`); what was heard is
//! kept in `~/.lookout-studio/samples.jsonl` and only new files are listened to again.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Item {
    /// under the library folder, with forward slashes
    pub path: String,
    pub bytes: u64,
    /// "kick", "snare", "drumloop", "stab"… ("" = can't tell)
    pub kind: String,
    /// 1 = its name says so, less = by ear
    pub sure: f32,
    pub secs: f32,
    pub db: f32,
    /// home note, and minor or not if that's known
    pub key: Option<(u8, Option<bool>)>,
    /// one clear pitch, as a key number
    pub pitch: Option<f32>,
    /// for loops: how many beats, and how well its hits sit on that grid (0..1)
    pub beats: Option<f32>,
    pub grid: f32,
    /// how much of it is the three notes of one chord (then `key` is that chord)
    #[serde(default)]
    pub triad: f32,
    /// which way of listening this comes from
    #[serde(default)]
    pub heard: u8,
    pub tags: Vec<String>,
    /// the same sound under two names has the same print
    pub print: u64,
    /// what the ear learns from; kept in a file of its own
    #[serde(skip)]
    pub feat: Vec<f32>,
}

impl Item {
    pub fn name(&self) -> &str {
        let f = self.path.rsplit('/').next().unwrap_or(&self.path);
        f.rsplit_once('.').map(|x| x.0).unwrap_or(f)
    }
    pub fn dir(&self) -> &str {
        self.path.rsplit_once('/').map(|x| x.0).unwrap_or("")
    }
    pub fn pack(&self) -> &str {
        self.path.split('/').next().unwrap_or("")
    }
    pub fn bpm(&self) -> Option<f32> {
        self.beats.map(|b| b * 60.0 / self.secs)
    }
    pub fn file(&self) -> PathBuf {
        folder().join(&self.path)
    }
    pub fn id(&self) -> String {
        format!("x{:08x}", self.print as u32)
    }
}

/// Goes up when `hear` notices more, so files are listened to again.
const HEARD: u8 = 1;

pub const KINDS: &[&str] = &["kick", "snare", "clap", "rim", "hat", "openhat", "cymbal", "tom", "perc", "shaker", "bass", "stab", "pad", "keys", "vocal", "fx", "fill", "drumloop", "toploop", "loop"];
pub fn is_loop(kind: &str) -> bool {
    matches!(kind, "fill" | "drumloop" | "toploop" | "loop")
}

pub fn folder() -> PathBuf {
    if let Some(p) = std::env::var_os("LOOKOUT_SAMPLES") {
        return p.into();
    }
    PathBuf::from(std::env::var_os("USERPROFILE").or(std::env::var_os("HOME")).unwrap_or_default()).join("Music").join("Lookout Samples")
}

fn index_path() -> PathBuf {
    if let Some(p) = std::env::var_os("LOOKOUT_INDEX") {
        return p.into();
    }
    crate::memory::path().with_file_name("samples.jsonl")
}

// ---- what the name says ------------------------------------------------------------------------

/// Words in order of what they settle: "bass drum" before "bass", "drum loop" before "drum".
const NAMES: &[(&str, &[&str])] = &[
    ("toploop", &["hihat loop", "hihat loops", "hi hat loop", "hi hat loops", "hat loop", "hat loops", "top loop", "top loops", "perc loop", "perc loops", "percussion loop", "percussion loops", "shaker loop", "shaker loops"]),
    ("drumloop", &["drum loop", "drum loops", "break", "breaks", "breakbeat", "breakbeats", "amen", "drumloop", "drumloops"]),
    ("loop", &["loop", "loops", "songstarter", "songstarters", "chord progression", "chord progressions", "progression", "instr and stab loops", "phrase", "jam"]),
    ("fx", &["fx", "sfx", "effect", "effects", "special sounds", "riser", "risers", "impact", "impacts", "sweep", "transition", "transitions", "foley", "glitch", "glitches", "noise textures", "textures", "texture", "atmos", "reverse", "noise", "zap", "siren", "laser", "uplifter", "downlifter"]),
    ("fill", &["fill", "fills", "snare roll", "snare rolls", "hi hat roll", "hat roll", "roll"]),
    ("kick", &["bassdrum", "bassdrums", "bass drum", "bass drums", "kick", "kicks", "kick drums", "kickin", "kik", "bd", "kd"]),
    ("rim", &["rim", "rims", "rimshot", "rimshots", "sidestick", "side stick", "stick"]),
    ("snare", &["snare", "snares", "snare drum", "sd", "sn", "snr"]),
    ("clap", &["clap", "claps", "hand clap", "snap", "snaps", "clp"]),
    ("openhat", &["open hat", "open hats", "hi hats open", "hihat open", "hh open", "o hihat", "openhat", "openhats", "oh", "ohh"]),
    ("hat", &["hi hats closed", "closed hat", "closed hats", "c hihat", "hihat", "hihats", "hi hat", "hi hats", "hat", "hats", "hh", "chh", "ch"]),
    ("cymbal", &["cymbal", "cymbals", "crash", "crashes", "ride", "rides", "cym", "splash", "china"]),
    ("tom", &["tom", "toms", "ft1", "ft2", "rt1", "rt2", "floor tom", "rack tom"]),
    ("shaker", &["shaker", "shakers", "tambourine", "tambourines", "tamb", "tmb", "shk"]),
    ("perc", &["perc", "percs", "percussion", "conga", "congas", "bongo", "bongos", "cowbell", "block", "woodblock", "timbale", "tabla", "clave", "triangle", "djembe"]),
    ("vocal", &["vocal", "vocals", "vox", "voice", "voices", "acapella", "choir", "dialogue", "speech", "mc", "adlib"]),
    ("bass", &["bass", "808", "808s", "sub", "reese", "bassline"]),
    ("pad", &["pad", "pads", "strings", "drone", "atmosphere", "atmospheres"]),
    ("keys", &["piano", "rhodes", "keys", "organ", "epiano", "wurli"]),
    ("stab", &["stab", "stabs", "chord", "chords", "chd", "hoover", "orch hit", "hit", "hits", "synth", "riff", "riffs", "lead", "pluck", "arp", "brass", "horn"]),
];

/// Lower case, words only, letters and digits kept together, single spaces, a space either side.
fn plain(s: &str) -> String {
    let t: String = s.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '#' { c } else { ' ' }).collect();
    format!(" {} ", t.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// "snare 28" and "kick04" are a snare and a kick.
fn unnumbered(t: &str) -> String {
    let w: Vec<&str> = t.split_whitespace().map(|w| if w.starts_with(|c: char| c.is_alphabetic()) && !["ft1", "ft2", "rt1", "rt2"].contains(&w) { w.trim_end_matches(|c: char| c.is_ascii_digit()) } else { w }).collect();
    format!(" {} ", w.join(" "))
}

fn word_kind(t: &str) -> Option<&'static str> {
    NAMES.iter().find(|k| k.1.iter().any(|w| t.contains(&format!(" {w} ")))).map(|k| k.0)
}

/// What a file is, from its own name first, then the folders it is in from the inside out. A
/// record's title in brackets says nothing about the sound.
pub fn named(path: &str) -> Option<&'static str> {
    let mut parts: Vec<String> = path.split('/').map(str::to_string).collect();
    let mut file = parts.pop()?;
    file = file.rsplit_once('.').map(|x| x.0.to_string()).unwrap_or(file);
    if let Some(i) = file.find(" (").filter(|i| *i > 3) {
        file.truncate(i);
    }
    // the pack's name says what music it's for, not what each file is
    let folders: Vec<String> = parts.iter().skip(1).rev().cloned().collect();
    let inner = folders.iter().find_map(|f| word_kind(&unnumbered(&plain(f))));
    let own = word_kind(&unnumbered(&plain(&file)));
    match (own, inner) {
        // a "Snare" in a folder of drum loops is a loop with a snare in it
        (Some(o), Some(i)) if is_loop(i) && !is_loop(o) => Some(i),
        // "Vinyl Break Bass" in Bass: the folder was sorted by hand
        (Some("drumloop" | "loop"), Some(i)) if !is_loop(i) => Some(if ["stab", "keys", "pad", "bass", "vocal"].contains(&i) { i } else { "drumloop" }),
        // "Rolling Vox" and "Rolling Bass" aren't drum rolls
        (Some("stab" | "fx" | "perc" | "fill"), Some(i)) => Some(i),
        (Some("hat"), Some("openhat")) => Some("openhat"),
        (Some(o), _) => Some(o),
        (None, Some(i)) => Some(i),
        (None, None) => parts.first().and_then(|p| word_kind(&plain(p))).filter(|k| ["stab", "keys", "drumloop", "loop"].contains(k)),
    }
}

/// Which music a word points at.
const TAGS: &[(&str, &[&str])] = &[
    ("jungle", &["jungle", "amen", "ragga", "dnb", "drum and bass", "breakbeat"]),
    ("rave", &["rave", "hoover", "oldskool", "hardcore", "mentasm"]),
    ("house", &["house", "deep house", "tech house"]),
    ("hardstyle", &["hardstyle", "gabber", "hard dist"]),
    ("garage", &["garage", "2step", "2 step"]),
    ("trap", &["trap", "drill", "phonk", "808s", "drumkit"]),
    ("vinyl", &["crate", "vinyl", "dusty", "boom bap", "hip hop", "breaks"]),
    ("acoustic", &["acoustic", "ludwig", "brushes", "live drums"]),
    ("jazz", &["jazz", "rhodes"]),
    ("soul", &["soul", "rnb", "funk", "gospel"]),
    ("rock", &["rock", "indie", "punk", "metal"]),
    ("pop", &["pop"]),
    ("machine", &["dr 110", "boss", "909", "606", "707", "linn", "drum machine", "drumcomputer"]),
    ("lofi", &["lofi", "lo fi"]),
    ("chip", &["n64", "snes", "nes", "chiptune", "gameboy", "8 bit"]),
];

fn tags_in(path: &str) -> Vec<String> {
    let t = plain(path);
    TAGS.iter().filter(|k| k.1.iter().any(|w| t.contains(&format!(" {w} ")))).map(|k| k.0.to_string()).collect()
}

/// The key a name gives: "Bm", "E_minor", "Dmin", "F#m", or a DJ's wheel ("5A" is C minor).
pub fn key_named(name: &str) -> Option<(u8, Option<bool>)> {
    let words: Vec<&str> = name.split(|c: char| !(c.is_alphanumeric() || c == '#')).filter(|w| !w.is_empty()).collect();
    if let Some(w) = words.last() {
        let (n, side) = w.split_at(w.len() - w.chars().last()?.len_utf8());
        if let (Ok(n @ 1..=12), "A" | "B") = (n.parse::<u32>(), side) {
            // 8A is A minor, 8B is C major, each step a fifth
            let home = if side == "A" { 9 } else { 0 };
            return Some((((home + (n + 4) * 7) % 12) as u8, Some(side == "A")));
        }
    }
    // a lone letter is as often a take number as a key: only with "minor" or "m" on it
    crate::flip::key_in(&words.join(" ")).filter(|k| k.1.is_some())
}

/// A tempo written in the name, if the length agrees that it's a loop at that tempo.
fn beats_named(name: &str, secs: f32) -> Option<f32> {
    let t = plain(name).replace("bpm", " bpm ");
    t.split_whitespace().filter_map(|w| w.parse::<f32>().ok()).filter(|b| (60.0..=200.0).contains(b)).find_map(|b| {
        let beats = secs * b / 60.0;
        let whole = beats.round();
        (whole >= 2.0 && (beats - whole).abs() < 0.04 * whole.min(8.0) && whole as u32 % 2 == 0).then_some(whole)
    })
}

// ---- what it sounds like -----------------------------------------------------------------------

const N: usize = 1024;

/// What a sound is recognized by: how long, how sudden, how bright, how noisy, how pitched, how
/// many hits, and a picture of its spectrum at five moments.
fn features(x: &[f32], sr: f32, pitch: Option<(f32, f32)>) -> Vec<f32> {
    let hop = (sr / 200.0).max(1.0) as usize;
    let env: Vec<f32> = x.chunks(hop).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let peak = env.iter().copied().fold(1e-9, f32::max);
    let at = env.iter().position(|v| *v >= peak * 0.9).unwrap_or(0);
    let from = env.iter().position(|v| *v > peak * 0.05).unwrap_or(0);
    let until = |f: f32| env.iter().rposition(|v| *v > peak * f).unwrap_or(0) + 1;
    let ln = |frames: usize| ((frames as f32 + 1.0) * 5.0).ln();
    let jumps = env.windows(4).step_by(3).filter(|w| w[3] > w[0] * 2.0 && w[3] > peak * 0.2).count();
    let edges = [0.0, 90.0, 200.0, 500.0, 1200.0, 3000.0, 6500.0, 24000.0];
    let shape = |frames: &[usize]| {
        let mut bands = [1e-9f32; 7];
        let (mut top, mut all, mut logs, mut n) = (0.0f32, 1e-9f32, 0.0f32, 0.0f32);
        for f in frames {
            let end = (f + N).min(x.len());
            if *f >= end {
                continue;
            }
            for (i, m) in crate::ears::spectrum(&x[*f..end], N).iter().enumerate().skip(1) {
                let hz = i as f32 * sr / N as f32;
                let p = m * m;
                if let Some(b) = (0..7).find(|b| hz >= edges[*b] && hz < edges[b + 1]) {
                    bands[b] += p;
                }
                top += p * hz;
                all += p;
                logs += (p + 1e-9).ln();
                n += 1.0;
            }
        }
        let sum: f32 = bands.iter().sum();
        (bands.map(|b| (b / sum).max(1e-4).ln()), (top / all).max(20.0).ln(), logs / n.max(1.0) - (all / n.max(1.0)).ln())
    };
    let a = from * hop;
    let (first, c1, _) = shape(&[a, a + N / 2]);
    let last = until(0.02) * hop;
    let (body, c2, flat) = shape(&(1..=10).map(|i| a + (last.saturating_sub(a)) * i / 11).collect::<Vec<_>>());
    let half = (from + until(0.02)) / 2;
    let power = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>() + 1e-9;
    let mut f = vec![ln(until(0.02) - from), ln(until(0.1) - from), ln(at - from), c1, c2, flat, (power(&env[half.min(env.len())..]) / power(&env)).ln().max(-9.0), (jumps as f32 + 1.0).ln(), pitch.map(|p| p.1).unwrap_or(0.0), pitch.map(|p| p.0.ln()).unwrap_or(4.0)];
    f.extend(first);
    f.extend(body);
    f.extend(picture(x, sr, env.iter().position(|v| *v > peak * 0.1).unwrap_or(0) * hop));
    f.iter().map(|v| (v * 1000.0).round() / 1000.0).collect()
}

/// 18 bands at 0–20, 20–60, 60–150, 150–400 and 400–1000 ms after `at`, in tens of dB under the
/// loudest of them.
fn picture(x: &[f32], sr: f32, at: usize) -> Vec<f32> {
    const EDGES: [f32; 18] = [0.0, 60.0, 100.0, 150.0, 220.0, 320.0, 450.0, 630.0, 880.0, 1200.0, 1650.0, 2200.0, 3000.0, 4000.0, 5300.0, 7000.0, 9200.0, 12000.0];
    let n = ((sr * 0.023).log2().round().exp2() as usize).max(256);
    let mut out = Vec::with_capacity(90);
    for (a, b) in [(0.0, 0.02), (0.02, 0.06), (0.06, 0.15), (0.15, 0.4), (0.4, 1.0f32)] {
        let mut bands = [0f32; 18];
        for k in 0..4 {
            let s = (at + ((a + (b - a) * k as f32 / 4.0) * sr) as usize).min(x.len());
            for (i, m) in crate::ears::spectrum(&x[s..(s + n).min(x.len())], n).iter().enumerate() {
                let hz = i as f32 * sr / n as f32;
                bands[EDGES.iter().rposition(|e| hz >= *e).unwrap_or(0)] += m * m;
            }
        }
        out.extend(bands);
    }
    let top = out.iter().copied().fold(1e-12, f32::max);
    out.iter().map(|v| (v / top + 1e-6).log10()).collect()
}

/// (Hz, how clear) of a sound with one pitch, looked for past the attack.
fn pitch_of(x: &[f32], sr: f32) -> Option<(f32, f32)> {
    let k = (sr / 11025.0).floor().max(1.0) as usize;
    let low: Vec<f32> = x.chunks(k).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect();
    let r = sr / k as f32;
    let peak = low.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let looks: Vec<(f32, f32)> = (0..8).filter_map(|i| {
        let a = (0.03 * r) as usize + i * (low.len().min((r * 1.2) as usize)) / 9;
        let w = low.get(a..a + 1024)?;
        (w.iter().fold(0.0f32, |m, v| m.max(v.abs())) > peak * 0.05).then(|| crate::live::yin(w, r, 32.0, 1800.0)).flatten()
    }).collect();
    let mut hz: Vec<f32> = looks.iter().map(|l| l.0).collect();
    hz.sort_by(f32::total_cmp);
    let mid = *hz.get(hz.len() / 2)?;
    let agree: Vec<&(f32, f32)> = looks.iter().filter(|l| (12.0 * (l.0 / mid).log2()).abs() < 0.6).collect();
    let clear = agree.iter().map(|l| l.1).sum::<f32>() / looks.len() as f32;
    Some((mid, clear))
}

/// How many beats a loop has, by where its hits fall: the count that puts most of them on 16ths,
/// at a tempo people use, whole bars preferred.
fn beats_of(x: &[f32], sr: f32) -> Option<(f32, f32)> {
    let secs = x.len() as f32 / sr;
    let hop = (sr / 200.0) as usize;
    let mut was = 0.0f32;
    let rise: Vec<f32> = x.chunks(hop.max(1)).map(|c| {
        // differences bring out the hats and snares
        let e = (c.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / c.len() as f32).sqrt();
        let up = (e - was).max(0.0);
        was = e;
        up
    }).collect();
    let total: f32 = rise.iter().sum::<f32>().max(1e-9);
    (1..=32).map(|i| i as f32 * 2.0).filter(|b| (84.0..=176.0).contains(&(b * 60.0 / secs))).map(|b| {
        let step = rise.len() as f32 / (b * 4.0);
        let on: f32 = rise.iter().enumerate().map(|(i, v)| {
            let off = (i as f32 / step - (i as f32 / step).round()).abs() * step; // in 5 ms
            v * (1.0 - off / 4.0).max(0.0)
        }).sum();
        // what chance would give a grid this fine
        let luck = (4.0 / step).min(0.9);
        let fit = ((on / total - luck) / (1.0 - luck)).clamp(0.0, 1.0);
        let whole = if (b as u32).is_power_of_two() { 0.12 } else if b as u32 % 4 == 0 { 0.03 } else { 0.0 };
        (b, fit, fit + whole)
    }).max_by(|a, b| a.2.total_cmp(&b.2)).map(|x| (x.0, x.1))
}

/// The chord a hit plays: (root, minor, how much of the sound is its three notes). Each of them
/// has to be there in its own right.
fn triad_of(x: &[f32], sr: f32) -> Option<(u8, bool, f32)> {
    let mut long = x.to_vec();
    long.resize(long.len().max(8193), 0.0);
    let c = crate::flip::chroma(&long, sr, |m| m);
    let all: f32 = c.iter().sum();
    (0..24usize).filter_map(|n| {
        let (r, minor) = (n / 2, n % 2 == 1);
        let notes = [c[r], c[(r + if minor { 3 } else { 4 }) % 12], c[(r + 7) % 12]].map(|v| v / all.max(1e-9));
        notes.iter().all(|v| *v > 0.1).then(|| (r as u8, minor, notes.iter().sum::<f32>()))
    }).max_by(|a, b| a.2.total_cmp(&b.2))
}

fn print_of(x: &[f32]) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    h.write_usize(x.len());
    x.iter().step_by((x.len() / 4000).max(1)).for_each(|v| h.write_i32((v * 8000.0) as i32));
    h.finish()
}

/// Listen to one file.
fn hear(root: &Path, path: &str, bytes: u64) -> anyhow::Result<Item> {
    let (x, sr) = crate::breaks::read_audio(&root.join(path))?;
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    anyhow::ensure!(x.len() > 200 && peak > 0.003, "silent");
    let secs = x.len() as f32 / sr;
    let kind = named(path);
    // a minute says enough
    let part = &x[..x.len().min((sr * 60.0) as usize)];
    let pitch = pitch_of(part, sr);
    let mut it = Item { path: path.into(), bytes, kind: kind.unwrap_or("").into(), sure: if kind.is_some() { 1.0 } else { 0.0 }, secs, db: crate::ears::loudness(part, sr), print: print_of(&x), tags: tags_in(path), heard: HEARD, feat: features(part, sr, pitch), ..Default::default() };
    it.pitch = pitch.filter(|p| p.1 > 0.75).map(|p| 69.0 + 12.0 * (p.0 / 440.0).log2());
    // the key finder wants a fifth of a second at least
    it.key = key_named(it.name());
    if it.key.is_none() && secs > 0.15 {
        let mut long = part.to_vec();
        long.resize(long.len().max(8193 + 1), 0.0);
        it.key = crate::flip::key_of(&long, sr);
    }
    if secs < 2.5 {
        if let Some((root, minor, share)) = triad_of(part, sr) {
            it.triad = share;
            if share > 0.7 {
                it.key = Some((root, Some(minor)));
            }
        }
    }
    if secs > 1.0 && secs < 60.0 {
        let by_ear = beats_of(part, sr);
        it.grid = by_ear.map(|b| b.1).unwrap_or(0.0);
        it.beats = by_ear.map(|b| b.0);
        if let Some(b) = beats_named(it.name(), secs) {
            (it.beats, it.grid) = (Some(b), 1.0);
        }
    }
    Ok(it)
}

// ---- learning ----------------------------------------------------------------------------------

const HIDDEN: usize = 64;

struct Net {
    /// features to hidden, hidden to kinds; the last row of each is what's added
    a: Vec<f32>,
    b: Vec<f32>,
}

/// A small network taught by the samples whose names say what they are. Three of them, started
/// differently: where they disagree it isn't sure.
pub struct Ear {
    mean: Vec<f32>,
    dev: Vec<f32>,
    nets: Vec<Net>,
}

fn softmax(v: &mut [f32]) {
    let top = v.iter().copied().fold(f32::MIN, f32::max);
    v.iter_mut().for_each(|x| *x = (*x - top).exp());
    let sum: f32 = v.iter().sum();
    v.iter_mut().for_each(|x| *x /= sum);
}

impl Net {
    fn hidden(&self, x: &[f32], h: &mut [f32]) {
        h.copy_from_slice(&self.a[x.len() * HIDDEN..]);
        for (v, w) in x.iter().zip(self.a.chunks_exact(HIDDEN)) {
            h.iter_mut().zip(w).for_each(|(h, w)| *h += v * w);
        }
        h.iter_mut().for_each(|v| *v = v.max(0.0));
    }
    fn out(&self, h: &[f32], q: &mut [f32]) {
        let k = q.len();
        q.copy_from_slice(&self.b[HIDDEN * k..]);
        for (v, w) in h.iter().zip(self.b.chunks_exact(k)).filter(|x| *x.0 != 0.0) {
            q.iter_mut().zip(w).for_each(|(q, w)| *q += v * w);
        }
        softmax(q);
    }

    fn train(x: &[Vec<f32>], y: &[usize], weight: &[f32], seed: u64) -> Net {
        const TURNS: usize = 60;
        let (d, k) = (x[0].len(), KINDS.len());
        let mut r = crate::theory::Rand(seed);
        // near enough a bell curve
        let mut bell = move || (0..6).map(|_| r.unit()).sum::<f32>() * std::f32::consts::SQRT_2 - 3.0 * std::f32::consts::SQRT_2;
        let mut n = Net { a: vec![0.0; (d + 1) * HIDDEN], b: vec![0.0; (HIDDEN + 1) * k] };
        n.a[..d * HIDDEN].iter_mut().for_each(|v| *v = bell() / (d as f32).sqrt());
        n.b[..HIDDEN * k].iter_mut().for_each(|v| *v = bell() / (HIDDEN as f32).sqrt());
        let mut dice = crate::theory::Rand(seed ^ 0x6561_7273);
        let mut order: Vec<usize> = (0..x.len()).collect();
        let mut past = [(vec![0f32; n.a.len()], vec![0f32; n.a.len()]), (vec![0f32; n.b.len()], vec![0f32; n.b.len()])];
        let (mut h, mut q, mut gh, mut t) = (vec![0f32; HIDDEN], vec![0f32; k], vec![0f32; HIDDEN], 0);
        let mut input = vec![0f32; d];
        for turn in 0..TURNS {
            (1..order.len()).rev().for_each(|i| order.swap(i, dice.below(i + 1)));
            let rate = 2e-3 * (1.0 - turn as f32 / TURNS as f32) + 1e-5;
            for batch in order.chunks(128) {
                let (mut ga, mut gb) = (vec![0f32; n.a.len()], vec![0f32; n.b.len()]);
                for &i in batch {
                    // a little different every time, and some of the hidden ones left out
                    input.iter_mut().zip(&x[i]).for_each(|(a, b)| *a = b + bell() * 0.3);
                    n.hidden(&input, &mut h);
                    h.iter_mut().for_each(|v| *v = if dice.chance(30) { 0.0 } else { *v / 0.7 });
                    n.out(&h, &mut q);
                    let w = weight[i] / batch.len() as f32;
                    for (j, v) in q.iter_mut().enumerate() {
                        *v = (*v - 0.1 / k as f32 - if j == y[i] { 0.9 } else { 0.0 }) * w;
                    }
                    for (j, g) in gh.iter_mut().enumerate() {
                        let row = &n.b[j * k..(j + 1) * k];
                        *g = if h[j] > 0.0 { q.iter().zip(row).map(|(a, b)| a * b).sum::<f32>() / 0.7 } else { 0.0 };
                    }
                    for (v, row) in h.iter().chain([&1.0]).zip(gb.chunks_exact_mut(k)) {
                        row.iter_mut().zip(&q).for_each(|(g, e)| *g += v * e);
                    }
                    for (v, row) in input.iter().chain([&1.0]).zip(ga.chunks_exact_mut(HIDDEN)) {
                        row.iter_mut().zip(&gh).for_each(|(g, e)| *g += v * e);
                    }
                }
                t += 1;
                let (c1, c2) = (1.0 - 0.9f32.powi(t), 1.0 - 0.999f32.powi(t));
                for ((p, g), (m, v)) in [(&mut n.a, &ga), (&mut n.b, &gb)].into_iter().zip(past.iter_mut()) {
                    for i in 0..p.len() {
                        m[i] = 0.9 * m[i] + 0.1 * g[i];
                        v[i] = 0.999 * v[i] + 0.001 * g[i] * g[i];
                        p[i] -= rate * (m[i] / c1 / ((v[i] / c2).sqrt() + 1e-8) + 0.03 * p[i]);
                    }
                }
            }
        }
        n
    }
}

impl Ear {
    pub fn learn<'a>(from: impl Iterator<Item = &'a Item>) -> Option<Ear> {
        // no more than 60 of a kind from one folder: 113 near-identical kicks teach no more than 60
        let mut seen: HashMap<(String, String), usize> = HashMap::new();
        let mut twice = HashSet::new();
        let v: Vec<(usize, &Item)> = from.filter(|i| i.sure == 1.0 && !i.feat.is_empty() && twice.insert(i.print)).filter_map(|i| {
            let n = seen.entry((i.dir().into(), i.kind.clone())).or_default();
            *n += 1;
            (*n <= 60).then(|| KINDS.iter().position(|k| *k == i.kind)).flatten().map(|k| (k, i))
        }).collect();
        if v.len() < 200 {
            return None;
        }
        let (d, n) = (v[0].1.feat.len(), v.len() as f32);
        let mean: Vec<f32> = (0..d).map(|j| v.iter().map(|i| i.1.feat[j]).sum::<f32>() / n).collect();
        let dev: Vec<f32> = (0..d).map(|j| (v.iter().map(|i| (i.1.feat[j] - mean[j]).powi(2)).sum::<f32>() / n).sqrt() + 1e-3).collect();
        // a big pack doesn't drown a small one, nor a common kind a rare one
        let mut of: HashMap<(usize, &str), f32> = HashMap::new();
        v.iter().for_each(|i| *of.entry((i.0, i.1.pack())).or_default() += 1.0);
        let mut w: Vec<f32> = v.iter().map(|i| 1.0 / of[&(i.0, i.1.pack())].sqrt()).collect();
        let mut sums = vec![0f32; KINDS.len()];
        v.iter().zip(&w).for_each(|(i, w)| sums[i.0] += w);
        v.iter().zip(w.iter_mut()).for_each(|(i, w)| *w /= sums[i.0].sqrt());
        let m = w.iter().sum::<f32>() / n;
        w.iter_mut().for_each(|w| *w /= m);
        let mut ear = Ear { mean, dev, nets: Vec::new() };
        let x: Vec<Vec<f32>> = v.iter().map(|i| ear.scale(&i.1.feat)).collect();
        let y: Vec<usize> = v.iter().map(|i| i.0).collect();
        ear.nets = std::thread::scope(|s| {
            let jobs: Vec<_> = (1..=3).map(|seed| s.spawn({ let (x, y, w) = (&x, &y, &w); move || Net::train(x, y, w, seed) })).collect();
            jobs.into_iter().filter_map(|j| j.join().ok()).collect()
        });
        Some(ear)
    }

    fn scale(&self, f: &[f32]) -> Vec<f32> {
        f.iter().zip(&self.mean).zip(&self.dev).map(|((x, m), d)| (x - m) / d).collect()
    }

    /// (kind, how sure 0..1)
    pub fn tell(&self, feat: &[f32]) -> (&'static str, f32) {
        let x = self.scale(feat);
        let (mut h, mut q, mut all) = (vec![0f32; HIDDEN], vec![0f32; KINDS.len()], vec![0f32; KINDS.len()]);
        for n in &self.nets {
            n.hidden(&x, &mut h);
            n.out(&h, &mut q);
            all.iter_mut().zip(&q).for_each(|(a, v)| *a += v / self.nets.len() as f32);
        }
        let best = (0..all.len()).max_by(|a, b| all[*a].total_cmp(&all[*b])).unwrap_or(0);
        (KINDS[best], all[best])
    }
}

// ---- the library -------------------------------------------------------------------------------

fn files(root: &Path) -> Vec<(String, u64)> {
    let (mut out, mut todo) = (Vec::new(), vec![root.to_path_buf()]);
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let (p, Ok(m)) = (e.path(), e.metadata()) else { continue };
            if m.is_dir() {
                todo.push(p);
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| ["wav", "aif", "aiff"].contains(&x.to_lowercase().as_str())) && !e.file_name().to_string_lossy().starts_with("._") {
                if let Ok(r) = p.strip_prefix(root) {
                    out.push((r.to_string_lossy().replace('\\', "/"), m.len()));
                }
            }
        }
    }
    out.sort();
    out
}

/// Listen to everything new in the library folder and write the index.
pub fn scan(say: &dyn Fn(String)) -> anyhow::Result<String> {
    let root = folder();
    let all = files(&root);
    anyhow::ensure!(!all.is_empty(), "no WAV or AIFF files in {}", root.display());
    let old: HashMap<String, Item> = read_all(&index_path()).into_iter().map(|i| (i.path.clone(), i)).collect();
    let (mut items, mut new): (Vec<Item>, Vec<(String, u64)>) = (Vec::new(), Vec::new());
    for (p, b) in all {
        match old.get(&p).filter(|i| i.bytes == b && i.heard == HEARD && !i.feat.is_empty()) {
            Some(i) => items.push(i.clone()),
            None => new.push((p, b)),
        }
    }
    say(format!("listening to {} samples ({} known already)", new.len(), items.len()));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let (heard, bad) = (Mutex::new(Vec::new()), std::sync::atomic::AtomicUsize::new(0));
    // half the machine at most: Live may be playing
    let hands = std::thread::available_parallelism().map(|n| n.get() / 2).unwrap_or(2).clamp(1, 6);
    std::thread::scope(|s| {
        for _ in 0..hands {
            s.spawn(|| loop {
                let Some((p, b)) = new.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
                match hear(&root, p, *b) {
                    Ok(i) => heard.lock().unwrap().push(i),
                    Err(_) => drop(bad.fetch_add(1, std::sync::atomic::Ordering::Relaxed)),
                }
            });
        }
    });
    items.extend(heard.into_inner().unwrap());
    items.sort_by(|a, b| a.path.cmp(&b.path));
    // names are read afresh, so a better rule reaches files heard long ago
    for i in items.iter_mut() {
        let k = named(&i.path);
        (i.kind, i.sure, i.tags) = (k.unwrap_or("").into(), if k.is_some() { 1.0 } else { 0.0 }, tags_in(&i.path));
    }
    by_ear(&mut items);
    save(&items)?;
    let bad = bad.into_inner();
    Ok(format!("{}{}", summary(&items), if bad > 0 { format!("\n{bad} were silent or couldn't be read") } else { String::new() }))
}

/// Name what the names left open, and give each pack the tags most of its files share.
fn by_ear(items: &mut [Item]) {
    if let Some(ear) = Ear::learn(items.iter()) {
        for i in items.iter_mut().filter(|i| i.sure < 1.0) {
            let (k, sure) = ear.tell(&i.feat);
            (i.kind, i.sure) = (k.into(), (sure * 0.99 * 100.0).round() / 100.0);
        }
    }
    let mut packs: BTreeMap<String, HashMap<String, usize>> = BTreeMap::new();
    let mut size: HashMap<String, usize> = HashMap::new();
    items.iter().for_each(|i| *size.entry(i.pack().into()).or_default() += 1);
    for i in items.iter() {
        for t in &i.tags {
            *packs.entry(i.pack().into()).or_default().entry(t.clone()).or_default() += 1;
        }
    }
    for i in items.iter_mut().filter(|i| i.tags.is_empty()) {
        if let Some(p) = packs.get(i.pack()) {
            i.tags = p.iter().filter(|t| *t.1 * 20 >= size[i.pack()]).map(|t| t.0.clone()).collect();
            i.tags.sort();
        }
    }
}

fn read(p: &Path) -> Vec<Item> {
    std::fs::read_to_string(p).map(|s| s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
}

fn feat_path(p: &Path) -> PathBuf {
    p.with_extension("heard.jsonl")
}

/// The index with what the ear learns from.
fn read_all(p: &Path) -> Vec<Item> {
    let mut f: HashMap<String, Vec<f32>> = std::fs::read_to_string(feat_path(p)).map(|s| s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default();
    let mut v = read(p);
    v.iter_mut().for_each(|i| i.feat = f.remove(&i.path).unwrap_or_default());
    v
}

fn save(items: &[Item]) -> anyhow::Result<()> {
    let p = index_path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension("tmp");
    let mut s = String::new();
    for i in items {
        s += &serde_json::to_string(i)?;
        s.push('\n');
    }
    std::fs::write(&tmp, s)?;
    let mut f = String::new();
    for i in items {
        f += &serde_json::to_string(&(&i.path, &i.feat))?;
        f.push('\n');
    }
    std::fs::write(feat_path(&p), f)?;
    Ok(std::fs::rename(tmp, p)?)
}

/// The library as last scanned (read again when the index changes). Empty without one.
pub fn known() -> Arc<Vec<Item>> {
    type Kept = Option<(Option<std::time::SystemTime>, Arc<Vec<Item>>)>;
    static KEPT: Mutex<Kept> = Mutex::new(None);
    let p = index_path();
    let t = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
    let mut k = KEPT.lock().unwrap();
    if let Some((was, v)) = k.as_ref() {
        if *was == t {
            return v.clone();
        }
    }
    let v = Arc::new(if t.is_some() { read(&p) } else { Vec::new() });
    *k = Some((t, v.clone()));
    v
}

pub fn summary(items: &[Item]) -> String {
    if items.is_empty() {
        return format!("no samples yet: put some in {} and say \"scan my samples\"", folder().display());
    }
    let mut n: BTreeMap<&str, usize> = BTreeMap::new();
    items.iter().filter(|i| usable(i)).for_each(|i| *n.entry(&i.kind).or_default() += 1);
    let mut v: Vec<_> = n.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    let ear = items.iter().filter(|i| i.sure < 1.0 && usable(i)).count();
    let packs: HashSet<&str> = items.iter().map(|i| i.pack()).collect();
    format!("{} samples from {} packs: {}. {ear} of them recognized by ear, {} not clear enough to use", items.len(), packs.len(), v.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", "), items.iter().filter(|i| !usable(i)).count())
}

/// Sure enough of what it is to put in a song.
pub fn usable(i: &Item) -> bool {
    i.sure >= 0.6
}

/// Samples whose path has every word asked for (a kind counts as a word), best first.
pub fn find<'a>(items: &'a [Item], words: &str) -> Vec<&'a Item> {
    let w = plain(words);
    let w: Vec<&str> = w.split_whitespace().filter(|w| !["my", "the", "a", "an", "some", "sample", "samples", "called", "one", "please", "with", "of", "in", "from"].contains(w)).collect();
    if w.is_empty() {
        return Vec::new();
    }
    let mut v: Vec<(usize, &Item)> = items.iter().filter_map(|i| {
        let (own, all) = (plain(i.name()), plain(&i.path));
        let hit = |t: &str, x: &str| t.contains(&format!(" {x}"));
        w.iter().all(|x| hit(&all, x) || i.kind == x.trim_end_matches('s')).then(|| (w.iter().filter(|x| hit(&own, x)).count(), i))
    }).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.path.len().cmp(&b.1.path.len())));
    v.into_iter().map(|x| x.1).collect()
}

/// What there is, or what fits some words.
pub fn look_up(words: &str) -> String {
    let items = known();
    if words.is_empty() || items.is_empty() {
        return summary(&items);
    }
    let v = find(&items, words);
    if v.is_empty() {
        return format!("nothing called {words:?} in your samples");
    }
    let mut out = vec![format!("{} samples fit {words:?}:", v.len())];
    out.extend(v.iter().take(12).map(|i| {
        let key = i.key.filter(|_| is_loop(&i.kind) || i.kind == "vocal").map(|(k, m)| format!(", {}{}", crate::producer::NAMES[k as usize % 12], match m { Some(true) => "m", Some(false) => " major", None => "" })).unwrap_or_default();
        let bpm = i.bpm().filter(|_| i.grid > 0.25).map(|b| format!(", {b:.0} BPM")).unwrap_or_default();
        format!("  {} ({}{}, {:.1} s{bpm}{key})", i.name(), i.kind, if i.sure < 1.0 { " by ear" } else { "" }, i.secs)
    }));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_say_what_a_sample_is() {
        for (p, k) in [
            ("Pack/Bassdrums/Kickin Bass/Kickin Bass 66.wav", "kick"),
            ("Pack/Bassdrums/Clubby/Clubby 35.wav", "kick"),
            ("Pack/Drum Loops 122-134bpm/AB12_lop_124bpm.wav", "drumloop"),
            ("Pack/Loops/Hihat Loops/G_130_Hihat Loop_Fold.wav", "toploop"),
            ("Pack/Oneshots/Hi-hats open/FA31_hh.wav", "openhat"),
            ("Pack/One Shots/Funk_HH Open 2.wav", "openhat"),
            ("Pack/One Shots/BO_22_HH 6.wav", "hat"),
            ("Pack/Snares/Snare 28 (Somebody - Happy Bass Days).wav", "snare"),
            ("Pack/Toms/Tom 46 (Somebody - Red).wav", "tom"),
            ("Pack/Breaks/Adrift Break.wav", "drumloop"),
            ("Pack/Bass/Deep Bass - 8A.wav", "bass"),
            ("Pack/Vocals/Rolling Vox - 5B.wav", "vocal"),
            ("Pack/ALL MICS/KD_Room_5.wav", "kick"),
            ("STABS/STABS/Rave 101.wav", "stab"),
            ("Old Breaks/untitled - Track 7.wav", "drumloop"),
        ] {
            assert_eq!(named(p), Some(k), "{p}");
        }
        assert_eq!(named("Game/Samples/BANK_00_INSTR_0006_SND_0001.wav"), None);
    }

    #[test]
    fn keys_and_tempos_from_names() {
        assert_eq!(key_named("Deep Bass - 8A"), Some((9, Some(true))));
        assert_eq!(key_named("Rolling Vox - 8B"), Some((0, Some(false))));
        assert_eq!(key_named("Bad Hit - 5A"), Some((0, Some(true))));
        assert_eq!(key_named("G_130_Play Me_Bm"), Some((11, Some(true))));
        assert_eq!(key_named("Stab A"), None);
        assert_eq!(beats_named("AB12_lop_124bpm", 4.0 * 60.0 / 124.0), Some(4.0));
        assert_eq!(beats_named("Hit 124", 0.8), None);
    }

    #[test]
    fn a_chord_hit_says_which_chord() {
        let sr = 44100.0;
        let play = |keys: &[f32]| (0..22050).map(|i| keys.iter().flat_map(|k| (1..=4).map(move |h| (440.0 * 2f32.powf((k - 69.0) / 12.0) * h as f32, h as f32))).map(|(hz, h)| (std::f32::consts::TAU * hz * i as f32 / sr).sin() / (h * h)).sum::<f32>() * 0.1).collect::<Vec<f32>>();
        let (r, minor, share) = triad_of(&play(&[67.0, 70.0, 74.0]), sr).unwrap();
        assert!((r, minor) == (7, true) && share > 0.7, "{share}");
        let (r, minor, share) = triad_of(&play(&[64.0, 69.0, 73.0]), sr).unwrap();
        assert!((r, minor) == (9, false) && share > 0.7, "{share}");
        // one note isn't a chord
        assert!(triad_of(&play(&[69.0]), sr).is_none());
    }

    #[test]
    fn a_loops_beats_are_counted() {
        let sr = 22050.0;
        // two bars at 140: hits on some 16ths
        let step = 60.0 / 140.0 / 4.0 * sr;
        let mut x = vec![0.0f32; (step * 32.0) as usize];
        let mut r = crate::theory::Rand(5);
        for s in [0usize, 4, 7, 10, 12, 16, 18, 20, 23, 26, 28, 31] {
            for i in 0..900 {
                if let Some(v) = x.get_mut((s as f32 * step) as usize + i) {
                    *v += (r.unit() - 0.5) * (-(i as f32) / 200.0).exp();
                }
            }
        }
        let (b, fit) = beats_of(&x, sr).unwrap();
        assert_eq!(b, 8.0);
        assert!(fit > 0.6, "{fit}");
    }

    /// How well it hears: each pack in turn is hidden, the rest is learned from, then the hidden
    /// one is named by ear. `cargo test --release how_well -- --ignored --nocapture` with
    /// LOOKOUT_INDEX=<samples.jsonl>.
    #[test]
    #[ignore]
    fn how_well_it_hears() {
        let mut v = read_all(Path::new(&std::env::var("LOOKOUT_INDEX").unwrap()));
        v.iter_mut().for_each(|i| if named(&i.path).is_none() { i.sure = 0.0 });
        let packs: std::collections::BTreeSet<String> = v.iter().map(|i| i.pack().to_string()).collect();
        let (mut table, mut sure): (BTreeMap<String, BTreeMap<&str, usize>>, (usize, usize)) = Default::default();
        for p in &packs {
            let Some(ear) = Ear::learn(v.iter().filter(|i| i.pack() != p)) else { continue };
            for i in v.iter().filter(|i| i.pack() == p && i.sure == 1.0).enumerate().filter(|(n, i)| n % if i.kind == "stab" { 8 } else { 1 } == 0).map(|x| x.1) {
                let (k, s) = ear.tell(&i.feat);
                *table.entry(i.kind.clone()).or_default().entry(k).or_default() += 1;
                if s >= 0.6 {
                    sure.0 += 1;
                    sure.1 += (k == i.kind) as usize;
                }
            }
        }
        let (mut right, mut all) = (0, 0);
        for (k, row) in &table {
            let n: usize = row.values().sum();
            let ok = row.get(k.as_str()).copied().unwrap_or(0);
            (right, all) = (right + ok, all + n);
            let mut r: Vec<_> = row.iter().collect();
            r.sort_by_key(|x| std::cmp::Reverse(*x.1));
            println!("{k:9} {ok:4}/{n:<4} {:3}%  {}", ok * 100 / n, r.iter().take(5).map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", "));
        }
        println!("all {right}/{all} = {}%; when sure {}/{} = {}%", right * 100 / all, sure.1, sure.0, sure.1 * 100 / sure.0.max(1));
        // the key finder against the keys in names
        let (mut same, mut near, mut n) = (0, 0, 0);
        for i in v.iter().filter(|i| i.secs > 1.0 && !["drumloop", "toploop", "fill", "fx"].contains(&i.kind.as_str())) {
            let Some((k, Some(m))) = key_named(i.name()) else { continue };
            let Ok((x, sr)) = crate::breaks::read_audio(&i.file()) else { continue };
            let Some((h, Some(hm))) = crate::flip::key_of(&x, sr) else { continue };
            n += 1;
            same += (h == k && hm == m) as usize;
            let notes = |k: u8, m: bool| if m { (k + 3) % 12 } else { k };
            near += (notes(h, hm) == notes(k, m)) as usize;
        }
        println!("keys: {same}/{n} the same, {near}/{n} the same notes");
    }

    /// `LOOKOUT_SAMPLES=<folder> LOOKOUT_MEMORY=<dir>/memory.jsonl` picks the places.
    #[test]
    #[ignore]
    fn scan_the_library() {
        println!("{}", scan(&|s| println!("{s}")).unwrap());
    }
}
