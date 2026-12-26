//! Flipping samples: a loop from Live's library (or the user's own) cut into slices, listened
//! to, and played as a new part on its own track. The best slices become a set of twelve: two
//! runs of four that belong together and four strong hits. A flip is a hook over that set, which
//! comes back through the song and is used differently in each section. Every chop that has a
//! clear pitch is tuned to the chord it lands on (Simpler's Transpose, moved inside the clip);
//! the rest move with the sample's key into the song's.

use crate::producer::{Note, Session, Spec, Style};
use crate::theory::Rand;
use std::collections::BTreeMap;

pub const PART: &str = "sample";

/// Loops worth flipping, by what they are: `v`oice, `s`ynth, `g`uitar, `k`eys, `p`ercussion.
/// All of them come with Live (Lite too).
pub const LIBRARY: &[(char, &[&str])] = &[
    ('v', &["Vocal Patience Main", "Vocal Patience Hum", "Vocal Patience Adlib", "Vocal Patience Harmony", "Vocal Demo Make You Mine", "Vocal Demo Lead Takes", "Vocal Demo Harmony", "Vocal Demo Hum High", "Vocal Demo Hum Low", "Phrase Uh High 130 bpm", "L10 Demo Voc", "Kyathe Monks"]),
    ('k', &["Dirty Herbie Chords 73 bpm", "Grand Piano Dirty Stabs E Minor 90 bpm", "Organ Laid Back C 105 bpm", "Organic Bells TL Amin 115 bpm", "Piano Warped G Minor 98 bpm", "Rhodes Dust BbMaj 115 bpm"]),
    ('g', &["Amp Bmin 150 bpm", "Banjo Arpeggio E Minor 100 bpm", "Beefy Chop F#", "Bowed Guitar G", "Electric Guitar Funky Wah G# Minor 115 bpm", "Electric Guitar Muffled C# Minor 96 bpm", "Game Time B 101 bpm", "Guitar Loop Abmin 160 bpm", "Loveline TL E 100 bpm"]),
    ('s', &["Chugged Arp Fmin 130 bpm", "Mority Dm 140 bpm", "Phasersynth F 80 bpm", "Pluck Pad Progression Dm 121 bpm", "Reptile F 130 bpm", "Stinger F 128 bpm", "Stutter Fmin 130 bpm", "Synth Chords Cmin11 122 bpm", "Underwater Synth Progression Bb Minor 85 bpm", "Hornet Pillow A", "Blocked G# 135 bpm"]),
    ('p', &["Agogo Bells 90 bpm", "Bongos 121 bpm", "Clapping Flamenco 120 bpm", "Djembe 120 bpm", "Tabla 130 bpm", "Pandeiro 110 bpm", "Conga 100 bpm", "Beatbox Quasheesh"]),
];

const KINDS: &[(char, &[&str])] = &[
    ('v', &["vocal", "vocals", "voice", "voices", "vox", "acapella", "acappella", "choir", "singer", "singing"]),
    ('k', &["piano", "keys", "rhodes", "organ", "soul", "jazz"]),
    ('g', &["guitar", "banjo"]),
    ('s', &["synth", "arp", "stab", "stabs"]),
    ('p', &["percussion", "bongo", "bongos", "tabla", "conga", "congas", "beatbox", "claps"]),
];

pub struct Way {
    pub name: &'static str,
    pub says: &'static str,
    words: &'static [&'static str],
}

/// What to do with the slices.
pub const WAYS: &[Way] = &[
    Way { name: "chop", says: "chopped into a new hook", words: &["chop", "chops", "chopped", "hook"] },
    Way { name: "run", says: "cut into phrases that start, jump and restart", words: &["phrase", "phrases", "restart", "jump"] },
    Way { name: "gate", says: "gated in 16ths", words: &["gate", "gated", "trance gate"] },
    Way { name: "stutter", says: "stuttered: one slice hammered faster and faster, then let go", words: &["stutter", "stuttered", "stutters", "glitch", "glitchy"] },
    Way { name: "ladder", says: "one slice played like an instrument, up and down the chord", words: &["play it like an instrument", "like an instrument", "like a synth", "melody", "ladder", "tuned"] },
    Way { name: "answer", says: "short replies in the gaps", words: &["answer", "answers", "reply", "replies", "sparse", "gaps"] },
];

/// Rhythms for the hook, over two bars of 16ths, each with room to breathe at the end.
const RHYTHMS: &[&str] = &[
    "x..x..x.....x...x..x..x.x.......",
    "..x..x..x.......x..x.x....x.....",
    "x.....x...x.....x.....x...x.x...",
    "x..x....x..x....x..x......x.x...",
    "..x...x...x.....x...x.x...x.....",
    "x.x...x.....x...x.x...x..x......",
];
const GATES: &[&str] = &["x.xx.xx.x.xx.x.x", "x.x.xx.xx.x.xxx.", "xx.xx.xx.xx.x.x.", "x..xx..xx..xx.x."];

/// The sample this take flips ("category:name").
pub fn sample(spec: &Spec) -> Option<&str> {
    spec.roll.as_ref()?.sounds.get(PART).map(|s| s.as_str())
}

fn bare(s: &str) -> &str {
    s.split_once(':').map(|x| x.1).unwrap_or(s)
}

fn kind_of(name: &str) -> Option<char> {
    // Live calls the copy it plays backwards "… R"
    let name = name.strip_suffix(" R").unwrap_or(name);
    LIBRARY.iter().find(|l| l.1.iter().any(|n| n.eq_ignore_ascii_case(name))).map(|l| l.0)
}

/// Is this sample somebody singing or talking?
pub fn sings(sound: &str) -> bool {
    kind_of(bare(sound)) == Some('v') || crate::dig::is_voice(bare(sound))
}

/// The kinds a take was going to flip, by the loop it had picked.
pub fn kinds_like(sound: &str) -> Vec<char> {
    match kind_of(bare(sound)) {
        Some('g') => vec!['k', 's'],
        Some(k) => vec![k],
        None => vec!['v', 'k', 's'],
    }
}

/// Is this device one of the loops Lookout picks from?
pub fn ours(device: &str) -> bool {
    kind_of(device).is_some()
}

/// "Vocal Patience Main, gated in 16ths, backwards".
pub fn says(spec: &Spec) -> Option<String> {
    let (s, r) = (sample(spec)?, spec.roll.as_ref()?);
    let mut v = format!("flips {}: {}", crate::dig::plain(bare(s)), WAYS[r.flip as usize % WAYS.len()].says);
    if r.reverse {
        v += ", backwards";
    }
    match r.repitch {
        1.. => v += ", pitched up",
        ..=-1 => v += ", pitched down",
        _ => {}
    }
    Some(v)
}

/// How often a new take has a sample in it, in a hundred, and which kinds suit it.
fn taste(style: Style, genre: &str) -> (usize, &'static [char]) {
    use Style::*;
    match genre {
        _ if crate::heavy::band(genre).is_some() => (0, &[]),
        "uk garage" | "future garage" | "speed garage" | "jersey club" | "footwork" => (65, &['v', 'v', 'v', 'k']),
        "boom bap" | "chillhop" | "trip hop" | "phonk" | "vaporwave" => (60, &['k', 'k', 'g', 'v']),
        "disco house" | "deep house" | "bass house" | "tech house" | "uk bass" | "uk funky" => (45, &['v', 'v', 'k', 'p']),
        "dubstep" | "deep dubstep" | "brostep" | "liquid" | "neurofunk" | "ragga jungle" | "breakbeat hardcore" => (40, &['v', 'v', 's']),
        "trance" | "uplifting trance" | "progressive trance" | "tech trance" | "psytrance" => (30, &['v', 's']),
        // these are played, not cut up
        "jazz" | "rock" | "punk" | "metal" | "country" | "folk" | "classical" | "bossa nova" | "samba" | "salsa" | "swing jazz" | "modal jazz" | "blues" | "gospel" | "neoclassical" | "gamelan" | "surf rock" | "math rock" | "folktronica" | "chiptune" => (0, &[]),
        _ => match style {
            HipHop | Lofi => (35, &['k', 'g', 'v']),
            House | Jungle => (30, &['v', 'v', 's', 'k']),
            Ebm | Industrial | DarkTechno => (30, &['v', 's', 's', 'p']),
            Trap => (20, &['v', 'k', 'g']),
            _ => (0, &[]),
        },
    }
}

fn norm(t: &str) -> String {
    let t: String = t.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '\'' || c == '#' { c } else { ' ' }).collect();
    format!(" {} ", t.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn has(t: &str, words: &[&str]) -> bool {
    words.iter().any(|w| t.contains(&format!(" {w} ")))
}

/// The words are about a sample.
fn about(t: &str) -> bool {
    has(t, &["sample", "samples", "sampled", "sampling", "vocal chop", "vocal chops", "vocal cuts", "chopped vocal", "chopped vocals", "chopped up vocal", "chopped up vocals"]) || has(t, &["flip", "flips", "flipping", "flipped"]) && !has(t, &["beat", "chords", "melody", "drums", "bass", "bassline"])
}

/// They ask for one that isn't there yet, or name the kind.
pub fn wants(text: &str) -> bool {
    let t = norm(text);
    about(&t) && !out(&t)
}

/// They want it gone. ("Vocal chops in the drop" is not "drop the vocal chops".)
fn out(t: &str) -> bool {
    has(t, &["no", "without", "remove", "lose", "kill", "take out", "get rid of", "delete"]) || t.starts_with(" drop ")
}

fn kinds_in(t: &str) -> Vec<char> {
    KINDS.iter().filter(|k| has(t, k.1)).map(|k| k.0).collect()
}

fn way_in(t: &str) -> Option<u8> {
    // "chop" is what any flip does, so it only counts when nothing better is said
    WAYS.iter().enumerate().skip(1).chain(WAYS.iter().enumerate().take(1)).find(|w| has(t, w.1.words)).map(|w| w.0 as u8)
}

/// A loop the words name: one of Live's ("flip the stutter fmin loop") or their own ("flip my
/// choir recording"), which has to be in Live's User Library.
fn named(t: &str) -> Option<String> {
    let skip = ["flip", "flips", "sample", "samples", "a", "an", "the", "loop", "loops", "up", "chop", "chopped", "and", "it", "file", "called", "bpm", "some", "with", "please", "use"];
    if let Some((_, own)) = t.split_once(" my ") {
        let own: Vec<&str> = own.split_whitespace().take_while(|w| !["and", "into", "with", "as", "for", "like", "backwards"].contains(w)).filter(|w| !["sample", "samples", "file", "library", "packs", "own", "crate", "collection", "archive", "sounds"].contains(w)).collect();
        if !own.is_empty() {
            // in the sample library, or in Live's own User Library
            if let Some((_, s)) = crate::dig::called(&own.join(" ")) {
                return Some(s);
            }
            return Some(format!("user_library:{}", own.join(" ")));
        }
    }
    // "make a beat with a vocal sample" doesn't name "Vocal Demo Make You Mine"
    let words: Vec<&str> = t.split_whitespace().filter(|w| !skip.contains(w) && (!["make", "you", "low", "high", "main", "demo"].contains(w) || t.contains("make you mine"))).collect();
    let score = |n: &str| norm(n).split_whitespace().filter(|w| words.contains(w) && w.parse::<u32>().is_err()).count();
    LIBRARY.iter().flat_map(|l| l.1).map(|n| (score(n), *n)).filter(|x| x.0 >= 2).max_by_key(|x| x.0).map(|x| format!("samples:{}", x.1))
}

fn choose(kinds: &[char], not: &[String], r: &mut Rand) -> String {
    let k = r.pick(kinds);
    let all = LIBRARY.iter().find(|l| l.0 == k).map(|l| l.1).unwrap_or(LIBRARY[0].1);
    let new: Vec<&str> = all.iter().copied().filter(|n| !not.iter().any(|u| bare(u).eq_ignore_ascii_case(n))).collect();
    format!("samples:{}", r.pick(if new.is_empty() { all } else { &new }))
}

/// One of Live's own, of any kind that has a tune in it.
pub fn stock(r: &mut Rand) -> String {
    choose(&['v', 'k', 's'], &[], r)
}

/// Decide a new take's sample: always when the words ask, often where the music is made of them.
pub fn roll(spec: &mut Spec, text: &str, asked: &BTreeMap<String, String>, used: &[String]) {
    let t = norm(text);
    let genre = spec.roll.as_ref().map(|r| r.genre.clone()).unwrap_or_default();
    let (odds, usual) = taste(spec.style, &genre);
    // its own dice, so the rest of the take stays as rolled
    let mut r = Rand(spec.seed ^ 0x666c_6970);
    let ask = wants(text);
    if !ask && (spec.heard.is_some() || has(&t, &["no sample", "no samples", "without samples", "no vocals", "no tricks", "played straight", "keep it simple"]) || !r.chance(odds)) {
        return;
    }
    let told = kinds_in(&t);
    let kinds = if !told.is_empty() && ask { &told[..] } else if usual.is_empty() { &['v', 'k', 's'][..] } else { usual };
    let name = asked.get(PART).cloned().or_else(|| named(&t).filter(|_| ask)).unwrap_or_else(|| choose(kinds, used, &mut r));
    let way = way_in(&t).filter(|_| ask).unwrap_or_else(|| usual_way(&genre, &mut r));
    let back = has(&t, &["reversed", "backwards", "reverse"]) || r.chance(12);
    let Some(roll) = spec.roll.as_mut() else { return };
    roll.sounds.insert(PART.into(), name);
    (roll.flip, roll.flip_seed, roll.reverse) = (way, r.next(), back);
    roll.repitch = if r.chance(20) { r.pick(&[1, -1]) } else { 0 };
}

fn usual_way(genre: &str, r: &mut Rand) -> u8 {
    match genre {
        g if g.contains("trance") => r.pick(&[2, 2, 0, 4]),
        g if g.contains("garage") || g == "jersey club" || g == "footwork" => r.pick(&[0, 0, 4, 3, 5]),
        _ => r.below(WAYS.len()) as u8,
    }
}

// ---- playing -------------------------------------------------------------------------------

/// The flip for a section. A note's key says which of the twelve chops it plays (from 36 up),
/// plus twelve for each chord tone it climbs (`tune`).
pub fn play(spec: &Spec, kind: &str) -> Vec<Note> {
    let Some(roll) = spec.roll.as_ref().filter(|_| sample(spec).is_some()) else { return Vec::new() };
    // the take's dice, not the section's: the hook is the same one all through the song
    let mut r = Rand(roll.flip_seed);
    let hook = hook(roll.flip, &mut r);
    let bars = spec.bars;
    let mut out: Vec<(f32, usize, usize, f32, f32)> = Vec::new(); // beat, chop, climb, length, force
    if kind == "prechorus" {
        // the build: one chop, twice as fast each quarter of the way
        let total = bars as f32 * 4.0;
        let mut t = 0.0f32;
        while t < total - 0.01 {
            let far = t / total;
            let gap: f32 = if far < 0.25 { 2.0 } else if far < 0.5 { 1.0 } else if far < 0.75 { 0.5 } else { 0.25 };
            out.push((t, 8, usize::from(far >= 0.5) + usize::from(far >= 0.75), gap.min(0.5), 0.6 + 0.4 * far));
            t += gap;
        }
    } else {
        for two in 0..bars.div_ceil(2) {
            let t0 = two as f32 * 8.0;
            let in_eight = two % 4;
            let plays = match kind {
                // a glimpse of it before the song starts
                "intro" => in_eight == 3 || bars < 8 && two + 1 == bars.div_ceil(2),
                "outro" => in_eight == 0,
                // in the verse it only answers; it owns the peaks and the breakdown
                "verse" => two % 2 == 1 || bars < 4,
                _ => true,
            };
            if !plays {
                continue;
            }
            for &(step, chop, climb, len, force) in &hook {
                // the third time round it plays the other phrase
                let chop = if in_eight == 2 && chop < 8 { (chop + 4) % 8 } else { chop };
                // the answer stops short: a hook needs a hole after it
                if in_eight == 1 && step >= 26 {
                    continue;
                }
                out.push((t0 + step as f32 * 0.25, chop, climb, len, force * if kind == "intro" { 0.8 } else { 1.0 }));
            }
            // and the fourth ends in a roll
            if in_eight == 3 && kind != "intro" {
                out.retain(|x| x.0 < t0 + 7.0 - 0.01);
                out.extend((0..4).map(|i| (t0 + 7.0 + i as f32 * 0.25, 8, i / 2, 0.22, 0.7 + 0.08 * i as f32)));
            }
        }
    }
    let end = bars as f32 * 4.0;
    out.retain(|x| x.0 < end - 0.05);
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut v: Vec<Note> = Vec::new();
    for (i, &(t, chop, climb, len, force)) in out.iter().enumerate() {
        let next = out.get(i + 1).map(|x| x.0).unwrap_or(end);
        // the offbeats swing with the band
        let late = |t: f32| crate::theory::late(spec, t);
        v.push(Note { pitch: (36 + chop + 12 * climb) as u8, start: t + late(t), dur: (next + late(next) - t - late(t)).min(len).min(end - t - late(t)).max(0.05), vel: (force * 112.0).clamp(30.0, 124.0) as u8 });
    }
    v
}

/// Two bars: (16th, chop, climb, length in beats, force).
fn hook(way: u8, r: &mut Rand) -> Vec<(usize, usize, usize, f32, f32)> {
    let hits = |p: &str| p.bytes().enumerate().filter(|x| x.1 == b'x').map(|x| x.0).collect::<Vec<usize>>();
    match WAYS[way as usize % WAYS.len()].name {
        "run" => {
            // a phrase starts, starts again, then the other phrase answers
            let shapes: [&[(usize, usize)]; 3] = [&[(0, 0), (2, 1), (4, 0), (6, 1), (8, 2), (10, 3), (16, 0), (18, 1), (20, 4), (22, 5), (24, 6), (26, 7)], &[(0, 0), (2, 1), (4, 2), (7, 0), (9, 1), (11, 2), (16, 4), (18, 5), (20, 6), (23, 4), (25, 5), (28, 9)], &[(0, 0), (3, 0), (6, 0), (8, 1), (10, 2), (12, 3), (16, 4), (19, 4), (22, 4), (24, 5), (26, 6), (28, 7)]];
            r.pick(&shapes).iter().map(|&(s, c)| (s, c, 0, 1.0, if s % 4 == 0 { 0.95 } else { 0.85 })).collect()
        }
        "gate" => {
            let g = hits(r.pick(GATES));
            // the chop under the gate changes every beat
            let under: Vec<usize> = (0..8).map(|b| if b < 4 { b } else { r.pick(&[4usize, 5, 6, 7]) }).collect();
            (0..32).filter(|s| g.contains(&(s % 16))).map(|s| (s, under[s / 4], 0, 0.2, if s % 4 == 0 { 0.95 } else { 0.72 })).collect()
        }
        "stutter" => {
            let c = r.pick(&[0usize, 4, 8, 9]);
            let mut v: Vec<_> = [0, 2, 4, 6, 8, 9, 10, 11].iter().enumerate().map(|(i, s)| (*s, c, 0, 0.22, 0.62 + 0.05 * i as f32)).collect();
            v.extend(hits(&RHYTHMS[r.below(RHYTHMS.len())][16..]).into_iter().enumerate().map(|(i, s)| (16 + s, [0, 1, 2, 3, 9, 10, 11][i % 7], 0, 0.5, 0.92)));
            v
        }
        "ladder" => {
            // the ninth chop is the one with the clearest note (`pick`)
            let c = 8;
            let shape = r.pick(&[[0usize, 1, 2, 1], [0, 0, 1, 2], [2, 1, 0, 1], [0, 2, 1, 3]]);
            hits(r.pick(RHYTHMS)).into_iter().enumerate().map(|(i, s)| (s, c, shape[i % 4], 0.45, if i % 4 == 0 { 0.96 } else { 0.84 })).collect()
        }
        "answer" => {
            let p = r.pick(&[[18usize, 21, 24, 30], [19, 22, 26, 29], [16, 19, 22, 28]]);
            let mut v = vec![(r.pick(&[10usize, 14]), 9, 0, 0.5, 0.75)];
            v.extend(p.iter().enumerate().map(|(i, s)| (*s, [0, 1, 0, 10][i], 0, 0.5, 0.92)));
            v
        }
        _ => {
            // a few chops, one of them coming back, and the second bar ending another way
            let few = [r.below(4), r.below(4) + 4, 8 + r.below(4), r.below(8)];
            let word = r.pick(&[[0usize, 1, 0, 2, 0, 1, 3, 2], [0, 0, 1, 2, 0, 0, 1, 3], [0, 1, 2, 0, 1, 2, 3, 3], [0, 2, 0, 1, 0, 2, 3, 1]]);
            hits(r.pick(RHYTHMS)).into_iter().enumerate().map(|(i, s)| (s, few[word[i % 8]], usize::from(i % 8 == 6 && r.chance(40)), 1.0, if s % 4 == 0 { 0.96 } else { 0.84 })).collect()
        }
    }
}

// ---- listening -----------------------------------------------------------------------------

/// One slice as heard.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Slice {
    pub level: f32,
    /// how much louder it starts than what came before
    pub attack: f32,
    /// as a key number, if it has one clear pitch
    pub pitch: Option<f32>,
    /// how long it lasts at the song's tempo, in beats (0 = not known)
    pub beats: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Heard {
    pub slices: Vec<Slice>,
    /// the sample's own key: (home note, minor or not if that's known)
    pub key: Option<(u8, Option<bool>)>,
    /// how loud the recording is
    pub db: Option<f32>,
}

/// Where a recording's syllables and notes start, in frames: where new partials appear, also
/// when the voice never stops between them.
pub fn cuts(path: &str) -> Option<Vec<usize>> {
    static SEEN: std::sync::Mutex<BTreeMap<String, Vec<usize>>> = std::sync::Mutex::new(BTreeMap::new());
    if path.is_empty() {
        return None;
    }
    if let Some(v) = SEEN.lock().unwrap().get(path) {
        return Some(v.clone());
    }
    let (x, sr) = crate::breaks::read_audio(std::path::Path::new(path)).ok()?;
    let v = onsets(&x[..x.len().min(sr as usize * 60)], sr);
    SEEN.lock().unwrap().insert(path.into(), v.clone());
    Some(v)
}

fn onsets(x: &[f32], sr: f32) -> Vec<usize> {
    const N: usize = 1024;
    const HOP: usize = 256;
    const BANDS: usize = 48;
    let k = (sr / 22050.0).floor().max(1.0) as usize;
    let low: Vec<f32> = x.chunks_exact(k).map(|c| c.iter().sum::<f32>() / k as f32).collect();
    let sr = sr / k as f32;
    if low.len() < N * 4 {
        return Vec::new();
    }
    let edge = |i: usize| 120.0 * (8000.0f32 / 120.0).powf(i as f32 / BANDS as f32) * N as f32 / sr;
    let mut raw: Vec<[f32; BANDS]> = Vec::new();
    let mut level = Vec::new();
    for f in low.windows(N).step_by(HOP) {
        let s = crate::ears::spectrum(f, N);
        let mut b = [0.0f32; BANDS];
        for (i, b) in b.iter_mut().enumerate() {
            let (from, to) = (edge(i).ceil() as usize, (edge(i + 1).ceil() as usize).min(s.len()));
            *b = s[from.min(to)..to].iter().sum();
        }
        raw.push(b);
        level.push((f.iter().map(|v| v * v).sum::<f32>() / N as f32).sqrt());
    }
    let top = raw.iter().flatten().copied().fold(1e-9, f32::max);
    let loud = level.iter().copied().fold(1e-9, f32::max);
    raw.iter_mut().flatten().for_each(|v| *v = (1.0 + 100.0 * *v / top).log10());
    // against the neighbouring bands of three frames ago, so vibrato isn't a new note
    let flux: Vec<f32> = (0..raw.len())
        .map(|i| if i < 3 { 0.0 } else { (0..BANDS).map(|b| (raw[i][b] - raw[i - 3][b.saturating_sub(1)..(b + 2).min(BANDS)].iter().copied().fold(0.0, f32::max)).max(0.0)).sum() })
        .collect();
    let t = HOP as f32 / sr;
    let w = (0.05 / t) as usize;
    let mut out: Vec<usize> = Vec::new();
    for i in 0..flux.len() {
        let near = &flux[i.saturating_sub(w)..(i + w + 1).min(flux.len())];
        let mut wide = flux[i.saturating_sub(6 * w)..(i + 6 * w).min(flux.len())].to_vec();
        wide.sort_by(f32::total_cmp);
        if flux[i] >= near.iter().copied().fold(0.0, f32::max) && flux[i] > wide[wide.len() / 2] * 1.6 + 0.35 && level[(i + 4).min(level.len() - 1)] > loud * 0.06 && out.last().is_none_or(|l| (i - l) as f32 * t > 0.12) {
            out.push(i);
        }
    }
    // a hair before the change, so the consonant is in
    out.iter().map(|i| ((i * HOP + N / 2) as f32 - 0.02 * sr).max(0.0) as usize * k).collect()
}

/// "Chugged Arp Fmin", "G# Minor", "BbMaj", "Mority Dm", "Beefy Chop F#": the key in a name.
pub fn key_in(name: &str) -> Option<(u8, Option<bool>)> {
    let words: Vec<&str> = name.split_whitespace().collect();
    words.iter().enumerate().rev().find_map(|(i, w)| {
        let mut c = w.chars();
        let pc = [9u8, 11, 0, 2, 4, 5, 7][(c.next().filter(|x| ('A'..='G').contains(x))? as u8 - b'A') as usize];
        let rest = c.as_str();
        let (pc, rest) = if let Some(r) = rest.strip_prefix('#') { ((pc + 1) % 12, r) } else if let Some(r) = rest.strip_prefix('b') { ((pc + 11) % 12, r) } else { (pc, rest) };
        let rest = rest.to_lowercase();
        let next = words.get(i + 1).map(|x| x.to_lowercase()).unwrap_or_default();
        match rest.as_str() {
            "" if next.starts_with("min") => Some((pc, Some(true))),
            // only a home note: it says nothing about major or minor
            "" => Some((pc, None)),
            _ if rest.starts_with("min") || rest == "m" => Some((pc, Some(true))),
            _ if rest.starts_with("maj") => Some((pc, Some(false))),
            _ => None,
        }
    })
}

/// How much of each pitch class is in some audio.
pub fn chroma(x: &[f32], sr: f32, weigh: impl Fn(f32) -> f32) -> [f32; 12] {
    const N: usize = 8192;
    let mut chroma = [0f32; 12];
    let step = (x.len() / 60).max(N);
    for f in (0..x.len().saturating_sub(N)).step_by(step) {
        let s = crate::ears::spectrum(&x[f..f + N], N);
        // only the peaks, placed between the bins: the skirts of a loud note are not notes
        let top = s.iter().copied().fold(0.0, f32::max);
        for i in 1..s.len() - 1 {
            let (a, m, b) = (s[i - 1], s[i], s[i + 1]);
            if m < a || m <= b || m < top * 0.02 {
                continue;
            }
            let hz = (i as f32 + 0.5 * (a - b) / (a - 2.0 * m + b)) * sr / N as f32;
            if (100.0..1600.0).contains(&hz) {
                chroma[(69.0 + 12.0 * (hz / 440.0).log2()).round() as usize % 12] += weigh(m);
            }
        }
    }
    chroma
}

/// The key of some audio, from how much of each pitch class is in it. None when nothing fits well:
/// a wrong key would put every chop out of tune.
pub fn key_of(x: &[f32], sr: f32) -> Option<(u8, Option<bool>)> {
    const SURE: f32 = 0.6;
    let chroma = chroma(x, sr, f32::sqrt);
    let mean = chroma.iter().sum::<f32>() / 12.0;
    if mean <= 1e-6 {
        return None;
    }
    const MAJOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MINOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let fit = |k: usize, p: &[f32; 12]| {
        let m = p.iter().sum::<f32>() / 12.0;
        let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
        for i in 0..12 {
            let (u, v) = (chroma[(i + k) % 12] - mean, p[i] - m);
            a += u * v;
            b += u * u;
            c += v * v;
        }
        a / (b * c).sqrt().max(1e-9)
    };
    (0..12).flat_map(|k| [(k, false, fit(k, &MAJOR)), (k, true, fit(k, &MINOR))]).max_by(|a, b| a.2.total_cmp(&b.2)).filter(|x| x.2 > SURE).map(|x| (x.0 as u8, Some(x.1)))
}

/// Listen to a loop's slices (`starts` in frames).
/// `beats`: how long the whole recording is at the song's tempo.
pub fn hear(name: &str, x: &[f32], sr: f32, starts: &[usize], beats: f32) -> Heard {
    let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt();
    // the pitch finder needs no more than 11 kHz
    let k = (sr / 11025.0).floor().max(1.0) as usize;
    let slices = starts
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            let s = s.min(x.len());
            let e = starts.get(i + 1).copied().unwrap_or(x.len()).clamp(s, x.len()).min(s + sr as usize);
            let w = (sr * 0.03) as usize;
            // past the consonant or the pick, in the body of the note: most looks have to agree
            let looks: Vec<f32> = (1..=8)
                .filter_map(|i| {
                    let a = s + (e - s) * i / 10;
                    let low: Vec<f32> = x[a..(a + 1024 * k).min(x.len())].chunks(k).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect();
                    if low.len() < 1024 || rms(&low) < 0.004 {
                        return None;
                    }
                    crate::live::yin(&low, sr / k as f32, 70.0, 1100.0).filter(|p| p.1 > 0.8).map(|p| 69.0 + 12.0 * (p.0 / 440.0).log2())
                })
                .collect();
            let mut sorted = looks.clone();
            sorted.sort_by(f32::total_cmp);
            let pitch = sorted.get(looks.len() / 2).copied().filter(|m| looks.iter().filter(|p| (**p - m).abs() < 0.7).count() >= 4);
            let long = starts.get(i + 1).copied().unwrap_or(x.len()).saturating_sub(s) as f32 / x.len().max(1) as f32 * beats;
            Slice { level: rms(&x[s..e]), attack: (rms(&x[s..(s + w).min(e)]) + 1e-5) / (rms(&x[s.saturating_sub(w)..s]) + 1e-5), pitch, beats: long }
        })
        .collect();
    let drums = kind_of(name) == Some('p');
    Heard { slices, key: if drums { None } else { key_in(name).or_else(|| key_of(x, sr)) }, db: Some(crate::ears::loudness(x, sr)) }
}

/// `hear` for the file Live has loaded, kept so a song asks once.
pub fn listen(name: &str, path: &str, starts: &[usize], beats: f32) -> anyhow::Result<Heard> {
    static SEEN: std::sync::Mutex<BTreeMap<(String, usize), Heard>> = std::sync::Mutex::new(BTreeMap::new());
    let key = (path.to_string(), starts.len());
    if let Some(h) = SEEN.lock().unwrap().get(&key) {
        return Ok(h.clone());
    }
    let (x, sr) = crate::breaks::read_audio(std::path::Path::new(path))?;
    let h = hear(name, &x, sr, starts, beats);
    SEEN.lock().unwrap().insert(key, h.clone());
    Ok(h)
}

/// The twelve chops: two runs of four slices in a row that start on something, then four of the
/// strongest that aren't in them.
pub fn pick(h: &Heard, seed: u64) -> [usize; 12] {
    // Simpler's slices sit on keys 36 to 127
    let n = h.slices.len().clamp(1, 92);
    let s = |i: usize| h.slices.get(i % n).copied().unwrap_or_default();
    let top = (0..n).map(|i| s(i).level).fold(1e-6, f32::max);
    let mut r = Rand(seed ^ 0x6368_6f70);
    // a run is as good as its quietest part, better with a clear start and a clear pitch
    let worth = |i: usize| (0..4).map(|k| s(i + k).level / top).fold(1.0f32, f32::min) + 0.25 * (s(i).attack.ln().clamp(0.0, 2.0)) + 0.25 * (0..4).filter(|k| s(i + k).pitch.is_some()).count() as f32;
    let mut runs: Vec<usize> = (0..n.saturating_sub(3).max(1)).collect();
    runs.sort_by(|a, b| worth(*b).total_cmp(&worth(*a)));
    // from the better third, so another flip finds another part of the sample
    let good = (runs.len() / 3).max(2).min(runs.len());
    let a = runs[r.below(good)];
    let far: Vec<usize> = runs[..good].iter().copied().filter(|x| x.abs_diff(a) >= 4).collect();
    let b = if far.is_empty() { runs.iter().copied().find(|x| x.abs_diff(a) >= 4).unwrap_or(a) } else { r.pick(&far) };
    let mut hits: Vec<usize> = (0..n).filter(|i| !(a..a + 4).contains(i) && !(b..b + 4).contains(i)).collect();
    let hit = |i: usize| s(i).level * s(i).attack.min(4.0) * if s(i).pitch.is_some() { 2.0 } else { 1.0 };
    hits.sort_by(|x, y| hit(*y).total_cmp(&hit(*x)));
    hits.truncate(8);
    let mut out = [0; 12];
    for i in 0..4 {
        out[i] = (a + i) % n;
        out[4 + i] = (b + i) % n;
        out[8 + i] = if hits.is_empty() { (a + i) % n } else { hits.remove(r.below(hits.len())) };
    }
    // a chop that gets played like an instrument has to have a note in it
    let loud = |i: &usize| s(*i).pitch.is_some() && s(*i).level > top * 0.2;
    if let Some(best) = (0..n).filter(loud).max_by(|x, y| s(*x).level.total_cmp(&s(*y).level)) {
        let some: Vec<usize> = (0..n).filter(loud).filter(|i| s(*i).level > s(best).level * 0.6).collect();
        out[8] = r.pick(&some);
    }
    out
}

/// The notes as the slices will play them, and the transposition each needs: (beat, semitones).
/// `chord` gives the pitch classes sounding at a beat.
pub fn tune(notes: &[Note], h: &Heard, chops: &[usize; 12], spec: &Spec, chord: &dyn Fn(f32) -> Vec<u8>) -> (Vec<Note>, Vec<(f32, i32)>) {
    let repitch = spec.roll.as_ref().map(|r| r.repitch).unwrap_or(0) as i32;
    // the short way round to the song's key; a major loop in a minor song goes to its relative
    let home = h.key.map(|(k, minor)| {
        let to = match (minor, spec.minor) {
            (Some(false), true) => spec.root + 3,
            (Some(true), false) => spec.root + 9,
            _ => spec.root,
        };
        (to as i32 - k as i32 + 6).rem_euclid(12) - 6
    });
    let base = home.unwrap_or(0) + match repitch { 1.. => 7, ..=-1 => -5, _ => 0 };
    let drums = h.key.is_none() && h.slices.iter().filter(|s| s.pitch.is_some()).count() * 4 < h.slices.len();
    let mut moves: Vec<(f32, i32)> = Vec::new();
    let played = notes
        .iter()
        .map(|n| {
            let (chop, climb) = ((n.pitch as usize - 36) % 12, (n.pitch as usize - 36) / 12);
            let slice = chops[chop];
            let pcs = chord(n.start);
            // chord tones above the one it would land on
            let shift = match h.slices.get(slice).and_then(|s| s.pitch) {
                _ if drums => climb as i32 * 5 + if repitch == 0 { 0 } else { base },
                Some(p) if !pcs.is_empty() => {
                    let p = p.round() as i32;
                    let on = |q: i32| pcs.contains(&(q.rem_euclid(12) as u8));
                    // the tune that was sung, in this key: only a note that is held or on the beat
                    // moves to the chord, and no further than a tone
                    let scale: Vec<i32> = spec.scale().iter().map(|x| (*x as i32 + spec.root as i32) % 12).collect();
                    let sung = p + base;
                    let near = |ok: &dyn Fn(i32) -> bool, far: i32| (0..=far).flat_map(|d| [sung - d, sung + d]).find(|q| ok(*q));
                    let held = climb > 0 || n.dur >= 0.45 || n.start.fract() < 0.05;
                    let mut q = near(&on, if climb > 0 || home.is_none() { 6 } else if held { 2 } else { 0 }).or_else(|| near(&|q| scale.contains(&q.rem_euclid(12)), 2)).unwrap_or(sung);
                    for _ in 0..climb {
                        q = (q + 1..=q + 12).find(|x| on(*x)).unwrap_or(q);
                    }
                    q - p
                }
                // more than one note at once: up by fourths and fifths, which fit the most
                _ => base + [0, 7, 12, 19][climb.min(3)],
            };
            // more than about an octave from home and a voice stops being one: the same note nearer
            let mut shift = shift;
            while shift > 14 {
                shift -= 12;
            }
            while shift < -14 {
                shift += 12;
            }
            if moves.last().is_none_or(|m| m.1 != shift) {
                moves.push((n.start, shift));
            }
            // it ends with its syllable, not in the middle of the next
            let long = h.slices.get(slice).map(|s| s.beats).filter(|b| *b > 0.05).unwrap_or(n.dur);
            Note { pitch: 36 + slice.min(91) as u8, dur: n.dur.min(long), ..*n }
        })
        .collect();
    if let Some(m) = moves.first_mut() {
        m.0 = 0.0;
    }
    // the knob moves just before the chop, so the chop starts on its note
    for m in moves.iter_mut().skip(1) {
        m.0 -= 0.02;
    }
    (played, moves)
}

// ---- words ---------------------------------------------------------------------------------

/// Take a request clause by clause: what `f` did, and the rest of the line for somebody else.
pub fn by_clause(sess: &mut Session, request: &str, f: impl Fn(&mut Session, &str) -> Vec<String>) -> (Vec<String>, Option<String>) {
    let (mut did, mut rest) = (Vec::new(), Vec::new());
    for c in request.split([',', ';']).flat_map(|c| c.split(" and ")).flat_map(|c| c.split(" but ")).filter(|c| !c.trim().is_empty()) {
        let d = f(sess, c);
        if d.is_empty() {
            rest.push(c.trim());
        }
        did.extend(d);
    }
    if did.is_empty() {
        return (did, Some(request.to_string()));
    }
    (did, (!rest.is_empty()).then(|| rest.join(" and ")))
}

/// "Flip the sample", "chop it differently", "reverse the sample", "another sample", "no
/// sample", "add vocal chops": what changed, and what's left of the line.
pub fn direct(sess: &mut Session, request: &str) -> (Vec<String>, Option<String>) {
    // "flip it and reverse it" is all about the sample once there is one
    let whole = norm(request);
    let on_it = sample(&sess.spec).is_some() && about(&whole);
    let request = if on_it { request.replace(" and pitch ", " and pitch the sample ").replace(" and reverse it", " and reverse the sample").replace(" and gate it", " and gate the sample").replace(" and stutter it", " and stutter the sample") } else { request.to_string() };
    by_clause(sess, &request, clause)
}

fn clause(sess: &mut Session, c: &str) -> Vec<String> {
    let t = norm(c);
    // the drum break is chopped by its own kicks and snares: another order for it
    if has(&t, &["break", "breaks", "amen"]) && has(&t, &["chop", "chops", "rechop", "flip"]) {
        let Some(r) = sess.spec.roll.as_mut() else { return Vec::new() };
        if !sess.spec.breaks {
            sess.spec.breaks = true;
            return vec!["a chopped break under the drums".into()];
        }
        r.rechop = r.rechop.wrapping_add(1);
        return vec!["the break, chopped another way".into()];
    }
    let there = sample(&sess.spec).is_some();
    let it = there && has(&t, &["chop it differently", "chop it again", "chop it up differently", "chop it another way", "flip it", "flip it again", "the chops", "the vocal", "the vocals", "different chops", "new chops"]);
    if !about(&t) && !it {
        return Vec::new();
    }
    // about the sound of it or a place in the song: the mix and the shape know what to do
    if !has(&t, &["flip", "chop", "reverse", "another", "different", "add", "gate", "stutter", "pitch"]) && has(&t, &["louder", "quieter", "reverb", "delay", "echo", "wider", "mute", "unmute", "softer", "brighter", "darker", "pan", "loud", "quiet", "solo", "turn", "up", "down"]) {
        return Vec::new();
    }
    if there && has(&t, &["intro", "verse", "chorus", "the drop", "bridge", "breakdown", "outro", "prechorus", "ending", "middle"]) && !has(&t, &["flip", "reverse"]) {
        return Vec::new();
    }
    let seed = sess.spec.seed;
    let style = sess.spec.style;
    let whole = sess.spec.clone();
    let Some(r) = sess.spec.roll.as_mut() else { return Vec::new() };
    let mut dice = Rand(seed ^ r.flip_seed.rotate_left(9) ^ 0x7365_636f_6e64);
    if out(&t) {
        if r.sounds.remove(PART).is_none() {
            return vec!["there's no sample in it".into()];
        }
        sess.sounds.remove(PART);
        return vec!["the sample is out".into()];
    }
    let (told, way, name) = (kinds_in(&t), way_in(&t), named(&t));
    let old = r.sounds.get(PART).cloned();
    let mut did = Vec::new();
    let other = has(&t, &["another", "different sample", "new sample", "other sample", "change the sample", "swap the sample"]) && !has(&t, &["another way"]);
    let kind_now = old.as_deref().and_then(|o| kind_of(bare(o)).or_else(|| crate::dig::voice_of(bare(o))));
    if old.is_none() || other || name.as_ref().is_some_and(|n| Some(n) != old.as_ref()) || told.first().is_some_and(|k| Some(*k) != kind_now) {
        let usual = taste(style, &r.genre).1;
        let kinds = if !told.is_empty() { &told[..] } else if usual.is_empty() { &['v', 'k', 's'][..] } else { usual };
        let not: Vec<String> = old.iter().cloned().collect();
        // one of theirs is followed by another of theirs
        let theirs = old.as_deref().filter(|o| o.starts_with("mine:") && name.is_none()).and_then(|o| crate::dig::another_like(&whole, PART, o, kinds));
        let new = name.or(theirs).unwrap_or_else(|| choose(kinds, &not, &mut dice));
        r.sounds.insert(PART.into(), new.clone());
        sess.sounds.remove(PART);
        if new.starts_with("user_library:") {
            sess.sounds.insert(PART.into(), new.clone());
        }
        if old.is_none() {
            r.flip = way.unwrap_or_else(|| usual_way(&r.genre, &mut dice));
        }
        r.flip_seed = dice.next();
        did.push(format!("sample: {}", crate::dig::plain(bare(&new))));
    }
    let added = old.is_none();
    // "vocal chops in the drop": there, and nowhere else
    let place = if added { place(&mut sess.spec, &t) } else { None };
    did.extend(place.map(|p| p + if sess.song.is_empty() { " (turn this into a song to hear it there)" } else { "" }));
    let Some(r) = sess.spec.roll.as_mut() else { return did };
    let mut same = false;
    if has(&t, &["reverse", "reversed", "backwards", "backward"]) {
        same = r.reverse;
        r.reverse = true;
        if !same {
            did.push("the sample runs backwards".into());
        }
    } else if has(&t, &["forwards", "forward", "the right way round"]) {
        same = !r.reverse;
        r.reverse = false;
        if !same {
            did.push("the sample runs forwards again".into());
        }
    }
    let up = has(&t, &["pitch up", "pitched up", "chipmunk", "higher"]) || has(&t, &["pitch"]) && has(&t, &["up"]);
    let down = has(&t, &["pitch down", "pitched down", "screwed", "lower", "deeper"]) || has(&t, &["pitch"]) && has(&t, &["down"]);
    if up || down {
        let was = r.repitch;
        r.repitch = (was + if up { 1 } else { -1 }).clamp(-1, 1);
        same |= was == r.repitch;
        if was != r.repitch {
            did.push(match r.repitch { 0 => "the sample back at its own pitch", 1 => "the sample pitched up a fifth", _ => "the sample pitched down a fourth" }.into());
        }
    }
    if let Some(w) = way.filter(|w| *w != r.flip && *w != 0) {
        r.flip = w;
        did.push(format!("the sample {}", WAYS[w as usize].says));
    }
    if did.is_empty() && same {
        return vec!["the sample is that way already".into()];
    }
    if did.is_empty() {
        // flip it again: other slices, another way of playing them
        let left: Vec<u8> = (0..WAYS.len() as u8).filter(|w| *w != r.flip).collect();
        r.flip = dice.pick(&left);
        r.flip_seed = dice.next();
        did.push(format!("a new flip of {}: {}", old.as_deref().map(bare).unwrap_or("the sample"), WAYS[r.flip as usize].says));
    }
    did
}

/// A new song whose words say where its sample goes ("with vocal chops in the drop").
pub fn settle(spec: &mut Spec, text: &str) {
    if sample(spec).is_none() || spec.form.is_empty() {
        return;
    }
    for c in text.split([',', ';', '.']).flat_map(|c| c.split(" and ")) {
        // from the sample on: "a big drop with a vocal sample" doesn't say where
        let t = norm(c);
        if let Some(i) = ["sample", "samples", "chops", "cuts", "vocals", "vocal"].iter().filter_map(|w| t.find(&format!(" {w} "))).min().filter(|_| about(&t) && !out(&t)) {
            if has(&t[i..], &["in the", "on the", "only in", "for the"]) {
                place(spec, &t[i..]);
            }
        }
    }
}

/// Keep a sample that was just added to the sections the words name.
fn place(spec: &mut Spec, t: &str) -> Option<String> {
    let mut plan = crate::producer::song_plan(spec);
    let (at, name) = crate::shape::sections(t, &plan).filter(|x| !x.0.is_empty())?;
    for i in 0..plan.len() {
        let mut now = crate::shape::playing(&plan[i], spec);
        let there = now.iter().any(|p| p == PART);
        if at.contains(&i) && !there {
            now.push(PART.into());
        } else if !at.contains(&i) && there && now.len() > 1 {
            now.retain(|p| p != PART);
        } else {
            continue;
        }
        plan[i].only = now;
    }
    spec.form = plan;
    Some(format!("only in {}{name}", if name.starts_with("the ") { "" } else { "the " }))
}

#[cfg(test)]
#[path = "flip_tests.rs"]
mod tests;
