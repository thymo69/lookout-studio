//! Listening to a break's slices: which ones start with a kick, a snare, a hat, or only a ghost
//! note, so chops can put kicks and snares where a groove wants them instead of moving whole
//! beats around blind. Reads uncompressed AIFF / WAV (what Live's library ships) with no extra
//! crates.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Kick,
    Snare,
    Hat,
    /// a quiet hit: ghost notes, tails
    Ghost,
}

impl Role {
    pub fn letter(self) -> char {
        match self {
            Role::Kick => 'K',
            Role::Snare => 'S',
            Role::Hat => 'h',
            Role::Ghost => '.',
        }
    }
}

/// Mono samples and the sample rate of an uncompressed AIFF or WAV file.
pub fn read_audio(path: &Path) -> anyhow::Result<(Vec<f32>, f32)> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if !["aif", "aiff", "wav"].contains(&ext.as_str()) {
        anyhow::bail!("can't read .{ext} audio (only AIFF and WAV)");
    }
    let data = std::fs::read(path)?;
    if data.len() < 12 {
        anyhow::bail!("not an audio file");
    }
    match &data[0..4] {
        b"FORM" => read_aiff(&data),
        b"RIFF" => read_wav(&data),
        _ => anyhow::bail!("not an AIFF or WAV file"),
    }
}

fn chunks(data: &[u8], start: usize, big_endian: bool) -> Vec<([u8; 4], usize, usize)> {
    let mut out = Vec::new();
    let mut i = start;
    while i + 8 <= data.len() {
        let id = [data[i], data[i + 1], data[i + 2], data[i + 3]];
        let b = [data[i + 4], data[i + 5], data[i + 6], data[i + 7]];
        let len = if big_endian { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) } as usize;
        let body = i + 8;
        out.push((id, body, len.min(data.len().saturating_sub(body))));
        i = body + len + (len & 1);
    }
    out
}

/// 80-bit IEEE extended (AIFF's sample rate) to f64.
fn ext80(b: &[u8]) -> f64 {
    let exp = (((b[0] as i32) & 0x7f) << 8 | b[1] as i32) - 16383;
    let mant = u64::from_be_bytes([b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9]]);
    let v = mant as f64 * 2f64.powi(exp - 63);
    if b[0] & 0x80 != 0 { -v } else { v }
}

fn pcm(bytes: &[u8], bits: u16, channels: usize, big_endian: bool, float: bool) -> Vec<f32> {
    let w = (bits as usize).div_ceil(8);
    let frame = w * channels;
    let mut out = Vec::with_capacity(bytes.len() / frame.max(1));
    for f in bytes.chunks_exact(frame.max(1)) {
        let mut sum = 0.0;
        for c in 0..channels {
            let s = &f[c * w..c * w + w];
            let v = match (w, float) {
                (4, true) => {
                    let a = [s[0], s[1], s[2], s[3]];
                    if big_endian { f32::from_be_bytes(a) } else { f32::from_le_bytes(a) }
                }
                (1, _) => (s[0] as f32 - 128.0) / 128.0,
                _ => {
                    // signed integer of w bytes, scaled to -1..1
                    let mut x: i64 = 0;
                    for k in 0..w {
                        let byte = if big_endian { s[k] } else { s[w - 1 - k] } as i64;
                        x = (x << 8) | byte;
                    }
                    let shift = 64 - 8 * w as u32;
                    ((x << shift) >> shift) as f32 / (1i64 << (8 * w - 1)) as f32
                }
            };
            sum += v;
        }
        out.push(sum / channels as f32);
    }
    out
}

fn read_aiff(d: &[u8]) -> anyhow::Result<(Vec<f32>, f32)> {
    let aifc = &d[8..12] == b"AIFC";
    let (mut ch, mut bits, mut sr, mut audio) = (0usize, 0u16, 0.0f64, None);
    let mut float = false;
    for (id, at, len) in chunks(d, 12, true) {
        match &id {
            b"COMM" if len >= 18 => {
                ch = u16::from_be_bytes([d[at], d[at + 1]]) as usize;
                bits = u16::from_be_bytes([d[at + 6], d[at + 7]]);
                sr = ext80(&d[at + 8..at + 18]);
                if aifc && len >= 22 {
                    let kind = &d[at + 18..at + 22];
                    float = kind == b"fl32" || kind == b"FL32";
                    if !(kind == b"NONE" || kind == b"twos" || float) {
                        anyhow::bail!("compressed AIFF-C ({}) isn't supported", String::from_utf8_lossy(kind));
                    }
                }
            }
            b"SSND" if len >= 8 => {
                let offset = u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]) as usize;
                audio = Some(&d[(at + 8 + offset).min(at + len)..at + len]);
            }
            _ => {}
        }
    }
    let (Some(a), true) = (audio, ch > 0 && bits > 0 && sr > 0.0) else { anyhow::bail!("AIFF without sound data") };
    Ok((pcm(a, bits, ch, true, float), sr as f32))
}

fn read_wav(d: &[u8]) -> anyhow::Result<(Vec<f32>, f32)> {
    let (mut ch, mut bits, mut sr, mut audio, mut float) = (0usize, 0u16, 0u32, None, false);
    for (id, at, len) in chunks(d, 12, false) {
        match &id {
            b"fmt " if len >= 16 => {
                let fmt = u16::from_le_bytes([d[at], d[at + 1]]);
                ch = u16::from_le_bytes([d[at + 2], d[at + 3]]) as usize;
                sr = u32::from_le_bytes([d[at + 4], d[at + 5], d[at + 6], d[at + 7]]);
                bits = u16::from_le_bytes([d[at + 14], d[at + 15]]);
                float = fmt == 3;
                if !(fmt == 1 || fmt == 3 || fmt == 0xFFFE) {
                    anyhow::bail!("compressed WAV (format {fmt}) isn't supported");
                }
            }
            b"data" => audio = Some(&d[at..at + len]),
            _ => {}
        }
    }
    let (Some(a), true) = (audio, ch > 0 && bits > 0 && sr > 0) else { anyhow::bail!("WAV without sound data") };
    Ok((pcm(a, bits, ch, false, float), sr as f32))
}

/// Energy of the first ~50 ms of each slice in three bands (below ~150 Hz, ~150 Hz to 5 kHz,
/// above 5 kHz), and how much it jumps from just before (a real hit, not a tail).
#[derive(Debug, Clone, Copy, Default)]
pub struct SliceSound {
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub attack: f32,
}

fn lp(x: &[f32], sr: f32, hz: f32) -> Vec<f32> {
    let a = 1.0 - (-2.0 * std::f32::consts::PI * hz / sr).exp();
    let mut y = 0.0;
    x.iter().map(|v| {
        y += a * (v - y);
        y
    }).collect()
}

pub fn measure(mono: &[f32], sr: f32, starts: &[usize]) -> Vec<SliceSound> {
    // filter once, then read windows
    let low = lp(&lp(mono, sr, 150.0), sr, 150.0);
    let below5k = lp(mono, sr, 5000.0);
    let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt();
    let win = (sr * 0.05) as usize;
    let pre = (sr * 0.012) as usize;
    starts.iter().map(|&s| {
        let s = s.min(mono.len());
        let e = (s + win).min(mono.len());
        if e <= s {
            return SliceSound::default();
        }
        let l: Vec<f32> = low[s..e].to_vec();
        let m: Vec<f32> = (s..e).map(|i| below5k[i] - low[i]).collect();
        let h: Vec<f32> = (s..e).map(|i| mono[i] - below5k[i]).collect();
        let now = rms(&mono[s..(s + pre).min(e)]) + 1e-6;
        let before = rms(&mono[s.saturating_sub(pre)..s]) + 1e-6;
        SliceSound { low: rms(&l), mid: rms(&m), high: rms(&h), attack: now / before }
    }).collect()
}

/// Label each slice. Bands are compared with the loudest slice in the same band, so the same
/// rules work for a quiet vinyl break and a loud modern one.
pub fn classify(s: &[SliceSound]) -> Vec<Role> {
    let max = |f: fn(&SliceSound) -> f32| s.iter().map(f).fold(1e-6f32, f32::max);
    let (ml, mm, mh) = (max(|x| x.low), max(|x| x.mid), max(|x| x.high));
    s.iter().map(|x| {
        let (l, m, h) = (x.low / ml, x.mid / mm, x.high / mh);
        let hit = x.attack > 1.4;
        let kick = l - 0.6 * m;
        let snare = m + 0.3 * h - 0.5 * l;
        if hit && l > 0.45 && kick > 0.15 {
            Role::Kick
        } else if hit && m > 0.45 && snare > 0.35 {
            Role::Snare
        } else if l > 0.7 && kick > 0.25 {
            Role::Kick // a kick that rides on a ringing tail still counts
        } else if m > 0.7 && snare > 0.5 {
            Role::Snare
        } else if h > 0.35 && h > m {
            Role::Hat
        } else {
            Role::Ghost
        }
    }).collect()
}

/// Chop patterns, 16 steps a bar: K and S say where a kick or a snare goes, '.' keeps whatever
/// the break itself plays there (its own hats and ghosts), 'r' is a snare roll in 32nds.
/// Jungle and breakbeat skeletons: classic two-step and amen-like placements.
pub const SKELETONS: &[&str] = &[
    "K.K...S...KK..S.",
    "K.....S.K.K...S.",
    "K..K..S...K...S.",
    "K.K...S..K....S.",
    "K.....S...K.S..S",
];
/// The bar that ends a 4-bar phrase.
pub const STRAIGHT: &str = "................";
/// Sparser: two kicks, two snares.
pub const SPARSE: &str = "K.....S...K...S.";
pub const FILLS: &[&str] = &["K.K...S...K.rrrr", "K.....S.S.S.rrrr", "K.K...S.SS..rrrr"];

/// One bar of chopped break: (beat, slice number from 0, velocity) for 16 steps, with 'r' steps
/// split into two 32nds. Steps the pattern leaves alone play the loop's own slice `src + step`.
pub fn chop_bar(roles: &[Role], src: usize, pattern: &str, pick: &mut dyn FnMut(usize) -> usize) -> Vec<(f32, usize, u8)> {
    let n = roles.len().max(1);
    let kicks: Vec<usize> = (0..n).filter(|i| roles[*i] == Role::Kick).collect();
    let snares: Vec<usize> = (0..n).filter(|i| roles[*i] == Role::Snare).collect();
    let mut out = Vec::new();
    // a bar with no K or S plays the loop as it is, at full strength
    let straight = !pattern.contains(['K', 'S', 'r']);
    for (step, c) in pattern.chars().enumerate() {
        let own = (src + step) % n;
        let at = step as f32 * 0.25;
        match c {
            'K' if !kicks.is_empty() => out.push((at, kicks[pick(kicks.len())], 112)),
            'S' if !snares.is_empty() => out.push((at, snares[pick(snares.len())], 112)),
            'r' if !snares.is_empty() => {
                let s = snares[pick(snares.len())];
                out.push((at, s, 84 + step as u8 * 2));
                out.push((at + 0.125, s, 78 + step as u8 * 2));
            }
            _ => {
                // the break's own step, unless it's a kick or snare that would fight the pattern
                let v = match roles[own] {
                    Role::Kick | Role::Snare if straight => 108,
                    Role::Kick | Role::Snare => 64,
                    Role::Hat => 92,
                    Role::Ghost => 84,
                };
                out.push((at, own, v));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn dump_factory_break() {
        let path = std::env::var("BREAK").unwrap();
        let (x, sr) = read_audio(Path::new(&path)).unwrap();
        let n = 64;
        let len = x.len() / n;
        let starts: Vec<usize> = (0..n).map(|i| i * len).collect();
        let m = measure(&x, sr, &starts);
        let r = classify(&m);
        for (i, (a, b)) in m.iter().zip(&r).enumerate().take(32) {
            println!("{i:2} {:?} low {:.3} mid {:.3} high {:.3} att {:.2}", b, a.low, a.mid, a.high, a.attack);
        }
    }

    /// A synthetic break: kicks (low thump) on 1 and the and of 3, snares (noise) on 2 and 4,
    /// hats (high ticks) on the 8ths.
    fn fake_break(sr: f32) -> (Vec<f32>, Vec<usize>) {
        let step = (sr * 0.125) as usize; // 16ths at 120 BPM
        let mut x = vec![0.0f32; step * 16];
        let mut seed = 1u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
        };
        for s in 0..16 {
            let at = s * step;
            for i in 0..step {
                let t = i as f32 / sr;
                let env = (-t * 30.0).exp();
                let v = match s {
                    0 | 10 => (2.0 * std::f32::consts::PI * 55.0 * t).sin() * env,
                    4 | 12 => noise() * 0.6 * env + (2.0 * std::f32::consts::PI * 200.0 * t).sin() * 0.3 * env,
                    s if s % 2 == 0 => noise() * 0.15 * (-t * 200.0).exp(),
                    _ => 0.0,
                };
                x[at + i] += v;
            }
        }
        (x, (0..16).map(|s| s * step).collect())
    }

    #[test]
    fn finds_kicks_and_snares() {
        let sr = 44100.0;
        let (x, starts) = fake_break(sr);
        let roles = classify(&measure(&x, sr, &starts));
        let s: String = roles.iter().map(|r| r.letter()).collect();
        assert_eq!(roles[0], Role::Kick, "{s}");
        assert_eq!(roles[10], Role::Kick, "{s}");
        assert_eq!(roles[4], Role::Snare, "{s}");
        assert_eq!(roles[12], Role::Snare, "{s}");
        for i in [2, 6, 8, 14] {
            assert!(matches!(roles[i], Role::Hat | Role::Ghost), "slice {i}: {s}");
        }
    }

    #[test]
    fn chops_put_hits_where_the_pattern_says() {
        let mut roles = vec![Role::Ghost; 16];
        roles[0] = Role::Kick;
        roles[4] = Role::Snare;
        roles[2] = Role::Hat;
        let mut k = 0;
        let bar = chop_bar(&roles, 0, "K.K...S...KK..rr", &mut |n| {
            k += 1;
            k % n
        });
        let at = |t: f32| bar.iter().find(|x| (x.0 - t).abs() < 1e-4).map(|x| x.1);
        assert_eq!(at(0.0), Some(0));
        assert_eq!(at(0.5), Some(0));
        assert_eq!(at(1.5), Some(4));
        assert_eq!(at(0.25), Some(1)); // the break's own step
        assert_eq!(bar.iter().filter(|x| x.0 >= 3.5).count(), 4); // two 32nd pairs
    }

    #[test]
    fn reads_a_wav_it_wrote() {
        let sr = 22050u32;
        let samples: Vec<i16> = (0..2205).map(|i| ((i as f32 * 0.1).sin() * 16000.0) as i16).collect();
        let mut f = Vec::new();
        f.extend(b"RIFF");
        f.extend(((36 + samples.len() * 2) as u32).to_le_bytes());
        f.extend(b"WAVEfmt ");
        f.extend(16u32.to_le_bytes());
        f.extend(1u16.to_le_bytes());
        f.extend(1u16.to_le_bytes());
        f.extend(sr.to_le_bytes());
        f.extend((sr * 2).to_le_bytes());
        f.extend(2u16.to_le_bytes());
        f.extend(16u16.to_le_bytes());
        f.extend(b"data");
        f.extend(((samples.len() * 2) as u32).to_le_bytes());
        for s in &samples {
            f.extend(s.to_le_bytes());
        }
        let dir = std::env::temp_dir().join("lookout-breaks-test");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.wav");
        std::fs::write(&p, f).unwrap();
        let (x, r) = read_audio(&p).unwrap();
        assert_eq!((x.len(), r), (2205, 22050.0));
        assert!((x[10] - (1.0f32).sin() * 16000.0 / 32768.0).abs() < 1e-3);
    }
}

/// Roles for a loop file's slices, cached per file and slice layout.
pub fn roles_for(path: &str, starts: &[usize]) -> anyhow::Result<Vec<Role>> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<(String, Vec<usize>), Vec<Role>>>> = OnceLock::new();
    let key = (path.to_string(), starts.to_vec());
    if let Some(r) = CACHE.get_or_init(Default::default).lock().unwrap().get(&key) {
        return Ok(r.clone());
    }
    let (mono, sr) = read_audio(Path::new(path))?;
    let roles = classify(&measure(&mono, sr, starts));
    CACHE.get_or_init(Default::default).lock().unwrap().insert(key, roles.clone());
    Ok(roles)
}
