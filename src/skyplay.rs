//! Play the sky: an opus in seven movements, written from the real sky between tonight and the
//! Moon's return to where it stands tonight.
//!
//! What the sky decides, and how:
//! - **Keys.** The twelve signs sit on the circle of fifths. Each movement is in the key of the
//!   sign the Moon is in when it begins, so the piece modulates as the Moon travels, and it ends
//!   at home because the Moon does.
//! - **The theme.** Tonight's ten bodies read once round the zodiac from the Moon: each body's
//!   place is a note of the scale, and the gap to the next one is how long it is held.
//! - **Harmony.** The aspects in force, tightest first, choose the chords between home and the
//!   dominant: trine IV, sextile VI, square V, opposition VII, conjunction II.
//! - **Form.** The climax falls on the full moon and the darkest movement on the new moon, in the
//!   order they really come, with the quick and the martial movements on the way.
//! - **Voices.** The Moon sings, Venus answers, Mercury runs, the Sun is the harmony, Mars the
//!   drums, Jupiter and Saturn the low strings, and the three outer planets a far choir. A body
//!   plays louder while it is in a tight aspect.
//! - **Tempo.** The Moon's own speed tonight.

use crate::osc::{Arg, Batch, Daw};
use crate::producer::{self, Clip, Lay, Note};
use crate::sky::{self, Sky};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
/// The signs' keys: Aries is C, and each sign on is a fifth up.
const SIGN_KEY: [u8; 12] = [0, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10, 5];
const IONIAN: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const MIXOLYDIAN: [u8; 7] = [0, 2, 4, 5, 7, 9, 10];
const DORIAN: [u8; 7] = [0, 2, 3, 5, 7, 9, 10];
const AEOLIAN: [u8; 7] = [0, 2, 3, 5, 7, 8, 10];
const PHRYGIAN: [u8; 7] = [0, 1, 3, 5, 7, 8, 10];

/// A voice: its track, the bodies that play it, what it is, the sounds to try (category, names),
/// the part it is to the automation, its volume, pan and reverb send.
pub struct Voice {
    pub track: &'static str,
    pub bodies: &'static [&'static str],
    pub role: &'static str,
    category: &'static str,
    sounds: &'static [&'static str],
    part: &'static str,
    mix: [f32; 3],
}

/// In order of importance: with few tracks free, the last ones are left out.
pub const VOICES: [Voice; 7] = [
    Voice { track: "Lookout sky harmony", bodies: &["sun"], role: "harmony", category: "sounds", sounds: &["Ac Strings Orch", "Slow Roll Strings", "Classic Ensemble Pad"], part: "chords", mix: [0.66, 0.0, 0.45] },
    Voice { track: "Lookout sky melody", bodies: &["moon"], role: "melody", category: "sounds", sounds: &["Celeste", "Mellow Bells", "Ethereal Brushed Bells"], part: "lead", mix: [0.74, 0.0, 0.5] },
    Voice { track: "Lookout sky deep", bodies: &["jupiter", "saturn"], role: "low strings", category: "sounds", sounds: &["Darkened Strings", "Deep Bass"], part: "bass", mix: [0.7, 0.0, 0.2] },
    Voice { track: "Lookout sky runs", bodies: &["mercury"], role: "runs", category: "sounds", sounds: &["Harp Concert", "Basic Harp Arp", "Synth Harp"], part: "lead", mix: [0.62, 0.28, 0.45] },
    Voice { track: "Lookout sky answer", bodies: &["venus"], role: "answer", category: "sounds", sounds: &["Horns Mellow", "Ac Flugelhorn", "Basic Silk Horns"], part: "lead", mix: [0.64, -0.24, 0.45] },
    Voice { track: "Lookout sky choir", bodies: &["uranus", "neptune", "pluto"], role: "far choir", category: "sounds", sounds: &["Choir Pad Avalon", "MPE Ghost Choir Pad", "Celestial Pad"], part: "chords", mix: [0.58, 0.0, 0.6] },
    Voice { track: "Lookout sky drums", bodies: &["mars"], role: "drums", category: "drums", sounds: &["808 Core Kit", "Percussion Core Kit"], part: "drums", mix: [0.68, 0.0, 0.35] },
];
const HARMONY: usize = 0;
const MELODY: usize = 1;
const DEEP: usize = 2;
const RUNS: usize = 3;
const ANSWER: usize = 4;
const CHOIR: usize = 5;
const DRUMS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Nightfall,
    Song,
    Quick,
    March,
    Full,
    Dark,
    Home,
}

/// A chord of a movement: its scale degree, its notes, and the scale note it raises (a minor
/// key's dominant is major, so the tune over it has to be too).
#[derive(Debug, Clone, PartialEq)]
pub struct Chord {
    pub degree: usize,
    pub pcs: Vec<u8>,
    raised: Option<u8>,
}

#[derive(Debug, Clone)]
pub struct Movement {
    pub kind: Kind,
    pub title: String,
    /// the days (since J2000) it plays through
    pub from: f64,
    pub to: f64,
    pub root: u8,
    pub scale: [u8; 7],
    pub bars: usize,
    /// its tempo against the piece's own
    pub pace: f32,
    /// a chord a bar
    pub chords: Vec<Chord>,
}

impl Movement {
    pub fn minor(&self) -> bool {
        self.scale[2] == 3
    }
    pub fn key(&self) -> String {
        format!("{} {}", NAMES[self.root as usize], if self.minor() { "minor" } else { "major" })
    }
    pub fn beats(&self) -> f32 {
        self.bars as f32 * 4.0
    }
}

pub struct Opus {
    pub bpm: f32,
    pub movements: Vec<Movement>,
    /// the theme: (scale step from home, beats); 16 beats
    pub theme: Vec<(i32, f32)>,
}

impl Opus {
    pub fn secs(&self) -> f32 {
        self.movements.iter().map(|m| m.beats() * 60.0 / (self.bpm * m.pace)).sum()
    }
}

/// The Moon's place ahead of the Sun, 0..360 (0 new, 180 full).
fn elongation(d: f64) -> f64 {
    let s = sky::at(d);
    (lon(&s, "moon") - lon(&s, "sun")).rem_euclid(360.0)
}

fn lon(s: &Sky, body: &str) -> f64 {
    s.body(body).map(|b| b.lon).unwrap_or(0.0)
}

/// The first day after `d` when `f` (an angle that only grows) passes `target`.
fn when(d: f64, target: f64, f: impl Fn(f64) -> f64) -> f64 {
    let past = |x: f64| (f(x) - target).rem_euclid(360.0);
    let step = 0.25;
    let mut x = d;
    // it has passed when the distance past the target falls from nearly a whole turn to little
    while x < d + 40.0 && !(past(x) > 270.0 && past(x + step) < 90.0) {
        x += step;
    }
    let (mut a, mut b) = (x, x + step);
    for _ in 0..20 {
        let m = (a + b) / 2.0;
        if past(m) > 180.0 { a = m } else { b = m }
    }
    b
}

fn sign_of(s: &Sky, body: &str) -> usize {
    (lon(s, body).rem_euclid(360.0) / 30.0) as usize % 12
}

/// "22 Dec": a day since J2000 in the calendar.
pub fn date(d: f64) -> String {
    let z = (d + 10_957.5).floor() as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {}", doy - (153 * mp + 2) / 5 + 1, MONTHS[(m - 1) as usize])
}

/// The chord on a degree, with its seventh if asked. `lead`: it leads home, so a minor dominant
/// becomes major.
fn chord(root: u8, scale: &[u8; 7], degree: usize, seventh: bool, lead: bool) -> Chord {
    let mut pcs: Vec<u8> = [0, 2, 4, 6].iter().take(if seventh { 4 } else { 3 }).map(|k| (root + scale[(degree + k) % 7]) % 12).collect();
    let mut raised = None;
    if lead && degree == 4 && (pcs[1] + 12 - pcs[0]) % 12 == 3 {
        raised = Some(pcs[1]);
        pcs[1] = (pcs[1] + 1) % 12;
    }
    Chord { degree, pcs, raised }
}

/// Eight chords from the aspects in force: home, two moves, the dominant; home (or its
/// neighbour), a move, the subdominant, the dominant.
fn progression(s: &Sky, scale: &[u8; 7]) -> [usize; 8] {
    let mut moves: Vec<usize> = s
        .aspects()
        .iter()
        .map(|a| match a.kind {
            "trine" => 3,
            "sextile" => 5,
            "square" => 4,
            "opposite" => 6,
            _ => 1,
        })
        .collect();
    moves.extend([3, 5, 1]);
    let mut p = [0, moves[0], moves[1], 4, if moves.len() > 5 { 5 } else { 0 }, moves[2], 3, 4];
    // a diminished chord isn't a place to rest, and no chord follows itself
    let bad = |deg: usize| (scale[(deg + 4) % 7] + 12 - scale[deg]) % 12 == 6;
    for i in 1..8 {
        let next = if i < 7 { p[i + 1] } else { 0 };
        let fixed = i == 3 || i == 7;
        for k in 0..7 {
            let c = if fixed { 4 } else { (p[i] + 5 * k) % 7 };
            if fixed || (!bad(c) && c != p[i - 1] && c != next) {
                p[i] = c;
                break;
            }
        }
    }
    p
}

/// The theme: the bodies once round the zodiac from the Moon. Each step is folded to the nearest
/// octave of the one before, so it sings; the gaps between them fill four bars.
fn theme(s: &Sky) -> Vec<(i32, f32)> {
    let moon = lon(s, "moon");
    let mut places: Vec<f64> = s.bodies.iter().map(|b| (b.lon - moon).rem_euclid(360.0)).collect();
    places.sort_by(f64::total_cmp);
    let step = |x: f64| ((x + moon).rem_euclid(360.0) / 360.0 * 14.0) as i32;
    // it opens on a note of the home chord
    let mut at = [0, 2, 4][(step(0.0) % 3) as usize];
    let mut out: Vec<(i32, f32)> = Vec::new();
    for (i, x) in places.iter().enumerate() {
        if i > 0 {
            let mut by = (step(*x) - step(places[i - 1]) + 3).rem_euclid(7) - 3;
            if by == 0 {
                by = if i % 2 == 0 { 1 } else { -1 };
            }
            at += by;
            if at > 9 { at -= 7 }
            if at < -2 { at += 7 }
        }
        let gap = places.get(i + 1).copied().unwrap_or(360.0) - x;
        out.push((at, ((gap / 360.0 * 32.0).round() as f32 / 2.0).clamp(0.5, 4.0)));
    }
    // exactly four bars: the longest notes give or take
    loop {
        let sum: f32 = out.iter().map(|n| n.1).sum();
        if (sum - 16.0).abs() < 0.01 {
            return out;
        }
        let i = if sum > 16.0 { (0..out.len()).max_by(|a, b| out[*a].1.total_cmp(&out[*b].1)) } else { (0..out.len()).min_by(|a, b| (out[*a].1 - 1.0).abs().total_cmp(&(out[*b].1 - 1.0).abs())) }.unwrap_or(0);
        out[i].1 += if sum > 16.0 { -0.5 } else { 0.5 };
    }
}

/// Write the piece for a night (days since J2000).
pub fn opus(d: f64) -> Opus {
    let tonight = sky::at(d);
    let start = lon(&tonight, "moon");
    // the full moon has to have something to climb from, and the piece ends at the Moon's first
    // return after both the full and the new moon
    let full = when(d + 6.0, 180.0, elongation);
    let dark = when(d + 3.0, 0.0, elongation);
    let mut home = when(d + 1.0, start, |x| lon(&sky::at(x), "moon"));
    while home < full.max(dark) + 3.0 {
        home = when(home + 1.0, start, |x| lon(&sky::at(x), "moon"));
    }
    let turn = full.min(dark);
    // the way to the first of them holds the song and the quick movement; the march leads to the
    // full moon wherever it comes
    let march = if full < dark { d + (full - d) * 0.75 } else { dark + (full - dark) * 0.5 };
    let mut plan = vec![(Kind::Nightfall, d), (Kind::Song, d + (turn - d) * 0.2), (Kind::Quick, d + (turn - d) * 0.5), (Kind::March, march), (Kind::Full, full), (Kind::Dark, dark)];
    plan.sort_by(|a, b| a.1.total_cmp(&b.1));
    plan.push((Kind::Home, home - 2.0));
    let speed = (lon(&sky::at(d + 0.5), "moon") - lon(&sky::at(d - 0.5), "moon")).rem_euclid(360.0);
    // 11.8 to 15.4 degrees a day: 66 to 82 beats a minute
    let bpm = (66.0 + (speed - 11.8) / 3.6 * 16.0).clamp(64.0, 84.0).round() as f32;
    let first = sign_of(&tonight, "moon");
    let mut movements = Vec::new();
    for (i, (kind, from)) in plan.iter().enumerate() {
        let s = sky::at(*from);
        let sign = if *kind == Kind::Home { first } else { sign_of(&s, "moon") };
        // the sign's element is the colour: fire, earth, air, water
        let own = [MIXOLYDIAN, IONIAN, DORIAN, AEOLIAN][sign % 4];
        let (scale, bars, pace) = match kind {
            Kind::Nightfall => (own, 20, 0.92),
            Kind::Song => (own, 24, 1.0),
            Kind::Quick => (own, 24, 1.18),
            Kind::March => (if own[2] == 4 { DORIAN } else { own }, 24, 1.08),
            Kind::Full => (if sign % 4 == 3 { AEOLIAN } else { IONIAN }, 32, 1.04),
            Kind::Dark => (if sign % 2 == 1 { PHRYGIAN } else { AEOLIAN }, 16, 0.86),
            Kind::Home => (own, 28, 0.9),
        };
        let root = SIGN_KEY[sign];
        let hold = match kind {
            Kind::Nightfall | Kind::Dark => 2,
            _ => 1,
        };
        let p = progression(&s, &scale);
        let sevenths = !matches!(kind, Kind::March | Kind::Full);
        let mut chords: Vec<Chord> = (0..bars).map(|b| chord(root, &scale, p[(b / hold) % 8], sevenths, (b / hold) % 8 == 7)).collect();
        // the long ones close a sentence on the way: a full cadence at the sixteenth bar
        if matches!(kind, Kind::Song | Kind::Home) {
            chords[14] = chord(root, &scale, 4, true, true);
            chords[15] = chord(root, &scale, 0, false, false);
        }
        // every movement ends at home, by way of the dominant; the last one stays there
        let tail = if *kind == Kind::Home { 6 } else { 2 };
        chords[bars - tail - 1] = chord(root, &scale, 4, true, true);
        for c in &mut chords[bars - tail..] {
            *c = chord(root, &scale, 0, false, false);
        }
        if *kind == Kind::Home && scale[2] == 3 {
            // the last light: a minor piece ends on a major chord
            for c in &mut chords[bars - 4..] {
                c.raised = Some(c.pcs[1]);
                c.pcs[1] = (c.pcs[1] + 1) % 12;
            }
        }
        let there = sky::sign(if *kind == Kind::Home { start } else { lon(&s, "moon") }).0;
        let there = there[..1].to_uppercase() + &there[1..];
        let title = match kind {
            Kind::Nightfall => format!("Nightfall, Moon in {there}"),
            Kind::Song => format!("The Moon's song, in {there}"),
            Kind::Quick => format!("Mercury runs, Moon in {there}"),
            Kind::March => format!("Mars and Venus, Moon in {there}"),
            Kind::Full => format!("Full Moon in {there}"),
            Kind::Dark => format!("Dark of the Moon, in {there}"),
            Kind::Home => format!("The Moon comes home to {there}"),
        };
        let to = plan.get(i + 1).map(|x| x.1).unwrap_or(home);
        movements.push(Movement { kind: *kind, title, from: *from, to, root, scale, bars, pace, chords });
    }
    Opus { bpm, movements, theme: theme(&tonight) }
}

/// The note of pitch class `pc` nearest `to`.
fn near(pc: u8, to: i32) -> i32 {
    let up = (pc as i32 - to).rem_euclid(12);
    to + if up > 6 { up - 12 } else { up }
}

/// How to sing the theme.
#[derive(Clone, Copy)]
struct Turn {
    /// each note this much longer
    stretch: f32,
    /// scale steps up
    up: i32,
    invert: bool,
    backwards: bool,
    /// the last note comes home
    close: bool,
}

const PLAIN: Turn = Turn { stretch: 1.0, up: 0, invert: false, backwards: false, close: false };

/// What a movement's writing needs at hand.
struct Desk<'a> {
    m: &'a Movement,
    /// the sky at each bar
    skies: Vec<Sky>,
    out: Vec<Vec<Note>>,
}

impl Desk<'_> {
    fn bar(&self, beat: f32) -> usize {
        ((beat / 4.0) as usize).min(self.m.bars - 1)
    }

    /// How loud a voice is at a beat: the movement's own arch, and the pull of its bodies'
    /// tightest aspect that day.
    fn loud(&self, voice: usize, beat: f32) -> f32 {
        let x = beat / self.m.beats();
        let (a, b) = match self.m.kind {
            Kind::Nightfall => (0.42, 0.62),
            Kind::Song => (0.6, 0.76),
            Kind::Quick => (0.58, 0.8),
            Kind::March => (0.62, 0.96),
            Kind::Full => (0.86, 1.0),
            Kind::Dark => (0.5, 0.4),
            Kind::Home => (0.72, 0.34),
        };
        let bodies = VOICES[voice].bodies;
        let pull = self.skies[self.bar(beat)].aspects().iter().find(|q| bodies.contains(&q.a) || bodies.contains(&q.b)).map(|q| q.strength as f32).unwrap_or(0.0);
        // and each eight-bar phrase swells and settles
        let swell = ((x * self.m.bars as f32 / 8.0).fract() * std::f32::consts::PI).sin() * 0.07;
        a + (b - a) * x + 0.14 * pull + swell - 0.05
    }

    fn put(&mut self, voice: usize, pitch: i32, start: f32, dur: f32, k: f32) {
        let end = self.m.beats();
        if start >= end - 0.01 || start < 0.0 || k <= 0.0 {
            return;
        }
        let vel = (118.0 * self.loud(voice, start) * k).clamp(14.0, 122.0) as u8;
        self.out[voice].push(Note { pitch: pitch.clamp(21, 108) as u8, start, dur: dur.min(end - start).max(0.08), vel });
    }

    /// A scale step as a pitch near `centre`, agreeing with the chord under it: long notes and
    /// strong beats take the nearest chord tone, passing ones only avoid the raised note.
    fn sung(&self, step: i32, centre: i32, beat: f32, dur: f32) -> i32 {
        let home = near(self.m.root, centre);
        let p = home + self.m.scale[step.rem_euclid(7) as usize] as i32 + 12 * step.div_euclid(7);
        let c = &self.m.chords[self.bar(beat)];
        let pc = p.rem_euclid(12) as u8;
        if dur >= 1.0 || beat % 2.0 < 0.01 {
            // (the seventh is colour, not a place to stand)
            c.pcs.iter().take(3).map(|t| near(*t, p)).min_by_key(|n| ((n - p).abs(), *n)).unwrap_or(p)
        } else if c.raised == Some(pc) {
            p + 1
        } else {
            p
        }
    }

    /// Sing the theme from `at`; returns where it ends.
    fn sing(&mut self, voice: usize, theme: &[(i32, f32)], at: f32, centre: i32, t: Turn, k: f32) -> f32 {
        let first = theme.first().map(|n| n.0).unwrap_or(0);
        let order: Vec<(i32, f32)> = if t.backwards { theme.iter().rev().copied().collect() } else { theme.to_vec() };
        let mut beat = at;
        for (i, (step, len)) in order.iter().enumerate() {
            let step = if t.invert { 2 * first - step } else { *step } + t.up;
            let len = len * t.stretch;
            let last = i + 1 == order.len();
            let p = self.sung(step, centre, beat, if last { len.max(1.0) } else { len });
            // home at the end, when the chord under it is home too
            let p = if last && t.close && self.m.chords[self.bar(beat)].pcs.contains(&self.m.root) { near(self.m.root, p) } else { p };
            // the first note of each bar leans in a little
            let lean = if beat % 4.0 < 0.01 { 1.05 } else { 0.95 };
            self.put(voice, p, beat, len * 0.96, k * lean);
            beat += len;
        }
        beat
    }

    /// The harmony, moving as little as it can from chord to chord; a chord held over several
    /// bars is one long note.
    fn harmony(&mut self, bars: std::ops::Range<usize>, dark: i8, k: f32) {
        let mut prev: Vec<u8> = Vec::new();
        let mut b = bars.start;
        while b < bars.end {
            let mut n = b + 1;
            while n < bars.end && self.m.chords[n] == self.m.chords[b] {
                n += 1;
            }
            let v = producer::voice(&self.m.chords[b].pcs, &prev, dark);
            for (i, p) in v.iter().enumerate() {
                // spread by a hair, as players breathe in
                self.put(HARMONY, *p as i32, b as f32 * 4.0 + i as f32 * 0.02, (n - b) as f32 * 4.0 - 0.1, k);
            }
            prev = v;
            b = n;
        }
    }

    /// The low strings: Jupiter takes the root, Saturn holds the fifth or the octave below.
    fn deep(&mut self, bars: std::ops::Range<usize>, way: Bass, k: f32) {
        for b in bars {
            let c = self.m.chords[b].clone();
            let root = near(c.pcs[0], 38);
            let fifth = near(c.pcs[2], root + 6);
            let at = b as f32 * 4.0;
            match way {
                Bass::Long => self.put(DEEP, root, at, 3.9, k),
                Bass::Walk => {
                    // towards the next chord's root by its neighbour
                    let next = self.m.chords.get(b + 1).map(|n| near(n.pcs[0], root)).unwrap_or(root);
                    let step = if next > root { next - 2 } else if next < root { next + 2 } else { fifth };
                    let fits = |p: i32| self.m.scale.iter().any(|s| (self.m.root + s) % 12 == p.rem_euclid(12) as u8);
                    let step = if fits(step) { step } else { next + (next < root) as i32 * 2 - 1 };
                    self.put(DEEP, root, at, 1.95, k);
                    self.put(DEEP, fifth, at + 2.0, 0.95, k * 0.9);
                    self.put(DEEP, step, at + 3.0, 0.95, k * 0.88);
                }
                Bass::Drive => {
                    for (i, s) in [0.0, 0.75, 1.5, 2.0, 2.75, 3.5].into_iter().enumerate() {
                        self.put(DEEP, if i == 5 { fifth } else { root }, at + s, 0.45, k * if i % 3 == 0 { 1.0 } else { 0.86 });
                    }
                }
            }
        }
    }

    /// Mercury over the chords: `per` notes a beat, up and over in a figure of its own.
    fn run(&mut self, bars: std::ops::Range<usize>, per: usize, figure: usize, k: f32) {
        const FIGURES: [[usize; 8]; 4] = [[0, 2, 4, 5, 7, 5, 4, 2], [0, 4, 2, 5, 4, 7, 5, 2], [7, 5, 4, 2, 0, 2, 4, 5], [0, 2, 4, 7, 6, 4, 2, 1]];
        for b in bars {
            let c = self.m.chords[b].pcs.clone();
            let low = near(c[0], 60);
            // the chord's notes over two octaves and a bit, low to high
            let mut rungs: Vec<i32> = (0..3).flat_map(|o| c.iter().map(move |pc| low + (*pc as i32 - low).rem_euclid(12) + 12 * o)).collect();
            rungs.sort();
            rungs.dedup();
            for i in 0..4 * per {
                let f = FIGURES[(figure + b / 4) % 4][i % 8];
                let p = rungs[(f + if i >= 8 { 1 } else { 0 }).min(rungs.len() - 1)];
                let start = b as f32 * 4.0 + i as f32 / per as f32;
                self.put(RUNS, p, start, 1.4 / per as f32, k * if i % per == 0 { 1.0 } else { 0.8 });
            }
        }
    }

    /// One slow harp roll on a bar.
    fn roll(&mut self, b: usize, k: f32) {
        let c = self.m.chords[b].pcs.clone();
        let mut p = near(c[0], 55);
        for i in 0..7 {
            self.put(RUNS, p, b as f32 * 4.0 + i as f32 * 0.125, 3.5 - i as f32 * 0.125, k * (0.75 + 0.05 * i as f32));
            let next = c[(i + 1) % c.len()];
            p += (next as i32 - p).rem_euclid(12).max(1);
        }
    }

    /// The far choir: one body to a note, each entering after the one before.
    fn choir(&mut self, bars: std::ops::Range<usize>, high: bool, k: f32) {
        let mut b = bars.start;
        while b < bars.end {
            let mut n = b + 1;
            while n < bars.end && self.m.chords[n] == self.m.chords[b] && n - b < 4 {
                n += 1;
            }
            let c = self.m.chords[b].pcs.clone();
            for (i, pc) in c.iter().take(3).enumerate() {
                let at = b as f32 * 4.0 + i as f32 * 0.5;
                self.put(CHOIR, near(*pc, if high { 69 } else { 57 } + i as i32 * 3), at, (n * 4) as f32 - at - 0.15, k);
            }
            b = n;
        }
    }

    fn hit(&mut self, pitch: i32, at: f32, k: f32) {
        self.put(DRUMS, pitch, at, 0.25, k);
    }
}

#[derive(Clone, Copy)]
enum Bass {
    Long,
    Walk,
    Drive,
}

const KICK: i32 = 36;
const SNARE: i32 = 38;
const HAT: i32 = 42;
const LOW_TOM: i32 = 41;
const MID_TOM: i32 = 45;
const HIGH_TOM: i32 = 48;
const CRASH: i32 = 49;

/// Write one movement: a list of notes for each of `VOICES`.
pub fn score(o: &Opus, i: usize) -> Vec<Vec<Note>> {
    let m = &o.movements[i];
    let th = &o.theme;
    let day = |b: usize| m.from + (m.to - m.from) * b as f64 / m.bars as f64;
    let mut s = Desk { m, skies: (0..m.bars).map(|b| sky::at(day(b))).collect(), out: vec![Vec::new(); VOICES.len()] };
    let figure = (lon(&s.skies[0], "mercury") / 90.0) as usize % 4;
    match m.kind {
        Kind::Nightfall => {
            // the choir alone, then the strings under it, and the theme at half speed
            s.choir(0..20, false, 0.8);
            s.harmony(4..20, 1, 0.72);
            for b in [2, 6, 10, 14, 18] {
                s.roll(b, 0.6);
            }
            s.sing(MELODY, th, 32.0, 72, Turn { stretch: 2.0, close: true, ..PLAIN }, 0.9);
            s.sing(ANSWER, &th[..4.min(th.len())], 16.0, 60, Turn { stretch: 2.0, ..PLAIN }, 0.6);
            s.deep(12..20, Bass::Long, 0.72);
        }
        Kind::Song => {
            // question, answer, a second idea a third higher, and the question again
            s.harmony(0..24, 0, 0.74);
            s.deep(0..8, Bass::Long, 0.78);
            s.deep(8..24, Bass::Walk, 0.8);
            for (at, up, close) in [(0.0, 0, false), (16.0, 0, true), (32.0, 2, false), (48.0, 1, true), (64.0, 0, false), (80.0, 0, true)] {
                s.sing(MELODY, th, at, 72, Turn { up, close, ..PLAIN }, 0.95);
            }
            for b in [7, 15] {
                s.roll(b, 0.6);
            }
            s.run(16..23, 2, figure, 0.62);
            // Venus holds a line of her own under the return
            s.sing(ANSWER, th, 64.0, 60, Turn { stretch: 2.0, invert: true, close: true, ..PLAIN }, 0.7);
            s.choir(16..24, false, 0.6);
        }
        Kind::Quick => {
            s.run(0..8, 2, figure, 0.85);
            s.run(8..23, 4, figure, 0.84);
            s.deep(4..23, Bass::Walk, 0.74);
            s.deep(23..24, Bass::Long, 0.8);
            s.harmony(8..24, -1, 0.6);
            // the theme's head, tossed between the Moon and Venus
            let head = &th[..5.min(th.len())];
            for (n, bar) in [4, 6, 8, 10, 12, 14, 16, 18, 20].into_iter().enumerate() {
                let (voice, centre) = if n % 2 == 0 { (MELODY, 76) } else { (ANSWER, 64) };
                s.sing(voice, head, bar as f32 * 4.0, centre, Turn { stretch: 0.5, up: [0, 0, 2, 2, 4, 4, 2, 1, 0][n], invert: n % 4 == 3, ..PLAIN }, 0.85);
            }
            for b in 8..23 {
                let at = b as f32 * 4.0;
                s.hit(KICK, at, 0.62);
                for e in 0..8 {
                    s.hit(HAT, at + e as f32 * 0.5, if e % 2 == 1 { 0.5 } else { 0.36 });
                }
                if b >= 16 {
                    s.hit(HIGH_TOM, at + 1.5, 0.5);
                    s.hit(MID_TOM, at + 3.0, 0.52);
                }
            }
        }
        Kind::March => {
            s.deep(0..24, Bass::Drive, 0.86);
            s.harmony(8..24, 0, 0.78);
            // Venus has the theme now, and the Moon follows her two beats behind
            for (at, up, close) in [(16.0, 0, false), (32.0, 0, true), (48.0, 2, false), (64.0, 2, false)] {
                s.sing(ANSWER, th, at, 62, Turn { up, close, ..PLAIN }, 0.95);
                if at >= 32.0 {
                    s.sing(MELODY, th, at + 2.0, 74, Turn { up, ..PLAIN }, 0.8);
                }
            }
            s.run(16..24, 4, figure + 1, 0.7);
            s.choir(16..24, true, 0.66);
            for b in 0..24 {
                let at = b as f32 * 4.0;
                for (p, x, k) in [(KICK, 0.0, 0.9), (LOW_TOM, 0.75, 0.6), (LOW_TOM, 1.5, 0.66), (KICK, 2.0, 0.84), (MID_TOM, 2.75, 0.62), (MID_TOM, 3.5, 0.7)] {
                    s.hit(p, at + x, k * if b < 4 { 0.75 } else { 1.0 });
                }
                if b >= 8 {
                    s.hit(SNARE, at + 1.0, 0.6);
                    s.hit(SNARE, at + 3.0, 0.66);
                }
            }
            // two bars of roll into whatever comes next
            for n in 0..32 {
                s.hit(SNARE, 88.0 + n as f32 * 0.25, 0.4 + 0.018 * n as f32);
            }
        }
        Kind::Full => {
            s.harmony(0..32, -1, 0.92);
            s.deep(0..8, Bass::Long, 0.95);
            s.deep(8..30, Bass::Drive, 0.92);
            s.deep(30..32, Bass::Long, 1.0);
            s.choir(0..32, true, 0.86);
            s.run(0..8, 2, figure, 0.7);
            s.run(8..30, 4, figure + 2, 0.76);
            // the theme broad over everything, then whole and in octaves, then climbing
            s.sing(MELODY, th, 0.0, 76, Turn { stretch: 2.0, ..PLAIN }, 1.0);
            for (at, up, close) in [(32.0, 0, false), (48.0, 0, true), (64.0, 2, false), (80.0, 3, false), (96.0, 4, false)] {
                s.sing(MELODY, th, at, 76, Turn { up, close, ..PLAIN }, 1.0);
                s.sing(ANSWER, th, at, 64, Turn { up, close, ..PLAIN }, 0.92);
            }
            s.sing(ANSWER, th, 0.0, 60, Turn { stretch: 2.0, invert: true, ..PLAIN }, 0.8);
            s.sing(MELODY, &th[..6.min(th.len())], 112.0, 84, Turn { up: 2, close: true, ..PLAIN }, 1.0);
            for b in 0..32 {
                let at = b as f32 * 4.0;
                if b % 8 == 0 {
                    s.hit(CRASH, at, 0.9);
                }
                s.hit(KICK, at, 1.0);
                if b < 8 || b >= 30 {
                    s.hit(LOW_TOM, at + 2.0, 0.7);
                    continue;
                }
                s.hit(KICK, at + 1.5, 0.76);
                s.hit(KICK, at + 2.5, 0.84);
                s.hit(SNARE, at + 1.0, 0.88);
                s.hit(SNARE, at + 3.0, 0.92);
                for e in 0..8 {
                    s.hit(HAT, at + e as f32 * 0.5, if e % 2 == 0 { 0.5 } else { 0.4 });
                }
                if b % 4 == 3 {
                    for (n, p) in [HIGH_TOM, HIGH_TOM, MID_TOM, LOW_TOM].into_iter().enumerate() {
                        s.hit(p, at + 3.0 + n as f32 * 0.25, 0.8 + 0.05 * n as f32);
                    }
                }
            }
        }
        Kind::Dark => {
            // the theme backwards and upside down, low, with almost nothing round it
            s.choir(0..16, false, 0.8);
            s.harmony(4..16, 2, 0.62);
            s.deep(0..16, Bass::Long, 0.7);
            s.sing(ANSWER, th, 8.0, 57, Turn { stretch: 1.5, invert: true, backwards: true, ..PLAIN }, 0.8);
            s.sing(MELODY, th, 36.0, 67, Turn { stretch: 1.5, invert: true, close: true, ..PLAIN }, 0.72);
            for b in [0, 4, 8, 12] {
                s.hit(KICK, b as f32 * 4.0, 0.8);
                s.hit(LOW_TOM, b as f32 * 4.0 + 0.5, 0.45);
            }
        }
        Kind::Home => {
            s.harmony(0..28, 0, 0.8);
            s.deep(0..16, Bass::Walk, 0.78);
            s.deep(16..28, Bass::Long, 0.74);
            s.sing(MELODY, th, 0.0, 72, PLAIN, 1.0);
            s.sing(MELODY, th, 16.0, 72, Turn { close: true, ..PLAIN }, 1.0);
            s.sing(ANSWER, th, 32.0, 62, Turn { close: true, ..PLAIN }, 0.86);
            s.sing(MELODY, th, 50.0, 74, Turn { up: 2, ..PLAIN }, 0.8);
            // once more at half speed, and then only the first notes
            s.sing(MELODY, th, 68.0, 72, Turn { stretch: 1.25, close: true, ..PLAIN }, 0.86);
            s.run(0..16, 2, figure, 0.6);
            for b in [16, 18, 20, 22, 24] {
                s.roll(b, 0.62);
            }
            s.choir(8..28, false, 0.72);
            let c = m.chords[m.bars - 1].pcs.clone();
            for (n, pc) in [c[0], c[2], c[1], c[0]].into_iter().enumerate() {
                s.put(MELODY, near(pc, 72 + 4 * n as i32), 96.0 + n as f32 * 2.0, 3.9, 0.8 - 0.08 * n as f32);
            }
        }
    }
    let mut out = s.out;
    for v in &mut out {
        untangle(v);
    }
    out
}

/// Live merges a note into one of the same pitch still sounding, so the earlier one ends first
/// (and of two starting together the longer stays): the clip then holds exactly what was written.
fn untangle(notes: &mut Vec<Note>) {
    notes.sort_by(|a, b| a.pitch.cmp(&b.pitch).then(a.start.total_cmp(&b.start)).then(b.dur.total_cmp(&a.dur)));
    let mut kept: Vec<Note> = Vec::new();
    for n in notes.drain(..) {
        if let Some(k) = kept.last_mut().filter(|k| k.pitch == n.pitch) {
            if n.start - k.start < 0.05 {
                continue;
            }
            k.dur = k.dur.min(n.start - k.start - 0.01);
        }
        kept.push(n);
    }
    kept.sort_by(|a, b| a.start.total_cmp(&b.start));
    *notes = kept;
}

// ---------- in Live ----------

/// The piece while it plays: the overlay turns the chronograph to the night being played.
struct Playing {
    seen: Instant,
    beat: f32,
    bps: f32,
    /// (start beat, day it begins, day it ends, title)
    movements: Vec<(f32, f64, f64, String)>,
    end: f32,
    /// (start, body, pitch, velocity), in order
    notes: Vec<(f32, &'static str, u8, u8)>,
}

static NOW: Mutex<Option<Playing>> = Mutex::new(None);
static RUN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Playing {
    fn at(&self) -> f32 {
        self.beat + self.seen.elapsed().as_secs_f32() * self.bps
    }
}

/// The day the chronograph shows (since J2000): now, or the night the opus has reached.
pub fn shown_day() -> f64 {
    let now = || sky::days_j2000(std::time::SystemTime::now());
    let g = NOW.lock().unwrap();
    let Some(p) = g.as_ref() else { return now() };
    let at = p.at();
    let Some(i) = p.movements.iter().rposition(|m| m.0 <= at) else { return now() };
    let m = &p.movements[i];
    let end = p.movements.get(i + 1).map(|n| n.0).unwrap_or(p.end);
    m.1 + (m.2 - m.1) * ((at - m.0) / (end - m.0).max(1.0)).clamp(0.0, 1.0) as f64
}

/// The movement playing now, for under the orb: its title and the night it has reached.
pub fn movement() -> Option<String> {
    let title = {
        let g = NOW.lock().unwrap();
        let p = g.as_ref()?;
        let i = p.movements.iter().rposition(|m| m.0 <= p.at())?;
        format!("{}  {}", ROMAN[i.min(9)], p.movements[i].3)
    };
    Some(format!("{title} · {}", date(shown_day())))
}

const ROMAN: [&str; 10] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];

/// How strongly a body is sounding (0..1): its last notes, dying away slowly.
pub fn sings(body: &str) -> f32 {
    let g = NOW.lock().unwrap();
    let Some(p) = g.as_ref() else { return 0.0 };
    let at = p.at();
    let upto = p.notes.partition_point(|n| n.0 <= at);
    p.notes[..upto].iter().rev().take_while(|n| at - n.0 < 5.0).filter(|n| n.1 == body).map(|n| (1.0 - (at - n.0) / 5.0) * n.3 as f32 / 127.0).fold(0.0, f32::max)
}

/// "E5": a MIDI note's name.
pub fn note_name(p: u8) -> String {
    format!("{}{}", NAMES[p as usize % 12], p as i32 / 12 - 1)
}

/// What a body is to the music, for its label: the note it is singing while the opus plays, or
/// the part it takes and the key its place gives.
pub fn part_of(body: &str) -> String {
    let Some(v) = VOICES.iter().find(|v| v.bodies.contains(&body)) else { return "THE STILL CENTRE · NO NOTE".into() };
    let role = v.role.to_uppercase();
    {
        let g = NOW.lock().unwrap();
        if let Some(p) = g.as_ref() {
            let at = p.at();
            let upto = p.notes.partition_point(|n| n.0 <= at);
            return match p.notes[..upto].iter().rev().find(|n| n.1 == body).filter(|n| at - n.0 < 16.0) {
                Some(_) if body == "mars" => format!("PLAYING · {role}"),
                Some(n) => format!("SINGS {} · {role}", note_name(n.2)),
                None => format!("RESTS · {role}"),
            };
        }
    }
    let s = sky::now();
    if body == "moon" { format!("{role} · KEY OF {}", NAMES[SIGN_KEY[sign_of(&s, body)] as usize]) } else { format!("PLAYS THE {role}") }
}

/// The opus for tonight in words, without writing it.
pub fn describe() -> String {
    let o = opus(sky::days_j2000(std::time::SystemTime::now()));
    let secs = o.secs() as u32;
    let mut out = vec![format!("an opus in {} movements, {}:{:02} at {:.0} BPM", o.movements.len(), secs / 60, secs % 60, o.bpm)];
    for (i, m) in o.movements.iter().enumerate() {
        out.push(format!("  {}. {}: {}, {} bars, {}, {} notes", ROMAN[i], m.title, m.key(), m.bars, if i == 0 { "tonight".into() } else { date(m.from) }, score(&o, i).iter().map(|v| v.len()).sum::<usize>()));
    }
    out.join("\n")
}

/// Write the opus into Live, on the timeline and as scenes, and play it.
pub fn play(say: &dyn Fn(String)) -> anyhow::Result<String> {
    crate::endless::stop();
    producer::stop_song();
    halt();
    let o = opus(sky::days_j2000(std::time::SystemTime::now()));
    let secs = o.secs();
    say(format!("writing the sky: {} movements, {}:{:02}, from tonight to {}", o.movements.len(), secs as u32 / 60, secs as u32 % 60, date(o.movements.last().map(|m| m.to).unwrap_or(0.0))));
    let mut said = Vec::new();
    let nothing = producer::Session::new(producer::parse_request("ambient"), usize::MAX);
    let slots = producer::song_slots(&producer::Session::load().unwrap_or(nothing), o.movements.len())?;
    let live = Daw::connect()?;
    // an earlier piece can't go on under the writing of this one
    let _ = live.send("/live/song/stop_playing", &[]);
    let _ = live.send("/live/song/stop_all_clips", &[]);
    let _ = live.send("/live/song/set/tempo", &[Arg::Float(o.bpm)]);
    let tracks = producer::claim_tracks(&live, &VOICES.iter().map(|v| v.track.to_string()).collect::<Vec<_>>())?;
    producer::set_aside(&slots);
    // whatever Lookout had in these scenes goes, on every track of its own
    let names = producer::track_names(&live)?;
    let ours: Vec<usize> = names.iter().enumerate().filter(|(_, n)| n.starts_with("Lookout ") && *n != "Lookout jam").map(|x| x.0).collect();
    producer::delete_clips(&live, &ours.iter().flat_map(|t| slots.iter().map(move |s| (*t, *s))).collect::<Vec<_>>());
    let mut devs: Vec<Vec<String>> = Vec::new();
    for (v, t) in VOICES.iter().zip(&tracks) {
        let Some(t) = *t else {
            said.push(format!("  no room for the {} ({}): Live is at its track limit", v.role, v.bodies.join(", ")));
            devs.push(Vec::new());
            continue;
        };
        let mut on = producer::devices(&live, t);
        if on.is_empty() {
            match producer::load_sound(&live, t, v.category, v.sounds) {
                Ok(_) => on = producer::devices(&live, t),
                Err(e) => said.push(format!("  couldn't load a sound for the {}: {e}", v.role)),
            }
        }
        for (what, args) in [("volume", vec![Arg::Float(v.mix[0])]), ("panning", vec![Arg::Float(v.mix[1])]), ("send", vec![Arg::Int(0), Arg::Float(v.mix[2])]), ("mute", vec![Arg::Int(0)])] {
            let _ = live.send(&format!("/live/track/set/{what}"), &[vec![Arg::Int(t as i32)], args].concat());
        }
        devs.push(on);
    }
    let mut heard: Vec<(f32, &'static str, u8, u8)> = Vec::new();
    let mut marks = Vec::new();
    let mut order = Vec::new();
    let mut at = 0.0;
    let mut count = 0;
    for (i, m) in o.movements.iter().enumerate() {
        let parts = score(&o, i);
        let kind = match m.kind {
            Kind::Nightfall => "intro",
            Kind::Song | Kind::Quick => "verse",
            Kind::March => "prechorus",
            Kind::Full => "chorus",
            Kind::Dark => "breakdown",
            Kind::Home => "outro",
        };
        let mut lays = Vec::new();
        for (v, notes) in parts.into_iter().enumerate() {
            let Some(t) = tracks[v] else { continue };
            if notes.is_empty() {
                continue;
            }
            count += notes.len();
            let bodies = VOICES[v].bodies;
            heard.extend(notes.iter().enumerate().map(|(n, x)| (at + x.start, bodies[n % bodies.len()], x.pitch, x.vel)));
            lays.push(Lay { part: VOICES[v].part, kind, seed: i as u64 * 31 + v as u64, devs: devs[v].clone(), clip: Clip { track: t, slot: slots[i], beats: m.beats(), name: format!("{} {}", ROMAN[i], VOICES[v].role), notes } });
        }
        producer::lay(&live, &lays)?;
        let _ = live.send("/live/scene/set/name", &[Arg::Int(slots[i] as i32), Arg::Str(format!("{} {} · {} bars", i + 1, m.title, m.bars))]);
        said.push(format!("  {}. {}: {}, {} bars, {}", ROMAN[i], m.title, m.key(), m.bars, if i == 0 { "tonight".into() } else { date(m.from) }));
        marks.push((at, m.from, m.to, m.title.clone()));
        order.push((slots[i], m.beats()));
        at += m.beats();
        say(format!("written: {}. {}", ROMAN[i], m.title));
    }
    heard.sort_by(|a, b| a.0.total_cmp(&b.0));
    // the timeline: the whole piece laid out, on every Lookout track so nothing old plays under it
    producer::place_on_timeline(&live, &ours, &order);
    let _ = live.send("/live/app/show", &[Arg::Str("Arranger".into())]);
    producer::play_timeline_from_top(&live);
    drop(live);
    follow(o.bpm, o.movements.iter().map(|m| m.pace).collect(), Playing { seen: Instant::now(), beat: 0.0, bps: o.bpm / 60.0, movements: marks, end: at, notes: heard });
    for r in producer::take_removed() {
        said.push(format!("  made room: removed the track {r}"));
    }
    said.insert(0, format!("playing the sky: an opus in {} movements, {}:{:02}, {count} notes at {:.0} BPM. The Moon sings, Venus answers, Mercury runs, the Sun is the harmony, Mars the drums; the full moon is the climax", o.movements.len(), secs as u32 / 60, secs as u32 % 60, o.bpm));
    Ok(said.join("\n"))
}

/// Follow Live through the piece: where it is, for the chronograph, and the tempo of each
/// movement, reached gently.
fn follow(bpm: f32, paces: Vec<f32>, playing: Playing) {
    use std::sync::atomic::Ordering;
    let run = RUN.fetch_add(1, Ordering::Relaxed) + 1;
    *NOW.lock().unwrap() = Some(playing);
    std::thread::spawn(move || {
        let mut tempo = bpm;
        let mut missed = 0;
        let mut looked = Instant::now() - Duration::from_secs(9);
        while RUN.load(Ordering::Relaxed) == run {
            std::thread::sleep(Duration::from_millis(250));
            if looked.elapsed() > Duration::from_secs(2) {
                looked = Instant::now();
                if let Some(d) = Daw::connect_in(1).ok().filter(|d| d.hears()) {
                    let mut b = Batch::default();
                    b.ask("/live/song/get/current_song_time", vec![]);
                    b.ask("/live/song/get/is_playing", vec![]);
                    let r: Vec<Option<f32>> = d.run(b).into_iter().map(|r| r.ok().and_then(|v| v.first().and_then(|a| a.as_f32()))).collect();
                    if let [Some(beat), Some(on)] = r[..] {
                        missed = if on > 0.0 { 0 } else { missed + 1 };
                        if let Some(p) = NOW.lock().unwrap().as_mut().filter(|_| RUN.load(Ordering::Relaxed) == run) {
                            (p.seen, p.beat, p.bps) = (Instant::now(), beat, tempo / 60.0);
                        }
                    }
                }
            }
            let place = NOW.lock().unwrap().as_ref().map(|p| (p.at(), p.end, p.movements.iter().rposition(|m| m.0 <= p.at()).unwrap_or(0)));
            let Some((at, end, i)) = place else { return };
            if missed >= 2 || at > end + 8.0 {
                if RUN.load(Ordering::Relaxed) == run {
                    if at > end {
                        let _ = Daw::connect_in(0).and_then(|d| d.send("/live/song/stop_playing", &[]));
                    }
                    *NOW.lock().unwrap() = None;
                }
                return;
            }
            // two beats a minute each second: a player's change, not a machine's
            let want = bpm * paces.get(i).copied().unwrap_or(1.0);
            if (want - tempo).abs() > 0.05 {
                tempo += (want - tempo).clamp(-0.5, 0.5);
                if Daw::connect_in(0).and_then(|d| d.send("/live/song/set/tempo", &[Arg::Float(tempo)])).is_ok() {
                    if let Some(p) = NOW.lock().unwrap().as_mut() {
                        (p.beat, p.seen, p.bps) = (p.at(), Instant::now(), tempo / 60.0);
                    }
                }
            }
        }
    });
}

/// Stop following the opus: the chronograph goes back to tonight.
pub fn halt() -> bool {
    RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    NOW.lock().unwrap().take().is_some()
}

/// Stop the sky.
pub fn stop() -> anyhow::Result<String> {
    let was = halt();
    let live = Daw::connect_in(0)?;
    live.send("/live/song/stop_playing", &[])?;
    live.send("/live/song/stop_all_clips", &[])?;
    Ok(if was { "the sky stops; the opus stays on the timeline" } else { "stopped" }.into())
}

/// "play the sky", "stop the sky": Some(true/false) when the words are about playing the sky.
pub fn asked(q: &str) -> Option<bool> {
    let l = q.trim().to_lowercase();
    let about = ["the sky", "the planets", "the stars", "the opus"].iter().any(|w| l.contains(w)) || l.starts_with("sky ");
    if !about {
        return None;
    }
    if ["stop", "silence", "quiet", "mute"].iter().any(|w| l.starts_with(w)) {
        Some(false)
    } else if ["play", "sing", "sound", "listen to", "hear"].iter().any(|w| l.starts_with(w)) || l == "sky play" {
        Some(true)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nights() -> Vec<f64> {
        // spread over a year, so every phase, sign and order of new and full moon comes up
        let d = sky::parse_date("2026-12-22").unwrap();
        (0..24).map(|i| d + i as f64 * 15.7).collect()
    }

    #[test]
    fn the_opus_has_the_skys_own_shape() {
        for d in nights() {
            let o = opus(d);
            assert_eq!(o.movements.len(), 7);
            let secs = o.secs();
            assert!((420.0..720.0).contains(&secs), "{secs}");
            // in the order of the nights, from tonight to the Moon's return
            assert!(o.movements.windows(2).all(|w| w[0].from <= w[1].from && w[0].to == w[1].from), "{:?}", o.movements.iter().map(|m| (m.kind, m.from - d)).collect::<Vec<_>>());
            assert_eq!(o.movements[0].kind, Kind::Nightfall);
            let last = &o.movements[6];
            assert!(sky::sep(lon(&sky::at(last.to), "moon"), lon(&sky::at(d), "moon")).abs() < 1.0);
            // it ends in the key it began in, on the home chord
            assert_eq!((last.root, last.kind), (o.movements[0].root, Kind::Home));
            assert_eq!(last.chords.last().unwrap().degree, 0);
            // the climax really is a full moon, the dark movement a new one
            let lit = |k: Kind| sky::at(o.movements.iter().find(|m| m.kind == k).unwrap().from).moon_lit;
            assert!(lit(Kind::Full) > 0.97 && lit(Kind::Dark) < 0.03, "{} {}", lit(Kind::Full), lit(Kind::Dark));
        }
    }

    #[test]
    fn the_theme_sings() {
        for d in nights() {
            let t = opus(d).theme;
            assert_eq!(t.len(), 10);
            assert_eq!(t.iter().map(|n| n.1).sum::<f32>(), 16.0);
            assert!(t.iter().all(|n| (-2..=9).contains(&n.0) && n.1 >= 0.5), "{t:?}");
        }
    }

    #[test]
    fn every_note_fits_and_none_overlap() {
        for d in nights() {
            let o = opus(d);
            for (i, m) in o.movements.iter().enumerate() {
                let parts = score(&o, i);
                for (v, notes) in parts.iter().enumerate() {
                    for (a, n) in notes.iter().enumerate() {
                        assert!(n.start >= 0.0 && n.start + n.dur <= m.beats() + 1e-3 && n.dur > 0.0 && n.vel > 0, "{:?} {n:?}", m.kind);
                        assert!(!notes[a + 1..].iter().any(|b| b.pitch == n.pitch && b.start < n.start + n.dur - 1e-4), "{:?} voice {v} {n:?}", m.kind);
                    }
                }
                // the harmony and the low strings play the chord, and the tune lands on it
                for n in parts[HARMONY].iter().chain(&parts[MELODY]).chain(&parts[ANSWER]).filter(|n| n.dur >= 1.9) {
                    let c = &m.chords[(n.start / 4.0) as usize];
                    assert!(c.pcs.contains(&(n.pitch % 12)), "{:?} {n:?} over {c:?}", m.kind);
                }
                // every other note is in the key, or the raised one
                for n in parts[..6].iter().flatten() {
                    let pc = n.pitch % 12;
                    let c = &m.chords[(n.start / 4.0) as usize];
                    assert!(m.scale.iter().any(|s| (m.root + s) % 12 == pc) || c.pcs.contains(&pc), "{:?} {n:?} in {}", m.kind, m.key());
                }
            }
        }
    }

    #[test]
    fn the_full_moon_is_the_loudest_and_fullest() {
        let o = opus(nights()[0]);
        let weight = |k: Kind| {
            let i = o.movements.iter().position(|m| m.kind == k).unwrap();
            let n: Vec<Note> = score(&o, i).concat();
            (n.iter().map(|x| x.vel as f32).sum::<f32>() / o.movements[i].bars as f32, score(&o, i).iter().filter(|v| !v.is_empty()).count())
        };
        let full = weight(Kind::Full);
        assert_eq!(full.1, VOICES.len());
        for k in [Kind::Nightfall, Kind::Song, Kind::Quick, Kind::March, Kind::Dark, Kind::Home] {
            assert!(weight(k).0 < full.0, "{k:?} {} {}", weight(k).0, full.0);
        }
    }

    #[test]
    fn the_calendar_agrees_with_itself() {
        assert_eq!(date(sky::parse_date("2026-12-22").unwrap()), "22 Dec");
        assert_eq!(date(sky::parse_date("2028-02-29 23:00").unwrap()), "29 Feb");
    }

    #[test]
    fn words_that_play_the_sky() {
        assert_eq!(asked("play the sky"), Some(true));
        assert_eq!(asked("sing the planets"), Some(true));
        assert_eq!(asked("stop the sky"), Some(false));
        assert_eq!(asked("what's in the sky tonight"), None);
        assert_eq!(asked("make a song"), None);
    }
}
