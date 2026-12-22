//! Harmony as a musician thinks of it: numerals with their extensions, progressions composed
//! from what chords do (home, away, pull) and not from a list, substitutions (secondary dominants,
//! tritone subs, borrowed chords, suspensions, ii-Vs), cadences, inversions, the scale that goes
//! with each chord, and names spelled the way the key spells them. Rules only.

use crate::producer::{self, spell, Section, Session, Spec, NAMES};
use crate::theory::{fresh, BarChord, Mode, Rand, Roll};

// ---- numerals ------------------------------------------------------------------------------

/// Extensions a numeral or a chord name can carry, as intervals (root, third, fifth, seventh, then
/// the colours). The third and fifth follow the numeral's case where they are given as 99.
const KINDS: &[(&str, &[u8])] = &[
    ("maj7", &[0, 99, 7, 11]),
    ("maj9", &[0, 99, 7, 11, 2]),
    ("m7b5", &[0, 3, 6, 10]),
    ("7sus4", &[0, 5, 7, 10]),
    ("9sus4", &[0, 5, 7, 10, 2]),
    ("7b9", &[0, 99, 7, 10, 1]),
    ("add9", &[0, 99, 7, 2]),
    ("sus2", &[0, 2, 7]),
    ("sus4", &[0, 5, 7]),
    ("sus", &[0, 5, 7]),
    ("dim7", &[0, 3, 6, 9]),
    ("dim", &[0, 3, 6]),
    ("°7", &[0, 3, 6, 9]),
    ("°", &[0, 3, 6]),
    ("ø7", &[0, 3, 6, 10]),
    ("ø", &[0, 3, 6, 10]),
    ("aug", &[0, 4, 8]),
    ("+", &[0, 4, 8]),
    ("69", &[0, 99, 7, 9, 2]),
    ("m7", &[0, 3, 7, 10]),
    ("m9", &[0, 3, 7, 10, 2]),
    ("m", &[0, 3, 7]),
    ("5", &[0, 7]),
    ("6", &[0, 99, 7, 9]),
    ("7", &[0, 99, 7, 10]),
    ("9", &[0, 99, 7, 10, 2]),
    ("11", &[0, 99, 7, 10, 2, 5]),
    ("13", &[0, 99, 7, 10, 2, 9]),
];

const DEGREES: [&str; 7] = ["i", "ii", "iii", "iv", "v", "vi", "vii"];
const NATURAL: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

/// A numeral taken apart: its step of the scale (0..7), semitones above the tonic, upper case, and
/// its extension ("7", "sus4"; empty = none written).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Num<'a> {
    pub deg: usize,
    pub semis: u8,
    pub upper: bool,
    pub kind: &'a str,
}

pub fn read(n: &str) -> Option<Num<'_>> {
    if let Some((of, target)) = n.split_once('/') {
        let (t, o) = (read(target)?, read(of)?);
        return Some(Num { deg: (t.deg + o.deg) % 7, semis: (t.semis + o.semis) % 12, ..o });
    }
    let (acc, rest) = if let Some(r) = n.strip_prefix(['b', '♭']) {
        (11, r)
    } else if let Some(r) = n.strip_prefix('#') {
        (1, r)
    } else {
        (0, n)
    };
    let len = rest.bytes().take_while(|c| b"ivIV".contains(c)).count();
    let (core, kind) = rest.split_at(len);
    let deg = DEGREES.iter().position(|d| *d == core.to_lowercase())?;
    let upper = core.bytes().all(|c| c.is_ascii_uppercase());
    if !upper && !core.bytes().all(|c| c.is_ascii_lowercase()) || !kind.is_empty() && !KINDS.iter().any(|k| k.0 == kind) {
        return None;
    }
    Some(Num { deg, semis: (NATURAL[deg] + acc) % 12, upper, kind })
}

fn written(kind: &str, upper: bool) -> Option<Vec<u8>> {
    let v = KINDS.iter().find(|k| k.0 == kind)?.1;
    Some(v.iter().map(|x| if *x == 99 { if upper { 4 } else { 3 } } else { *x }).collect())
}

/// Is this numeral a dominant: does it want to fall a fifth (or, as a tritone sub, a semitone)?
fn dominant(n: &str, x: &Num) -> bool {
    x.upper && (n.contains('/') || x.semis == 7)
}

/// The notes of a numeral, root first, in the order third, fifth, seventh, colours. `level` 0
/// plays triads, 1 sevenths, 2 ninths, 3 elevenths and thirteenths, each only where the scale has room
/// for it: a phrygian home chord gets no ninth, a dominant on its way to a minor chord a flat one.
pub fn notes(n: &str, root: u8, mode: Mode, level: u8, fifths: bool) -> Vec<u8> {
    let x = read(n).unwrap_or(Num { deg: 0, semis: 0, upper: !mode.minor(), kind: "" });
    let r = root + x.semis;
    if fifths {
        return vec![r % 12, (r + 7) % 12];
    }
    let out = |v: Vec<u8>| v.iter().map(|i| (r + i) % 12).collect::<Vec<u8>>();
    if let Some(v) = written(x.kind, x.upper) {
        // a written triad ("ii°") still takes its seventh when the others have one
        // (the leading note's is the fully diminished one, B D F A flat in C minor)
        let full = mode.scale().contains(&((x.semis + 9) % 12)) && !mode.scale().contains(&((x.semis + 10) % 12));
        return out(if x.kind == "°" && level > 0 { vec![0, 3, 6, if full { 9 } else { 10 }] } else { v });
    }
    let third = if x.upper { 4 } else { 3 };
    let mut v = vec![0, third, 7];
    if level == 0 {
        return out(v);
    }
    let scale = mode.scale();
    let has = |i: u8| scale.contains(&((x.semis + i) % 12));
    let pulls = dominant(n, &x);
    // the flat seven borrowed into a major key walks up into home: a dominant too
    let backdoor = x.semis == 10 && scale.contains(&11);
    v.push(if x.upper && !pulls && !backdoor && has(11) { 11 } else { 10 });
    if level == 1 {
        return out(v);
    }
    let to_minor = match n.split_once('/') {
        Some((_, t)) => read(t).is_some_and(|t| !t.upper),
        None => mode.minor(),
    };
    if pulls && to_minor {
        v.push(1);
    } else if pulls || has(2) || !has(0) {
        v.push(2);
        if level >= 3 {
            match (x.upper, pulls) {
                (true, true) => v.push(9),
                (false, _) if has(5) => v.push(5),
                _ => {}
            }
        }
    }
    out(v)
}

/// How rich a take's chords are.
pub fn level(r: &Roll) -> u8 {
    r.color.max(r.sevenths as u8)
}

/// The notes the hands play: at most four over a bass, which has the root already. Alone, the
/// root stays and the fifth goes; it says the least.
pub fn hand(pcs: &[u8], alone: bool) -> Vec<u8> {
    let mut v = pcs.to_vec();
    if v.len() <= 4 {
        return v;
    }
    let most = if alone { 5 } else { 4 };
    if !alone {
        v.remove(0);
    }
    if v.len() > most || alone {
        v.retain(|p| (p + 12 - pcs[0]) % 12 != 7);
    }
    v.truncate(most);
    v
}

/// The scale to play over a chord: the mode, with each step the chord bends bent too. (Over G7 in
/// C minor the B flat becomes a B; the plain scale would rub against the chord.) Steps stay in
/// place, so a line counted in steps still works.
pub fn over(scale: [u8; 7], root: u8, pcs: &[u8]) -> [i32; 7] {
    let mut s = scale.map(|x| x as i32);
    let rel = |p: u8| ((p + 12 - root % 12) % 12) as i32;
    let tones: Vec<i32> = pcs.iter().map(|p| rel(*p)).collect();
    for (p, t) in pcs.iter().zip(&tones) {
        if s.iter().any(|x| x.rem_euclid(12) == *t) {
            continue;
        }
        // flat colours come down from the step above, raised ones up from the step below
        let from = match (p + 12 - pcs[0]) % 12 {
            2 | 4 | 7 | 9 | 11 => [-1, 1],
            _ => [1, -1],
        };
        for d in from {
            if let Some(i) = s.iter().position(|x| (x - t - d).rem_euclid(12) == 0 && !tones.contains(&x.rem_euclid(12))) {
                s[i] -= d;
                break;
            }
        }
    }
    s
}

// ---- composing a progression ---------------------------------------------------------------

/// Four or eight chords made from what chords do. Major and minor go home, away, pull and home
/// again in one of the orders that work; the modes circle home by way of the chord that makes them
/// that mode, and leave out the strong fifth that would turn them back into major or minor.
pub fn compose(mode: Mode, r: &mut Rand) -> String {
    let home = mode.home();
    let pick = |r: &mut Rand, from: &[&'static str], not: &str| loop {
        let c = r.pick(from);
        if c != not {
            break c;
        }
    };
    let (t, s, d): (&[&str], &[&str], &[&str]) = match mode {
        Mode::Ionian => (&["I", "I", "vi", "iii"], &["IV", "ii", "IV", "ii", "iv"], &["V", "V", "V", "bVII"]),
        Mode::Aeolian => (&["i", "i", "bVI", "bIII"], &["iv", "iv", "bVI", "ii°"], &["bVII", "bVII", "V", "v"]),
        Mode::HarmonicMinor => (&["i", "i", "bVI"], &["iv", "bVI", "ii°", "bII"], &["V", "V", "vii°"]),
        Mode::MelodicMinor => (&["i", "i", "bIII"], &["IV", "ii", "IV"], &["V", "V", "vii°"]),
        _ => {
            let (own, near): (&[&str], &[&str]) = match mode {
                Mode::Dorian => (&["IV", "IV", "ii"], &["bVII", "bIII", "v", "i"]),
                Mode::Mixolydian => (&["bVII", "bVII", "v"], &["IV", "ii", "vi", "I"]),
                Mode::Lydian => (&["II", "II", "vii"], &["vi", "iii", "V", "I"]),
                Mode::Phrygian => (&["bII", "bII", "bvii"], &["bIII", "bVI", "iv", "i"]),
                _ => (&["bII", "bII", "bvii"], &["iv", "bVI", "I"]),
            };
            // the mode's own chord second or last, where it is heard most
            let mut v = vec![home; 4];
            let at = r.pick(&[1usize, 1, 3]);
            v[at] = r.pick(own);
            for i in 1..4 {
                if i != at {
                    let not = v[i - 1];
                    v[i] = pick(r, near, not);
                    if i + 1 == at && v[i] == v[at] {
                        v[i] = home;
                    }
                }
            }
            return v.join(" ");
        }
    };
    let phrase = |r: &mut Rand, shape: &str| {
        let mut v: Vec<&'static str> = Vec::new();
        for (i, f) in shape.chars().enumerate() {
            let not = v.last().copied().unwrap_or("");
            let c = match f {
                'H' => home,
                'T' => pick(r, t, not),
                'S' => pick(r, s, not),
                _ => pick(r, d, not),
            };
            debug_assert!(i < 8);
            v.push(c);
        }
        v
    };
    let mut v = if r.chance(20) {
        // a question that stops on the pull, and an answer that gets home
        let mut a = phrase(r, "HSTD");
        let shape = r.pick(&["TSDH", "TTDH", "SSDH"]);
        a.extend(phrase(r, shape));
        a
    } else {
        let shape = r.pick(&["HTSD", "HTSD", "HSTD", "HSDT", "SDHT", "TSHD", "HDTS", "HDTS", "SDTH", "HTDS"]);
        phrase(r, shape)
    };
    // home twice running at the seam of the shapes reads as a stall
    for i in 1..v.len() {
        if v[i] == v[i - 1] {
            v[i] = s[0];
        }
    }
    v.join(" ")
}

// ---- substitutions -------------------------------------------------------------------------

/// A substitution a take can carry. It works on every section's chords, so it's the song's habit.
pub struct Move {
    pub name: &'static str,
    pub says: &'static str,
    words: &'static [&'static str],
}

pub const MOVES: &[Move] = &[
    Move { name: "secondary", says: "a secondary dominant: a chord from outside the key that pulls into the next one", words: &["secondary dominant", "secondary dominants", "applied dominant", "applied chord", "five of five", "v of v"] },
    Move { name: "tritone", says: "a tritone sub: the pulling chord swapped for the one a semitone above its target", words: &["tritone sub", "tritone subs", "tritone substitution", "tritone substitutions", "sub five", "flat two seven"] },
    Move { name: "borrowed", says: "a borrowed chord from the parallel key", words: &["borrowed chord", "borrowed chords", "modal interchange", "modal mixture", "mode mixture", "minor four", "borrow a chord", "parallel minor", "bittersweet chord"] },
    Move { name: "sus", says: "a suspended chord that holds its breath before it resolves", words: &["sus chord", "sus chords", "suspended chord", "suspended chords", "sus4", "sus2"] },
    Move { name: "twofive", says: "a ii-V turning the progression back to its start", words: &["two five", "2 5 1", "ii v i", "ii v", "turnaround", "turn around at the end"] },
];

/// Apply one move, or None where it has nothing to work on.
fn apply(v: &[String], name: &str, mode: Mode) -> Option<Vec<String>> {
    let n = v.len();
    let mut out = v.to_vec();
    let at = |i: usize| read(&v[i % n]);
    let home = |i: usize| at(i).is_some_and(|x| x.semis == 0);
    match name {
        "secondary" => {
            // the chord before a target gives way to the target's own dominant: never the first
            // chord, never one that already falls into it, and it must bring a note from outside
            let i = (1..n).find(|&i| {
                let Some(t) = at(i + 1).filter(|t| t.semis != 0 && !v[(i + 1) % n].contains('°') && !v[(i + 1) % n].contains('/')) else { return false };
                let lead = (t.semis + 11) % 12;
                !home(i) && !v[i].contains('/') && at(i).is_some_and(|x| x.semis != (t.semis + 7) % 12 || !x.upper) && !mode.scale().contains(&lead)
            })?;
            let target: &str = &v[(i + 1) % n];
            let t = read(target)?;
            out[i] = format!("V/{}", &target[..target.len() - t.kind.len()]);
        }
        "tritone" => {
            // a chord falling a fifth into the next is swapped for the one a semitone above it
            let i = (1..n).find(|&i| at(i).zip(at(i + 1)).is_some_and(|(x, t)| x.upper && x.kind.is_empty() && x.semis == (t.semis + 7) % 12)).or_else(|| (home(0) && n > 1 && !home(n - 1)).then_some(n - 1))?;
            let target: &str = &v[(i + 1) % n];
            let t = read(target)?;
            out[i] = if t.semis == 0 { "bII7".into() } else if target.contains('/') { return None } else { format!("bII7/{}", &target[..target.len() - t.kind.len()]) };
        }
        "borrowed" => {
            let swaps: &[(&str, &str)] = if mode.minor() { &[("iv", "IV"), ("v", "V"), ("ii°", "bII"), ("bVII", "V"), ("IV", "iv"), ("bIII", "III")] } else { &[("IV", "iv"), ("ii", "ii°"), ("vi", "bVI"), ("V", "bVII"), ("iii", "bIII")] };
            // the last one it fits: a colour late in the round is heard as a turn, not a mistake
            let (i, to) = swaps.iter().find_map(|(a, b)| (1..n).rev().find(|i| v[*i] == *a).map(|i| (i, *b)))?;
            out[i] = to.into();
        }
        "sus" => {
            let i = (0..n).rev().find(|i| at(*i).is_some_and(|x| x.semis == 7 && x.upper && x.kind.is_empty())).map(|i| (i, "7sus4")).or_else(|| (1..n).rev().find(|i| at(*i).is_some_and(|x| x.upper && x.kind.is_empty() && !v[*i].contains('/'))).map(|i| (i, "sus2")))?;
            if v[i.0].contains('/') {
                return None;
            }
            out[i.0] = format!("{}{}", v[i.0], i.1);
        }
        "twofive" => {
            if n < 4 || !home(0) {
                return None;
            }
            out[n - 2] = if mode.minor() { "ii°" } else { "ii" }.into();
            out[n - 1] = "V".into();
        }
        _ => return None,
    }
    (out != v).then_some(out)
}

/// A take's chords as numerals, its substitutions made.
pub fn numerals(r: &Roll) -> Vec<String> {
    let mut v: Vec<String> = r.prog.split_whitespace().map(String::from).collect();
    for m in &r.moves {
        if let Some(x) = apply(&v, m, r.mode) {
            v = x;
        }
    }
    v
}

/// The progression was given in words: it stays as it is in every section.
pub const GIVEN: &str = "given";

pub fn given(r: &Roll) -> bool {
    r.moves.iter().any(|m| m == GIVEN)
}

/// Roll the substitutions, the way it closes, the inversions and the melody's leaning notes, on
/// dice of their own so the rest of the take stays as rolled.
pub fn colour(spec: &mut Spec, text: &str, genre: Option<&str>) {
    let t = plain(text);
    let mut d = Rand(spec.seed ^ 0x6861_726d_6f6e_79);
    let fifths = spec.style.fifths();
    let Some(r) = spec.roll.as_mut() else { return };
    let g = genre.unwrap_or("");
    let jazz = ["jazz", "bossa", "gospel", "r&b", "city pop", "liquid", "chillhop"].iter().any(|w| g.contains(w));
    let vamp = r.prog.split(' ').collect::<std::collections::BTreeSet<_>>().len() <= 2;
    r.color = match (r.sevenths, jazz) {
        (true, true) => d.pick(&[2, 2, 3]),
        (true, false) => d.pick(&[1, 1, 2]),
        _ => 0,
    };
    if has(&t, RICH) || has(&t, &["jazzy", "lush chords", "rich chords", "rich harmony", "lush harmony"]) {
        r.color = (level(r) + 1).clamp(2, 3);
    }
    if has(&t, PLAIN) {
        (r.color, r.sevenths) = (0, false);
    }
    let rich = level(r) > 0;
    if !given(r) && !r.prog.is_empty() {
        let asked: Vec<&str> = MOVES.iter().filter(|m| has(&t, m.words)).map(|m| m.name).collect();
        for m in &asked {
            // asked for: if this progression has no place for it, one that has
            for _ in 0..60 {
                if add_move(r, m) || r.moves.iter().any(|x| x == m) {
                    break;
                }
                r.prog = compose(r.mode, &mut d);
                r.moves.clear();
            }
        }
        if asked.is_empty() && !vamp && !fifths && d.chance(if rich { 50 } else { 18 }) {
            let pool: &[&str] = if jazz { &["secondary", "tritone", "borrowed", "twofive"] } else if rich { &["secondary", "borrowed", "sus", "secondary"] } else { &["borrowed", "sus", "secondary"] };
            // a mode keeps its own colour: only a suspension leaves that alone
            let modal = !matches!(r.mode, Mode::Ionian | Mode::Aeolian | Mode::HarmonicMinor | Mode::MelodicMinor);
            let m = if modal { "sus" } else { d.pick(pool) };
            add_move(r, m);
        }
    }
    r.close = if fifths || vamp { 0 } else if jazz { d.pick(&[2, 2, 4, 5]) } else if rich { d.pick(&[0, 1, 2, 3, 5]) } else { d.pick(&[0, 0, 1, 3, 5]) };
    if let Some(c) = CLOSES.iter().position(|c| has(&t, c.1)) {
        r.close = c as u8;
    }
    r.slash = !fifths && !vamp && r.bass != 1 && d.chance(if jazz || matches!(spec.style, producer::Style::Pop | producer::Style::Lofi | producer::Style::Synthwave) { 50 } else { 15 }) || has(&t, SLASH);
    r.lean = d.chance(45) || has(&t, LEAN);
}

fn add_move(r: &mut Roll, m: &str) -> bool {
    if r.moves.iter().any(|x| x == m) || apply(&numerals(r), m, r.mode).is_none() {
        return false;
    }
    r.moves.push(m.into());
    true
}

// ---- cadences ------------------------------------------------------------------------------

/// How a section gets home: (name, words).
pub const CLOSES: &[(&str, &[&str])] = &[
    ("the mode's own pull home", &["perfect cadence", "authentic cadence", "full cadence", "strong cadence"]),
    ("a plagal close, the amen: the fourth chord sinks home", &["plagal", "plagal cadence", "amen cadence", "amen ending"]),
    ("a ii-V-I close", &["two five one", "ii v i ending", "ii v i cadence", "jazz cadence", "jazz ending"]),
    ("a back-door close: two chords borrowed from the flat side walk up into home", &["backdoor", "back door", "backdoor cadence", "heroic cadence", "heroic ending", "epic cadence"]),
    ("a tritone-sub close: it slides home from a semitone above", &["tritone cadence", "tritone ending"]),
    ("a suspended close: the fourth holds over the pull, then gives way", &["sus cadence", "suspended cadence", "suspended ending"]),
    ("a deceptive close: it pulls home and lands next door", &["deceptive", "deceptive cadence", "deceptive ending", "surprise ending", "false ending"]),
];

/// The last two bars of a section as numerals: a bar is one chord, or two. `home` = it lands;
/// otherwise it stops on the pull.
pub fn cadence(mode: Mode, close: u8, home: bool) -> [Vec<&'static str>; 2] {
    let (h, pull, m) = (mode.home(), mode.pull(), mode.minor());
    let tonal = matches!(mode, Mode::Ionian | Mode::Aeolian | Mode::HarmonicMinor | Mode::MelodicMinor);
    let two = if m { "ii°" } else { "ii" };
    if !home {
        // the bar before stays as the progression has it (empty)
        return [vec![], if !tonal { vec![pull] } else { match close {
            2 => vec![two, "V"],
            3 => vec![if m { "bVI" } else { "IV" }, "V"],
            5 => vec!["V7sus4", "V"],
            _ => vec![pull],
        } }];
    }
    let to = match (close, tonal) {
        (1, true) => vec![if m { "iv" } else { "IV" }],
        (1, false) if mode == Mode::Dorian || mode == Mode::Mixolydian => vec!["IV"],
        (2, true) => vec![two, "V"],
        (3, true) => vec![if m { "bVI" } else { "iv" }, "bVII"],
        (4, true) => vec!["bII7"],
        (5, true) => vec!["V7sus4", "V"],
        _ => vec![pull],
    };
    [to, vec![if close == 6 { if m { "bVI" } else { "vi" } } else { h }]]
}

/// Smooth the bass: a chord between two others gives it its third instead of its root where that
/// makes the line move by step (C, G/B, Am).
pub fn invert(bars: &mut [BarChord], from: usize, to: usize) {
    let step = |a: u8, b: u8| matches!((a + 12 - b) % 12, 1 | 2 | 10 | 11);
    for i in from.max(1)..to.min(bars.len().saturating_sub(1)) {
        let (before, after) = (bars[i - 1].second.as_ref().map(|s| s[0]).unwrap_or(bars[i - 1].bass), bars[i + 1].bass);
        let c = &bars[i];
        if c.second.is_some() || c.first.len() < 3 || step(c.bass, before) && step(c.bass, after) {
            continue;
        }
        let third = c.first[1];
        if matches!((third + 12 - c.first[0]) % 12, 3 | 4) && step(third, before) && step(third, after) {
            bars[i].bass = third;
        }
    }
}

// ---- spelling ------------------------------------------------------------------------------

/// A pitch class written as the `deg`-th letter above the tonic's. None if it would take a double
/// sharp or flat.
fn letter(tonic: &str, deg: usize, pc: u8) -> Option<String> {
    const L: [char; 7] = ['C', 'D', 'E', 'F', 'G', 'A', 'B'];
    let i = L.iter().position(|c| tonic.starts_with(*c))?;
    let k = (i + deg) % 7;
    match (pc + 12 - NATURAL[k]) % 12 {
        0 => Some(L[k].to_string()),
        1 => Some(format!("{}#", L[k])),
        11 => Some(format!("{}b", L[k])),
        _ => None,
    }
}

pub fn tonic(s: &Spec) -> String {
    spell(NAMES[s.root as usize % 12], s.flat_key())
}

/// A note of the key, spelled as its step of the scale (the leading note of A minor is G sharp, the
/// flat sixth of C is A flat).
pub fn spelled(pc: u8, s: &Spec) -> String {
    const DEG: [usize; 12] = [0, 1, 1, 2, 2, 3, 3, 4, 5, 5, 6, 6];
    letter(&tonic(s), DEG[((pc + 12 - s.root % 12) % 12) as usize], pc % 12).unwrap_or_else(|| spell(NAMES[pc as usize % 12], s.flat_key()))
}

/// A chord's name and notes, spelled from its numeral: E7 in C is E G# B D.
pub fn spell_chord(n: &str, pcs: &[u8], s: &Spec) -> (String, Vec<String>) {
    let deg = read(n).map(|x| x.deg).unwrap_or(0);
    let t = tonic(s);
    let at = |p: u8| {
        let up = match (p + 12 - pcs[0]) % 12 {
            0 => 0,
            1 | 2 => 1,
            3 | 4 => 2,
            5 => 3,
            6 | 7 | 8 => 4,
            9 => 5,
            _ => 6,
        };
        letter(&t, (deg + up) % 7, p).unwrap_or_else(|| spell(NAMES[p as usize % 12], s.flat_key()))
    };
    let all: Vec<String> = pcs.iter().map(|p| at(*p)).collect();
    // nobody wants to read Fb7: outside the key the plain name wins
    let odd = ["Fb", "Cb", "E#", "B#"].contains(&all[0].as_str()) && !s.scale().contains(&((pcs[0] + 12 - s.root % 12) % 12));
    if odd {
        let sharp = all[0].ends_with('#');
        let plain: Vec<String> = pcs.iter().map(|p| spell(NAMES[*p as usize % 12], !sharp)).collect();
        return (format!("{}{}", plain[0], suffix(pcs)), plain);
    }
    (format!("{}{}", all[0], suffix(pcs)), all)
}

/// What comes after the root in a chord's name.
pub fn suffix(pcs: &[u8]) -> String {
    let has = |i: u8| pcs.iter().any(|p| (p + 12 - pcs[0]) % 12 == i);
    if pcs.len() == 2 && has(7) {
        return "5".into();
    }
    let third = if has(4) { "" } else if has(3) { "m" } else { "sus" };
    if third == "sus" {
        let s = if has(5) { "sus4" } else if has(2) { "sus2" } else { return String::new() };
        return match (has(10), has(2) && has(5)) {
            (true, true) => "9sus4".into(),
            (true, false) => format!("7{s}"),
            _ => s.into(),
        };
    }
    if third == "m" && has(6) && !has(7) {
        return if has(10) { "m7b5" } else if has(9) { "dim7" } else { "dim" }.into();
    }
    if third.is_empty() && has(8) && !has(7) && !has(10) {
        return "aug".into();
    }
    match (has(10), has(11)) {
        (true, _) if has(1) => format!("{third}7b9"),
        (true, _) => format!("{third}{}", if has(9) && has(2) { "13" } else if has(5) && has(2) { "11" } else if has(2) { "9" } else { "7" }),
        (_, true) if third == "m" => "m(maj7)".into(),
        (_, true) => if has(2) { "maj9" } else { "maj7" }.into(),
        _ if has(9) && has(2) => format!("{third}69"),
        _ if has(9) => format!("{third}6"),
        _ if has(2) => format!("{third}add9"),
        _ => third.into(),
    }
}

// ---- a progression in words ----------------------------------------------------------------

/// A chord name in a key as a numeral ("Bb7" in C = "bVII7").
fn from_name(name: &str, root: u8) -> Option<String> {
    let name = name.split('/').next()?;
    let l = NATURAL[(name.bytes().next()?.checked_sub(b'A')? as usize + 5) % 7];
    let rest = &name[1..];
    let (pc, rest) = if let Some(r) = rest.strip_prefix('#') { (l + 1, r) } else if let Some(r) = rest.strip_prefix('b') { (l + 11, r) } else { (l, rest) };
    let rest = if let Some(r) = rest.strip_prefix("min") { format!("m{r}") } else { rest.to_string() };
    let semis = (pc + 12 - root % 12) % 12;
    let (flat, deg) = [("", 0), ("b", 1), ("", 1), ("b", 2), ("", 2), ("", 3), ("#", 3), ("", 4), ("b", 5), ("", 5), ("b", 6), ("", 6)][semis as usize];
    let minor = rest.starts_with('m') && !rest.starts_with("maj") || rest.starts_with("dim");
    let kind = if minor && !["m7b5", "dim", "dim7"].contains(&rest.as_str()) { rest[1..].to_string() } else { rest };
    let d = if minor { DEGREES[deg].to_string() } else { DEGREES[deg].to_uppercase() };
    let n = format!("{flat}{d}{kind}");
    read(&n).is_some().then_some(n)
}

/// Numerals or chord names written in a row, as numerals of `spec`'s key, and the key when names
/// settle one that the words left open.
pub fn typed(text: &str, spec: &Spec, key_open: bool) -> Option<(Vec<String>, u8, bool)> {
    let (mut best, mut run): (Vec<String>, Vec<String>) = Default::default();
    for w in text.split(|c: char| c.is_whitespace() || ",-–—|>→".contains(c)).filter(|w| !w.is_empty()).chain(std::iter::once(".")) {
        let w = w.trim_matches(|c: char| "().:;\"'!?".contains(c));
        // "V/vi" is one chord, "I/V/vi/IV" is four
        let one = !w.contains('/') || read(w).is_some_and(|x| dominant(w, &x) && w.matches('/').count() == 1 && w.starts_with('V')) || ["bII7/", "ii/", "vii°/"].iter().any(|p| w.starts_with(p));
        if one && read(w).is_some() {
            run.push(w.to_string());
        } else if !one && w.split('/').all(|x| read(x).is_some()) {
            run.extend(w.split('/').map(String::from));
        } else {
            if run.len() > best.len() {
                best = std::mem::take(&mut run);
            }
            run.clear();
        }
    }
    if best.len() >= 2 {
        let says_i = best.iter().find_map(|n| read(n).filter(|x| x.semis == 0 && x.deg == 0).map(|x| !x.upper));
        let lazy = best.iter().all(|n| n.chars().all(|c| "iv".contains(c)));
        // "i v vi iv" typed without the shift key: the key's own chords
        let sloppy = lazy && (best.iter().any(|n| ["vi", "iii"].contains(&n.as_str())) || !key_open && !spec.minor);
        let minor = if key_open && !sloppy { says_i.unwrap_or(spec.minor) } else { spec.minor };
        let v: Vec<String> = best
            .iter()
            .map(|n| match read(n) {
                Some(x) if sloppy => (if minor { ["i", "ii°", "bIII", "iv", "v", "bVI", "bVII"] } else { ["I", "ii", "iii", "IV", "V", "vi", "vii°"] })[x.deg].to_string(),
                // a minor key's III, VI and VII are often written without their flats
                Some(x) if minor && x.upper && !n.starts_with(['b', '#']) && !n.contains('/') && [2, 5, 6].contains(&x.deg) => format!("b{n}"),
                _ => n.clone(),
            })
            .collect();
        return Some((v, spec.root, minor));
    }
    let names = crate::brief::chord_names(text)?;
    let (root, minor) = if key_open { producer::key_from_chords(&names) } else { (spec.root, spec.minor) };
    let v: Vec<String> = names.iter().map(|n| from_name(n, root)).collect::<Option<_>>()?;
    Some((v, root, minor))
}

/// Does the text name a key, or at least major or minor?
fn key_said(text: &str) -> bool {
    producer::key_named(text).is_some() || has(&plain(text), &["major", "minor"]) || crate::theory::mode_in(text).is_some()
}

/// Give a take the progression its words spell out. Returns how it reads, in the key.
pub fn give(spec: &mut Spec, text: &str, key_open: bool) -> Option<String> {
    let (mut v, root, minor) = typed(text, spec, key_open && !key_said(text))?;
    // three chords in four bars: the last one is held
    if v.len() == 3 {
        v.push(v[2].clone());
    }
    let r = spec.roll.as_mut()?;
    // the mode these chords live in: the one that has the most of their notes
    let fit = |m: Mode| v.iter().flat_map(|n| notes(n, 0, m, 0, false)).filter(|p| m.scale().contains(p)).count();
    if r.mode.minor() != minor || crate::theory::mode_in(text).is_none() {
        let first = if minor { Mode::Aeolian } else { Mode::Ionian };
        r.mode = Mode::ALL.into_iter().filter(|m| m.minor() == minor).fold(first, |a, b| if fit(b) > fit(a) { b } else { a });
    }
    r.prog = v.join(" ");
    r.moves = vec![GIVEN.into()];
    // names say exactly which notes ("Am" is not Am9); numerals leave the colour open
    if crate::brief::chord_names(text).is_some() {
        (r.color, r.sevenths) = (0, false);
    }
    if v.len() > 4 && r.pace != 2 {
        r.pace = 0;
    }
    (spec.root, spec.minor) = (root, minor);
    (spec.prog, spec.heard) = (None, None);
    Some(named(spec))
}

/// The take's chords by name, spelled in its key.
pub fn named(spec: &Spec) -> String {
    let Some(r) = &spec.roll else { return String::new() };
    numerals(r).iter().map(|n| spell_chord(n, &notes(n, spec.root, r.mode, level(r), spec.style.fifths()), spec).0).collect::<Vec<_>>().join(" ")
}

// ---- words ---------------------------------------------------------------------------------

const RICH: &[&str] = &["jazzier", "jazzier chords", "jazz chords", "jazzy chords", "richer chords", "richer harmony", "richer harmonies", "lusher chords", "extended chords", "more extensions", "add extensions", "ninth chords", "add ninths", "9th chords", "add 9ths", "seventh chords", "add sevenths", "7th chords", "add 7ths", "more colorful chords", "more colourful chords", "fancier chords", "more complex chords", "more sophisticated chords", "more sophisticated", "neo soul chords"];
const PLAIN: &[&str] = &["simpler chords", "simple chords", "plain chords", "plainer chords", "basic chords", "triads", "just triads", "less jazzy", "too jazzy", "no extensions", "no sevenths", "no ninths"];
const SLASH: &[&str] = &["slash chords", "inversions", "chord inversions", "inverted chords", "smoother bass line", "smoother bassline", "stepwise bass", "bass moves by step", "walk the bass down", "descending bass", "bass walks down"];
const LEAN: &[&str] = &["appoggiatura", "appoggiaturas", "suspensions", "leaning notes", "more expressive melody", "more expressive lead", "yearning melody", "more yearning", "make the melody ache"];
const FRESH: &[&str] = &["reharmonize", "reharmonise", "reharm", "reharmonization", "new chords", "different chords", "other chords", "better chords", "more interesting chords", "new progression", "different progression", "another progression", "another chord progression", "new chord progression", "different chord progression"];
const LIFT: &[&str] = &["key change", "change key", "change keys", "modulate", "modulation", "lift the key", "truck driver", "up a key"];

fn plain(s: &str) -> String {
    let s: String = s.to_lowercase().replace('’', "'").chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect();
    format!(" {} ", s.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn has(t: &str, w: &[&str]) -> bool {
    w.iter().any(|w| t.contains(&format!(" {w} ")))
}

/// One clause of a request, if it's about harmony: what was done.
fn clause(sess: &mut Session, raw: &str) -> Option<String> {
    let t = plain(raw);
    let off = has(&t, &["no", "without", "lose", "remove", "drop the", "take out", "fewer", "less"]);
    // a part of the song named: rewriting one section is `shape`'s
    let place = has(&t, &["verse", "chorus", "bridge", "intro", "outro", "drop", "breakdown", "prechorus", "middle", "ending"]);
    if has(&t, LIFT) {
        let mut plan = producer::song_plan(&sess.spec);
        if sess.song.is_empty() {
            return Some("a key change needs a song to happen in: \"turn it into a song\" first".into());
        }
        if off {
            if plan.iter().all(|s| s.lift == 0) {
                return Some("it stays in one key already".into());
            }
            plan.iter_mut().for_each(|s| s.lift = 0);
            sess.spec.form = plan;
            return Some("one key all the way through".into());
        }
        if let Some(s) = plan.iter().find(|s| s.lift > 0) {
            return Some(format!("it already changes key, at the {}", s.kind));
        }
        let step = if has(&t, &["half step", "semitone", "half a step"]) { 1 } else { 2 };
        let i = plan.iter().rposition(|s| ["chorus", "drop"].contains(&s.kind.as_str())).filter(|i| *i > 0)?;
        lift_from(&mut plan, i, step);
        let to = Spec { root: (sess.spec.root + plan[i].lift) % 12, ..sess.spec.clone() };
        let says = format!("a key change: the last {} goes up to {}, and the bar before it pulls there", plan[i].kind, to.key_name());
        sess.spec.form = plan;
        return Some(says);
    }
    let fifths = sess.spec.style.fifths();
    let rolled = sess.spec.roll.as_ref().is_some_and(|r| !r.prog.is_empty()) && sess.spec.heard.is_none() && sess.spec.prog.is_none();
    // a progression written out
    if sess.spec.roll.is_some() && !place && typed(raw, &sess.spec, false).is_some() {
        let names = typed(raw, &sess.spec, false).is_some_and(|_| crate::brief::chord_names(raw).is_some());
        return give(&mut sess.spec, raw, names).map(|s| format!("the chords are now {s}, in {}", sess.spec.key_name()));
    }
    let r = sess.spec.roll.as_mut().filter(|_| rolled)?;
    if has(&t, PLAIN) || has(&t, RICH) {
        if fifths {
            return Some("this style plays bare fifths: weight, no colour. Name another style for richer chords".into());
        }
        let (was, down) = (level(r), has(&t, PLAIN) || off);
        let to = if has(&t, &["triads", "just triads", "no sevenths"]) { 0 } else if down { was.saturating_sub(1) } else { (was + 1).min(3) };
        if to == was {
            return Some(if down { "they're plain triads already" } else { "the chords are as rich as they get" }.into());
        }
        (r.color, r.sevenths) = (to, to > 0);
        let what = ["plain triads", "sevenths", "ninths", "elevenths and thirteenths"][to as usize];
        return Some(format!("{} chords: {what} ({})", if down { "plainer" } else { "richer" }, named(&sess.spec)));
    }
    if let Some(i) = CLOSES.iter().position(|c| has(&t, c.1)) {
        if r.close == i as u8 {
            return Some(format!("sections end with {} already", CLOSES[i].0));
        }
        if given(r) {
            return Some("your own chords are played as you gave them, endings too: ask for new chords and I'll write the ending".into());
        }
        r.close = i as u8;
        let modal = i != 0 && i != 6 && cadence(r.mode, i as u8, true) == cadence(r.mode, 0, true);
        return Some(if modal { format!("{} has no such cadence without turning into plain {}: it keeps its own", r.mode.name(), if r.mode.minor() { "minor" } else { "major" }) } else { format!("sections end with {}", CLOSES[i].0) });
    }
    if let Some(m) = MOVES.iter().find(|m| has(&t, m.words)) {
        let on = r.moves.iter().position(|x| x == m.name);
        let says = match (on, off) {
            (Some(i), true) => {
                r.moves.remove(i);
                format!("without {}", m.says)
            }
            (None, true) => return Some(format!("it doesn't have {} already", m.says)),
            (Some(_), false) => return Some(format!("it already has {}", m.says)),
            (None, false) if add_move(r, m.name) => m.says.to_string(),
            (None, false) => return Some(format!("no place for {} in {}: ask for new chords first", m.says.split(':').next().unwrap_or(m.says), numerals(r).join(" "))),
        };
        return Some(format!("{says} ({})", named(&sess.spec)));
    }
    if has(&t, SLASH) {
        if r.slash != off {
            return Some(if off { "the bass plays roots already" } else { "the bass already takes the smooth way where there is one" }.into());
        }
        let was = under(&sess.spec);
        sess.spec.roll.as_mut().unwrap().slash = !off;
        if under(&sess.spec) == was {
            sess.spec.roll.as_mut().unwrap().slash = false;
            return Some("no chord here would let the bass move by step: try new chords, or a secondary dominant".into());
        }
        return Some(if off { "the bass back on the roots" } else { "inversions: the bass moves by step where the chords allow it" }.into());
    }
    if has(&t, LEAN) {
        if r.lean != off {
            return Some(if off { "the tune doesn't lean already" } else { "the tune leans on its long notes already" }.into());
        }
        r.lean = !off;
        return Some(if off { "the tune lands straight on its notes" } else { "the tune leans: it touches the note above, then gives way" }.into());
    }
    if has(&t, FRESH) && !place {
        let was = r.prog.clone();
        let mut d = Rand(fresh());
        while r.prog == was {
            r.prog = compose(r.mode, &mut d);
        }
        r.moves.clear();
        if r.prog.split(' ').count() > 4 && r.pace != 2 {
            r.pace = 0;
        }
        return Some(format!("new chords under the same tune: {}", named(&sess.spec)));
    }
    None
}

/// The notes under the chords in every kind of section the song has.
fn under(spec: &Spec) -> Vec<u8> {
    let mut kinds: Vec<Section> = producer::song_plan(spec);
    kinds.push(Section { kind: "verse".into(), bars: spec.bars, ..Default::default() });
    kinds.iter().flat_map(|k| {
        let (mut s, _) = producer::section_spec(spec, producer::kind_word(&k.kind));
        s.bars = k.bars.max(1);
        crate::theory::harmony(&s).unwrap_or_default().into_iter().map(|b| b.bass)
    }).collect()
}

fn lift_from(plan: &mut [Section], i: usize, step: u8) {
    plan.iter_mut().skip(i).for_each(|s| s.lift = (s.lift + step) % 12);
}

/// Carry out the harmony in a request. Returns what was done and what's left for the others.
pub fn direct(sess: &mut Session, request: &str) -> (Vec<String>, Option<String>) {
    // chords written with commas belong together
    if typed(request, &sess.spec, false).is_some() {
        if let Some(d) = clause(sess, request) {
            return (vec![d], None);
        }
    }
    let (mut did, mut rest) = (Vec::new(), Vec::new());
    for b in request.split([',', ';']).flat_map(|c| c.split(" and ")).flat_map(|c| c.split(" but ")) {
        match clause(sess, b) {
            Some(d) => did.push(d),
            None if !b.trim().is_empty() => rest.push(b.trim()),
            None => {}
        }
    }
    if did.is_empty() {
        return (did, Some(request.to_string()));
    }
    (did, (!rest.is_empty()).then(|| rest.join(" and ")))
}

/// Is any of this about harmony?
pub fn is_mine(request: &str, sess: &Session) -> bool {
    !direct(&mut sess.clone(), request).0.is_empty()
}

#[cfg(test)]
#[path = "harmony_tests.rs"]
mod tests;
