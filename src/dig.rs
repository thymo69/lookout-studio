//! Making music with the artist's own samples (`samples` knows what each one is). Picks what
//! suits the genre, tempo and key, different ones every time, and prepares a copy for Live:
//!
//! - a **kit**: up to sixteen hits, mostly from one drum set, put one after the other in a file
//!   whose slices fall on the drum notes (36 kick, 38 snare, 42 hat…);
//! - a **break**: turned faster or slower like a record until it fits the tempo, cut in 16ths;
//! - a **loop or voice** to flip;
//! - a **stab, tone or bass hit**, tuned by its own pitch and played as an instrument.
//!
//! Copies go to `Samples/Lookout` in Live's User Library. The originals are never touched.

use crate::osc::{Arg, Daw};
use crate::producer::{Note, Session, Spec, Style};
use crate::samples::{self, Item};
use crate::theory::Rand;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

const SR: f32 = 44100.0;
/// The parts samples can play.
const PARTS: [&str; 6] = ["drums", "break", "sample", "lead", "chords", "bass"];

// ---- names --------------------------------------------------------------------------------------

/// "Deep Bass x1a2b3c4d": the id at the end is how Lookout knows its own.
fn id_in(name: &str) -> Option<&str> {
    name.split_whitespace().rev().find(|w| w.len() == 9 && w.starts_with('x') && w[1..].chars().all(|c| c.is_ascii_hexdigit()))
}

/// Is this device one of the artist's samples, put there by Lookout?
pub fn ours(dev: &str) -> bool {
    id_in(dev).is_some()
}

/// A name without the id, for people.
pub fn plain(name: &str) -> String {
    name.split_whitespace().filter(|w| id_in(w).is_none()).collect::<Vec<_>>().join(" ")
}

pub fn is_voice(name: &str) -> bool {
    id_in(name).is_some_and(|id| samples::known().iter().any(|i| i.kind == "vocal" && i.id() == id))
}

/// Some text with the ids taken out.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(" x") {
        let id = rest.get(i + 1..i + 10).filter(|w| id_in(w).is_some() && !rest[i + 10..].starts_with(|c: char| c.is_alphanumeric()));
        out += &rest[..i];
        match id {
            Some(_) => rest = &rest[i + 10..],
            None => {
                out += " x";
                rest = &rest[i + 2..];
            }
        }
    }
    out + rest
}

fn tidy(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '#' { c } else { ' ' }).collect();
    let mut out = String::new();
    for w in t.split_whitespace() {
        if out.len() + w.len() > 26 && !out.is_empty() {
            break;
        }
        out += if out.is_empty() { "" } else { " " };
        out += &w[..w.len().min(26)];
    }
    out
}

fn label(i: &Item) -> String {
    let key = match i.key {
        Some((k, Some(m))) if samples::is_loop(&i.kind) || i.kind == "vocal" => format!(" {}{}", crate::producer::NAMES[k as usize % 12], if m { "m" } else { "maj" }),
        _ => String::new(),
    };
    format!("{} {}{key}", tidy(i.name()), i.id())
}

// ---- what suits what ---------------------------------------------------------------------------

/// The kinds of pack a style or genre reaches for, the closest first.
fn wants(style: Style, genre: &str) -> &'static [&'static str] {
    use Style::*;
    let g = |w: &[&str]| w.iter().any(|x| genre.contains(x));
    if g(&["garage", "2-step", "2 step"]) {
        &["garage", "house", "jungle", "machine"]
    } else if g(&["hardstyle", "gabber", "hardcore", "rave", "trance"]) {
        &["hardstyle", "rave", "jungle"]
    } else if g(&["chip", "8-bit", "vaporwave"]) {
        &["chip", "machine"]
    } else if g(&["jazz", "blues", "gospel", "swing", "bossa", "samba", "salsa"]) {
        &["acoustic", "jazz", "soul"]
    } else if g(&["rock", "punk", "metal", "country", "folk", "indie"]) {
        &["acoustic", "rock", "pop"]
    } else if g(&["phonk", "drill"]) {
        &["trap", "vinyl", "machine"]
    } else if g(&["disco", "funk", "soul", "r&b"]) {
        &["soul", "vinyl", "acoustic"]
    } else {
        match style {
            Jungle => &["jungle", "vinyl", "rave", "soul", "machine", "acoustic"],
            House => &["house", "garage", "machine", "rave"],
            HipHop | Lofi => &["vinyl", "soul", "jazz", "acoustic", "lofi"],
            Trap => &["trap", "machine"],
            Pop => &["pop", "acoustic", "machine", "house"],
            Ambient => &["garage", "chip", "lofi", "jungle"],
            Industrial | Ebm | DarkTechno => &["hardstyle", "machine", "house", "rave"],
            Darkwave | Synthwave => &["machine", "pop", "garage"],
            WitchHouse => &["trap", "machine", "garage"],
        }
    }
}

fn suits(tags: &[String], wants: &[&str]) -> f32 {
    match wants.iter().position(|w| tags.iter().any(|t| t == w)) {
        Some(p) => 12.0 / (1.0 + p as f32),
        None => 1.0,
    }
}

/// One of them, likelier the better it suits; none played lately while there's another.
fn draw<'a>(from: Vec<(&'a Item, f32)>, used: &[String], r: &mut Rand) -> Option<&'a Item> {
    let new: Vec<_> = from.iter().copied().filter(|x| !used.iter().any(|u| u.contains(&x.0.id()))).collect();
    let v = if new.is_empty() { from } else { new };
    let mut at = r.unit() * v.iter().map(|x| x.1).sum::<f32>();
    v.iter().find(|x| { at -= x.1; at <= 0.0 }).or(v.last()).map(|x| x.0)
}

// ---- kits --------------------------------------------------------------------------------------

/// The drum map: what each slice is, in order of preference, how long it gets and how loud it is
/// next to the kick (dB). Slice n plays from key 36 + n.
const PADS: [(&[&str], f32, f32); 16] = [
    (&["kick"], 0.8, 0.0),
    (&["rim", "perc", "snare"], 0.5, -5.0),
    (&["snare", "clap"], 0.8, -1.0),
    (&["clap", "snare"], 0.8, -3.0),
    (&["snare", "rim", "clap"], 0.8, -3.0),
    (&["tom", "perc"], 0.9, -3.0),
    (&["hat", "shaker"], 0.4, -9.0),
    (&["tom", "perc"], 0.9, -3.0),
    (&["hat", "shaker"], 0.4, -10.0),
    (&["tom", "perc"], 0.9, -3.0),
    (&["openhat", "cymbal", "shaker"], 0.8, -9.0),
    (&["tom", "perc"], 0.9, -3.0),
    (&["tom", "perc"], 0.9, -3.0),
    (&["cymbal", "openhat"], 2.8, -8.0),
    (&["perc", "shaker", "rim"], 0.6, -7.0),
    (&["cymbal", "openhat", "hat"], 1.6, -11.0),
];

/// Where each pad starts in a kit's file, in frames.
fn pad_starts() -> Vec<usize> {
    PADS.iter().scan(0usize, |at, p| { let s = *at; *at += (p.1 * SR) as usize; Some(s) }).collect()
}

fn half(s: &str) -> u16 {
    // steady between runs; a kit balanced another way needs another start here, or the copy made
    // before (a saved song may be playing it) would be taken for it
    s.bytes().fold(0x811c_9dc6u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)).to_be_bytes()[..].chunks(2).fold(0, |h, c| h ^ u16::from_be_bytes([c[0], c[1]]))
}

/// Folders that hold a whole drum set.
fn sets(items: &[Item]) -> BTreeMap<String, Vec<&Item>> {
    let mut all: BTreeMap<String, Vec<&Item>> = BTreeMap::new();
    for i in items.iter().filter(|i| samples::usable(i) && PADS.iter().any(|p| p.0.contains(&i.kind.as_str())) && i.secs < 6.0) {
        let dirs: Vec<&str> = i.dir().split('/').collect();
        for n in 1..=dirs.len().min(3) {
            all.entry(dirs[..n].join("/")).or_default().push(i);
        }
    }
    let has = |v: &[&Item], k: &[&str]| v.iter().filter(|i| k.contains(&i.kind.as_str())).count();
    all.retain(|_, v| has(v, &["kick"]) > 0 && (has(v, &["snare", "clap"]) > 0 || has(v, &["hat", "openhat", "shaker"]) > 1));
    // a folder that only holds the next one is the same set twice
    let size: Vec<(String, usize)> = all.iter().map(|(k, v)| (k.clone(), v.len())).collect();
    all.retain(|k, v| !size.iter().any(|(c, n)| *n == v.len() && c.strip_prefix(k.as_str()).is_some_and(|r| r.starts_with('/'))));
    all
}

fn kit_label(items: &[Item], spec: &Spec, genre: &str, used: &[String], r: &mut Rand) -> Option<String> {
    let all = sets(items);
    let w = wants(spec.style, genre);
    // a kit has to belong to the music somewhat: jazz on hardstyle kicks is nobody's idea
    let v: Vec<(&String, f32)> = all.iter().map(|(k, v)| (k, v.iter().map(|i| suits(&i.tags, w)).sum::<f32>() / v.len() as f32)).collect();
    let fit = v.iter().any(|x| x.1 > 1.5);
    let v: Vec<_> = v.into_iter().filter(|x| !fit || x.1 > 1.5).collect();
    // another drum set than the last ones, while there is one
    let played = |set: &str| used.iter().any(|u| u.contains("Kit ") && id_in(u).is_some_and(|id| id[1..5] == format!("{:04x}", half(set))));
    let new: Vec<_> = v.iter().copied().filter(|x| !played(x.0)).collect();
    let v = if new.is_empty() { v } else { new };
    let mut at = r.unit() * v.iter().map(|x| x.1).sum::<f32>();
    let set = v.iter().find(|x| { at -= x.1; at <= 0.0 }).or(v.last())?.0;
    let name = tidy(set.rsplit('/').find(|d| !["one shots", "samples", "oneshots"].contains(&norm(d).trim())).unwrap_or(set));
    (0..8).map(|_| format!("Kit {name} x{:04x}{:04x}", half(set), r.next() as u16)).find(|l| !used.iter().any(|u| u == l))
}

/// The sixteen hits of the kit with this id.
fn kit<'a>(items: &'a [Item], id: &str) -> Option<Vec<Option<&'a Item>>> {
    let n = u32::from_str_radix(id.strip_prefix('x')?, 16).ok()?;
    let all = sets(items);
    let set = all.iter().find(|s| half(s.0) == (n >> 16) as u16)?.1;
    let mut r = Rand(n as u64);
    // sets of the same music, for what this one lacks and now and then a kick or snare of theirs
    let tags: BTreeSet<&String> = set.iter().flat_map(|i| &i.tags).collect();
    let kin: Vec<&Item> = all.values().flatten().copied().filter(|i| i.tags.iter().any(|t| tags.contains(t))).collect();
    // a machine's kit isn't finished with a drummer's snare, nor either with a game's
    let world = |i: &Item| i.tags.iter().find(|t| ["acoustic", "chip"].contains(&t.as_str())).cloned();
    let here = set.first().and_then(|i| world(i));
    let any: Vec<&Item> = all.values().flatten().copied().filter(|i| world(i) == here).collect();
    let mut out: Vec<Option<&Item>> = Vec::new();
    for (p, (kinds, _, _)) in PADS.iter().enumerate() {
        let guest = [0, 2, 3].contains(&p) && r.chance(20);
        let from: [&[&Item]; 3] = if guest { [&kin, set, &any] } else { [set, &kin, &any] };
        let got = from.iter().find_map(|s| kinds.iter().find_map(|k| {
            let v: Vec<&Item> = s.iter().copied().filter(|i| i.kind == *k && !out.iter().flatten().any(|o| o.print == i.print)).collect();
            (!v.is_empty()).then(|| r.pick(&v))
        }));
        // a pad with nothing on it would leave a hole in the beat: play one twice
        out.push(got.or_else(|| {
            let v: Vec<&Item> = any.iter().copied().filter(|i| kinds.contains(&i.kind.as_str())).collect();
            (!v.is_empty()).then(|| r.pick(&v))
        }).or_else(|| out.iter().flatten().last().copied()));
    }
    // toms from low to high
    let seats = [5, 7, 9, 11, 12];
    let mut toms: Vec<Option<&Item>> = seats.iter().map(|s| out[*s]).collect();
    toms.sort_by(|a, b| {
        let hz = |i: &Option<&Item>| i.and_then(|i| i.pitch).unwrap_or(127.0);
        hz(a).total_cmp(&hz(b))
    });
    seats.iter().zip(toms).for_each(|(s, t)| out[*s] = t);
    Some(out)
}

// ---- choosing ----------------------------------------------------------------------------------

/// A sample for a part ("Deep Bass x1a2b3c4d"), or None when nothing in the library fits.
fn pick(spec: &Spec, part: &str, voices: &[char], used: &[String], r: &mut Rand) -> Option<String> {
    let items = samples::known();
    pick_from(&items, spec, part, voices, used, r)
}

fn pick_from(items: &[Item], spec: &Spec, part: &str, voices: &[char], used: &[String], r: &mut Rand) -> Option<String> {
    let long = spec.roll.as_ref().is_some_and(|r| [crate::bass::REESE, crate::bass::WARP, crate::bass::SLIDE, crate::bass::WOBBLE].contains(&r.bass));
    let genre = spec.roll.as_ref().map(|r| r.genre.as_str()).unwrap_or("");
    let w = wants(spec.style, genre);
    let good = items.iter().filter(|i| samples::usable(i));
    // how far apart two keys are in notes: the same scale 0, a fifth 1…
    let apart = |i: &Item| i.key.map(|(k, m)| {
        let notes = |k: u8, m: bool| (if m { k as i32 + 3 } else { k as i32 }) * 7 % 12;
        let d = (notes(k, m.unwrap_or(spec.minor)) - notes(spec.root, spec.minor)).rem_euclid(12);
        d.min(12 - d)
    });
    let v: Vec<(&Item, f32)> = match part {
        "drums" => return kit_label(items, spec, genre, used, r),
        "break" => good.filter(|i| i.kind == "drumloop" && i.grid > 0.25 && i.beats.is_some_and(|b| (4.0..=32.0).contains(&b) && b % 4.0 == 0.0)).filter_map(|i| {
            let off = (spec.bpm / near(i.bpm()?, spec.bpm)).ln().abs();
            (off < 0.32).then(|| (i, suits(&i.tags, w) * (1.2 - off * 3.0) * (0.3 + i.grid)))
        }).collect(),
        "sample" => good.filter(|i| {
            voice(i).is_some_and(|k| voices.contains(&k)) && (1.2..40.0).contains(&i.secs)
        }).filter_map(|i| {
            let far = if i.kind == "toploop" { 0 } else { apart(i).unwrap_or(3) };
            (far <= 4).then(|| (i, suits(&i.tags, w) / (1.0 + far as f32) * match i.kind.as_str() {
                // a phrase has more in it to cut up than one hit
                "stab" => 0.02 * i.secs.min(5.0),
                "pad" => 1.0,
                _ => 3.0,
            }))
        }).collect(),
        // one clear note, held long enough to play
        "lead" => items.iter().filter(|i| (samples::usable(i) && ["stab", "keys"].contains(&i.kind.as_str()) || i.tags.iter().any(|t| t == "chip")) && (0.12..4.0).contains(&i.secs) && i.triad <= 0.7 && i.pitch.is_some_and(|p| (46.0..80.0).contains(&p)) && !samples::is_loop(&i.kind)).map(|i| (i, suits(&i.tags, w))).collect(),
        // a real bass that can hold its note: a rave stab called "bass" is still a stab
        "bass" => good.filter(|i| i.kind == "bass" && i.sure > 0.99 && !i.path.to_lowercase().contains("stab") && (if long { 1.2 } else { 0.6 }..5.0).contains(&i.secs) && i.grid < 0.5 && i.pitch.is_some_and(|p| {
            // close to where the line sits, or it stops sounding like itself
            let home = if spec.root > 7 { 24.0 } else { 36.0 } + spec.root as f32;
            (-5.0..=7.0).contains(&(home - p))
        })).map(|i| (i, suits(&i.tags, w))).collect(),
        // a chord in one hit: its colour has to be the song's
        "chords" => good.filter(|i| i.kind == "stab" && (0.15..1.6).contains(&i.secs) && i.triad > 0.7 && i.key.is_some_and(|k| k.1 == Some(spec.minor))).map(|i| (i, suits(&i.tags, w))).collect(),
        _ => Vec::new(),
    };
    let mut v = v;
    let i = loop {
        let i = draw(v.clone(), used, r)?;
        if part != "bass" || deep(i) {
            break i;
        }
        v.retain(|x| x.0.id() != i.id());
    };
    Some(if part == "break" { format!("{} at {:.0} {}", tidy(i.name()), spec.bpm, i.id()) } else { label(i) })
}

/// A bass that can carry a line alone: most of it is low, and it is one note, not a phrase.
fn deep(i: &Item) -> bool {
    let Ok((x, sr)) = read(i) else { return false };
    // the bass is played in mono: a wide one that cancels itself out there is no use
    let wide = x.iter().map(|f| (f[0] * f[0] + f[1] * f[1]) / 2.0).sum::<f32>();
    if x.iter().map(|f| ((f[0] + f[1]) / 2.0).powi(2)).sum::<f32>() < 0.75 * wide {
        return false;
    }
    let x: Vec<f32> = x.iter().map(|f| (f[0] + f[1]) / 2.0).collect();
    let small = |to: f32| {
        let k = (sr / to) as usize;
        (x.chunks(k).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect::<Vec<f32>>(), sr / k as f32)
    };
    let power = |v: &[f32]| v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32;
    // averaging down to 400 a second leaves what is under about 150 Hz
    if power(&small(400.0).0) < 0.5 * power(&x) {
        return false;
    }
    let (low, r) = small(2750.0);
    let top = power(&low);
    let notes: Vec<f32> = low.chunks_exact((r * 0.2) as usize).filter(|w| power(w) > top * 0.1).filter_map(|w| crate::live::yin(w, r, 25.0, 250.0)).map(|p| crate::live::hz_to_midi(p.0)).collect();
    let Some(first) = notes.first() else { return false };
    notes.iter().all(|n| ((n - first + 6.0).rem_euclid(12.0) - 6.0).abs() < 1.0)
}

/// What `flip` calls it: a voice, keys, a synth, percussion.
fn voice(i: &Item) -> Option<char> {
    Some(match i.kind.as_str() {
        "vocal" => 'v',
        "keys" => 'k',
        "loop" if i.tags.iter().any(|t| t == "jazz" || t == "lofi") || i.path.to_lowercase().contains("piano") => 'k',
        "loop" | "stab" | "pad" => 's',
        "toploop" => 'p',
        _ => return None,
    })
}

pub fn voice_of(name: &str) -> Option<char> {
    let id = id_in(name)?;
    samples::known().iter().find(|i| i.id() == id).and_then(voice)
}

/// A tempo counted twice as fast or half as fast, whichever is nearer.
fn near(bpm: f32, to: f32) -> f32 {
    [bpm, bpm * 2.0, bpm / 2.0].into_iter().min_by(|a, b| (a / to).ln().abs().total_cmp(&(b / to).ln().abs())).unwrap_or(bpm)
}

fn norm(t: &str) -> String {
    let t: String = t.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect();
    format!(" {} ", t.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn has(t: &str, w: &[&str]) -> bool {
    w.iter().any(|w| t.contains(&format!(" {w} ")))
}

const OFF: &[&str] = &["stock sounds", "live's sounds", "live's own sounds", "factory sounds", "without my samples", "no samples", "none of my samples", "not my samples", "only live's"];
const ON: &[&str] = &["my samples", "my own samples", "my sample library", "my library", "my sample packs", "my packs", "my crate", "my crates", "my collection", "my sounds", "my archive"];
/// "my breaks", "my kits": the part they mean.
const MINE: &[(&str, &[&str])] = &[
    ("drums", &["drums", "kit", "kits", "drum kit", "drum kits", "drum samples", "drum sounds", "one shots", "kicks", "snares"]),
    ("break", &["breaks", "break", "breakbeats", "amens", "drum loops"]),
    ("sample", &["vocals", "vocal", "loops", "voices", "vox", "piano loops", "vocal samples"]),
    ("chords", &["stabs", "chord stabs", "rave stabs"]),
    ("bass", &["bass", "basses", "808s", "bass samples"]),
    ("lead", &["leads", "synth samples", "tones"]),
];

fn parts_named(t: &str) -> Vec<&'static str> {
    MINE.iter().filter(|m| m.1.iter().any(|w| t.contains(&format!(" my {w} ")) || t.contains(&format!(" my own {w} ")))).map(|m| m.0).collect()
}

/// Which of a new take's parts play the artist's samples: always when the words ask, never when they say no or name a sound. Otherwise it's what the part needs (`leaning`).
pub fn roll(spec: &mut Spec, text: &str, asked: &BTreeMap<String, String>, used: &[String]) {
    let items = samples::known();
    roll_from(&items, spec, text, asked, used)
}

/// Whether a part wants a recording (1) or an instrument (0), and why.
fn leaning(spec: &Spec, part: &str) -> (f32, &'static str) {
    use crate::bass::{ACID, EUCLID, FIRST, REESE, SEQUENCE, SLIDE, WARP, WOBBLE};
    let Some(roll) = spec.roll.as_ref() else { return (0.0, "") };
    if crate::heavy::of(spec).is_some() {
        return (0.0, "it's a band playing");
    }
    let w = wants(spec.style, &roll.genre);
    // music that was made with samplers
    let sampler = w.iter().take(2).any(|w| ["rave", "jungle", "house", "garage", "vinyl", "trap", "chip"].contains(w));
    match part {
        "drums" if w[0] == "machine" => (0.5, "drum machine or sampled hits, both belong here"),
        // (often, not always: Live has good kits too)
        "drums" => (0.6, "real hits have the character this music is known for"),
        "break" => (0.8, "a break is a recording: the feel is in it"),
        "sample" => (0.8, "it's there to be cut up"),
        "bass" if w[0] == "acoustic" => (0.0, "a player's bass, with every note its own"),
        "bass" if spec.style == Style::Ambient => (0.2, "it should swell and fade, not hit"),
        "bass" => match roll.bass {
            2 => (0.1, "it walks, so it needs a player's bass"),
            REESE | WARP | WOBBLE => (0.1, "the notes are long, so the sound has to move inside them"),
            SLIDE => (0.2, "it slides from note to note, and a recording can't"),
            ACID | SEQUENCE | EUCLID => (0.2, "the pattern hardly changes, so the synth's tone does the talking"),
            FIRST.. => (if sampler { 0.7 } else { 0.5 }, "short notes with a hit of their own"),
            _ if spec.style == Style::Trap => (0.75, "an 808 is a recording of a drum to begin with"),
            _ => (if sampler { 0.55 } else { 0.35 }, if sampler { "a plain line, and this music samples its bass" } else { "a plain line that follows the chords" }),
        },
        "chords" => {
            let hits = crate::theory::comp(spec.style, roll.comp, spec.style == Style::Ambient, false);
            if hits.iter().any(|h| h.1 >= 0.6) {
                (0.0, "the chords are held, and a recorded stab is over at once")
            } else if crate::theory::shapes(spec) == 1 {
                (if sampler { 0.75 } else { 0.4 }, "short stabs, all the same shape of chord")
            } else if w.iter().take(2).any(|w| ["rave", "jungle"].contains(w)) {
                (0.55, "one recorded chord moved up and down is how rave does it")
            } else if w.iter().take(2).any(|w| ["house", "garage"].contains(w)) {
                (0.48, "the chords change shape, which an instrument can follow")
            } else {
                (0.1, "the chords change shape, and a recording has only one")
            }
        }
        _ if !sampler => (0.15, "a tune to be played, not triggered"),
        _ if roll.motif.iter().any(|n| n.1 > 1.5) => (0.3, "it has long notes to hold"),
        _ => (0.55, "short notes: one good hit can play them all"),
    }
}

/// Why a part has the sound it has. None where the choice wasn't about that.
pub fn why(spec: &Spec, part: &str, sound: &str) -> Option<String> {
    let mine = sound.starts_with("mine:");
    if samples::known().is_empty() && !mine {
        return None;
    }
    let (lean, says) = leaning(spec, part);
    (mine && lean >= 0.5 || !mine && lean < 0.5 && !says.is_empty()).then(|| says.to_string())
}

/// The reasons behind a take's bass, chords and lead, for the report.
pub fn whys(spec: &Spec) -> Option<String> {
    let r = spec.roll.as_ref()?;
    let v: Vec<String> = ["bass", "chords", "lead"].iter().filter(|p| **p != "lead" || spec.lead).filter_map(|p| {
        let s = r.sounds.get(*p)?;
        Some(format!("{} for the {p} ({})", if s.starts_with("mine:") { "a sample" } else { "an instrument" }, why(spec, p, s)?))
    }).collect();
    (!v.is_empty()).then(|| v.join(", "))
}

fn roll_from(items: &[Item], spec: &mut Spec, text: &str, asked: &BTreeMap<String, String>, used: &[String]) {
    let t = norm(text);
    if items.is_empty() || spec.heard.is_some() || has(&t, OFF) || spec.roll.is_none() {
        return;
    }
    let (all, named) = (has(&t, ON), parts_named(&t));
    if named.contains(&"break") {
        spec.breaks = true;
    }
    let flips = spec.roll.as_ref().and_then(|r| r.sounds.get("sample").cloned());
    let mut r = Rand(spec.seed ^ 0x6372_6174_6573);
    for part in PARTS {
        let here = match part {
            "break" => spec.breaks,
            "sample" => flips.is_some(),
            _ => true,
        };
        let sure = named.contains(&part);
        let lean = leaning(spec, part).0 + if all { 0.25 } else { 0.0 };
        if !here || asked.contains_key(part) && !sure || !sure && lean <= 0.25 {
            continue;
        }
        // a recording asked for by name stays, and a new one is of the kind that was going to be
        let was = flips.as_deref().unwrap_or("");
        if part == "sample" && !was.starts_with("samples:") {
            continue;
        }
        let kinds = if part == "sample" { crate::flip::kinds_like(was) } else { Vec::new() };
        if let Some(s) = pick_from(items, spec, part, &kinds, used, &mut r) {
            // one from another kind of music has to be wanted more
            let genre = spec.roll.as_ref().map(|r| r.genre.as_str()).unwrap_or("");
            let far = id_in(&s).and_then(|id| items.iter().find(|i| i.id() == id)).is_some_and(|i| suits(&i.tags, wants(spec.style, genre)) < 4.0);
            // clear cases are clear; only a close call is left to chance
            let odds = (lean - if far { 0.15 } else { 0.0 } - 0.25) * 200.0;
            if !sure && !r.chance(odds.clamp(0.0, 100.0) as usize) {
                continue;
            }
            spec.roll.as_mut().unwrap().sounds.insert(part.into(), format!("mine:{s}"));
        }
    }
}

/// Another of the artist's samples for a part that has one.
pub fn another(spec: &Spec, part: &str, was: &str) -> Option<String> {
    another_like(spec, part, was, &['v', 'k', 's'])
}

pub fn another_like(spec: &Spec, part: &str, was: &str, voices: &[char]) -> Option<String> {
    let mut r = Rand(crate::theory::fresh());
    pick(spec, part, voices, &[was.to_string()], &mut r).map(|s| format!("mine:{s}"))
}

/// A sample asked for by name ("my night break"): the part it plays and its sound.
pub fn called(words: &str) -> Option<(Option<&'static str>, String)> {
    let items = samples::known();
    let i = *samples::find(&items, words).first()?;
    let part = match i.kind.as_str() {
        "drumloop" => "break",
        "bass" => "bass",
        "loop" | "vocal" | "toploop" | "pad" => "sample",
        "stab" | "keys" if i.pitch.is_some() => "lead",
        "stab" | "keys" => "chords",
        _ => return None,
    };
    let bpm = i.bpm().unwrap_or(0.0);
    Some((Some(part), if part == "break" { format!("mine:{} at {bpm:.0} {}", tidy(i.name()), i.id()) } else { format!("mine:{}", label(i)) }))
}

/// "use my samples", "my breaks instead", "another kit", "back to stock sounds": what changed.
pub fn direct(sess: &mut Session, request: &str) -> Vec<String> {
    let t = norm(request);
    let theirs = |sess: &Session, p: &str| sess.sounds.get(p).or(sess.spec.roll.as_ref().and_then(|r| r.sounds.get(p))).cloned().unwrap_or_default();
    // the words have to be about whose sounds, not about how they are ("make my drums louder")
    let ask = has(&t, &["use", "with", "from", "play", "put", "add", "switch", "try", "swap", "another", "different", "new", "instead", "other", "more"]) && !has(&t, &["louder", "quieter", "reverb", "darker", "brighter"]);
    if has(&t, OFF) && !t.contains(" no samples ") {
        let mut did = Vec::new();
        // "stock sounds on the drums": only those
        let named = crate::producer::parts_in(&OFF.iter().fold(t.clone(), |t, w| t.replace(w, " ")));
        for p in PARTS.iter().copied().filter(|p| named.is_empty() || named.contains(p)) {
            if theirs(sess, p).starts_with("mine:") {
                sess.sounds.remove(p);
                if let Some(r) = sess.spec.roll.as_mut() {
                    r.sounds.remove(p);
                    if p == "sample" {
                        r.sounds.insert(p.into(), crate::flip::stock(&mut Rand(crate::theory::fresh())));
                    }
                }
                did.push(format!("Live's own sound on the {p}"));
            }
        }
        return did;
    }
    let mut parts = if ask { parts_named(&t) } else { Vec::new() };
    if ask && has(&t, ON) && parts.is_empty() {
        parts = vec!["drums"];
        parts.extend(sess.spec.breaks.then_some("break"));
        parts.extend(crate::flip::sample(&sess.spec).map(|_| "sample"));
        parts.push("bass");
    }
    // "another kit", when the one playing is theirs
    if parts.is_empty() && has(&t, &["another", "different", "new", "other"]) {
        for (p, w) in [("drums", &["kit", "drums", "drum kit"][..]), ("break", &["break", "breakbeat"][..])] {
            if w.iter().any(|w| ["another", "different", "a new", "other"].iter().any(|a| t.contains(&format!(" {a} {w} ")))) && theirs(sess, p).starts_with("mine:") {
                parts.push(p);
            }
        }
    }
    let mut r = Rand(crate::theory::fresh());
    let mut did = Vec::new();
    for p in parts {
        let was = theirs(sess, p);
        match pick(&sess.spec, p, &['v', 'k', 's'], &[was], &mut r) {
            Some(s) => {
                did.push(format!("your {} on the {p}", plain(&s)));
                sess.spec.breaks |= p == "break";
                sess.muted.remove(p);
                sess.sounds.remove(p);
                match sess.spec.roll.as_mut() {
                    Some(r) => drop(r.sounds.insert(p.into(), format!("mine:{s}"))),
                    None => drop(sess.sounds.insert(p.into(), format!("mine:{s}"))),
                }
            }
            None => did.push(format!("nothing in your samples fits the {p} here")),
        }
    }
    did
}

/// "your own samples: Kit Funk (drums), Night Break at 172 (break)".
pub fn says(spec: &Spec) -> Option<String> {
    let r = spec.roll.as_ref()?;
    let v: Vec<String> = PARTS.iter().filter(|p| **p != "break" || spec.breaks).filter_map(|p| Some(format!("{} ({p})", plain(r.sounds.get(*p)?.strip_prefix("mine:")?)))).collect();
    (!v.is_empty()).then(|| format!("your own samples: {}", v.join(", ")))
}

// ---- preparing a copy --------------------------------------------------------------------------

type Stereo = Vec<[f32; 2]>;

fn read(i: &Item) -> anyhow::Result<(Stereo, f32)> {
    let p = i.file();
    let both = || -> anyhow::Result<(Stereo, f32)> {
        let mut w = hound::WavReader::open(&p)?;
        let s = w.spec();
        let v: Vec<f32> = match s.sample_format {
            hound::SampleFormat::Float => w.samples::<f32>().collect::<Result<_, _>>()?,
            hound::SampleFormat::Int => w.samples::<i32>().map(|v| v.map(|v| v as f32 / (1i64 << (s.bits_per_sample - 1)) as f32)).collect::<Result<_, _>>()?,
        };
        let n = s.channels as usize;
        Ok((v.chunks_exact(n).map(|c| [c[0], c[1.min(n - 1)]]).collect(), s.sample_rate as f32))
    };
    both().or_else(|_| crate::breaks::read_audio(&p).map(|(x, sr)| (x.into_iter().map(|v| [v, v]).collect(), sr)))
}

/// Play it `by` times as fast (a record's way: the pitch goes along).
fn turn(x: &[[f32; 2]], by: f32) -> Stereo {
    if (by - 1.0).abs() < 1e-5 {
        return x.to_vec();
    }
    let at = |i: isize, c: usize| x[i.clamp(0, x.len() as isize - 1) as usize][c];
    (0..(x.len() as f64 / by as f64) as usize).map(|n| {
        let t = n as f64 * by as f64;
        let (i, f) = (t as isize, t.fract() as f32);
        [0, 1].map(|c| {
            let (a, b, d, e) = (at(i - 1, c), at(i, c), at(i + 1, c), at(i + 2, c));
            b + 0.5 * f * (d - a + f * (2.0 * a - 5.0 * b + 4.0 * d - e + f * (3.0 * (b - d) + e - a)))
        })
    }).collect()
}

/// The loudest 5 ms, as a level.
fn loudest(x: &[[f32; 2]]) -> f32 {
    x.chunks(220).map(|c| (c.iter().map(|s| (s[0] * s[0] + s[1] * s[1]) / 2.0).sum::<f32>() / c.len() as f32).sqrt()).fold(1e-6, f32::max)
}

/// How loud it is to the ear: its loudest 50 ms, without the lows we hardly hear.
fn heard(x: &[[f32; 2]]) -> f32 {
    let k = (-std::f32::consts::TAU * 700.0 / SR).exp();
    let (mut low, mut v) = (0.0f32, Vec::with_capacity(x.len()));
    for s in x {
        let m = (s[0] + s[1]) / 2.0;
        low = m + (low - m) * k;
        v.push((m - low) * (m - low));
    }
    v.chunks((SR * 0.05) as usize).map(|c| (c.iter().sum::<f32>() / (SR * 0.05)).sqrt()).fold(1e-6, f32::max)
}

fn peak(x: &[[f32; 2]]) -> f32 {
    x.iter().fold(1e-6, |m, s| m.max(s[0].abs()).max(s[1].abs()))
}

/// From where it starts sounding, at 44.1 kHz.
fn hit(i: &Item, most: f32) -> anyhow::Result<Stereo> {
    let (x, sr) = read(i)?;
    let floor = peak(&x) * 0.01;
    let from = x.iter().position(|s| s[0].abs().max(s[1].abs()) > floor).unwrap_or(0).saturating_sub(20);
    let to = (from + (most * sr) as usize + 8).min(x.len());
    let mut v = turn(&x[from..to], sr / SR);
    v.truncate((most * SR) as usize);
    // no click where it's cut
    let (n, fade) = (v.len(), ((0.01 * SR) as usize).max((most * SR * 0.1) as usize));
    let cut = to < x.len();
    let fade = if cut { fade } else { 200 }.min(n);
    v[n - fade..].iter_mut().enumerate().for_each(|(k, s)| { let g = 1.0 - k as f32 / fade as f32; *s = [s[0] * g, s[1] * g] });
    Ok(v)
}

fn write(p: &std::path::Path, x: &[[f32; 2]]) -> anyhow::Result<()> {
    let gain = 0.9 / peak(x);
    let tmp = p.with_extension("part");
    let mut w = hound::WavWriter::create(&tmp, hound::WavSpec { channels: 2, sample_rate: SR as u32, bits_per_sample: 16, sample_format: hound::SampleFormat::Int })?;
    for s in x {
        for v in s {
            w.write_sample((v * gain * 32767.0) as i16)?;
        }
    }
    w.finalize()?;
    // Live's browser never sees half a file
    Ok(std::fs::rename(tmp, p)?)
}

/// Where Live's browser finds them.
fn shelf() -> anyhow::Result<PathBuf> {
    if let Some(p) = std::env::var_os("LOOKOUT_USER_LIBRARY") {
        return Ok(PathBuf::from(p).join("Samples").join("Lookout"));
    }
    let home = |v: &str| std::env::var_os(v).map(PathBuf::from);
    [home("USERPROFILE").map(|h| h.join("Documents/Ableton/User Library")), home("OneDrive").map(|h| h.join("Documents/Ableton/User Library")), home("HOME").map(|h| h.join("Music/Ableton/User Library"))].into_iter().flatten().find(|p| p.is_dir()).map(|p| p.join("Samples").join("Lookout")).ok_or_else(|| anyhow::anyhow!("can't find Live's User Library (set LOOKOUT_USER_LIBRARY to it)"))
}

/// The copy Live loads for a label, made if it isn't there yet.
pub fn stage(name: &str) -> anyhow::Result<PathBuf> {
    let dir = shelf()?;
    let p = dir.join(format!("{name}.wav"));
    if !p.is_file() {
        std::fs::create_dir_all(&dir)?;
        write(&p, &bake(&samples::known(), name)?)?;
    }
    Ok(p)
}

fn bake(items: &[Item], name: &str) -> anyhow::Result<Stereo> {
    let id = id_in(name).ok_or_else(|| anyhow::anyhow!("{name} isn't one of your samples"))?;
    if name.starts_with("Kit ") {
        let hits = kit(items, id).ok_or_else(|| anyhow::anyhow!("the samples of {} aren't there any more", plain(name)))?;
        let mut out: Stereo = Vec::new();
        for (n, ((_, secs, db), i)) in PADS.iter().zip(hits).enumerate() {
            // a hair short, so the next hit's attack is its own
            let mut x = i.and_then(|i| hit(i, secs - 0.01).ok()).unwrap_or_default();
            // as loud as its place in the kit, short of clipping against the others
            let gain = (10f32.powf(db / 20.0) * 0.4 / loudest(&x)).min(10f32.powf(db / 20.0) * 1.4 / peak(&x));
            // and no louder to the ear than the kit can carry: a bright one that rings would
            // drown the kick, which is mostly felt
            let gain = if n == 0 { gain } else { gain.min(10f32.powf((db - 19.0) / 20.0) / heard(&x)) };
            x.iter_mut().for_each(|s| *s = [s[0] * gain, s[1] * gain]);
            x.resize((secs * SR) as usize, [0.0; 2]);
            out.extend(x);
        }
        return Ok(out);
    }
    let i = items.iter().find(|i| i.id() == id).ok_or_else(|| anyhow::anyhow!("{} isn't in your samples any more", plain(name)))?;
    if let (Some(bpm), Some(beats)) = (tempo_in(name), i.beats) {
        // sixteen beats at most: Simpler has 92 keys for slices
        let (x, _) = read(i)?;
        let beats = beats * near(i.secs_bpm(beats), bpm) / i.secs_bpm(beats);
        let keep = beats.min(16.0);
        let part = &x[..((x.len() as f32 * keep / beats) as usize).min(x.len())];
        let mut v = turn(part, part.len() as f32 / (keep * 60.0 / bpm * SR));
        v.resize((keep * 60.0 / bpm * SR).round() as usize, [0.0; 2]);
        return Ok(v);
    }
    hit(i, 40.0)
}

impl Item {
    fn secs_bpm(&self, beats: f32) -> f32 {
        beats * 60.0 / self.secs
    }
}

/// "Night Break at 172 x…": the tempo it was turned to.
fn tempo_in(name: &str) -> Option<f32> {
    let (_, r) = name.rsplit_once(" at ")?;
    r.split_whitespace().next()?.parse().ok()
}

/// The name for a break at this tempo ("Night Break at 160 x…" in a song at 168).
pub fn at_tempo(name: &str, bpm: f32) -> String {
    match (tempo_in(name), name.rsplit_once(" at "), id_in(name)) {
        (Some(_), Some((n, _)), Some(id)) => format!("{n} at {bpm:.0} {id}"),
        _ => name.to_string(),
    }
}

/// A break's copy and where its 16ths start; None for anything else.
pub fn cuts(name: &str) -> Option<(PathBuf, Vec<usize>)> {
    id_in(name)?;
    let bpm = tempo_in(name)?;
    let p = stage(name).ok()?;
    let frames = hound::WavReader::open(&p).ok()?.duration() as f32;
    let step = 15.0 / bpm * SR;
    Some((p, (0..(frames / step).round() as usize).map(|n| (n as f32 * step) as usize).collect()))
}

/// Set up the Simpler that just loaded one: how it plays, its tuning, its cuts. Unwarped, so
/// Live doesn't guess a tempo and stretch it.
pub fn ready(d: &Daw, track: usize, part: &str, name: &str) -> anyhow::Result<()> {
    let at = crate::producer::devices(d, track).iter().position(|x| x == name).ok_or_else(|| anyhow::anyhow!("Live didn't load {}", plain(name)))?;
    let items = samples::known();
    let item = id_in(name).and_then(|id| items.iter().find(|i| i.id() == id));
    let (mode, cents, starts) = if name.starts_with("Kit ") {
        (2, 0.0, pad_starts())
    } else if let Some((_, starts)) = cuts(name) {
        (2, 0.0, starts)
    } else if part == "sample" {
        return Ok(()); // the flip cuts it
    } else {
        (0, item.map(tuning).unwrap_or(0.0), Vec::new())
    };
    // a new Simpler is 12 dB down. Loops are balanced for that; single hits come up to full
    let volume = if mode == 2 && !name.starts_with("Kit ") { -12.0 } else { 0.0 };
    let n = own(d, track, at, mode, cents, volume, &starts)?.len();
    anyhow::ensure!(n == starts.len() || mode != 2, "Live cut {} in {n} pieces, not {}", plain(name), starts.len());
    Ok(())
}

/// How far key 60 is from middle C with this sample, in cents.
fn tuning(i: &Item) -> f32 {
    match (i.pitch.filter(|_| i.triad <= 0.7 || i.kind == "bass"), i.key) {
        (Some(p), _) => (60.0 - p) * 100.0,
        (None, Some((k, _))) => if k > 6 { (12 - k) as f32 * 100.0 } else { k as f32 * -100.0 },
        _ => 0.0,
    }
}

/// `/live/simpler/own`: unwarped, in this mode, tuned, this loud (dB), cut here. Returns where the slices are.
pub fn own(d: &Daw, track: usize, device: usize, mode: i32, cents: f32, volume: f32, starts: &[usize]) -> anyhow::Result<Vec<usize>> {
    let semis = (cents / 100.0).round();
    let mut a = vec![Arg::Int(track as i32), Arg::Int(device as i32), Arg::Int(mode), Arg::Float(semis), Arg::Float(cents - semis * 100.0), Arg::Float(volume)];
    // the first slice is always there
    a.extend(starts.iter().skip(1).map(|s| Arg::Int(*s as i32)));
    let v = d.query_for("/live/simpler/own", &a, Duration::from_secs(8)).map_err(|e| anyhow::anyhow!("{e} (is AbletonOSC's Lookout addition up to date?)"))?;
    Ok(v.iter().skip(1).filter_map(|x| x.as_i32()).map(|x| x.max(0) as usize).collect())
}

/// Load one on a track. Live's browser takes a moment to notice a new file.
pub fn load(d: &Daw, track: usize, name: &str) -> anyhow::Result<String> {
    stage(name)?;
    let until = std::time::Instant::now() + Duration::from_secs(12);
    loop {
        match d.query_for("/live/browser/load", &[Arg::Int(track as i32), Arg::Str("user_library".into()), Arg::Str(name.into()), Arg::Int(1)], Duration::from_secs(8)) {
            Ok(_) => return Ok(name.to_string()),
            Err(e) if std::time::Instant::now() > until => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(400)),
        }
    }
}

/// How loud the copy is, for the desk.
pub fn level(name: &str) -> Option<f32> {
    id_in(name)?;
    // what a normal velocity takes off; a bass holds its loudest, so it weighs more than a hit
    let touch = if samples::known().iter().any(|i| i.kind == "bass" && Some(i.id()) == id_in(name).map(Into::into)) { 0.0 } else { 2.0 };
    let (x, sr) = crate::breaks::read_audio(&stage(name).ok()?).ok()?;
    Some(-touch + if tempo_in(name).is_none() { 20.0 * x.chunks((sr / 200.0) as usize).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).fold(1e-5, f32::max).log10() } else { crate::ears::loudness(&x, sr) })
}

/// A hit that is a whole chord plays each chord as one key, its root: the sampler's way.
pub fn one_key(notes: &[Note]) -> Vec<Note> {
    let mut v: Vec<Note> = notes.to_vec();
    v.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
    let mut out: Vec<Note> = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let n = v[i..].iter().take_while(|x| x.start - v[i].start < 0.06).count();
        let c = &v[i..i + n];
        let on = |pc: u8| c.iter().any(|x| x.pitch % 12 == pc % 12);
        // the note with the most of its own chord above it; the lowest when it's a tie
        let root = c.iter().rev().max_by_key(|x| 2 * on(x.pitch + 7) as u8 + (on(x.pitch + 3) || on(x.pitch + 4)) as u8).map(|x| x.pitch % 12).unwrap_or(0);
        out.push(Note { pitch: if root > 6 { 48 + root } else { 60 + root }, start: v[i].start, dur: c.iter().map(|x| x.dur).fold(0.0, f32::max), vel: c.iter().map(|x| x.vel).max().unwrap_or(90) });
        i += n;
    }
    out
}

#[cfg(test)]
#[path = "dig_tests.rs"]
mod tests;
