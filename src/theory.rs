//! What a song is made of, chosen fresh for every take: a mode, a progression (with borrowed
//! chords, secondary dominants, ii-Vs and chromatic mediants), how fast the chords change, a
//! motif and how it develops, a groove, a bass style, voicings, sounds and a form. The words
//! always win; whatever they leave open is rolled from fresh randomness, and a take that comes
//! out too much like a recent one is rolled again.

use crate::genres::{craft, hits};
use crate::harmony;
use crate::producer::{Part, Section, Spec, Style};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Splitmix64: small, seedable.
pub struct Rand(pub u64);

impl Rand {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// 0..n
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    /// True `pct` times in a hundred.
    pub fn chance(&mut self, pct: usize) -> bool {
        self.below(100) < pct
    }
    pub fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.below(v.len())]
    }
    /// 0..1
    pub fn unit(&mut self) -> f32 {
        self.below(10_000) as f32 / 10_000.0
    }
}

/// A seed no earlier take had: the system's randomness and the clock.
pub fn fresh() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let os = std::collections::hash_map::RandomState::new().build_hasher().finish();
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    os ^ nanos.rotate_left(32)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Ionian,
    Mixolydian,
    Lydian,
    Aeolian,
    Dorian,
    Phrygian,
    HarmonicMinor,
    MelodicMinor,
    PhrygianDominant,
}

impl Mode {
    pub const ALL: [Mode; 9] = [Mode::Ionian, Mode::Mixolydian, Mode::Lydian, Mode::Aeolian, Mode::Dorian, Mode::Phrygian, Mode::HarmonicMinor, Mode::MelodicMinor, Mode::PhrygianDominant];
    pub fn minor(self) -> bool {
        matches!(self, Mode::Aeolian | Mode::Dorian | Mode::Phrygian | Mode::HarmonicMinor | Mode::MelodicMinor)
    }
    pub fn scale(self) -> [u8; 7] {
        match self {
            Mode::Ionian => [0, 2, 4, 5, 7, 9, 11],
            Mode::Mixolydian => [0, 2, 4, 5, 7, 9, 10],
            Mode::Lydian => [0, 2, 4, 6, 7, 9, 11],
            Mode::Aeolian => [0, 2, 3, 5, 7, 8, 10],
            Mode::Dorian => [0, 2, 3, 5, 7, 9, 10],
            Mode::Phrygian => [0, 1, 3, 5, 7, 8, 10],
            Mode::HarmonicMinor => [0, 2, 3, 5, 7, 8, 11],
            Mode::MelodicMinor => [0, 2, 3, 5, 7, 9, 11],
            Mode::PhrygianDominant => [0, 1, 4, 5, 7, 8, 10],
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Mode::Ionian => "major",
            Mode::Mixolydian => "mixolydian",
            Mode::Lydian => "lydian",
            Mode::Aeolian => "minor",
            Mode::Dorian => "dorian",
            Mode::Phrygian => "phrygian",
            Mode::HarmonicMinor => "harmonic minor",
            Mode::MelodicMinor => "melodic minor",
            Mode::PhrygianDominant => "phrygian dominant",
        }
    }
    /// The chord that pulls home in this mode.
    pub fn pull(self) -> &'static str {
        match self {
            Mode::Ionian | Mode::Lydian | Mode::Aeolian | Mode::HarmonicMinor | Mode::MelodicMinor => "V",
            Mode::Mixolydian | Mode::Dorian => "bVII",
            Mode::Phrygian | Mode::PhrygianDominant => "bII",
        }
    }
    pub fn home(self) -> &'static str {
        if self.minor() { "i" } else { "I" }
    }
    /// Progressions that belong to the mode, some with chords from outside it: numerals count
    /// from the major scale ("bVI" is the flat sixth), lower case is minor, "V/vi" is the
    /// dominant of vi.
    pub fn progressions(self) -> &'static [&'static str] {
        match self {
            Mode::Ionian => &[
                "I V vi IV", "I vi IV V", "vi IV I V", "I IV vi V", "ii V I vi", "IV V iii vi", "I iii IV iv", "I V/vi vi IV",
                "I bVI bVII I", "I bIII IV iv", "I vi V/V V", "I V vi iii IV I IV V", "IV iv I V/ii", "I IV ii V",
            ],
            Mode::Mixolydian => &["I bVII IV I", "I v IV I", "I bVII I v", "I IV bVII IV", "v IV I I", "I bIII bVII IV", "I bVII bVI bVII"],
            Mode::Lydian => &["I II I II", "I II iii II", "I V II I", "I II vi II", "I iii II I", "vi II I I"],
            Mode::Aeolian => &[
                "i bVI bIII bVII", "i iv bVII bIII", "i bVI bVII i", "i v bVI iv", "i bVII bVI bVII", "bVI bVII i i", "i bIII bVII iv",
                "i bVI iv V", "i V/iv iv bVII", "i bIII bVI bII", "iv i bVI bVII", "i bVII bVI V i bIII iv V", "i bvi bIII bVII",
            ],
            Mode::Dorian => &["i IV i IV", "i bIII IV i", "i bVII IV i", "i ii bIII IV", "i IV bVII i", "i v IV i", "bIII IV i i"],
            Mode::Phrygian => &["i bII i bII", "i bII bIII bII", "i bvii bII i", "i bIII bII i", "i bVI bII i", "bVI bvii bII i"],
            Mode::HarmonicMinor => &["i iv V i", "i bVI V i", "i ii° V i", "i bVI ii° V", "i bII V i", "i iv bVI V", "i V i iv", "i bIII bVI V"],
            Mode::MelodicMinor => &["i IV V i", "i ii V i", "i IV i V", "i bIII IV V", "i ii bIII V"],
            Mode::PhrygianDominant => &["I bII I bII", "I bII bvii I", "I iv bII I", "I bVI bII I", "I bII iv bII"],
        }
    }
}

/// A numeral as (semitones above the tonic, triad): "bVI" = (8, major), "V/vi" = (4, major).
pub fn numeral(s: &str) -> Option<(u8, [u8; 3])> {
    let semis = harmony::read(s)?.semis;
    let v = harmony::notes(s, 0, Mode::Ionian, 0, false);
    let at = |i: usize| (v[i] + 12 - semis) % 12;
    Some((semis, [0, at(1), if v.len() > 2 { at(2) } else { 7 }]))
}

/// One bar's harmony: its chord, and a second one from beat 3 when the chords move faster.
#[derive(Debug, Clone, PartialEq)]
pub struct BarChord {
    pub first: Vec<u8>,
    pub second: Option<Vec<u8>>,
    /// the note under the first chord: its root, or its third in an inversion
    pub bass: u8,
}

impl BarChord {
    fn new(first: Vec<u8>, second: Option<Vec<u8>>) -> BarChord {
        BarChord { bass: first[0], first, second }
    }
}

/// Every musical choice behind one take. Saved with the session, so changes keep its character.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Roll {
    pub mode: Mode,
    /// numerals; empty = the words gave the chords
    pub prog: String,
    /// 0 a chord a bar, 1 held two bars, 2 two a bar, 3 a bar each then two in the third
    pub pace: u8,
    pub sevenths: bool,
    /// 0 close, 1 drop-2 (open)
    pub voicing: u8,
    /// chord rhythm (`comp`)
    pub comp: u8,
    /// 0 = the style's own beat, else `groove(style)[n - 1]`
    pub groove: u8,
    /// 0 the style's line, 1 pedal, 2 walking, 3 locked to the kick, 4 tresillo, then `bass::LINES`
    pub bass: u8,
    pub swing: f32,
    /// (beat in the bar, length, scale steps from the phrase's centre)
    pub motif: Vec<(f32, f32, i8)>,
    /// how the motif answers itself: 0 repeat, 1 sequence down, 2 sequence up, 3 inversion
    pub answer: u8,
    /// how a section treats the motif: 0 as it is, 1 inverted, 2 augmented, 3 raised
    #[serde(default)]
    pub treat: u8,
    /// how the section ends: 0 goes round, 1 comes home, 2 left hanging
    #[serde(default)]
    pub cadence: u8,
    /// the sounds this take rolled (part -> "category:name"), so a restyle can let them go
    #[serde(default)]
    pub sounds: BTreeMap<String, String>,
    /// the effects on the chords and lead: 0 = the style's own (`fx`)
    #[serde(default)]
    pub fx: u8,
    pub form: String,
    /// the genre it follows (`genres::craft`); empty = the style's own patterns
    #[serde(default)]
    pub genre: String,
    /// wabi-sabi: loose timing, uneven touch, gaps, worn tape, endings that don't quite close
    #[serde(default)]
    pub wabi: bool,
    /// the production touches played into it (`engineer::TOUCHES`)
    #[serde(default)]
    pub touches: Vec<String>,
    /// how far the chords reach: 1 sevenths, 2 ninths, 3 elevenths and thirteenths
    #[serde(default)]
    pub color: u8,
    /// the substitutions made in every section's chords (`harmony::MOVES`)
    #[serde(default)]
    pub moves: Vec<String>,
    /// how a section gets home (`harmony::CLOSES`)
    #[serde(default)]
    pub close: u8,
    /// the bass takes a chord's third where that makes it move by step
    #[serde(default)]
    pub slash: bool,
    /// the tune leans on the note above before it lands
    #[serde(default)]
    pub lean: bool,
    /// the next section is this many semitones up: the last bar pulls there
    #[serde(default)]
    pub to: u8,
    /// no bass under the chords: they keep their roots
    #[serde(default)]
    pub alone: bool,
    /// what the sample does, if there's one in `sounds` (`flip::WAYS`), and its own dice
    #[serde(default)]
    pub flip: u8,
    #[serde(default)]
    pub flip_seed: u64,
    #[serde(default)]
    pub reverse: bool,
    /// the sample up a fifth (1) or down a fourth (-1)
    #[serde(default)]
    pub repitch: i8,
    /// how many times the break was chopped again
    #[serde(default)]
    pub rechop: u8,
    /// the kind of section this is for (`section`); empty = the verse, or a beat on its own
    #[serde(default)]
    pub scene: String,
}

/// The chords of a clip, bar by bar, or None when the words, the player or an older session
/// decide them. The last bars make the cadence the section asks for.
pub fn harmony(spec: &Spec) -> Option<Vec<BarChord>> {
    let r = spec.roll.as_ref().filter(|r| !r.prog.is_empty() && r.mode.minor() == spec.minor)?;
    if spec.heard.is_some() || spec.prog.is_some() {
        return None;
    }
    let ch = |n: &str| harmony::notes(n, spec.root, r.mode, harmony::level(r), spec.style.fifths());
    let c: Vec<Vec<u8>> = harmony::numerals(r).iter().map(|n| ch(n)).collect();
    let one = |v: &Vec<u8>| BarChord::new(v.clone(), None);
    let turn: Vec<BarChord> = match r.pace {
        1 => c.iter().flat_map(|v| [one(v), one(v)]).collect(),
        2 => c.chunks(2).map(|p| BarChord::new(p[0].clone(), p.get(1).cloned())).collect(),
        3 if c.len() == 4 => vec![one(&c[0]), one(&c[1]), BarChord::new(c[2].clone(), Some(c[3].clone())), one(&c[3])],
        _ => c.iter().map(one).collect(),
    };
    let mut bars: Vec<BarChord> = (0..spec.bars).map(|b| turn[(b + spec.shift) % turn.len()].clone()).collect();
    let n = bars.len();
    let mut end = n;
    if n >= 4 && r.cadence > 0 {
        // wabi-sabi: the way home is started and not finished
        let close = if r.wabi && r.cadence == 1 { 6 } else { r.close };
        for (i, bar) in harmony::cadence(r.mode, close, r.cadence == 1).iter().enumerate().filter(|x| !x.1.is_empty()) {
            bars[n - 2 + i] = BarChord::new(ch(bar[0]), bar.get(1).map(|x| ch(x)));
            end = end.min(n - 2 + i);
        }
    }
    if r.to > 0 && n >= 2 {
        // the next section is in another key: its own fifth chord opens the door
        let there = |x: &str| harmony::notes(x, spec.root + r.to, r.mode, harmony::level(r).max(1), spec.style.fifths());
        bars[n - 1] = BarChord::new(there("V7sus4"), Some(there("V")));
        end = end.min(n - 1);
    }
    if r.slash {
        harmony::invert(&mut bars, 1, end);
    }
    Some(bars)
}

/// How many shapes of chord a take plays, all its sections counted: 1 = one chord moved about.
pub fn shapes(spec: &Spec) -> usize {
    let kinds: std::collections::BTreeSet<&str> = spec.form.iter().map(|s| s.kind.as_ref()).collect();
    let parts: Vec<Spec> = if kinds.is_empty() { vec![spec.clone()] } else { kinds.iter().map(|k| crate::producer::section_spec(spec, k).0).collect() };
    let mut all = std::collections::BTreeSet::new();
    for c in parts.iter().filter_map(harmony).flatten().flat_map(|b| std::iter::once(b.first).chain(b.second)) {
        let mut v: Vec<u8> = c.iter().map(|p| (p + 12 - c[0] % 12) % 12).collect();
        v.sort();
        all.insert(v);
    }
    all.len()
}

/// Open up a close voicing: the second voice from the top drops an octave, unless that would
/// put it down among the bass.
pub fn drop2(v: &[u8]) -> Vec<u8> {
    let mut o = v.to_vec();
    if o.len() >= 3 {
        let i = o.len() - 2;
        if o[i] >= 57 {
            o[i] -= 12;
            o.sort();
        }
    }
    o
}

fn stabby(s: Style) -> bool {
    matches!(s, Style::House | Style::DarkTechno | Style::Ebm | Style::Industrial)
}

/// Where the chords hit in a bar (beat, length). A bar with two chords is cut at beat 3 and the
/// second chord always sounds.
pub fn comp(style: Style, n: u8, calm: bool, split: bool) -> Vec<(f32, f32)> {
    let pats: &[&[(f32, f32)]] = if stabby(style) {
        &[
            &[(0.5, 0.25), (1.5, 0.25), (2.5, 0.25), (3.5, 0.25)],
            &[(0.0, 0.3), (0.75, 0.25), (1.5, 0.25), (2.5, 0.25), (3.25, 0.25)],
            &[(0.75, 0.2), (2.25, 0.3)],
            &[(0.0, 0.3), (1.5, 0.3), (3.0, 0.3)],
            &[(0.5, 0.25), (1.25, 0.25), (2.5, 0.25), (2.75, 0.25)],
        ]
    } else {
        &[&[(0.0, 3.9)], &[(0.0, 1.9), (2.0, 1.9)], &[(0.0, 1.4), (1.5, 1.4), (3.0, 0.9)], &[(0.0, 0.9), (1.5, 2.4)], &[(0.0, 1.4), (1.5, 0.45), (2.5, 1.4)]]
    };
    let p = if calm { &[(0.0, 3.9)][..] } else { pats[n as usize % pats.len()] };
    if !split {
        return p.to_vec();
    }
    let mut out: Vec<(f32, f32)> = p.iter().map(|&(at, d)| if at < 2.0 { (at, d.min(2.0 - at)) } else { (at, d) }).collect();
    if !out.iter().any(|x| x.0 >= 2.0) {
        out.push((2.0, if stabby(style) && !calm { 0.3 } else { 1.9 }));
    }
    out
}

/// A one-bar drum pattern: kicks, backbeats, ghost snares, closed and open hats, in beats.
pub struct Groove {
    pub kick: &'static [f32],
    pub snare: &'static [f32],
    pub ghost: &'static [f32],
    pub hat: &'static [f32],
    pub open: &'static [f32],
}

const EIGHTHS: &[f32] = &[0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5];
const SIXTEENTHS: &[f32] = &[0.0, 0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 2.75, 3.0, 3.25, 3.5, 3.75];
const OFFBEATS: &[f32] = &[0.5, 1.5, 2.5, 3.5];
/// Three against four: a hat every dotted eighth.
const THREES: &[f32] = &[0.0, 0.75, 1.5, 2.25, 3.0, 3.75];
const FOUR: &[f32] = &[0.0, 1.0, 2.0, 3.0];

/// The grooves a style can roll besides its own.
pub fn grooves(style: Style) -> &'static [Groove] {
    const fn g(kick: &'static [f32], snare: &'static [f32], ghost: &'static [f32], hat: &'static [f32], open: &'static [f32]) -> Groove {
        Groove { kick, snare, ghost, hat, open }
    }
    const FLOOR: &[Groove] = &[
        g(FOUR, &[1.0, 3.0], &[2.75], SIXTEENTHS, &[1.5, 3.5]),
        g(FOUR, &[1.0, 3.0], &[0.75, 3.25], THREES, &[2.5]),
        g(&[0.0, 1.0, 2.0, 2.75, 3.0], &[3.0], &[1.75], OFFBEATS, &[0.5]),
        g(&[0.0, 0.75, 1.5, 2.5, 3.0], &[1.0, 3.0], &[2.25], EIGHTHS, &[3.5]),
    ];
    const BACK: &[Groove] = &[
        g(&[0.0, 1.5, 2.5], &[1.0, 3.0], &[1.75, 3.75], EIGHTHS, &[]),
        g(&[0.0, 0.75, 2.25], &[1.0, 3.0], &[2.75], SIXTEENTHS, &[3.5]),
        g(&[0.0, 1.75, 2.0], &[1.0, 3.0], &[0.75, 2.5], THREES, &[]),
        g(&[0.0, 2.0, 3.5], &[1.0, 3.0], &[1.25], FOUR, &[1.5]),
    ];
    const HALF: &[Groove] = &[
        g(&[0.0, 1.5], &[2.0], &[3.75], SIXTEENTHS, &[3.5]),
        g(&[0.0, 0.75, 2.75], &[2.0], &[1.25], THREES, &[]),
        g(&[0.0, 1.75, 3.25], &[2.0], &[2.75], EIGHTHS, &[1.5]),
    ];
    const CHOP: &[Groove] = &[
        g(&[0.0, 0.5, 2.5], &[1.0, 3.0], &[1.75, 2.25], EIGHTHS, &[3.5]),
        g(&[0.0, 2.75], &[1.0, 3.0], &[0.75, 1.75, 3.75], SIXTEENTHS, &[]),
        g(&[0.0, 1.5, 2.5], &[1.0, 3.5], &[0.75, 2.25], EIGHTHS, &[]),
    ];
    match style {
        Style::House | Style::DarkTechno | Style::Ebm | Style::Industrial | Style::Synthwave => FLOOR,
        Style::Lofi | Style::HipHop | Style::Pop | Style::Darkwave => BACK,
        Style::Trap | Style::WitchHouse => HALF,
        Style::Jungle => CHOP,
        Style::Ambient => &[],
    }
}

/// The drum pattern a take plays, in beats; None = the style's own.
pub struct Beat {
    pub kick: Vec<f32>,
    pub snare: Vec<f32>,
    pub ghost: Vec<f32>,
    pub hat: Vec<f32>,
    pub open: Vec<f32>,
}

pub fn beat(spec: &Spec) -> Option<Beat> {
    let r = spec.roll.as_ref()?;
    let i = (r.groove as usize).checked_sub(1)?;
    if let Some(c) = craft(&r.genre).filter(|c| !c.beats.is_empty()) {
        let [kick, snare, ghost, hat, open] = c.beats[i % c.beats.len()].map(hits);
        return Some(Beat { kick, snare, ghost, hat, open });
    }
    let g = grooves(spec.style).get(i)?;
    Some(Beat { kick: g.kick.to_vec(), snare: g.snare.to_vec(), ghost: g.ghost.to_vec(), hat: g.hat.to_vec(), open: g.open.to_vec() })
}

/// How late the swing puts a hit at beat `t`. Club music swings its 16ths and leaves the offbeats
/// where they are; lofi and the older styles swing the 8ths.
pub fn late(spec: &Spec, t: f32) -> f32 {
    let swing = match (&spec.roll, spec.style) {
        (Some(r), _) => r.swing,
        (None, Style::Lofi) => 0.09,
        (None, Style::HipHop) => 0.06,
        _ => 0.0,
    };
    let k = t * if club(spec.style) || matches!(spec.style, Style::Jungle | Style::Trap) { 4.0 } else { 2.0 };
    if (k - k.round()).abs() < 1e-2 && k.round() as i64 % 2 == 1 { swing } else { 0.0 }
}

/// Four-on-the-floor dance music.
pub fn club(style: Style) -> bool {
    matches!(style, Style::House | Style::DarkTechno | Style::Ebm | Style::Industrial)
}

/// Wabi-sabi on the finished parts: time drifts and sits back, no two notes are struck alike,
/// some are missing, and every eighth bar the drums let go before the end.
pub fn weather(parts: &mut [Part], spec: &Spec) {
    let mut r = Rand(spec.seed ^ 0x3ab1);
    let phase = r.unit() * 6.28;
    let end = spec.bars as f32 * 4.0;
    for p in parts.iter_mut().filter(|p| p.name != "break") {
        let gaps = match p.name {
            "drums" => 18,
            "lead" => 14,
            _ => 4,
        };
        let back = if p.name == "drums" { 0.0 } else { 0.018 };
        p.notes.retain(|n| {
            let (bar, at) = ((n.start / 4.0) as usize, n.start % 4.0);
            let breath = p.name == "drums" && bar % 8 == 7 && at >= 2.0;
            // the downbeats stay, so it leans without falling over
            !breath && (at < 0.1 || !r.chance(gaps))
        });
        for n in p.notes.iter_mut() {
            let drift = (n.start / 4.0 * 0.9 + phase).sin() * 0.014;
            n.start = (n.start + drift + back + (r.unit() - 0.5) * 0.045).clamp(0.0, end - 0.05);
            n.dur = (n.dur * (0.8 + 0.25 * r.unit())).min(end - n.start);
            n.vel = (n.vel as f32 * (0.74 + 0.3 * r.unit())).clamp(1.0, 127.0) as u8;
        }
        p.notes.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
}

/// Turn wabi-sabi on or off for a take (a sketch from before rolls gets one).
pub fn set_wabi(spec: &mut Spec, on: bool) {
    if spec.roll.is_none() {
        roll_music(spec, "", String::new(), None, &BTreeMap::new(), &[], &mut Rand(spec.seed));
    }
    if let Some(r) = spec.roll.as_mut().filter(|r| r.wabi != on) {
        r.wabi = on;
        r.fx = if on { WORN } else { 0 };
        spec.energy = (spec.energy + if on { -1 } else { 1 }).clamp(-2, 2);
    }
}

/// The effect roll that means worn tape on both chords and lead.
const WORN: u8 = 9;

/// A one-bar bass line (pitch, beat, length) under one or two chord roots, heading for `next`
/// (the next bar's root). None = the style's own line. `kicks` are this groove's kicks.
pub fn bass_line(kind: u8, tonic: u8, root: u8, second: Option<u8>, chord: &[u8], next: u8, kicks: &[f32]) -> Option<Vec<(u8, f32, f32)>> {
    let at = |t: f32| if t >= 2.0 { second.unwrap_or(root) } else { root };
    Some(match kind {
        // a pedal: the tonic holds while the chords move over it
        1 => EIGHTHS.iter().map(|&t| (tonic, t, 0.42)).collect(),
        // walking: root, a chord tone, the root (or the second chord's), then a step into the next
        2 => {
            let up = |pc: u8| root + (pc + 12 - root % 12) % 12;
            // (over an inversion the third is in the bass already: the root is the chord tone)
            let mid = up(*chord.get(1).filter(|x| **x != root % 12).unwrap_or(&chord[0]));
            let lead_in = if next > at(3.0) { next - 1 } else { next + 1 };
            vec![(root, 0.0, 0.9), (mid, 1.0, 0.9), (second.unwrap_or(up(*chord.get(2).unwrap_or(&chord[0]))), 2.0, 0.9), (lead_in, 3.0, 0.9)]
        }
        3 if !kicks.is_empty() => kicks.iter().enumerate().map(|(i, &t)| (at(t), t, (kicks.get(i + 1).copied().unwrap_or(4.0) - t).min(0.9) * 0.9)).collect(),
        4 => vec![(root, 0.0, 1.3), (at(1.5), 1.5, 1.3), (at(3.0) + 12, 3.0, 0.8)],
        _ => return None,
    })
}

/// A motif: a one-bar rhythm and a contour that moves mostly by step and turns back after a leap.
fn motif(r: &mut Rand) -> Vec<(f32, f32, i8)> {
    const CELLS: &[&[f32]] = &[
        &[0.0, 1.0, 1.5, 2.0], &[0.0, 0.5, 1.0, 2.0], &[0.0, 0.75, 1.5, 2.5], &[0.0, 1.5, 2.0, 3.0], &[0.5, 1.0, 1.5, 2.5], &[0.0, 0.5, 1.5, 2.0, 3.0],
        &[0.0, 2.0, 2.5, 3.0], &[0.5, 1.5, 2.0, 3.5], &[0.0, 0.25, 0.5, 1.5, 2.0], &[0.0, 1.0, 2.0, 2.75, 3.5], &[1.0, 1.5, 2.0, 2.5, 3.0], &[0.0, 0.75, 1.0, 2.0, 2.75],
        &[0.0, 2.5, 3.0], &[0.0, 1.5, 3.0],
    ];
    let cell = r.pick(CELLS);
    let mut step = r.pick(&[0i8, 0, 2, 4, -1]);
    let mut leapt = 0i8;
    cell.iter()
        .enumerate()
        .map(|(i, &at)| {
            if i > 0 {
                let mv = if leapt != 0 { -leapt.signum() } else { r.pick(&[1i8, 1, -1, -1, 2, -2, 0, 3, 4, -3]) };
                leapt = if mv.abs() >= 3 { mv } else { 0 };
                step = (step + mv).clamp(-4, 6);
            }
            let end = cell.get(i + 1).copied().unwrap_or(4.0);
            (at, ((end - at) * if r.chance(30) { 0.5 } else { 0.92 }).min(1.8), step)
        })
        .collect()
}

/// The lead's bar: the motif, answered and developed over a four-bar phrase. Bar 1 states it,
/// bar 2 answers, bar 3 brings it back higher (highest near the end of the section), bar 4
/// comes to rest: on the fifth in the first phrase (a question), on the root in the next (the
/// answer). Notes on beats 1 and 3, and long ones, are chord tones; the rest move by scale.
pub fn melody(r: &Roll, spec: &Spec, bar: usize, chords: &BarChord) -> Vec<(u8, f32, f32)> {
    let d = spec.dark.clamp(-2, 2) as i32;
    let (lo, hi) = (62 - 5 * d, 88 - 5 * d);
    let tonic = 60 + spec.root as i32;
    let centre = 72 - 5 * d;
    let at_chord = |t: f32| if t >= 2.0 { chords.second.as_ref().unwrap_or(&chords.first) } else { &chords.first };
    // each chord bends the scale to fit it: over G7 in C minor the tune plays B, not B flat
    let scale_at = |t: f32| harmony::over(spec.scale(), spec.root, at_chord(t));
    let snap = |p: i32, pcs: &[u8]| (0..=6).flat_map(|k| [p - k, p + k]).find(|q| pcs.contains(&((q.rem_euclid(12)) as u8))).unwrap_or(p);
    let fit = |mut p: i32| {
        while p > hi {
            p -= 12;
        }
        while p < lo {
            p += 12;
        }
        p
    };
    // the next note of the scale above or below
    let beside = |p: i32, dir: i32, t: f32| {
        let s = scale_at(t);
        (1..=3).map(|k| p + dir * k).find(|q| s.iter().any(|x| (tonic + x - q).rem_euclid(12) == 0)).unwrap_or(p + dir * 2)
    };
    let phrase = bar % 4;
    if phrase == 3 || bar + 1 == spec.bars {
        let last_bar = bar + 1 == spec.bars;
        let home = if last_bar { r.cadence != 2 } else { (bar / 4) % 2 == 1 };
        let pcs = at_chord(2.0);
        // home rests on the root; a question stops on the third or fifth
        let goal = if home { pcs[0] } else { *pcs.get(if r.answer % 2 == 0 { 2 } else { 1 }).unwrap_or(&pcs[pcs.len() - 1]) };
        let end = fit(snap(centre, &[goal]));
        // it gets there by step, from above or below
        let dir = if r.answer < 2 { 1 } else { -1 };
        let near = beside(end, dir, 0.0);
        let start = snap(end + 4 * dir, at_chord(0.0));
        let mut v: Vec<(i32, f32, f32)> = match r.motif.len() % 3 {
            0 => vec![(start, 0.0, 0.9), (near, 1.0, 0.9)],
            1 => vec![(start, 0.0, 1.4), (near, 1.5, 0.45)],
            _ => vec![(start, 0.0, 0.7), (beside(near, dir, 0.0), 0.75, 0.7), (near, 1.5, 0.45)],
        };
        if r.lean && home {
            // the last note is held off: the one above sounds first, then gives way
            v.extend([(beside(end, 1, 2.0), 2.0, 0.95), (end, 3.0, 0.95)]);
        } else {
            v.push((end, 2.0, 1.8));
        }
        return v.into_iter().map(|(p, at, d)| (p.clamp(50, 100) as u8, at, d)).collect();
    }
    // near the end of the section the phrase reaches its highest
    let climax = bar + 2 == spec.bars || bar + 3 == spec.bars && phrase == 2;
    let shift = match phrase {
        1 => [0, -1, 2, 0][r.answer as usize % 4],
        2 => 1,
        _ => 0,
    } + if climax { 2 } else { 0 }
        + if r.treat == 3 { 2 } else { 0 };
    let flip = (phrase == 1 && r.answer == 3) != (r.treat == 1);
    let near = (0..=6).flat_map(|k| [centre - k, centre + k]).find(|p| at_chord(0.0).contains(&(p.rem_euclid(12) as u8))).unwrap_or(centre);
    let step = |k: i32, t: f32| tonic + 12 * k.div_euclid(7) + scale_at(t)[k.rem_euclid(7) as usize];
    // the nearest scale step to the phrase's centre, so the contour is counted in scale steps
    let base = (-14i32..21).min_by_key(|k| (step(*k, 0.0) - near).abs()).unwrap_or(0);
    // the contour turns around the phrase's centre, however lopsided the motif
    let mid = (r.motif.iter().map(|m| m.2).max().unwrap_or(0) + r.motif.iter().map(|m| m.2).min().unwrap_or(0)) as i32 / 2;
    let mut out: Vec<(i32, f32, f32)> = Vec::new();
    for &(at, dur, st) in &r.motif {
        let st = st as i32 - mid;
        let (at, dur) = if r.treat == 2 { (at * 2.0, dur * 2.0) } else { (at, dur) };
        if at >= 4.0 {
            continue;
        }
        let k = base + if flip { -st } else { st } + shift;
        let mut p = step(k, at);
        if at == 0.0 || at == 2.0 || dur >= 1.0 {
            p = snap(p, at_chord(at));
        }
        p = fit(p);
        // folding into range must not turn a step into a leap
        if let Some(was) = out.last().map(|x| x.0) {
            for by in [-12, 12] {
                if (p + by - was).abs() < (p - was).abs() && (p - was).abs() > 7 && (lo..=hi).contains(&(p + by)) {
                    p += by;
                }
            }
        }
        let dur = if stabby(spec.style) { dur.min(0.4) } else { dur.min(4.0 - at) };
        // an appoggiatura on the third bar's long note: the step above, falling into place
        if r.lean && phrase == 2 && at > 0.0 && dur >= 0.9 && (at >= 2.0 || chords.second.is_none()) {
            out.push((beside(p, 1, at), at, dur / 2.0));
            out.push((p, at + dur / 2.0, dur / 2.0));
        } else {
            out.push((p, at, dur));
        }
    }
    out.into_iter().map(|(p, at, d)| (p as u8, at, d)).collect()
}

/// A dance track's lead: a hook, not a tune. A few notes of the pentatonic scale close together,
/// stated, left to ring, said again and closed. It stays put while the chords move, and only
/// gives way where a long note would rub against one.
pub fn hook(r: &Roll, spec: &Spec, bar: usize, chords: &BarChord) -> Vec<(u8, f32, f32)> {
    let five: &[i32] = if r.mode.minor() { &[0, 3, 5, 7, 10] } else { &[0, 2, 4, 7, 9] };
    let scale = spec.scale();
    let steps: Vec<i32> = five.iter().copied().filter(|s| scale.iter().any(|x| *x as i32 == *s)).collect();
    // the key note nearest the middle of the range
    let mid = 70 - 4 * spec.dark.clamp(-2, 2) as i32;
    let tonic = mid - 6 + (spec.root as i32 - (mid - 6)).rem_euclid(12);
    let n = steps.len() as i32;
    let key = |k: i32| tonic + 12 * k.div_euclid(n) + steps[k.rem_euclid(n) as usize];
    let rub = |p: i32, at: f32| {
        let c = if at >= 2.0 { chords.second.as_ref().unwrap_or(&chords.first) } else { &chords.first };
        let pc = |q: i32| q.rem_euclid(12) as u8;
        !c.contains(&pc(p)) && (c.contains(&pc(p + 1)) || c.contains(&pc(p - 1)))
    };
    // its shape: the take's motif, squeezed into three steps, at most four notes
    let low = r.motif.iter().map(|m| m.2).min().unwrap_or(0) as i32;
    let high = r.motif.iter().map(|m| m.2).max().unwrap_or(0) as i32;
    let up = if r.treat == 3 { 1 } else { 0 };
    let say: Vec<(i32, f32, f32)> = r.motif.iter().take(4).map(|&(at, dur, st)| {
        let k = (st as i32 - low) * 2 / (high - low).max(2);
        ((if r.treat == 1 { 2 - k } else { k }) - 1 + up, at, dur)
    }).collect();
    let v: Vec<(i32, f32, f32)> = match bar % 4 {
        0 | 2 => say,
        // it rings: nothing, or its last note once more
        1 => say.last().filter(|_| r.answer % 2 == 1).map(|x| vec![(x.0, 0.0, 1.5)]).unwrap_or_default(),
        // and closes, on the key note every other time
        _ => {
            let end = if (bar / 4) % 2 == 1 { 0 } else { say.first().map(|x| x.0).unwrap_or(0) };
            vec![(end + 1, 0.0, 0.9), (end, 1.5, 2.2)]
        }
    };
    let mut was: Option<i32> = None;
    v.into_iter().map(|(k, at, dur)| {
        let long = dur >= 0.9;
        let k = if long && rub(key(k), at) { (if k > 0 { [k - 1, k + 1] } else { [k + 1, k - 1] }).into_iter().find(|j| !rub(key(*j), at)).unwrap_or(k) } else { k };
        // some scales have a hole in them: no leap is wider than a fifth
        let mut k = k;
        while let Some(w) = was.filter(|w| (key(k) - w).abs() > 7) {
            k += (w - key(k)).signum();
        }
        was = Some(key(k));
        (key(k) as u8, at, if stabby(spec.style) { dur.min(0.4) } else { dur.min(4.0 - at) })
    }).collect()
}

pub fn dance(s: Style) -> bool {
    matches!(s, Style::Jungle | Style::House | Style::DarkTechno | Style::Ebm | Style::Industrial | Style::Trap)
}

/// A song form: which one, how long each kind of section runs, and which parts open and close
/// it. Between about 1:40 and 4:40 at this tempo.
fn form(r: &mut Rand, spec: &Spec, own: &[&'static str], heavy: Option<&crate::heavy::Band>) -> (String, Vec<Section>) {
    const SONGS: &[(&str, &str)] = &[
        ("verse-chorus", "intro verse chorus verse chorus bridge chorus outro"),
        ("pre-chorus", "intro verse prechorus chorus verse prechorus chorus outro"),
        ("AABA", "intro verse verse bridge verse outro"),
        ("rondo", "chorus verse chorus bridge chorus outro"),
        ("through-composed", "intro verse prechorus bridge solo chorus outro"),
        ("cold open", "chorus verse breakdown chorus solo chorus outro"),
        ("slow burn", "intro breakdown verse prechorus chorus outro"),
        ("classic", "intro verse chorus breakdown chorus outro"),
    ];
    const DANCE: &[(&str, &str)] = &[
        ("build-drop", "intro prechorus drop breakdown prechorus drop outro"),
        ("two drops", "intro verse drop breakdown drop outro"),
        ("rondo", "drop verse drop bridge drop outro"),
        ("long build", "intro verse breakdown prechorus drop outro"),
        ("AABA", "intro drop drop breakdown drop outro"),
        ("through-composed", "intro verse prechorus drop bridge solo outro"),
        ("cold open", "drop breakdown verse prechorus drop outro"),
    ];
    let mut best = (String::new(), Vec::new());
    for _ in 0..40 {
        // a genre's own shapes most of the time
        let (name, kinds) = if !own.is_empty() && (heavy.is_some() || r.chance(75)) { ("the genre's own", r.pick(own)) } else { r.pick(if dance(spec.style) { DANCE } else { SONGS }) };
        let mut len: BTreeMap<&str, usize> = BTreeMap::new();
        let mut out: Vec<Section> = Vec::new();
        // heavy songs run from seconds to minutes: a section is what's left after sharing that out
        let share = heavy.map(|h| (h.secs.0 + (h.secs.1 - h.secs.0) * r.unit()) * spec.bpm / 240.0 / kinds.split(' ').count() as f32);
        for kind in kinds.split(' ') {
            let bars = *len.entry(kind).or_insert_with(|| match kind {
                _ if share.is_some() => {
                    let want = share.unwrap() * match kind { "verse" | "chorus" => 1.35, "intro" | "outro" | "prechorus" => 0.6, _ => 0.9 };
                    [4usize, 8, 16, 24, 32].into_iter().min_by(|a, b| (*a as f32 / want).ln().abs().total_cmp(&(*b as f32 / want).ln().abs())).unwrap()
                }
                "verse" | "chorus" | "drop" => r.pick(&[8, 8, 12, 16, 16]),
                "intro" | "breakdown" => r.pick(&[4, 8, 8, 16]),
                "bridge" | "solo" => r.pick(&[8, 8, 12]),
                _ => r.pick(&[4, 8, 8]),
            });
            // who opens, who's left in the breakdown, who closes
            let only: &[&str] = match kind {
                // a band: the guitar or the drums start it, and everyone plays the breakdown
                "intro" if heavy.is_some() => r.pick(&[&[][..], &["chords"], &["drums", "bass"], &["chords", "drums"]]),
                _ if heavy.is_some() => &[],
                "intro" => r.pick(&[&[][..], &["chords"], &["drums", "break", "bass"], &["chords", "lead"], &["chords", "bass"], &["drums", "break"]]),
                "breakdown" => r.pick(&[&[][..], &["chords"], &["chords", "bass"], &["lead", "bass"]]),
                "outro" => r.pick(&[&[][..], &["chords"], &["drums", "break", "bass"], &["chords", "lead"]]),
                _ => &[],
            };
            out.push(Section { kind: kind.into(), bars, lift: 0, fade: kind == "outro" && heavy.is_none() && r.chance(40), only: only.iter().map(|x| x.to_string()).collect(), ..Default::default() });
        }
        if !dance(spec.style) && r.chance(18) {
            if let Some(i) = out.iter().rposition(|s| s.kind == "chorus").filter(|i| *i > 2) {
                let step = r.pick(&[1u8, 2]);
                out.iter_mut().skip(i).for_each(|s| s.lift = step);
            }
        }
        let secs = out.iter().map(|s| s.bars).sum::<usize>() as f32 * 240.0 / spec.bpm;
        best = (name.to_string(), out);
        let (lo, hi) = heavy.map(|h| h.secs).unwrap_or((100.0, 280.0));
        if (lo..=hi).contains(&secs) {
            break;
        }
    }
    best
}

/// Other sounds of the same family, so a style isn't always the same four instruments. All are
/// in Live Lite's browser.
pub fn more_sounds(style: Style, part: &str) -> &'static [&'static str] {
    use Style::*;
    match (style, part) {
        (Trap | Jungle | WitchHouse, "bass" | "drums") => &[],
        (Lofi | HipHop | Pop | Ambient, "drums") => &["LDre Cozy Kit", "LDre Mellow Kit", "LDre Cafe Kit", "Late Nite Kit", "Dry Session Kit", "That Feel Kit"],
        (Lofi | HipHop | Pop | Ambient, "bass") => &["Electric Bass Soft", "Deep Bass", "Analog Bass", "Basic Mello Bass", "Low Vintage Bass", "Upright Bass"],
        (Lofi | HipHop | Pop | Ambient, "chords") => &["E-Piano Classic", "E-Piano Light", "E-Piano Wurli", "E-Piano Floating", "Grand Piano", "Childhood Home Piano", "Ac Piano Upright", "Warm Analog Pad", "Bloom Pad", "Organ Plush"],
        (Lofi | HipHop | Pop | Ambient, _) => &["Mellow Bells", "Basic Glide Lead", "Simple Pluck", "Basic Mallet", "Basic Bright Marimba", "Thumb Piano Tiny", "Synthetic Flute"],
        (Industrial | Darkwave, "drums") => &["DMX Core Kit", "LD Core Kit", "Cortex Kit", "Unseen Kit", "Combine Kit"],
        (Industrial | Darkwave, "bass") => &["Dark Bass", "Basic Reese Bass", "Drive Bass", "Caustic Bass", "Body Bass"],
        (Industrial | Darkwave | Jungle | WitchHouse, "chords") => &["Dark Corner Pad", "Dark Poly Pad", "Hallowed Pad", "Mourning Stories Pad", "Frozen Rings Pad", "M Tron Strings"],
        (Industrial | Darkwave | Jungle | WitchHouse, _) => &["Sunken Bells", "Tech Lead", "Basic Retro Lead", "Glass Pluck"],
        // the ones whose kick has weight, measured in Live
        (House | DarkTechno | Ebm, "drums") => &["909 Core Kit", "Garage Kit", "AG Techno Kit", "Street Mind Kit", "BNYX Boot Kit", "Rushmore Kit", "Loaded Kit", "Four AM Kit", "Strutter Kit", "Chicago Kit", "Fabrik Kit"],
        (_, "drums") => &["909 Core Kit", "707 Core Kit", "606 Core Kit", "505 Core Kit", "Chicago Kit", "DMX Core Kit", "Four AM Kit"],
        (_, "bass") => &["Analog Bass", "Basic Saw Bass", "Basic FM House Bass", "FM Pluck Bass", "Basic Jupo Bass", "Basic Analog Bass"],
        (_, "chords") => &["House Stab", "String Machine", "After Glow Pad", "Awakening Pad", "Stadium Pluck"],
        _ => &["Superstring Lead", "Basic Retro Lead", "Basic Glide Lead", "Tech Lead", "Snappy Pluck", "Glass Pluck"],
    }
}

/// The progressions a genre uses in this mode, or the mode's own.
fn progressions(genre: &str, mode: Mode) -> Vec<&'static str> {
    let own: Vec<&str> = craft(genre).map(|c| c.progs.iter().copied().filter(|p| p.split(' ').any(|n| n == "i") == mode.minor()).collect()).unwrap_or_default();
    if own.is_empty() { mode.progressions().to_vec() } else { own }
}

/// What the words already settled.
#[derive(Debug, Clone, Copy, Default)]
pub struct Given {
    pub bpm: bool,
    pub key: bool,
    /// major or minor named or implied (a key, a subgenre's mode, "major")
    pub mode: bool,
}

/// Before the brief is read: tempo, key, major or minor, how busy and dark, and the form (which
/// the brief then bends to the words).
pub fn roll_frame(spec: &mut Spec, given: Given, song: bool, genre: Option<&str>, r: &mut Rand) -> String {
    let own = genre.and_then(craft);
    if let Some(c) = own.filter(|_| !given.bpm) {
        spec.bpm = (c.bpm.0 + (c.bpm.1 - c.bpm.0) * r.unit()).round();
    } else if !given.bpm {
        let wide = if dance(spec.style) { 0.045 } else { 0.09 };
        spec.bpm = (spec.bpm * (1.0 + (r.unit() * 2.0 - 1.0) * wide)).round();
    }
    if !given.key {
        spec.root = if genre.and_then(crate::heavy::band).is_some() { r.pick(&crate::heavy::KEYS) } else { r.below(12) as u8 };
    }
    if !given.mode && !spec.style.is_dark() {
        spec.minor = r.chance(55);
    }
    spec.energy = (spec.energy + r.pick(&[-1, 0, 0, 1])).clamp(-2, 2);
    spec.dark = (spec.dark + r.pick(&[-1, 0, 0, 1])).clamp(-2, 2);
    spec.lead |= r.chance(60);
    if song {
        let (name, f) = form(r, spec, own.map(|c| c.forms).unwrap_or(&[]), genre.and_then(crate::heavy::band));
        spec.form = f;
        return name;
    }
    String::new()
}

/// A mode the words name or suggest.
pub fn mode_in(text: &str) -> Option<Mode> {
    let t = text.to_lowercase();
    // the longest name wins: "phrygian dominant" isn't phrygian
    let named = Mode::ALL.into_iter().filter(|m| !matches!(m, Mode::Ionian | Mode::Aeolian) && t.contains(m.name())).max_by_key(|m| m.name().len());
    named.or(t.contains("aeolian").then_some(Mode::Aeolian)).or(t.contains("ionian").then_some(Mode::Ionian))
}

fn mood_mode(t: &str, minor: bool) -> Option<Mode> {
    let has = |w: &[&str]| w.iter().any(|x| t.contains(x));
    if minor {
        if has(&["jazzy", "soulful", "funky", "groovy", "hypnotic"]) {
            return Some(Mode::Dorian);
        }
        if has(&["sinister", "menacing", "exotic", "spanish", "flamenco", "tense"]) {
            return Some(Mode::Phrygian);
        }
        if has(&["dramatic", "gothic", "tragic", "vampir", "haunt"]) {
            return Some(Mode::HarmonicMinor);
        }
    } else {
        if has(&["dreamy", "magical", "floating", "floaty", "wonder", "space"]) {
            return Some(Mode::Lydian);
        }
        if has(&["bluesy", "funky", "swagger", "road trip", "laid back", "laid-back"]) {
            return Some(Mode::Mixolydian);
        }
        if has(&["exotic", "spanish", "flamenco", "desert", "middle eastern"]) {
            return Some(Mode::PhrygianDominant);
        }
    }
    None
}

/// After the brief: mode, chords, pace, voicing, groove, bass, motif and sounds.
/// `asked` holds the sounds the words chose, `used` the names recent takes played.
pub fn roll_music(spec: &mut Spec, text: &str, form: String, genre: Option<&str>, asked: &BTreeMap<String, String>, used: &[String], r: &mut Rand) {
    let t = text.to_lowercase();
    let c = genre.and_then(craft);
    let heavy = genre.and_then(crate::heavy::band).is_some();
    let wabi = t.contains("wabi") || !heavy && r.chance(if dance(spec.style) { 5 } else { 12 });
    if wabi {
        spec.energy = (spec.energy - 1).max(-2);
    }
    // the genre's modes, in the major or minor asked for
    let modes: Vec<Mode> = c.map(|c| c.modes.iter().copied().filter(|m| m.minor() == spec.minor).collect()).unwrap_or_default();
    let given = spec.prog.is_some() || spec.heard.is_some();
    // chords given in words were read in the style's own scale: stay in it
    let own = Mode::ALL.into_iter().find(|m| m.minor() == spec.minor && m.scale() == spec.style.scale(spec.minor)).filter(|_| given);
    let mode = own.or_else(|| mode_in(&t)).or_else(|| mood_mode(&t, spec.minor).filter(|_| r.chance(75))).unwrap_or_else(|| if !modes.is_empty() { r.pick(&modes) } else { match (spec.minor, spec.style.is_dark()) {
        (true, true) => r.pick(&[Mode::Aeolian, Mode::Phrygian, Mode::Phrygian, Mode::HarmonicMinor, Mode::Dorian]),
        (true, false) => r.pick(&[Mode::Aeolian, Mode::Aeolian, Mode::Dorian, Mode::Dorian, Mode::HarmonicMinor]),
        (false, _) => r.pick(&[Mode::Ionian, Mode::Ionian, Mode::Ionian, Mode::Mixolydian, Mode::Lydian]),
    } });
    spec.minor = mode.minor();
    let pool = progressions(genre.unwrap_or(""), mode);
    // half the time a progression of its own, unless the genre lives on a vamp
    let still = c.is_some_and(|c| c.progs.iter().map(|p| p.split(' ').collect::<std::collections::BTreeSet<_>>().len()).sum::<usize>() * 2 <= c.progs.len() * 5);
    let prog = if given { String::new() } else if !still && r.chance(if c.is_some() { 45 } else { 60 }) { harmony::compose(mode, r) } else { r.pick(&pool).to_string() };
    let short = spec.bars < 8;
    let pace = if prog.split(' ').count() > 4 { if short { 2 } else { r.pick(&[0, 2]) } } else if short { r.pick(&[0, 0, 2, 3]) } else { r.pick(&[0, 0, 0, 1, 2, 3]) };
    let pace = if heavy { r.pick(&[0, 0, 1]) } else { pace };
    let grooves = grooves(spec.style).len();
    let beats = c.map(|c| c.beats.len()).unwrap_or(0);
    let swing = match spec.style {
        _ if c.is_some() => c.unwrap().swing * (0.75 + 0.5 * r.unit()),
        Style::Lofi | Style::HipHop => 0.03 + 0.1 * r.unit(),
        Style::House | Style::Pop => r.pick(&[0.0, 0.0, 0.03, 0.06]),
        _ => 0.0,
    };
    let comp_n = if wabi { r.pick(&[0, 3]) } else { r.below(5) as u8 };
    let bass = match spec.style {
        _ => r.pick(crate::bass::suits(spec.style, c.map(|c| c.bass))),
    };
    let bass = crate::bass::asked(&t).unwrap_or(bass);
    let sounds = band(spec, genre, comp_n, bass, wabi, asked, used, r);
    spec.roll = Some(Roll {
        mode,
        prog,
        pace,
        sevenths: match c {
            Some(c) => c.sevenths,
            None => spec.style.sevenths() || r.chance(35),
        },
        voicing: r.below(2) as u8,
        comp: comp_n,
        groove: if beats > 0 { 1 + r.below(beats) as u8 } else { r.below(grooves + 1) as u8 },
        bass,
        swing,
        motif: motif(r),
        answer: r.below(4) as u8,
        treat: 0,
        cadence: 0,
        sounds,
        fx: if wabi { WORN } else if heavy { 0 } else { r.below(7) as u8 },
        form,
        genre: genre.unwrap_or("").into(),
        wabi,
        touches: Vec::new(),
        color: 0,
        moves: Vec::new(),
        close: 0,
        slash: false,
        lean: false,
        to: 0,
        alone: false,
        flip: 0,
        flip_seed: 0,
        reverse: false,
        repitch: 0,
        rechop: 0,
        scene: String::new(),
    });
    // chords written out in the words are played as written
    harmony::give(spec, text, true);
    harmony::colour(spec, text, genre);
    // a preset that plays a chord from one key plays the same one everywhere
    if !asked.contains_key("chords") && shapes(spec) != 1 {
        for _ in 0..12 {
            let now = spec.roll.as_ref().and_then(|r| r.sounds.get("chords")).cloned().unwrap_or_default();
            if !crate::ears::one_key(now.split_once(':').map(|x| x.1).unwrap_or(&now)) {
                break;
            }
            let other = band(spec, genre, comp_n, bass, wabi, asked, used, r).remove("chords");
            spec.roll.as_mut().unwrap().sounds.extend(other.map(|s| ("chords".to_string(), s)));
        }
    }
    let touches = crate::engineer::roll(spec, &t);
    spec.roll.as_mut().unwrap().touches = touches;
    crate::flip::roll(spec, &t, asked, used);
    crate::dig::roll(spec, &t, asked, used);
}

/// The instruments for a take. `asked` holds the sounds the words chose.
fn band(spec: &Spec, genre: Option<&str>, comp_n: u8, bass: u8, wabi: bool, asked: &BTreeMap<String, String>, used: &[String], r: &mut Rand) -> BTreeMap<String, String> {
    // who plays it: the words' own choice, the genre's signature about half the time, otherwise
    // whatever in the library fits the part, the mood and the rest of the band
    let bare = |s: &str| s.split_once(':').map(|x| x.1).unwrap_or(s).to_string();
    let signature = genre.and_then(crate::lingo::genre).map(|g| g.sounds).unwrap_or(&[]);
    let world: Vec<&str> = signature.iter().filter_map(|x| x.1.split_once(':')).map(|x| x.1).collect();
    let hits = comp(spec.style, comp_n, spec.style == Style::Ambient, false);
    let (ears, taste) = (crate::ears::known(), crate::taste::load());
    let ask = crate::palette::Ask {
        style: spec.style,
        dark: spec.dark,
        energy: spec.energy,
        wabi,
        stabs: hits.iter().all(|h| h.1 < 0.6),
        genre: &world,
        bass,
        used,
        ears: &ears,
        taste: &taste,
    };
    let mut sounds: BTreeMap<String, String> = BTreeMap::new();
    let mut band: Vec<(&str, String)> = Vec::new();
    for part in ["drums", "kick", "bass", "chords", "lead"] {
        // only a heavy band has a kick of its own
        if part == "kick" && genre.and_then(|g| crate::heavy::gear(g, part)).is_none() {
            continue;
        }
        let (cat, own) = crate::producer::sounds(spec.style, part);
        let sign = signature.iter().find(|x| x.0 == part).map(|x| x.1).filter(|s| !crate::palette::plays_chords(&bare(s)));
        let known: Vec<&str> = own.iter().chain(more_sounds(spec.style, part)).copied().chain(sign.and_then(|s| s.split_once(':')).map(|x| x.1)).collect();
        let sound = match (asked.get(part), sign) {
            (Some(s), _) => s.clone(),
            // a heavy band is guitars, whatever else would fit
            (None, _) if genre.and_then(|g| crate::heavy::gear(g, part)).is_some() => r.pick(crate::heavy::gear(genre.unwrap(), part).unwrap()).to_string(),
            (None, Some(s)) if r.chance(50) && (part != "bass" || crate::palette::plays_line(&bare(s), bass) >= 0.0) => s.to_string(),
            _ => format!("{cat}:{}", crate::palette::choose(part, &ask, &known, &band, r).unwrap_or(own[0])),
        };
        band.push((part, bare(&sound)));
        sounds.insert(part.to_string(), sound);
    }
    sounds
}

/// The same music on other instruments: each part not in `keep` gets a new sound.
pub fn other_band(spec: &mut Spec, keep: &BTreeMap<String, String>, r: &mut Rand) {
    let Some(old) = spec.roll.clone() else { return };
    let used: Vec<String> = old.sounds.values().map(|s| s.split_once(':').map(|x| x.1).unwrap_or(s).to_string()).collect();
    let genre = Some(old.genre.as_str()).filter(|g| !g.is_empty());
    let mut new = band(spec, genre, old.comp, old.bass, old.wabi, keep, &used, r);
    // the kit is the same for both, so what you compare is the band
    if let Some(d) = old.sounds.get("drums") {
        new.insert("drums".into(), d.clone());
    }
    spec.roll.as_mut().unwrap().sounds = new;
}

/// Another sound for one part, fitting the rest of the band ("category:name").
pub fn another_sound(spec: &Spec, part: &str) -> Option<String> {
    let old = spec.roll.as_ref()?;
    let mut keep = old.sounds.clone();
    let was = keep.remove(part)?;
    if was.starts_with("mine:") {
        if let Some(s) = crate::dig::another(spec, part, &was) {
            return Some(s);
        }
    }
    let used = [was.split_once(':').map(|x| x.1).unwrap_or(&was).to_string()];
    let genre = Some(old.genre.as_str()).filter(|g| !g.is_empty());
    let mut r = Rand(fresh());
    (0..8).filter_map(|_| band(spec, genre, old.comp, old.bass, old.wabi, &keep, &used, &mut r).remove(part)).find(|s| *s != was)
}

/// The same take in another mode: new chords from it, and everything else as it was.
pub fn set_mode(spec: &mut Spec, m: Mode) {
    let Some(r) = spec.roll.as_mut() else { return };
    // (a genre's own progressions belong to its usual mode, so not those)
    let mut d = Rand(fresh());
    (r.mode, r.prog) = (m, if d.chance(50) { d.pick(m.progressions()).into() } else { harmony::compose(m, &mut d) });
    r.moves.clear();
    spec.minor = m.minor();
    spec.prog = None;
}

/// New music for a spec that has been rolled before (another take, a new style or mode).
pub fn reroll(spec: &mut Spec, text: &str) {
    if let Some(old) = spec.roll.take() {
        // a genre named now, or the one it had if it still fits the style
        let genre = crate::lingo::genre(text).map(|g| g.names[0]).or_else(|| crate::lingo::genre(&old.genre).filter(|g| g.base == spec.style).map(|g| g.names[0]));
        roll_music(spec, text, old.form.clone(), genre, &BTreeMap::new(), &played(&recent()), &mut Rand(fresh()));
        if old.wabi {
            set_wabi(spec, true);
        }
        // your own chords stay yours
        if let Some(r) = spec.roll.as_mut().filter(|r| harmony::given(&old) && !harmony::given(r) && r.mode.minor() == old.mode.minor()) {
            (r.mode, r.prog, r.moves) = (old.mode, old.prog, old.moves);
        }
        remember(&fingerprint(spec));
    }
}

/// Effects a take can roll for the chords and the lead instead of the style's.
pub fn fx(n: u8, part: &str) -> Option<&'static [&'static str]> {
    if n == WORN {
        return match part {
            "chords" => Some(&["Tape Flutter"]),
            "lead" => Some(&["Vintage Tape Channel"]),
            _ => None,
        };
    }
    let i = (n as usize).checked_sub(1)?;
    match part {
        "chords" => [&["Dark Hall"][..], &["Tape Flutter"], &["Ensemble Deep"], &["Dub Echo"], &["Warm Ensemble"], &["Dark Medium Room"]].get(i).copied(),
        "lead" => [&["Ping"][..], &["Slap Back"], &["Dub Echo"], &["Vintage Tape Channel"], &["Space Reverb"], &["Chorus Classic", "Longest Ping Pong"]].get(i).copied(),
        _ => None,
    }
}

/// How a section bends the take: its own progression from the same mode, how it cadences and
/// what it does with the motif.
pub fn section(roll: &Roll, seed: u64, kind: &str) -> Roll {
    let mut s = roll.clone();
    s.scene = kind.to_string();
    // (the verse's chords are in the dice: new ones there are new ones everywhere)
    let mut r = Rand(seed ^ kind.bytes().chain(roll.prog.bytes()).fold(3u64, |h, b| h.wrapping_mul(131).wrapping_add(b as u64)));
    if !matches!(kind, "verse" | "intro" | "outro" | "solo") && !s.prog.is_empty() && !harmony::given(roll) {
        let mut others = progressions(&roll.genre, roll.mode);
        others.retain(|p| *p != roll.prog);
        if others.is_empty() {
            others = roll.mode.progressions().iter().copied().filter(|p| *p != roll.prog).collect();
        }
        // a song that wrote its own verse writes its own chorus
        let composed = !progressions(&roll.genre, roll.mode).contains(&roll.prog.as_str());
        s.prog = if composed { (0..20).map(|_| harmony::compose(roll.mode, &mut r)).find(|p| *p != roll.prog).unwrap_or_else(|| others[0].into()) } else { r.pick(&others).into() };
        if s.prog.split(' ').count() > 4 && s.pace != 2 {
            s.pace = 0;
        }
    }
    (s.cadence, s.treat) = match kind {
        "chorus" | "drop" => (1, 3),
        "outro" => (1, 2),
        "prechorus" => (2, 0),
        "bridge" => (2, 1),
        "breakdown" => (2, 2),
        "solo" => (1, 1),
        "verse" => (2, 0),
        _ => (0, 0),
    };
    // a riff doesn't resolve: it stops
    if crate::heavy::band(&roll.genre).is_some() {
        s.cadence = 0;
    }
    // chords given in words are played as given; only the very end may come home
    if harmony::given(roll) && kind != "outro" {
        s.cadence = 0;
    }
    if matches!(kind, "chorus" | "drop") {
        s.comp = roll.comp.wrapping_add(1);
    }
    s
}

/// What a take was, short enough to keep and compare.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fingerprint {
    pub style: String,
    pub key: String,
    pub bpm: u16,
    pub prog: String,
    pub form: String,
    pub groove: u8,
    pub motif: String,
    /// the instruments, by name
    #[serde(default)]
    pub sounds: Vec<String>,
}

/// The instruments of the last dozen takes: a new one reaches for others.
pub fn played(takes: &[Fingerprint]) -> Vec<String> {
    takes.iter().rev().take(12).flat_map(|t| t.sounds.iter().cloned()).collect()
}

pub fn fingerprint(spec: &Spec) -> Fingerprint {
    let r = spec.roll.as_ref();
    Fingerprint {
        style: format!("{} {}", spec.style.name(), r.map(|r| r.genre.as_str()).unwrap_or("")).trim().into(),
        key: format!("{} {}", crate::producer::NAMES[spec.root as usize % 12], r.map(|r| r.mode.name()).unwrap_or("")),
        bpm: spec.bpm.round() as u16,
        prog: r.map(|r| r.prog.clone()).unwrap_or_default(),
        form: spec.form.iter().map(|s| format!("{}{}", s.kind, s.bars)).collect::<Vec<_>>().join(" "),
        groove: r.map(|r| r.groove).unwrap_or(0),
        motif: r.map(|r| r.motif.iter().map(|m| format!("{}:{}", m.0, m.2)).collect::<Vec<_>>().join(" ")).unwrap_or_default(),
        sounds: r.map(|r| r.sounds.values().map(|s| s.split_once(':').map(|x| x.1).unwrap_or(s).to_string()).collect()).unwrap_or_default(),
    }
}

/// How alike two takes are: the tune and the chords weigh most (0..=10).
pub fn alike(a: &Fingerprint, b: &Fingerprint) -> u8 {
    let kinds = |f: &str| f.chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
    let y = |c: bool, w: u8| if c { w } else { 0 };
    y(a.motif == b.motif, 3)
        + y(a.prog == b.prog && !a.prog.is_empty(), 2)
        + y(a.form == b.form && !a.form.is_empty(), 1)
        + y(kinds(&a.form) == kinds(&b.form) && !a.form.is_empty(), 1)
        + y(a.style == b.style, 1)
        + y(a.key == b.key, 1)
        + y(a.bpm.abs_diff(b.bpm) <= 2, 1)
}

const KEEP: usize = 60;

/// Roll takes until one is unlike the recent ones (at most a style and two smaller things in
/// common); if the words pin too much for that, the least alike of 24.
pub fn unlike<T>(recent: &[Fingerprint], mut roll: impl FnMut() -> (T, Fingerprint)) -> (T, Fingerprint) {
    let mut best: Option<(u8, (T, Fingerprint))> = None;
    for _ in 0..24 {
        let take = roll();
        let worst = recent.iter().rev().take(KEEP).map(|f| alike(f, &take.1)).max().unwrap_or(0);
        if worst <= 3 {
            return take;
        }
        if best.as_ref().is_none_or(|b| worst < b.0) {
            best = Some((worst, take));
        }
    }
    best.unwrap().1
}

fn takes_path() -> std::path::PathBuf {
    crate::memory::path().with_file_name("takes.jsonl")
}

/// The takes remembered, oldest first.
pub fn recent() -> Vec<Fingerprint> {
    std::fs::read_to_string(takes_path()).map(|s| s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
}

/// Remember a take, keeping the last sixty.
pub fn remember(f: &Fingerprint) {
    let mut all = recent();
    all.push(f.clone());
    let from = all.len().saturating_sub(KEEP);
    let text: String = all[from..].iter().filter_map(|x| serde_json::to_string(x).ok()).map(|l| l + "\n").collect();
    if let Some(dir) = takes_path().parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(takes_path(), text);
}

/// The take in a line, for the report.
pub fn describe(spec: &Spec) -> String {
    let Some(r) = &spec.roll else { return String::new() };
    let mut v = vec![format!("{} {}, {:.0} BPM", crate::producer::spell(crate::producer::NAMES[spec.root as usize % 12], spec.flat_key()), r.mode.name(), spec.bpm)];
    if !r.prog.is_empty() {
        v.push(format!("{} = {} ({})", harmony::numerals(r).join(" "), harmony::named(spec), ["a chord a bar", "each held two bars", "two a bar", "speeding up in the third bar"][r.pace as usize % 4]));
    }
    if !spec.form.is_empty() {
        v.push(format!("{}{}", if r.form.is_empty() { String::new() } else { format!("{}: ", r.form) }, spec.form.iter().map(|s| format!("{} {}", s.kind, s.bars)).collect::<Vec<_>>().join(" · ")));
    }
    let heavy = crate::heavy::says(spec);
    let riffs = heavy.is_some();
    v.extend(heavy);
    if !riffs || r.bass != 3 {
        v.push(crate::bass::name(r.bass).into());
    }
    v.extend(crate::flip::says(spec));
    v.extend(crate::dig::says(spec));
    v.extend(crate::dig::whys(spec));
    v.extend(harmony::MOVES.iter().filter(|m| r.moves.iter().any(|x| x == m.name)).map(|m| m.says.split(':').next().unwrap_or(m.says).to_string()));
    if r.slash {
        v.push("inversions in the bass".into());
    }
    if !riffs {
        v.push(if r.voicing == 1 { "open voicings" } else { "close voicings" }.into());
        v.push(format!("groove {}", r.groove + 1));
    }
    let on = |p: &str| r.sounds.get(p).map(|s| s.split_once(':').map(|x| x.1).unwrap_or(s).to_string());
    v.push(["bass", "chords", "lead"].iter().filter(|p| **p != "lead" || spec.lead).filter_map(|p| on(p).map(|s| format!("{s} on the {p}"))).chain(on("drums")).chain(on("kick")).collect::<Vec<_>>().join(", "));
    v.extend(crate::engineer::touches(spec).iter().map(|t| t.says.to_string()));
    if r.wabi {
        v.push("wabi-sabi: loose, sparse, worn tape, left a little unfinished".into());
    }
    crate::dig::clean(&format!("this take: {}{}", if r.genre.is_empty() { String::new() } else { format!("{} · ", r.genre) }, v.join(" · ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::producer::{parse_as, section_spec, sketch};

    /// Rolled specs across every style, minor and major.
    fn specs() -> Vec<Spec> {
        let mut v = Vec::new();
        for (i, st) in Style::ALL.iter().enumerate() {
            for k in 0..30u64 {
                let mut r = Rand(i as u64 * 1000 + k);
                let mut s = parse_as("8 bars", *st, None);
                let f = roll_frame(&mut s, Given::default(), true, None, &mut r);
                s.lead = true;
                roll_music(&mut s, "", f, None, &BTreeMap::new(), &[], &mut r);
                s.roll.as_mut().unwrap().wabi = false;
                v.push(s);
            }
        }
        v
    }

    #[test]
    fn every_numeral_reads() {
        for m in Mode::ALL {
            for p in m.progressions() {
                let n = p.split(' ').count();
                assert!(n == 4 || n == 8, "{p}");
                assert!(p.split(' ').all(|x| numeral(x).is_some()), "{p}");
            }
        }
        assert_eq!(numeral("V/vi"), Some((4, [0, 4, 7])));
        assert_eq!(numeral("bVI"), Some((8, [0, 4, 7])));
        assert_eq!(numeral("ii°"), Some((2, [0, 3, 6])));
    }

    #[test]
    fn sections_end_on_their_cadence() {
        for s in specs() {
            for (kind, last) in [("chorus", true), ("outro", true), ("prechorus", false), ("bridge", false)] {
                let (sec, _) = section_spec(&s, kind);
                let h = harmony(&sec).unwrap();
                let r = sec.roll.as_ref().unwrap();
                let home = s.root % 12;
                let pull = (s.root + numeral(r.mode.pull()).unwrap().0) % 12;
                assert_eq!(h[h.len() - 1].first[0], if last { home } else { pull }, "{kind} {}", r.prog);
                if last {
                    assert_eq!(h[h.len() - 2].first[0], pull);
                }
            }
        }
    }

    #[test]
    fn strong_beats_carry_chord_tones() {
        for s in specs() {
            let h = harmony(&s).unwrap();
            for (bar, c) in h.iter().enumerate() {
                let tune = melody(s.roll.as_ref().unwrap(), &s, bar, c);
                for (i, &(p, at, dur)) in tune.iter().enumerate() {
                    let pcs = if at >= 2.0 { c.second.as_ref().unwrap_or(&c.first) } else { &c.first };
                    // a leaning note falls by step onto a chord tone straight after
                    let leans = s.roll.as_ref().unwrap().lean && tune.get(i + 1).is_some_and(|n| n.0 < p && p - n.0 <= 3 && pcs.contains(&(n.0 % 12)));
                    if leans {
                        continue;
                    }
                    if at == 0.0 || at == 2.0 {
                        assert!(pcs.contains(&(p % 12)), "{} at {at}", p);
                    } else {
                        assert!(pcs.contains(&(p % 12)) || s.scale().contains(&((p + 12 - s.root) % 12)), "{p} is out of the mode");
                    }
                    assert!((50..=100).contains(&p) && dur > 0.0);
                }
            }
        }
    }

    #[test]
    fn chords_move_smoothly() {
        let (mut total, mut n) = (0.0f32, 0);
        for s in specs().iter().filter(|s| s.style == Style::Pop) {
            let mut s = s.clone();
            let r = s.roll.as_mut().unwrap();
            (r.voicing, r.comp, r.pace) = (0, 0, 0);
            s.energy = 0;
            let sk = sketch(&s);
            let chords = &sk.parts.iter().find(|p| p.name == "chords").unwrap().notes;
            let at = |b: usize| chords.iter().filter(|x| (x.start / 4.0) as usize == b).map(|x| x.pitch).collect::<Vec<_>>();
            for b in 1..s.bars {
                let (was, now) = (at(b - 1), at(b));
                let step = now.iter().map(|p| was.iter().map(|q| p.abs_diff(*q)).min().unwrap()).max().unwrap();
                assert!(step <= 7, "a voice jumps {step} semitones: {was:?} {now:?}");
                total += now.iter().map(|p| was.iter().map(|q| p.abs_diff(*q)).min().unwrap() as f32).sum::<f32>() / now.len() as f32;
                n += 1;
            }
        }
        assert!(total / (n as f32) < 2.5, "voices move {} on average", total / n as f32);
    }

    #[test]
    fn a_history_entry_forces_a_new_roll() {
        let s = specs();
        let old = fingerprint(&s[0]);
        let mut k = 0;
        let (_, f) = unlike(std::slice::from_ref(&old), || {
            k += 1;
            ((), fingerprint(&s[if k == 1 { 0 } else { 45 }]))
        });
        assert!(k == 2 && f != old);
    }

    #[test]
    fn a_section_is_not_the_verse_again() {
        for s in specs() {
            let r = s.roll.as_ref().unwrap();
            let c = section(r, s.seed, "chorus");
            assert!(c.prog != r.prog && c.motif == r.motif && c.treat != r.treat);
        }
    }
}
