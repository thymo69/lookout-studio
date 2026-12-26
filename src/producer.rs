//! The producer: from "an 85 BPM lofi sketch in D minor" to tracks and clips in the DAW.
//!
//! Two halves: a small music engine (key, style -> chords, bass, drums, lead as MIDI notes; pure and
//! tested) and a builder that writes those parts into Ableton Live through AbletonOSC. It only
//! ever creates or reuses its own "Lookout ..." tracks; it never deletes yours.

use crate::osc::{Arg, Batch, Daw};
use serde_json::{json, Value};

pub const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const MAJOR: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const MINOR: [u8; 7] = [0, 2, 3, 5, 7, 8, 10];
const PHRYGIAN: [u8; 7] = [0, 1, 3, 5, 7, 8, 10];
const HARMONIC_MINOR: [u8; 7] = [0, 2, 3, 5, 7, 8, 11];
pub(crate) const TOM: u8 = 45;
const CRASH: u8 = 49;
pub(crate) const RIDE: u8 = 51;

// General MIDI drum notes (what Live's Drum Racks map by default)
pub(crate) const KICK: u8 = 36;
pub(crate) const RIM: u8 = 37;
pub(crate) const SNARE: u8 = 38;
pub(crate) const CLAP: u8 = 39;
pub(crate) const HAT: u8 = 42;
pub(crate) const OPEN_HAT: u8 = 46;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    pub pitch: u8,
    /// in beats from the clip start
    pub start: f32,
    pub dur: f32,
    pub vel: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Style {
    Lofi,
    House,
    HipHop,
    Trap,
    Pop,
    Ambient,
    Industrial,
    Ebm,
    Jungle,
    Darkwave,
    WitchHouse,
    DarkTechno,
    Synthwave,
}

impl Style {
    // the dark styles come first so "witch house" isn't read as house, "dark techno" as techno
    pub const ALL: [Style; 13] = [Style::Industrial, Style::Ebm, Style::Jungle, Style::Darkwave, Style::WitchHouse, Style::DarkTechno, Style::Synthwave, Style::Lofi, Style::House, Style::HipHop, Style::Trap, Style::Pop, Style::Ambient];
    /// The darker, niche styles: lower register, minor modes, harder sounds by default.
    pub fn is_dark(self) -> bool {
        matches!(self, Style::Industrial | Style::Ebm | Style::Jungle | Style::Darkwave | Style::WitchHouse | Style::DarkTechno)
    }
    /// The scale chords and melodies are drawn from. Dark styles bend minor: phrygian (the flat
    /// second: industrial, EBM, dark techno), harmonic minor (witch house), natural minor otherwise.
    pub fn scale(self, minor: bool) -> [u8; 7] {
        if !minor {
            return MAJOR;
        }
        match self {
            Style::Industrial | Style::Ebm | Style::DarkTechno => PHRYGIAN,
            Style::WitchHouse => HARMONIC_MINOR,
            _ => MINOR,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Style::Lofi => "lofi",
            Style::House => "house",
            Style::HipHop => "hiphop",
            Style::Trap => "trap",
            Style::Pop => "pop",
            Style::Ambient => "ambient",
            Style::Industrial => "industrial",
            Style::Ebm => "ebm",
            Style::Jungle => "jungle",
            Style::Darkwave => "darkwave",
            Style::WitchHouse => "witchhouse",
            Style::DarkTechno => "darktechno",
            Style::Synthwave => "synthwave",
        }
    }
    pub fn parse(s: &str) -> Option<Style> {
        let s = s.to_lowercase().replace(['-', ' '], "");
        Style::ALL.into_iter().find(|x| s.contains(x.name())).or(match s.as_str() {
            x if x.contains("retrowave") || x.contains("outrun") || x.contains("synthpop") || x.contains("80s") || x.contains("eighties") || x.contains("vaporwave") || x.contains("chillwave") => Some(Style::Synthwave),
            x if x.contains("dnb") || x.contains("drumandbass") || x.contains("drum&bass") || x.contains("breakbeat") || x.contains("amen") || x.contains("ragga") => Some(Style::Jungle),
            x if x.contains("aggrotech") || x.contains("futurepop") || x.contains("newbeat") || x.contains("electroindustrial") => Some(Style::Ebm),
            x if x.contains("noise") || x.contains("powernoise") || x.contains("rhythmic") => Some(Style::Industrial),
            x if x.contains("goth") || x.contains("postpunk") || x.contains("coldwave") || x.contains("minimalwave") => Some(Style::Darkwave),
            x if x.contains("witch") || x.contains("drag") => Some(Style::WitchHouse),
            x if x.contains("techno") || x.contains("warehouse") => Some(Style::DarkTechno),
            x if x.contains("boombap") || x.contains("rap") && !x.contains("trap") => Some(Style::HipHop),
            x if x.contains("dance") || x.contains("disco") => Some(Style::House),
            x if x.contains("chill") || x.contains("jazz") => Some(Style::Lofi),
            x if x.contains("drone") || x.contains("pad") || x.contains("cinematic") => Some(Style::Ambient),
            _ => None,
        })
    }
    /// A typical tempo when none is given.
    pub fn default_bpm(self) -> f32 {
        match self {
            Style::Lofi => 82.0,
            Style::House => 124.0,
            Style::HipHop => 90.0,
            Style::Trap => 140.0,
            Style::Pop => 110.0,
            Style::Ambient => 70.0,
            Style::Industrial => 122.0,
            Style::Ebm => 126.0,
            Style::Jungle => 170.0,
            Style::Darkwave => 118.0,
            Style::WitchHouse => 70.0,
            Style::DarkTechno => 132.0,
            Style::Synthwave => 108.0,
        }
    }
    pub fn sevenths(self) -> bool {
        matches!(self, Style::Lofi | Style::HipHop | Style::Ambient)
    }
    /// Bare root + fifth ("power chords"): no third to soften it.
    pub fn fifths(self) -> bool {
        matches!(self, Style::Industrial | Style::DarkTechno)
    }
    /// Scale degrees (0 = tonic) of the progression, one chord per bar.
    fn progression(self, minor: bool) -> [usize; 4] {
        match (self, minor) {
            (Style::Lofi, false) | (Style::HipHop, false) => [1, 4, 0, 5],
            (Style::Lofi, true) => [0, 3, 5, 4],
            (Style::HipHop, true) => [0, 3, 0, 4],
            (Style::Pop, false) => [0, 4, 5, 3],
            (Style::Pop, true) | (Style::House, true) => [0, 5, 2, 6],
            (Style::House, false) | (Style::Trap, false) => [5, 3, 0, 4],
            (Style::Trap, true) => [0, 5, 0, 6],
            (Style::Ambient, false) => [0, 3, 5, 3],
            (Style::Ambient, true) => [0, 5, 3, 0],
            // i bII i bVII: the phrygian lurch
            (Style::Industrial, _) => [0, 1, 0, 6],
            // a drone on i, then VI VII
            (Style::Ebm, _) => [0, 0, 5, 6],
            // two bars of i, two of VI
            (Style::Jungle, _) => [0, 0, 5, 3],
            // i VI III VII
            (Style::Darkwave, _) => [0, 5, 2, 6],
            // i iv V i (harmonic minor's major V)
            (Style::WitchHouse, _) => [0, 3, 4, 0],
            // i i bII i
            (Style::DarkTechno, _) => [0, 0, 1, 0],
            // I vi IV V; minor: i VI III VII
            (Style::Synthwave, false) => [0, 5, 3, 4],
            (Style::Synthwave, true) => [0, 5, 2, 6],
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Spec {
    pub root: u8,
    pub minor: bool,
    pub bpm: f32,
    pub style: Style,
    pub bars: usize,
    pub seed: u64,
    pub lead: bool,
    /// -2 (sparse) ..= 2 (busy): hat density, bass pickups, chord rhythm
    #[serde(default)]
    pub energy: i8,
    /// -2 (bright) ..= 2 (dark): register and velocity of chords and lead
    #[serde(default)]
    pub dark: i8,
    /// start the progression this many bars in (a bridge starts somewhere else)
    #[serde(default)]
    pub shift: usize,
    /// chord names heard from the player (one per bar, looped) instead of the style's progression
    #[serde(default)]
    pub heard: Option<Vec<String>>,
    /// a chopped breakbeat (a sliced loop in Simpler) on its own track
    #[serde(default)]
    pub breaks: bool,
    /// a crash on the first beat (a section starting)
    #[serde(default)]
    pub crash: bool,
    /// this section's own progression (scale degrees, a chord a bar) instead of the style's
    #[serde(default)]
    pub prog: Option<[usize; 4]>,
    /// the song's own form when the words asked for one (sections, lengths, key change, fade);
    /// empty = the style's usual form (`song_form`)
    #[serde(default)]
    pub form: Vec<Section>,
    /// fade this clip out (velocities fall away over its length): an outro that "fades out"
    #[serde(default)]
    pub fade: bool,
    /// this take's own music: mode, chords, motif, groove, bass, sounds (`theory`); None = the
    /// style's fixed patterns (sessions from before, and sketches of what you played)
    #[serde(default)]
    pub roll: Option<crate::theory::Roll>,
}

/// One section of a song asked for in words: its kind ("intro", "verse", "prechorus", "chorus",
/// "drop", "breakdown", "bridge", "solo", "outro"), length in bars, semitones up (a key change),
/// whether it fades out, and the only parts that play in it (empty = the kind's usual parts).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Section {
    pub kind: String,
    pub bars: usize,
    #[serde(default)]
    pub lift: u8,
    #[serde(default)]
    pub fade: bool,
    #[serde(default)]
    pub only: Vec<String>,
    /// -3 (barely there) ..= 3 (everything): how hard this section goes, on top of its kind
    #[serde(default)]
    pub push: i8,
    /// darker (+) or brighter (-) than the song
    #[serde(default)]
    pub dark: i8,
    /// how many times it has been rewritten: its own chords and turn of the tune (0 = as rolled)
    #[serde(default)]
    pub turn: u8,
}

impl Spec {
    pub fn key_name(&self) -> String {
        format!("{} {}", spell(NAMES[self.root as usize], self.flat_key()), if self.minor { "minor" } else { "major" })
    }
    /// The scale in use: the take's mode, or the style's own major or minor.
    pub fn scale(&self) -> [u8; 7] {
        match &self.roll {
            Some(r) if r.mode.minor() == self.minor => r.mode.scale(),
            _ => self.style.scale(self.minor),
        }
    }
    /// Keys written with flats: F Bb Eb Ab Db Gb major, D G C F Bb Eb minor.
    pub fn flat_key(&self) -> bool {
        use crate::theory::Mode::*;
        // the major key with the same notes: a mode is written with its signature
        let up = match self.roll.as_ref().map(|r| r.mode).filter(|m| m.minor() == self.minor) {
            Some(Dorian) => 10,
            Some(Phrygian | PhrygianDominant) => 8,
            Some(Lydian) => 7,
            Some(Mixolydian) => 5,
            _ if self.minor => 3,
            _ => 0,
        };
        let major_root = (self.root + up) % 12;
        [5, 10, 3, 8, 1, 6].contains(&major_root)
    }
}

/// A note or chord name with sharps written as flats in a flat key ("A#m7" -> "Bbm7").
pub fn spell(name: &str, flat: bool) -> String {
    if !flat {
        return name.to_string();
    }
    const F: [(&str, &str); 5] = [("C#", "Db"), ("D#", "Eb"), ("F#", "Gb"), ("G#", "Ab"), ("A#", "Bb")];
    for (sh, fl) in F {
        if let Some(rest) = name.strip_prefix(sh) {
            return format!("{fl}{rest}");
        }
    }
    name.to_string()
}

/// Parse a key like "D minor", "Dm", "F# major", "Bb", "c#m".
pub fn parse_key(s: &str) -> Option<(u8, bool)> {
    let s = s.trim();
    let mut chars = s.chars();
    let letter = chars.next()?.to_ascii_uppercase();
    let mut root = NAMES.iter().position(|n| n.starts_with(letter) && n.len() == 1)? as i32;
    let rest: String = chars.collect();
    let mut rest = rest.as_str();
    if rest.starts_with('#') || rest.starts_with('♯') {
        root += 1;
        rest = &rest[rest.chars().next().unwrap().len_utf8()..];
    } else if rest.starts_with('b') || rest.starts_with('♭') {
        root -= 1;
        rest = &rest[rest.chars().next().unwrap().len_utf8()..];
    }
    let r = rest.trim().to_lowercase();
    let minor = r.starts_with("m") && !r.starts_with("maj") || r.starts_with("min");
    Some((root.rem_euclid(12) as u8, minor))
}

/// Read a free-text request ("lofi beat in D minor at 85 bpm, 8 bars") into a spec.
/// Plain words asking for a new beat or song in Live: "make a lofi hiphop beat in ableton",
/// "produce a dark techno track at 130 bpm". Not a recreation of something heard ("this song",
/// "listen") and not a change to the last one ("make it darker").
pub fn wants_sketch(q: &str) -> bool {
    let l = q.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| l.contains(x));
    !l.starts_with('/')
        && !l.starts_with("make it")
        && has(&["make", "create", "build", "produce", "write", "give me", "sketch", "cook up", "start", "compose", "craft", "generate", "come up with", "put together"])
        && has(&["beat", "song", "track", "loop", "groove", "tune", "instrumental", "riddim", "piece", "anthem", "composition", "ballad", "banger", "score", "soundtrack", "theme", "jingle"])
        && !has(&["this song", "this track", "this tune", "listen", "recreate", "remake", "what's playing", "whats playing"])
}

/// The tempo and length named in the words: "at 85 bpm", "128", "8 bars".
pub fn bpm_bars_in(t: &str) -> (Option<f32>, Option<usize>) {
    let t = t.to_lowercase();
    let words: Vec<&str> = t.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).collect();
    let mut bpm = None;
    let mut bars = None;
    for (i, w) in words.iter().enumerate() {
        let num: String = w.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        if let Ok(n) = num.parse::<f32>() {
            let next = words.get(i + 1).copied().unwrap_or("");
            if w.ends_with("bpm") || next.starts_with("bpm") || (60.0..=200.0).contains(&n) && !next.starts_with("bar") && !w.contains("808") && !w.contains("909") {
                bpm = Some(n);
            } else if w.ends_with("bars") || next.starts_with("bar") {
                bars = Some(n as usize);
            }
        }
    }
    (bpm, bars)
}

/// Read a request into a spec. The style comes from the words (a style, a subgenre, a nearby
/// genre, a cue or a tempo: `lingo::choose`); with nothing to go on, the words themselves seed
/// one. There is no default style: callers with the sky to hand re-pick with `parse_as`.
pub fn parse_request(text: &str) -> Spec {
    let (bpm, _) = bpm_bars_in(text);
    let (style, _, gn) = crate::lingo::choose(text, bpm);
    parse_as(text, style, gn)
}

/// A key in the words: "in D minor", "key of F#".
pub fn key_named(text: &str) -> Option<(u8, bool)> {
    let t = text.to_lowercase();
    let words: Vec<&str> = t.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).collect();
    for (i, w) in words.iter().enumerate() {
        if (*w == "in" || *w == "of") && i + 1 < words.len() {
            let cand = format!("{} {}", words[i + 1], words.get(i + 2).copied().unwrap_or(""));
            if let Some(k) = parse_key(&cand).filter(|_| words[i + 1].len() <= 3 && words[i + 1].chars().next().map(|c| "abcdefg".contains(c)).unwrap_or(false)) {
                return Some(k);
            }
        }
    }
    None
}

/// `parse_request` with the style decided (and the subgenre it came from, for tempo and mood).
pub fn parse_as(text: &str, style: Style, gn: Option<&crate::lingo::Genre>) -> Spec {
    let t = text.to_lowercase();
    let (bpm, bars) = bpm_bars_in(&t);
    let key = key_named(&t);
    // each style's usual home when no key is given
    let key_named = key.is_some();
    let (root, minor) = key.unwrap_or(match style {
        Style::Industrial | Style::Darkwave => (4, true),
        Style::Jungle | Style::DarkTechno => (5, true),
        Style::WitchHouse => (1, true),
        // major-leaning styles start in C, the rest in A minor
        Style::Pop | Style::House | Style::Synthwave if gn.and_then(|g| g.minor) == Some(false) => (0, false),
        _ => (9, true),
    });
    // a subgenre's own mode when no key is named; the dark styles live in minor unless major is
    // asked for by name
    let minor = if key_named { minor } else { gn.and_then(|g| g.minor).unwrap_or(minor) };
    let minor = minor || style.is_dark() && !t.contains("major");
    Spec {
        root,
        minor,
        bpm: bpm.unwrap_or(gn.map(|g| g.bpm).unwrap_or(style.default_bpm())).clamp(40.0, 220.0),
        style,
        bars: bars.unwrap_or(8).clamp(1, 32),
        seed: t.bytes().fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(b as u64)),
        lead: t.contains("lead") || t.contains("melod") || t.contains("full"),
        energy: gn.map(|g| g.energy).unwrap_or(0),
        dark: ((if style.is_dark() || t.contains("dark") || t.contains("sinister") || t.contains("evil") { 1 } else { 0 }) + gn.map(|g| g.dark).unwrap_or(0)).clamp(-2, 2),
        shift: 0,
        heard: None,
        breaks: gn.is_some_and(|g| g.breaks) || (style == Style::Jungle || t.contains("breakbeat") || t.contains("breaks") || t.contains("chop") || t.contains("amen")) && !t.contains("no break"),
        crash: false,
        prog: None,
        form: Vec::new(),
        fade: false,
        roll: None,
    }
}

/// Small deterministic randomness for humanizing.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f32) / (1u64 << 31) as f32
    }
    /// -1..1
    fn wobble(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }
}

fn hum(rng: &mut Rng, v: u8, amt: f32) -> u8 {
    (v as f32 + rng.wobble() * amt).clamp(1.0, 127.0) as u8
}

/// The chord on scale degree `d` as pitch classes above C (root first).
fn chord_pcs(spec: &Spec, d: usize) -> Vec<u8> {
    let scale = spec.scale();
    if spec.style.fifths() {
        return vec![(spec.root + scale[d % 7]) % 12, (spec.root + scale[(d + 4) % 7]) % 12];
    }
    let n = if spec.style.sevenths() { 4 } else { 3 };
    (0..n).map(|i| (spec.root + scale[(d + 2 * i) % 7]) % 12).collect()
}

/// Pitch classes of a chord name like "Am7", "F#", "Bbmaj7", "C/E" (root first; the slash bass is dropped).
pub fn chord_pcs_from_name(name: &str) -> Option<Vec<u8>> {
    let name = name.split('/').next()?.trim();
    let (root, minor_hint) = {
        let mut ch = name.chars();
        let l = ch.next()?.to_ascii_uppercase();
        let mut r = NAMES.iter().position(|n| n.len() == 1 && n.starts_with(l))? as i32;
        let rest: String = ch.collect();
        let rest = if let Some(x) = rest.strip_prefix('#') { r += 1; x.to_string() } else if let Some(x) = rest.strip_prefix('b') { r -= 1; x.to_string() } else { rest };
        (r.rem_euclid(12) as u8, rest)
    };
    // the richer chords the composer writes, which the listener doesn't look for
    const MORE: &[(&str, &[u8])] = &[("13", &[0, 4, 7, 10, 2, 9]), ("m11", &[0, 3, 7, 10, 2, 5]), ("7b9", &[0, 4, 7, 10, 1]), ("7sus4", &[0, 5, 7, 10]), ("9sus4", &[0, 5, 7, 10, 2]), ("69", &[0, 4, 7, 9, 2]), ("m(maj7)", &[0, 3, 7, 11])];
    let shape = crate::chords::SHAPES.iter().chain(MORE).find(|(suf, _)| *suf == minor_hint.as_str()).map(|x| x.1).or_else(|| if minor_hint.starts_with('m') && !minor_hint.starts_with("maj") { Some(&[0u8, 3, 7][..]) } else { Some(&[0u8, 4, 7][..]) })?;
    Some(shape.iter().map(|i| (root + i) % 12).collect())
}

/// The key that fits a chord loop best: most chord tones in the scale, tonic on a chord root
/// (the first chord counts double).
pub fn key_from_chords(names: &[String]) -> (u8, bool) {
    let chords: Vec<Vec<u8>> = names.iter().filter_map(|n| chord_pcs_from_name(n)).collect();
    let mut best = (f32::MIN, 9u8, true);
    for root in 0..12u8 {
        for minor in [false, true] {
            let scale: Vec<u8> = (if minor { MINOR } else { MAJOR }).iter().map(|x| (root + x) % 12).collect();
            let mut score = 0.0;
            for (i, c) in chords.iter().enumerate() {
                score += c.iter().filter(|p| scale.contains(p)).count() as f32 - c.iter().filter(|p| !scale.contains(p)).count() as f32 * 1.5;
                let third = if minor { 3 } else { 4 };
                if c[0] == root && c.get(1).map(|t| (t + 12 - root) % 12 == third).unwrap_or(false) {
                    score += if i == 0 { 2.0 } else { 1.0 };
                }
            }
            if score > best.0 {
                best = (score, root, minor);
            }
        }
    }
    (best.1, best.2)
}

pub fn chord_name(pcs: &[u8]) -> String {
    format!("{}{}", NAMES[pcs[0] as usize % 12], crate::harmony::suffix(pcs))
}

/// Voice a chord near the previous voicing (smooth voice leading), between E3 and C6.
pub(crate) fn voice(pcs: &[u8], prev: &[u8], dark: i8) -> Vec<u8> {
    let d = dark.clamp(-2, 2) as i32;
    let (low, high) = ((52 - 4 * d) as u8, (84 - 4 * d) as u8);
    let target: f32 = if prev.is_empty() { 62.0 - 4.0 * d as f32 } else { prev.iter().map(|p| *p as f32).sum::<f32>() / prev.len() as f32 };
    let mut best: (f32, Vec<u8>) = (f32::MAX, Vec::new());
    for inv in 0..pcs.len() {
        for base in [36u8, 48, 60, 72] {
            let mut v = Vec::new();
            let mut last = 0u8;
            for i in 0..pcs.len() {
                let pc = pcs[(inv + i) % pcs.len()];
                let mut n = base + pc;
                while n <= last {
                    n += 12;
                }
                v.push(n);
                last = n;
            }
            if v[0] < low || *v.last().unwrap() > high {
                continue;
            }
            let centre = v.iter().map(|p| *p as f32).sum::<f32>() / v.len() as f32;
            // thirds down low are mud, and two top notes a semitone apart hide the tune
            let mud: f32 = v.windows(2).filter(|w| w[1] - w[0] < 5 && w[0] < 50).count() as f32 * 6.0;
            let rub = if v.len() > 2 && v[v.len() - 1] - v[v.len() - 2] == 1 { 5.0 } else { 0.0 };
            // the top voice is the one people hear: it moves least
            let top = prev.last().map(|p| (*v.last().unwrap() as f32 - *p as f32).abs() * 0.4).unwrap_or(0.0);
            let moved: f32 = if prev.is_empty() { 0.0 } else { v.iter().map(|n| prev.iter().map(|p| (*n as f32 - *p as f32).abs()).fold(f32::MAX, f32::min)).sum() };
            let cost = (centre - target).abs() * 0.5 + moved + mud + rub + top;
            if cost < best.0 {
                best = (cost, v);
            }
        }
    }
    best.1
}

#[derive(Clone)]
pub struct Part {
    pub name: &'static str,
    pub notes: Vec<Note>,
}

pub struct Sketch {
    pub spec: Spec,
    pub chords: Vec<String>,
    pub parts: Vec<Part>,
}

/// Write the whole sketch: one chord per bar, the 4-chord progression looping over `bars`.
pub fn sketch(spec: &Spec) -> Sketch {
    let mut rng = Rng(spec.seed | 1);
    let prog = spec.prog.unwrap_or_else(|| spec.style.progression(spec.minor));
    let roll = spec.roll.as_ref();
    let harmony = crate::theory::harmony(spec);
    let groove = crate::theory::beat(spec);
    // the bass octave: C2..G2, G#1..B1
    let low = |pc: u8| if pc % 12 > 7 { 24 + pc % 12 } else { 36 + pc % 12 };
    let sw = |t: f32| t + crate::theory::late(spec, t);
    let mut chords_part = Vec::new();
    let mut bass = Vec::new();
    let mut drums = Vec::new();
    let mut lead = Vec::new();
    let mut names = Vec::new();
    let mut prev: Vec<u8> = Vec::new();
    let mut roots: Vec<u8> = Vec::new();
    let mut unders: Vec<crate::heavy::Under> = Vec::new();
    // named the way the key spells it
    let called = |p: &[u8]| format!("{}{}", crate::harmony::spelled(p[0], spec), crate::harmony::suffix(p));
    for bar in 0..spec.bars {
        let t0 = bar as f32 * 4.0;
        let own = harmony.as_ref().map(|h| &h[bar]);
        let second = own.and_then(|o| o.second.clone());
        let (pcs, name) = match &spec.heard {
            _ if own.is_some() => (own.unwrap().first.clone(), called(&own.unwrap().first)),
            Some(h) if !h.is_empty() => {
                let n = &h[(bar + spec.shift) % h.len()];
                (chord_pcs_from_name(n).unwrap_or_else(|| chord_pcs(spec, 0)), n.clone())
            }
            _ => {
                let pcs = chord_pcs(spec, prog[(bar + spec.shift) % 4]);
                let n = called(&pcs);
                (pcs, n)
            }
        };
        let loop_len = spec.heard.as_ref().map(|h| h.len().max(1)).unwrap_or(4);
        if own.is_some() || bar < loop_len {
            let under = own.map(|o| o.bass).filter(|b| *b != pcs[0]);
            names.push(match under {
                Some(b) => format!("{name}/{}", crate::harmony::spelled(b, spec)),
                None => name,
            });
            names.extend(second.as_ref().map(|s| called(s)));
        }
        // over a bass, a big chord leaves out what the bass or nobody needs
        let hand = |p: &[u8]| crate::harmony::hand(p, roll.is_some_and(|r| r.alone));
        let v = voice(&hand(&pcs), &prev, spec.dark);
        let v2 = second.as_ref().map(|s| voice(&hand(s), &v, spec.dark));
        prev = v2.clone().unwrap_or_else(|| v.clone());
        let open = roll.is_some_and(|r| r.voicing == 1);
        let played = if open { crate::theory::drop2(&v) } else { v.clone() };
        let played2 = v2.as_ref().map(|x| if open { crate::theory::drop2(x) } else { x.clone() });
        // club bass: the dark styles sit on the key note and only step off it as a phrase ends, the
        // others play the chord's own root (an inversion is a pianist's bass line)
        let free = roll.is_some() && spec.prog.is_none() && spec.heard.is_none();
        let still = free && matches!(spec.style, Style::Jungle | Style::DarkTechno | Style::Industrial | Style::Ebm);
        let under = if still {
            let far = (pcs[0] + 12 - spec.root) % 12;
            if bar % 4 == 3 && [3, 8, 10].contains(&far) { pcs[0] } else { spec.root }
        } else if free && crate::theory::dance(spec.style) {
            pcs[0]
        } else {
            own.map(|o| o.bass).unwrap_or(pcs[0])
        };
        let root_bass = 36 + under % 12; // C2..B2
        let root_bass = if root_bass > 43 { root_bass - 12 } else { root_bass };
        // the fifth, or over an inversion the chord's root above it
        let fifth = root_bass + if under == pcs[0] { 7 } else { (pcs[0] + 12 - under) % 12 };
        roots.push(root_bass);
        let third = |p: &[u8]| if p.iter().any(|x| (x + 24 - p[0] % 12) % 12 == 4) || p.len() < 3 && !spec.minor { 4 } else { 3 };
        unders.push(crate::heavy::Under { root: pcs[0], third: third(&pcs), second: second.as_ref().map(|s| (s[0], third(s))) });

        // chords
        let hits: &[(f32, f32)] = match spec.style {
            Style::Lofi | Style::Ambient | Style::Trap => &[(0.0, 3.9)],
            Style::House => &[(0.5, 0.25), (1.5, 0.25), (2.5, 0.25), (3.5, 0.25)],
            Style::Pop => &[(0.0, 1.9), (2.0, 1.9)],
            // industrial: a hit on the one and a stab before three
            Style::Industrial => &[(0.0, 0.5), (2.75, 0.25)],
            // EBM: one hard stab a bar, let the bass carry it
            Style::Ebm => &[(0.0, 0.35)],
            // jungle, darkwave, witch house: held pads
            Style::Jungle | Style::Darkwave | Style::WitchHouse | Style::Synthwave => &[(0.0, 3.95)],
            // dark techno: a dub stab on the and of one
            Style::DarkTechno => &[(0.75, 0.2)],
            Style::HipHop => &[(0.0, 1.4), (1.5, 0.45), (2.5, 1.4)],
        };
        let hits: Vec<(f32, f32)> = match roll {
            Some(r) => crate::theory::comp(spec.style, r.comp, spec.style == Style::Ambient, second.is_some()),
            None => hits.to_vec(),
        };
        // a preset that holds a whole chord on one key gets one key: the root
        let one_key = roll.and_then(|r| r.sounds.get("chords")).map(|s| s.split_once(':').map(|x| x.1).unwrap_or(s)).is_some_and(|n| crate::palette::plays_chords(n) || crate::ears::one_key(n));
        let key = |pc: u8| vec![if pc % 12 > 7 { 48 + pc % 12 } else { 60 + pc % 12 }];
        let (played, played2) = if one_key { (key(pcs[0]), second.as_ref().map(|s| key(s[0]))) } else { (played, played2) };
        for &(at, dur) in &hits {
            for (i, p) in if at >= 2.0 { played2.as_ref().unwrap_or(&played) } else { &played }.iter().enumerate() {
                // a lazy strum for the soft styles
                let strum = if matches!(spec.style, Style::Lofi | Style::Ambient) { i as f32 * 0.025 } else { 0.0 };
                let base: i32 = if spec.style == Style::Ambient { 62 } else { 78 };
                let vel = hum(&mut rng, (base - 6 * spec.dark.clamp(-2, 2) as i32) as u8, 8.0);
                chords_part.push(Note { pitch: *p, start: t0 + sw(at) + strum, dur: if spec.style == Style::Ambient && second.is_none() { 4.0 } else { dur }, vel });
            }
        }

        // bass
        let mut club: Option<Vec<(u8, f32, f32, u8)>> = None;
        let rolled = roll.and_then(|r| {
            let next = match &harmony {
                _ if still => root_bass,
                Some(h) => low(h[(bar + 1) % h.len()].bass),
                None => root_bass,
            };
            let to = second.as_ref().filter(|_| !still).map(|s| low(s[0]));
            if r.bass >= crate::bass::FIRST {
                let scale = |c: &[u8]| crate::harmony::over(spec.scale(), spec.root, c).iter().map(|x| (x + spec.root as i32).rem_euclid(12) as u8).collect::<Vec<u8>>();
                let first = scale(&pcs);
                let scales = [first.clone(), second.as_ref().map(|s| scale(s)).unwrap_or(first)];
                club = crate::bass::line(r.bass, spec.seed, bar, spec.bars, &crate::bass::Under { root: root_bass, second: to, still, scales });
            }
            crate::theory::bass_line(r.bass, low(spec.root), root_bass, to, &pcs, next, groove.as_ref().map(|g| &g.kick[..]).unwrap_or(&[]))
        });
        let line: Vec<(u8, f32, f32)> = match spec.style {
            _ if club.is_some() => Vec::new(),
            _ if rolled.is_some() => rolled.unwrap(),
            Style::Lofi => vec![(root_bass, 0.0, 1.4), (root_bass, 1.75, 0.25), (fifth, 2.5, 1.0)],
            Style::House => (0..4).map(|b| (root_bass, b as f32 + 0.5, 0.4)).collect(),
            Style::HipHop => vec![(root_bass, 0.0, 0.7), (root_bass, 0.75, 0.25), (fifth, 2.5, 0.9), (root_bass + 12, 3.5, 0.4)],
            Style::Trap => vec![(root_bass - 12 + 12, 0.0, 2.4), (root_bass, 2.75, 1.0)],
            Style::Pop => (0..8).map(|e| (if e == 6 { fifth } else { root_bass }, e as f32 * 0.5, 0.45)).collect(),
            Style::Ambient => vec![(root_bass, 0.0, 4.0)],
            // industrial: a hammering 8th pulse, octave kick on the four
            Style::Industrial => (0..8).map(|e| (if e == 7 { root_bass + 12 } else { root_bass }, e as f32 * 0.5, 0.4)).collect(),
            // EBM: the sequenced 16th line, rests under the kick, octave on the last 16th of each beat
            Style::Ebm => (0..16).filter(|s| s % 4 != 0).map(|s| (if s % 4 == 3 { root_bass + 12 } else { root_bass }, s as f32 * 0.25, 0.2)).collect(),
            // jungle: half-time reese, a long root and a push into the next bar
            Style::Jungle => vec![(root_bass, 0.0, 1.9), (root_bass, 2.5, 0.9), (fifth, 3.5, 0.45)],
            // darkwave: a driving melodic 8th line, root / octave / fifth
            Style::Darkwave => [0u8, 0, 12, 0, 7, 0, 12, 7].iter().enumerate().map(|(e, iv)| (root_bass + iv, e as f32 * 0.5, 0.45)).collect(),
            // witch house: a long, sliding 808 an octave down
            Style::WitchHouse => {
                let low = if root_bass >= 36 { root_bass - 12 } else { root_bass }; // 24..35, same note
                vec![(low, 0.0, 2.6), (low, 2.75, 1.1)]
            }
            // dark techno: the rumble, offbeat 16ths
            Style::DarkTechno => (0..16).filter(|s| s % 4 != 0).map(|s| (root_bass, s as f32 * 0.25, 0.15)).collect(),
            // synthwave: the octave-bouncing 8th pulse
            Style::Synthwave => (0..8).map(|e| (if e % 2 == 1 { root_bass + 12 } else { root_bass }, e as f32 * 0.5, 0.4)).collect(),
        };
        // the style's own line follows a second chord too
        let moved = second.as_ref().filter(|_| !still && roll.is_some_and(|r| r.bass == 0)).map(|s| low(s[0]) as i32 - root_bass as i32).unwrap_or(0);
        for (p, at, dur) in line {
            let (p, dur) = if moved != 0 && at < 2.0 { (p, dur.min(2.0 - at)) } else if moved != 0 { ((p as i32 + moved) as u8, dur) } else { (p, dur) };
            bass.push(Note { pitch: p, start: t0 + sw(at), dur, vel: hum(&mut rng, 96, 6.0) });
        }

        for (p, at, dur, vel) in club.into_iter().flatten() {
            bass.push(Note { pitch: p, start: t0 + sw(at), dur, vel: hum(&mut rng, vel, 5.0) });
        }

        // drums
        let mut hit = |p: u8, at: f32, vel: u8, rng: &mut Rng| drums.push(Note { pitch: p, start: t0 + sw(at), dur: 0.2, vel: (vel as f32 + rng.wobble() * 7.0).clamp(1.0, 127.0) as u8 });
        match spec.style {
            _ if groove.is_some() => {
                let g = groove.as_ref().unwrap();
                // a fill that builds closes every fourth bar; the last one is twice as long
                // (the dance floor gets a beat every eighth bar and a flick every fourth)
                let club = crate::theory::club(spec.style);
                let fill = match (club, bar + 1 == spec.bars || club && bar % 8 == 7, bar % 4 == 3) {
                    (true, true, _) => 3.0,
                    (true, _, true) => 3.5,
                    (false, true, _) => 2.0,
                    (false, _, true) => 3.0,
                    _ => 4.0,
                };
                g.kick.iter().filter(|t| **t < fill).for_each(|t| hit(KICK, *t, 108, &mut rng));
                g.snare.iter().filter(|t| **t < fill).for_each(|t| hit(SNARE, *t, 98, &mut rng));
                if spec.style == Style::House {
                    g.snare.iter().filter(|t| **t < fill && t.fract() == 0.0).for_each(|t| hit(CLAP, *t, 82, &mut rng));
                }
                g.ghost.iter().filter(|t| **t < fill).for_each(|t| hit(SNARE, *t, 34, &mut rng));
                for t in &g.hat {
                    // the offbeat drives a dance beat, the beat anything else
                    let (on, off) = if club { (52, 86) } else { (74, 62) };
                    hit(HAT, *t, if t.fract() == 0.0 { on } else if t.fract() == 0.5 { off } else { 46 }, &mut rng);
                }
                g.open.iter().filter(|t| **t < fill).for_each(|t| hit(OPEN_HAT, *t, 72, &mut rng));
                let steps = ((4.0 - fill) * 4.0) as usize;
                for k in 0..steps {
                    if k % 4 == 0 || rng.next() < 0.7 {
                        let up = (k + 1) as f32 / steps as f32;
                        hit(if up > 0.7 && k % 2 == 1 && !club { TOM } else { SNARE }, fill + k as f32 * 0.25, (54.0 + 50.0 * up) as u8, &mut rng);
                    }
                }
            }
            Style::Lofi => {
                for at in [0.0, 2.5] {
                    hit(KICK, at, 100, &mut rng);
                }
                hit(SNARE, 1.0, 92, &mut rng);
                hit(SNARE, 3.0, 92, &mut rng);
                for e in 0..8 {
                    hit(HAT, e as f32 * 0.5, if e % 2 == 0 { 70 } else { 52 }, &mut rng);
                }
                if bar % 2 == 1 {
                    hit(RIM, 3.75, 60, &mut rng);
                }
            }
            Style::House => {
                for b in 0..4 {
                    hit(KICK, b as f32, 110, &mut rng);
                    hit(HAT, b as f32 + 0.5, 80, &mut rng);
                }
                hit(CLAP, 1.0, 100, &mut rng);
                hit(CLAP, 3.0, 100, &mut rng);
                if bar % 4 == 3 {
                    hit(OPEN_HAT, 3.5, 85, &mut rng);
                }
            }
            Style::HipHop => {
                for at in [0.0, 0.75, 2.5] {
                    hit(KICK, at, 104, &mut rng);
                }
                hit(SNARE, 1.0, 100, &mut rng);
                hit(SNARE, 3.0, 100, &mut rng);
                for e in 0..8 {
                    hit(HAT, e as f32 * 0.5, if e % 2 == 0 { 78 } else { 58 }, &mut rng);
                }
            }
            Style::Trap => {
                hit(KICK, 0.0, 112, &mut rng);
                hit(KICK, 2.75, 100, &mut rng);
                hit(CLAP, 2.0, 105, &mut rng);
                for s in 0..16 {
                    let at = s as f32 * 0.25;
                    // a hat roll into the next bar
                    if (14..16).contains(&s) && bar % 2 == 1 {
                        hit(HAT, at, 70, &mut rng);
                        hit(HAT, at + 0.125, 62, &mut rng);
                    } else {
                        hit(HAT, at, if s % 2 == 0 { 82 } else { 60 }, &mut rng);
                    }
                }
            }
            Style::Pop => {
                for at in [0.0, 2.0, 2.5] {
                    hit(KICK, at, 104, &mut rng);
                }
                hit(SNARE, 1.0, 100, &mut rng);
                hit(SNARE, 3.0, 100, &mut rng);
                for e in 0..8 {
                    hit(HAT, e as f32 * 0.5, if e % 2 == 0 { 76 } else { 60 }, &mut rng);
                }
            }
            Style::Ambient => {}
            Style::Industrial => {
                for b in 0..4 {
                    hit(KICK, b as f32, 118, &mut rng);
                }
                hit(KICK, 3.75, 92, &mut rng);
                for at in [1.0, 3.0] {
                    hit(SNARE, at, 112, &mut rng);
                    hit(CLAP, at, 100, &mut rng);
                }
                // the metal: rim and tom hits off the grid of the snare
                for (p, at, v) in [(RIM, 0.75, 92), (TOM, 2.25, 84), (RIM, 2.5, 88)] {
                    hit(p, at, v, &mut rng);
                }
                for e in 0..8 {
                    hit(HAT, e as f32 * 0.5 + 0.0, if e % 2 == 1 { 96 } else { 60 }, &mut rng);
                }
                if bar % 4 == 0 {
                    hit(CRASH, 0.0, 100, &mut rng);
                }
            }
            Style::Ebm => {
                for b in 0..4 {
                    hit(KICK, b as f32, 116, &mut rng);
                    hit(HAT, b as f32 + 0.5, 82, &mut rng);
                }
                hit(CLAP, 1.0, 106, &mut rng);
                hit(CLAP, 3.0, 106, &mut rng);
                if bar % 2 == 1 {
                    hit(SNARE, 3.75, 80, &mut rng);
                }
            }
            Style::Jungle => {
                // a chopped break: kicks on 1, the and of 1, the and of 3; snares on 2 and 4 with ghosts
                let (kicks, snares, ghosts): (&[f32], &[f32], &[f32]) = if bar % 2 == 0 {
                    (&[0.0, 0.5, 2.5, 2.75], &[1.0, 3.0], &[1.75, 2.25, 3.75])
                } else {
                    (&[0.0, 0.5, 2.5], &[1.0, 3.0, 3.5], &[0.75, 1.75, 2.25])
                };
                for &at in kicks {
                    hit(KICK, at, 108, &mut rng);
                }
                for &at in snares {
                    hit(SNARE, at, 112, &mut rng);
                }
                for &at in ghosts {
                    hit(SNARE, at, 58, &mut rng);
                }
                for e in 0..8 {
                    hit(RIDE, e as f32 * 0.5, if e % 2 == 0 { 72 } else { 56 }, &mut rng);
                }
                if bar % 4 == 3 {
                    for s16 in 12..16 {
                        hit(SNARE, s16 as f32 * 0.25, 70 + (s16 as u8 - 12) * 10, &mut rng);
                    }
                }
            }
            Style::Synthwave => {
                // four on the floor, a big (gated-sounding) snare on 2 and 4, straight 8th hats
                for b in 0..4 {
                    hit(KICK, b as f32, 104, &mut rng);
                }
                hit(SNARE, 1.0, 116, &mut rng);
                hit(SNARE, 3.0, 116, &mut rng);
                for e in 0..8 {
                    hit(HAT, e as f32 * 0.5, if e % 2 == 0 { 76 } else { 58 }, &mut rng);
                }
                if bar % 2 == 1 {
                    hit(OPEN_HAT, 3.5, 80, &mut rng);
                }
            }
            Style::Darkwave => {
                for at in [0.0, 2.0, 2.5] {
                    hit(KICK, at, 104, &mut rng);
                }
                hit(SNARE, 1.0, 108, &mut rng);
                hit(SNARE, 3.0, 108, &mut rng);
                for e in 0..8 {
                    hit(HAT, e as f32 * 0.5, if e % 2 == 0 { 80 } else { 62 }, &mut rng);
                }
                if bar % 4 == 3 {
                    hit(TOM, 3.5, 90, &mut rng);
                    hit(TOM, 3.75, 96, &mut rng);
                }
            }
            Style::WitchHouse => {
                hit(KICK, 0.0, 110, &mut rng);
                hit(KICK, 2.75, 96, &mut rng);
                hit(CLAP, 2.0, 104, &mut rng);
                for e in 0..8 {
                    if e % 3 != 2 {
                        hit(HAT, e as f32 * 0.5, 58, &mut rng);
                    }
                }
                if bar % 2 == 1 {
                    // a dragging triplet roll
                    for k in 0..3 {
                        hit(HAT, 3.0 + k as f32 / 3.0, 64, &mut rng);
                    }
                }
            }
            Style::DarkTechno => {
                for b in 0..4 {
                    hit(KICK, b as f32, 118, &mut rng);
                    hit(OPEN_HAT, b as f32 + 0.5, 78, &mut rng);
                }
                for s16 in 0..16 {
                    if s16 % 2 == 1 {
                        hit(HAT, s16 as f32 * 0.25, 46, &mut rng);
                    }
                }
                if bar % 2 == 1 {
                    hit(CLAP, 3.0, 92, &mut rng);
                }
            }
        }

        // the hard styles get a riff instead of a melody: a short cell of scale steps (with the
        // flat second and the tritone-ish sixth), repeated, answered every other bar
        if let Some(r) = roll.filter(|_| spec.lead) {
            let now = crate::theory::BarChord { first: pcs.clone(), second: second.clone(), bass: under };
            let mut tune = if crate::theory::dance(spec.style) { crate::theory::hook(r, spec, bar, &now) } else { crate::theory::melody(r, spec, bar, &now) };
            // a bar picks up near where the last one left off: the whole bar moves an octave if
            // that joins them better and keeps it in range
            if let (false, Some(was), Some(first)) = (crate::theory::dance(spec.style), lead.last().map(|n: &Note| n.pitch as i32), tune.first().map(|n| n.0 as i32)) {
                let floor = 53 - 5 * spec.dark.clamp(-2, 2) as i32;
                for by in [-12, 12] {
                    if (first - was).abs() > 7 && (first + by - was).abs() < (first - was).abs() && tune.iter().all(|n| (floor..=floor + 38).contains(&(n.0 as i32 + by))) {
                        tune.iter_mut().for_each(|n| n.0 = (n.0 as i32 + by) as u8);
                        break;
                    }
                }
            }
            // and no leap is wider than an octave
            let mut was = lead.last().map(|n: &Note| n.pitch);
            for n in tune.iter_mut() {
                match was {
                    Some(w) if n.0 > w + 12 => n.0 -= 12,
                    Some(w) if n.0 + 12 < w => n.0 += 12,
                    _ => {}
                }
                was = Some(n.0);
            }
            for (pitch, at, dur) in tune {
                lead.push(Note { pitch, start: t0 + sw(at), dur, vel: hum(&mut rng, if at.fract() == 0.0 { 94 } else { 82 }, 7.0) });
            }
        } else if spec.lead && matches!(spec.style, Style::Industrial | Style::Ebm | Style::DarkTechno) {
            let scale = spec.style.scale(spec.minor);
            let d = spec.dark.clamp(-2, 2) as i32;
            let top = (60 - 5 * d).clamp(48, 72) as u8;
            let tonic = top + (spec.root + 12 - top % 12) % 12;
            let cell: &[(usize, f32, f32)] = if bar % 2 == 0 {
                &[(0, 0.0, 0.2), (1, 0.25, 0.2), (0, 0.75, 0.2), (4, 1.5, 0.4), (0, 2.0, 0.2), (1, 2.25, 0.2), (5, 3.0, 0.5)]
            } else {
                &[(0, 0.0, 0.2), (1, 0.25, 0.2), (0, 0.75, 0.2), (3, 1.5, 0.4), (2, 2.5, 0.3), (1, 3.0, 0.4), (0, 3.5, 0.3)]
            };
            for &(deg, at, dur) in cell {
                lead.push(Note { pitch: tonic + scale[deg], start: t0 + at, dur, vel: hum(&mut rng, 96, 8.0) });
            }
        } else if spec.lead {
            let scale = spec.style.scale(spec.minor);
            let d = spec.dark.clamp(-2, 2) as i32;
            let (lo, hi) = ((64 - 5 * d) as u8, (88 - 5 * d) as u8);
            let mut tones: Vec<u8> = v.iter().map(|p| p + 12).filter(|p| (lo..=hi).contains(p)).collect();
            if tones.is_empty() {
                tones = v.iter().copied().filter(|p| (lo..=hi).contains(p)).collect();
            }
            let rhythm: &[(f32, f32)] = if bar % 2 == 0 { &[(0.0, 0.75), (1.0, 0.5), (1.5, 1.0), (3.0, 0.75)] } else { &[(0.5, 0.5), (1.0, 1.25), (2.5, 0.5), (3.0, 0.9)] };
            for (i, &(at, dur)) in rhythm.iter().enumerate() {
                if rng.next() < 0.15 || tones.is_empty() {
                    continue;
                }
                let mut p = tones[(i + bar) % tones.len()];
                // now and then a passing note from the scale
                if i == 2 && rng.next() < 0.4 {
                    let pc = (spec.root + scale[(bar + i) % 7]) % 12;
                    p = (p / 12) * 12 + pc;
                }
                lead.push(Note { pitch: p, start: t0 + sw(at), dur, vel: hum(&mut rng, 88, 10.0) });
            }
        }
    }
    // energy: busier = 16th ghost hats, bass pickups, ghost kicks; sparser = hats on the beat, one chord a bar
    let e = spec.energy.clamp(-2, 2);
    let has_drums = !drums.is_empty();
    if e <= -1 {
        drums.retain(|n| n.pitch != HAT || n.start.fract() < 0.02 || n.start.fract() > 0.98);
        let two = |t: f32| harmony.as_ref().is_some_and(|h| h[((t / 4.0) as usize).min(h.len() - 1)].second.is_some());
        // one hit a chord, held (the first hit may be off the beat in the stabbing styles)
        let mut kept: Vec<Note> = Vec::new();
        for n in chords_part.iter() {
            let half = |t: f32| if two(t) { (t / 2.0) as usize } else { (t / 4.0) as usize * 2 };
            if kept.iter().all(|k| half(k.start) != half(n.start) || (k.start - n.start).abs() < 0.15) && (roll.is_some() || n.start - (n.start / 4.0).floor() * 4.0 < 0.3) {
                let mut n = n.clone();
                n.dur = if two(n.start) { 1.8 } else { n.dur.max(3.6 - n.start % 4.0) };
                kept.push(n);
            }
        }
        chords_part = kept;
    }
    if e <= -2 {
        drums.retain(|n| ![OPEN_HAT, RIM].contains(&n.pitch));
        bass.retain(|n| n.start - (n.start / 4.0).floor() * 4.0 < 0.3);
        for n in bass.iter_mut() {
            n.dur = n.dur.max(2.0);
        }
    }
    if e >= 1 && has_drums && spec.style != Style::Trap {
        for bar in 0..spec.bars {
            for s16 in (1..16).step_by(2) {
                let at = bar as f32 * 4.0 + s16 as f32 * 0.25;
                if !drums.iter().any(|n| n.pitch == HAT && (n.start - at).abs() < 0.1) {
                    drums.push(Note { pitch: HAT, start: sw(at), dur: 0.1, vel: hum(&mut rng, 40, 6.0) });
                }
            }
        }
    }
    // (a club line has its rests where it wants them)
    if e >= 1 && !roll.is_some_and(|r| r.bass >= crate::bass::FIRST) {
        for (bar, r) in roots.iter().enumerate() {
            let at = bar as f32 * 4.0 + 3.5;
            if !bass.iter().any(|n| (n.start - at).abs() < 0.3) {
                bass.push(Note { pitch: r + 12, start: at, dur: 0.25, vel: hum(&mut rng, 80, 6.0) });
            }
        }
    }
    if e >= 2 && has_drums {
        for bar in 0..spec.bars {
            let t0 = bar as f32 * 4.0;
            drums.push(Note { pitch: KICK, start: sw(t0 + 3.75), dur: 0.2, vel: hum(&mut rng, 72, 6.0) });
            if bar % 2 == 1 {
                drums.push(Note { pitch: OPEN_HAT, start: t0 + 1.5, dur: 0.2, vel: hum(&mut rng, 70, 6.0) });
            }
        }
    }
    // a heavy band plays a riff instead (and a bass line asked for by name over it)
    let mut boom = Vec::new();
    for p in crate::heavy::play(spec, &unders).into_iter().flatten() {
        match p.name {
            "drums" => drums = p.notes,
            "kick" => boom = p.notes,
            "bass" if roll.is_some_and(|r| r.bass == 3) => bass = p.notes,
            "chords" => chords_part = p.notes,
            "lead" => lead = p.notes,
            _ => {}
        }
    }
    for part in [&mut drums, &mut bass, &mut chords_part, &mut lead] {
        // two hits of one drum (or one note) at the same moment: Live keeps one, so do we (the louder)
        part.sort_by(|a, b| a.pitch.cmp(&b.pitch).then(a.start.total_cmp(&b.start)).then(b.vel.cmp(&a.vel)));
        part.dedup_by(|b, a| a.pitch == b.pitch && (a.start - b.start).abs() < 0.02);
        part.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
    }
    // the break: a loop cut into 16th slices (slice n = note 36 + n; the build wraps the step
    // number to however many slices the loop has). Chopping = re-ordering whole beats, repeating
    // one, and stuttering at 32nds at the end of a phrase; busier = more chops.
    let mut brk = Vec::new();
    if spec.breaks {
        let orders: &[[usize; 4]] = &[[0, 1, 2, 3], [0, 1, 0, 3], [0, 1, 2, 1], [2, 1, 2, 3], [0, 3, 2, 1], [0, 0, 2, 3], [1, 1, 2, 3]];
        let e = spec.energy.clamp(-2, 2);
        for bar in 0..spec.bars {
            let t0 = bar as f32 * 4.0;
            let src = (bar % 4) * 16; // which bar of the loop the steps come from
            // the first bar of each phrase plays straight so the break is recognisable
            let chop = bar % 4 != 0 && rng.next() < 0.55 + 0.2 * e as f32;
            let order = if chop { orders[1 + (rng.next() * (orders.len() - 1) as f32) as usize % (orders.len() - 1)] } else { orders[0] };
            let stutter = bar % 4 == 3 && e >= 0 || e >= 2 && bar % 2 == 1;
            for (beat, &from) in order.iter().enumerate() {
                if stutter && beat == 3 {
                    // the last beat: one slice hammered in 32nds, rising in velocity
                    let slice = src + from * 4;
                    for k in 0..8 {
                        brk.push(Note { pitch: 36 + slice as u8, start: t0 + 3.0 + k as f32 * 0.125, dur: 0.12, vel: (70 + k * 6) as u8 });
                    }
                    continue;
                }
                for step in 0..4 {
                    let slice = src + from * 4 + step;
                    brk.push(Note { pitch: 36 + slice as u8, start: t0 + beat as f32 + step as f32 * 0.25, dur: 0.25, vel: hum(&mut rng, if step == 0 { 110 } else { 96 }, 6.0) });
                }
            }
        }
        // under a break the kit only keeps a kick or two a bar: weight, not a second groove
        drums.retain(|n| n.pitch == KICK);
        drums.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut last = f32::MIN;
        drums.retain(|n| {
            let keep = n.start - last > 1.4;
            last = if keep { n.start } else { last };
            keep
        });
    }
    if spec.crash {
        drums.retain(|n| !(n.pitch == CRASH && n.start < 0.05));
        drums.push(Note { pitch: CRASH, start: 0.0, dur: 1.0, vel: 108 });
        drums.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
    }
    let mut parts = vec![Part { name: "drums", notes: drums }, Part { name: "bass", notes: bass }, Part { name: "chords", notes: chords_part }];
    if !boom.is_empty() {
        parts.insert(1, Part { name: "kick", notes: boom });
    }
    if spec.breaks {
        parts.insert(1, Part { name: "break", notes: brk });
    }
    if spec.lead {
        parts.push(Part { name: "lead", notes: lead });
    }
    if roll.is_some_and(|r| r.wabi) {
        crate::theory::weather(&mut parts, spec);
    }
    parts.retain(|p| !p.notes.is_empty());
    if spec.fade {
        // the clip fades away: velocities fall to a fifth by the end
        let len = (spec.bars as f32 * 4.0).max(1.0);
        for p in parts.iter_mut() {
            for n in p.notes.iter_mut() {
                n.vel = ((n.vel as f32) * (1.0 - 0.8 * (n.start / len).clamp(0.0, 1.0))).max(1.0) as u8;
            }
        }
    }
    Sketch { spec: spec.clone(), chords: names, parts }
}

// ---------------------------------------------------------------- talking to Live

fn strs(v: &[Arg]) -> Vec<String> {
    v.iter().filter_map(|a| a.as_str().map(|s| s.to_string())).collect()
}

/// What Live has right now: version, tempo, playing, tracks with their devices.
pub fn status(d: &Daw) -> anyhow::Result<Value> {
    let ver = d.query("/live/application/get/version", &[])?;
    let tempo = d.query("/live/song/get/tempo", &[])?.first().and_then(|a| a.as_f32()).unwrap_or(0.0);
    let playing = d.query("/live/song/get/is_playing", &[])?.first().and_then(|a| a.as_i32()).unwrap_or(0) != 0;
    let names = strs(&d.query("/live/song/get/track_names", &[])?);
    let mut tracks = Vec::new();
    for (i, n) in names.iter().enumerate() {
        let devs = d.query("/live/track/get/devices/name", &[Arg::Int(i as i32)]).map(|v| strs(&v[1.min(v.len())..])).unwrap_or_default();
        tracks.push(json!({"index": i, "name": n, "devices": devs}));
    }
    Ok(json!({"live": ver.iter().map(|a| a.to_json()).collect::<Vec<_>>(), "tempo": tempo, "playing": playing, "tracks": tracks}))
}

/// Whether a reply to `has_clip` says yes.
fn yes_clip(r: &anyhow::Result<Vec<Arg>>) -> bool {
    r.as_ref().ok().and_then(|v| v.get(2).and_then(|a| a.as_i32())) == Some(1)
}

/// Which of these (track, slot) places hold a clip.
fn have_clips(d: &Daw, at: &[(usize, usize)]) -> Vec<bool> {
    let mut b = Batch::default();
    for (t, s) in at {
        b.ask("/live/clip_slot/get/has_clip", vec![Arg::Int(*t as i32), Arg::Int(*s as i32)]);
    }
    d.run(b).iter().map(yes_clip).collect()
}

/// Delete the session clips at these (track, slot) places, where there are any. (Deleting from an
/// empty slot makes Live answer with an error, so it is asked first.)
pub(crate) fn delete_clips(d: &Daw, at: &[(usize, usize)]) {
    if at.is_empty() {
        return;
    }
    for ((t, s), _) in at.iter().zip(have_clips(d, at)).filter(|x| x.1) {
        let _ = d.send("/live/clip_slot/delete_clip", &[Arg::Int(*t as i32), Arg::Int(*s as i32)]);
    }
}

/// Tracks removed to stay within Live's limit since the last call.
pub fn take_removed() -> Vec<String> {
    std::mem::take(&mut *removed().lock().unwrap())
}

pub fn track_names(d: &Daw) -> anyhow::Result<Vec<String>> {
    Ok(strs(&d.query("/live/song/get/track_names", &[])?))
}

/// Find a track by exact name (case-insensitive).
pub fn find_track(d: &Daw, name: &str) -> anyhow::Result<Option<usize>> {
    let names = strs(&d.query("/live/song/get/track_names", &[])?);
    Ok(names.iter().position(|n| n.eq_ignore_ascii_case(name)))
}

/// Live Lite allows 8 tracks (LOOKOUT_LIVE_MAX_TRACKS for other editions or limits).
pub fn track_limit() -> usize {
    std::env::var("LOOKOUT_LIVE_MAX_TRACKS").ok().and_then(|v| v.parse().ok()).unwrap_or(8)
}

/// A track nobody is using: not one of Lookout's, no devices, no session clips, no arrangement
/// clips. Default-named ones ("3-Audio", "1-MIDI") first, the highest index first.
fn empty_track(d: &Daw) -> anyhow::Result<Option<(usize, String)>> {
    let names = strs(&d.query("/live/song/get/track_names", &[])?);
    let mut found: Vec<(bool, usize, String)> = Vec::new();
    for (i, n) in names.iter().enumerate() {
        if n.starts_with("Lookout ") || !devices(d, i).is_empty() {
            continue;
        }
        let clips = d.query("/live/track/get/clips/name", &[Arg::Int(i as i32)]).map(|v| strs(&v[1.min(v.len())..]).iter().any(|c| !c.is_empty())).unwrap_or(true);
        let arr = d.query("/live/track/get/arrangement_clips/name", &[Arg::Int(i as i32)]).map(|v| !strs(&v[1.min(v.len())..]).is_empty()).unwrap_or(true);
        if clips || arr {
            continue;
        }
        let default = matches!(n.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches(['-', ' ']), "MIDI" | "Audio");
        found.push((default, i, n.clone()));
    }
    // a default-named track before one the user named, later tracks before earlier ones
    found.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    Ok(found.into_iter().next().map(|(_, i, n)| (i, n)))
}

/// Make room for one more track by deleting an empty one (see `empty_track`). Returns its name.
fn free_a_track(d: &Daw) -> anyhow::Result<Option<String>> {
    let Some((i, n)) = empty_track(d)? else { return Ok(None) };
    d.send("/live/song/delete_track", &[Arg::Int(i as i32)])?;
    d.query("/live/song/get/num_tracks", &[])?; // wait for Live to finish
    Ok(Some(n))
}

/// Tracks removed to make room, for the report (cleared by whoever reports them).
fn removed() -> &'static std::sync::Mutex<Vec<String>> {
    static R: std::sync::OnceLock<std::sync::Mutex<Vec<String>>> = std::sync::OnceLock::new();
    R.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

/// Make sure there is a MIDI track called `name`; returns its index and whether it is new.
/// When Live is at its track limit, an empty track is deleted first, so Live never has to
/// refuse (and show its "maximum number of tracks" message).
pub fn ensure_track(d: &Daw, name: &str) -> anyhow::Result<(usize, bool)> {
    if let Some(i) = find_track(d, name)? {
        return Ok((i, false));
    }
    let count = |d: &Daw| -> anyhow::Result<usize> { Ok(d.query("/live/song/get/num_tracks", &[])?.first().and_then(|a| a.as_i32()).unwrap_or(0) as usize) };
    if count(d)? >= track_limit() {
        match free_a_track(d)? {
            Some(n) => removed().lock().unwrap().push(n),
            None => anyhow::bail!("Live is at its {} track limit and has no empty track to remove for a {name} track. Free one up, or ask for fewer parts.", track_limit()),
        }
    }
    d.send("/live/song/create_midi_track", &[Arg::Int(-1)])?;
    let i = match count(d) {
        Ok(n) => n.saturating_sub(1),
        // a lower limit than we thought: remove an empty track and try once more
        Err(e) => {
            let Some(n) = free_a_track(d)? else { anyhow::bail!("{e}: Live has no room for a {name} track and no empty track to remove.") };
            removed().lock().unwrap().push(n);
            d.send("/live/song/create_midi_track", &[Arg::Int(-1)])?;
            count(d)?.saturating_sub(1)
        }
    };
    d.send("/live/track/set/name", &[Arg::Int(i as i32), Arg::Str(name.into())])?;
    Ok((i, true))
}

/// How the endless mix names its second deck's tracks: "Lookout drums 2".
pub const DECK_B: &str = " 2";

/// The tracks a piece of Lookout's own needs, by name, in order of importance. At Live's track
/// limit an empty track goes first, then a Lookout track from an earlier piece that isn't wanted
/// here; your own tracks are never touched. A name there is no room for comes back as None.
pub fn claim_tracks(d: &Daw, want: &[String]) -> anyhow::Result<Vec<Option<usize>>> {
    for name in want {
        let names = track_names(d)?;
        if names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            continue;
        }
        if names.len() >= track_limit() && free_a_track(d)?.map(|n| removed().lock().unwrap().push(n)).is_none() {
            let old = names.iter().rposition(|n| n.starts_with("Lookout ") && n != "Lookout jam" && !want.iter().any(|w| w.eq_ignore_ascii_case(n)));
            let Some(i) = old else { continue };
            d.send("/live/song/delete_track", &[Arg::Int(i as i32)])?;
            d.query("/live/song/get/num_tracks", &[])?; // wait for Live to finish
            removed().lock().unwrap().push(names[i].clone());
        }
        ensure_track(d, name)?;
    }
    let names = track_names(d)?;
    Ok(want.iter().map(|w| names.iter().position(|n| n.eq_ignore_ascii_case(w))).collect())
}

/// Something else has taken the last song's tracks and scenes: its recipe stays, and "undo"
/// builds it again.
pub fn set_aside(used: &[usize]) {
    let Some(was) = Session::load().filter(|s| !s.song.is_empty() || s.sections.iter().any(|x| used.contains(&x.0))) else { return };
    let mut now = was.clone();
    crate::shape::before(Some(was), "");
    now.song.clear();
    now.slot = (0..).find(|i| !used.contains(i)).unwrap_or(0);
    now.sections = vec![(now.slot, "main".into())];
    now.save();
}

/// A clip to lay down with its moving knobs: which part it is to the automation, and in what
/// kind of section.
pub(crate) struct Lay {
    pub part: &'static str,
    pub kind: &'static str,
    pub seed: u64,
    pub devs: Vec<String>,
    pub clip: Clip,
}

/// Write these clips and their knob moves in one go; one that didn't land whole gets a second try.
pub(crate) fn lay(d: &Daw, all: &[Lay]) -> anyhow::Result<()> {
    let Some(last) = all.iter().map(|l| l.clip.slot).max() else { return Ok(()) };
    ensure_scene(d, last)?;
    let has = have_clips(d, &all.iter().map(|l| (l.clip.track, l.clip.slot)).collect::<Vec<_>>());
    let knobs = crate::automation::knobs(d, &all.iter().map(|l| (l.clip.track, l.devs.clone())).collect::<Vec<_>>());
    let moves = |b: &mut Batch, i: usize| {
        let l = &all[i];
        for (args, _) in crate::automation::moves(&knobs[i], l.clip.track, l.clip.slot, l.part, l.kind, l.clip.beats, l.seed) {
            b.ask("/live/clip/automate", args);
        }
    };
    let mut b = Batch::default();
    let mut asked = Vec::new();
    for (i, l) in all.iter().enumerate() {
        asked.push(l.clip.put(&mut b, has[i]));
        moves(&mut b, i);
    }
    let replies = d.run(b);
    for (i, l) in all.iter().enumerate() {
        if l.clip.check(&replies, &asked[i]).is_err() {
            write_clip(d, l.clip.track, l.clip.slot, l.clip.beats, &l.clip.name, &l.clip.notes)?;
            let mut b = Batch::default();
            moves(&mut b, i);
            d.run(b);
        }
    }
    Ok(())
}

/// Make sure Live has a scene for `slot`.
fn ensure_scene(d: &Daw, slot: usize) -> anyhow::Result<()> {
    let count = || -> anyhow::Result<usize> { Ok(d.query("/live/song/get/num_scenes", &[])?.first().and_then(|a| a.as_i32()).unwrap_or(0) as usize) };
    let scenes = count()?;
    if scenes > slot {
        return Ok(());
    }
    for _ in scenes..=slot {
        d.send("/live/song/create_scene", &[Arg::Int(-1)])?;
    }
    // Live makes scenes in its own time: wait until the slot is really there before using it
    // (using it too soon is Live's "Index out of range")
    let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while count()? <= slot {
        if std::time::Instant::now() > until {
            anyhow::bail!("Live didn't make scene {} in time", slot + 1);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Ok(())
}

/// The notes as Live will hold them: all starting inside the clip (loose timing can put the first
/// a hair before it), and none still sounding when the same pitch comes again, since Live cuts
/// the earlier one short or swallows the later.
pub fn in_clip(notes: &[Note], beats: f32) -> Vec<Note> {
    let mut all: Vec<Note> = notes.iter().map(|n| Note { start: n.start.max(0.0), ..*n }).filter(|n| n.start < beats - 0.001).collect();
    all.sort_by(|a, b| a.pitch.cmp(&b.pitch).then(a.start.total_cmp(&b.start)).then(b.dur.total_cmp(&a.dur)));
    let mut kept: Vec<Note> = Vec::with_capacity(all.len());
    for n in all {
        if let Some(k) = kept.last_mut().filter(|k| k.pitch == n.pitch) {
            if n.start - k.start < 0.012 {
                k.vel = k.vel.max(n.vel);
                continue;
            }
            k.dur = k.dur.min(n.start - k.start - 0.002);
        }
        kept.push(n);
    }
    kept.sort_by(|a, b| a.start.total_cmp(&b.start));
    kept
}

/// A clip to write.
pub(crate) struct Clip {
    pub track: usize,
    pub slot: usize,
    pub beats: f32,
    pub name: String,
    pub notes: Vec<Note>,
}

impl Clip {
    /// The messages that write it (`has`: over the clip that is there now), then the questions
    /// that read its notes back. Returns where their replies will be.
    fn put(&self, b: &mut Batch, has: bool) -> Vec<usize> {
        let at = || vec![Arg::Int(self.track as i32), Arg::Int(self.slot as i32)];
        let with = |more: Vec<Arg>| at().into_iter().chain(more).collect::<Vec<_>>();
        if has {
            b.tell("/live/clip_slot/delete_clip", at());
        }
        b.tell("/live/clip_slot/create_clip", with(vec![Arg::Float(self.beats)]));
        b.tell("/live/clip/set/name", with(vec![Arg::Str(self.name.clone())]));
        let notes = in_clip(&self.notes, self.beats);
        for chunk in notes.chunks(64) {
            b.tell("/live/clip/add/notes", with(chunk.iter().flat_map(|n| [Arg::Int(n.pitch as i32), Arg::Float(n.start), Arg::Float(n.dur), Arg::Int(n.vel as i32), Arg::Int(0)]).collect()));
        }
        // a long clip in windows: one reply has to fit in a single UDP packet
        if notes.len() <= 400 {
            return vec![b.ask("/live/clip/get/notes", at())];
        }
        // (notes are counted by start time, so each one lands in exactly one window)
        (0..(self.beats / 16.0).ceil() as usize).map(|i| b.ask("/live/clip/get/notes", with(vec![Arg::Int(0), Arg::Int(128), Arg::Float(i as f32 * 16.0), Arg::Float(16.0)]))).collect()
    }

    /// Be sure the notes landed.
    fn check(&self, replies: &[anyhow::Result<Vec<Arg>>], asked: &[usize]) -> anyhow::Result<()> {
        let mut got = 0;
        for i in asked {
            match &replies[*i] {
                Ok(v) => got += v.len().saturating_sub(2) / 5,
                Err(e) => anyhow::bail!("clip {}: {e}", self.name),
            }
        }
        let wrote = in_clip(&self.notes, self.beats).len();
        if got < wrote {
            anyhow::bail!("clip {}: wrote {wrote} notes, Live has {got}", self.name);
        }
        Ok(())
    }
}

/// Write a clip of `notes` into track `track`, slot `slot` (replacing what is there).
pub fn write_clip(d: &Daw, track: usize, slot: usize, beats: f32, name: &str, notes: &[Note]) -> anyhow::Result<()> {
    ensure_scene(d, slot)?;
    let c = Clip { track, slot, beats, name: name.into(), notes: notes.to_vec() };
    let mut b = Batch::default();
    let asked = c.put(&mut b, have_clips(d, &[(track, slot)])[0]);
    c.check(&d.run(b), &asked)
}

/// Live browser picks per style and part: (category, names to try in order). Names are
/// factory sounds that ship with Live 12 (Lite included); the first one found wins.
pub fn sounds(style: Style, part: &str) -> (&'static str, &'static [&'static str]) {
    use Style::*;
    match (style, part) {
        (Jungle, "break") => ("samples", &["Break Scatty 174 bpm", "Breakbeat 134 bpm", "Break Funky 102 bpm"]),
        (HipHop | Lofi, "break") => ("samples", &["Break 90s Vinyl 88 bpm", "Break Ghosts 90 bpm", "Break Funky 102 bpm"]),
        (Industrial | Ebm | DarkTechno, "break") => ("samples", &["Breakbeat 134 bpm", "Break Scatty 174 bpm"]),
        (_, "sub") => ("sounds", &["Basic Sub Sine"]),
        (_, "kick") => ("drums", &["Kick 808 Huge", "Kick 808 Long", "Kick 808 Deep"]),
        (_, "sample") => ("samples", &["Vocal Patience Main", "Vocal Demo Make You Mine"]),
        (_, "break") => ("samples", &["Break Funky 102 bpm", "Break Games You Play 100 bpm", "Breakbeat 134 bpm"]),
        (Lofi, "drums") => ("drums", &["Boom Bap Kit", "Lo-Fi Tech Kit", "808 Core Kit"]),
        (House, "drums") => ("drums", &["909 Core Kit", "Warehouse Stutter Kit", "808 Core Kit"]),
        (HipHop, "drums") => ("drums", &["Boom Bap Kit", "808 Core Kit"]),
        (Trap, "drums") => ("drums", &["808 Core Kit", "Halfstep Kit"]),
        (Pop, "drums") => ("drums", &["707 Core Kit", "808 Core Kit"]),
        (Ambient, "drums") => ("drums", &["Subtle Electronics Kit", "808 Core Kit"]),
        (Lofi, "bass") => ("sounds", &["Electric Bass Soft", "Deep Bass"]),
        (House, "bass") => ("sounds", &["Basic FM House Bass", "Analog Bass"]),
        (HipHop, "bass") => ("sounds", &["Hip-Hop Sub Bass", "Deep Bass"]),
        (Trap, "bass") => ("sounds", &["Sub 808 Bass", "808 Pure"]),
        (Pop, "bass") => ("sounds", &["Analog Bass", "Basic Saw Bass"]),
        (Ambient, "bass") => ("sounds", &["Sub Mellow", "Basic Sub Sine"]),
        (Lofi, "chords") => ("sounds", &["E-Piano Rusty", "E-Piano Moody", "E-Piano Classic"]),
        (House, "chords") => ("sounds", &["House Stab", "Organ House", "Chord Key Stabs"]),
        (HipHop, "chords") => ("sounds", &["E-Piano Old School", "Organ Funky", "E-Piano Classic"]),
        (Trap, "chords") => ("sounds", &["Dark Poly Pad", "Mellow Bells"]),
        (Pop, "chords") => ("sounds", &["Grand Piano", "E-Piano Classic"]),
        (Ambient, "chords") => ("sounds", &["Warm Analog Pad", "Celestial Pad"]),
        (Lofi, _) => ("sounds", &["Dusty Lead", "Mellow Sine Keys"]),
        (House, _) => ("sounds", &["Sweet Lead", "Basic OG Lead"]),
        (HipHop, _) => ("sounds", &["Dusty Bells", "Basic Retro Lead"]),
        (Trap, _) => ("sounds", &["Dreamscape Lead", "Basic Bells"]),
        (Pop, _) => ("sounds", &["Sweet Lead", "Basic Glide Lead"]),
        (Synthwave, "drums") => ("drums", &["LD Core Kit", "DMX Core Kit", "707 Core Kit"]),
        (Synthwave, "bass") => ("sounds", &["Basic Jupo Bass", "Analog Bass", "Basic Saw Bass"]),
        (Synthwave, "chords") => ("sounds", &["String Machine", "Basic Jun Strings", "Cars In The 80s Keys"]),
        (Synthwave, _) => ("sounds", &["Basic Retro Lead", "Superstring Lead", "Basic Glide Lead"]),
        (Ambient, _) => ("sounds", &["Mellow Bells", "Ethereal Brushed Bells"]),
        // the dark styles: harsh kits, reese / distorted basses, metal, choirs, organs
        (Industrial, "drums") => ("drums", &["Fabrik Kit", "Ironman Kit", "Railway Kit", "Driller Kit", "909 Core Kit"]),
        (Ebm, "drums") => ("drums", &["DMX Core Kit", "Cortex Kit", "606 Core Kit", "808 Core Kit"]),
        (Jungle, "drums") => ("drums", &["Crisp Kit", "Dry Session Kit", "Rattle Kit", "Boom Bap Kit"]),
        (Darkwave, "drums") => ("drums", &["DMX Core Kit", "LD Core Kit", "707 Core Kit"]),
        (WitchHouse, "drums") => ("drums", &["Unseen Kit", "Coma Kit", "808 Core Kit"]),
        (DarkTechno, "drums") => ("drums", &["AG Techno Kit", "Warehouse Stutter Kit", "909 Core Kit"]),
        (Industrial, "bass") => ("sounds", &["Hammer Bass", "Corrosive Bass", "Grimer Bass", "Jarble Disto Bass"]),
        (Ebm, "bass") => ("sounds", &["Basic Saw Bass", "Dark Bass", "Noise Bass", "Analog Bass"]),
        (Jungle, "bass") => ("sounds", &["Reese Classic", "Complex Reese Bass", "Basic Reese Bass"]),
        (Darkwave, "bass") => ("sounds", &["Dark Bass", "Electric Bass Raw", "Analog Bass"]),
        (WitchHouse, "bass") => ("sounds", &["Sub 808 Bass", "Talking 808 Bass", "808 Pure"]),
        (DarkTechno, "bass") => ("sounds", &["Dub Techno Bass", "Dark Bass", "Sub Drive"]),
        (Industrial, "chords") => ("sounds", &["Metal Pad", "Organ Angry", "Dark Corner Pad"]),
        (Ebm, "chords") => ("sounds", &["Plate Stab", "Stab Dense", "Analog Stab Lead"]),
        (Jungle, "chords") => ("sounds", &["Dark Swell Pad", "Darkened Strings", "Dark Corner Pad"]),
        (Darkwave, "chords") => ("sounds", &["String Machine", "La String Machine", "Dark Poly Pad"]),
        (WitchHouse, "chords") => ("sounds", &["Digi Noise Choir", "Choir Pad Avalon", "Synthetic Choir Strings"]),
        (DarkTechno, "chords") => ("sounds", &["Drubb Stabs", "Stab Dense", "Dark Corner Pad"]),
        (Industrial, _) => ("sounds", &["Disto Lead", "Grime Lead", "Screech Pad"]),
        (Ebm, _) => ("sounds", &["Analog Stab Lead", "Tech Lead", "Mod Saw Lead"]),
        (Jungle, _) => ("sounds", &["UK Siren Lead", "Dub Siren", "Rave Signal"]),
        (Darkwave, _) => ("sounds", &["Corrosion Bells", "Organ Ghost", "Sunken Bells"]),
        (WitchHouse, _) => ("sounds", &["Church Bell", "Sunken Bells", "MPE Evil Underneath"]),
        (DarkTechno, _) => ("sounds", &["Rave Signal", "Noise Sweep Lead", "Tech Lead"]),
    }
}

/// Load a browser item onto a track (needs Lookout's /live/browser/load addition to
/// AbletonOSC). Tries each name, then the category's first item; returns what loaded.
pub fn load_sound(d: &Daw, track: usize, category: &str, names: &[&str]) -> anyhow::Result<String> {
    if category == "mine" {
        return crate::dig::load(d, track, names.first().copied().unwrap_or(""));
    }
    let mut last = None;
    for name in names.iter().copied().chain(std::iter::once("*")) {
        if name == "*" && (category == "drums" || category == "audio_effects") {
            continue; // the first "drums" item is an empty Drum Rack: silent, so not a fallback
        }
        match d.query_for("/live/browser/load", &[Arg::Int(track as i32), Arg::Str(category.into()), Arg::Str(name.into())], std::time::Duration::from_secs(8)) {
            Ok(v) => return Ok(strs(&v[1.min(v.len())..]).join(" ")),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| anyhow::anyhow!("nothing to load")))
}

/// The producer's memory between requests: what was built, where, and the changes asked for.
/// Saved next to the control file so the MCP server and the overlay share it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Session {
    pub spec: Spec,
    /// the scene the current section lives in
    pub slot: usize,
    /// (scene, name) of each section written so far
    #[serde(default)]
    pub sections: Vec<(usize, String)>,
    /// part -> sound asked for ("swap the piano for a pad")
    #[serde(default)]
    pub sounds: std::collections::BTreeMap<String, String>,
    /// part -> [volume, pan, reverb] changes on top of the style's mix
    #[serde(default)]
    pub mix: std::collections::BTreeMap<String, [f32; 3]>,
    /// part -> [lows, mids, highs in dB, width] on top of the style's channel strip (`engineer`)
    #[serde(default)]
    pub desk: std::collections::BTreeMap<String, [f32; 4]>,
    /// parts whose strip has to be set again (all of them for a new take)
    #[serde(skip)]
    pub remix: std::collections::BTreeSet<String>,
    #[serde(default)]
    pub muted: std::collections::BTreeSet<String>,
    /// parts asked to have no effects ("no effects on the bass"); "*" = all
    #[serde(default)]
    pub nofx: std::collections::BTreeSet<String>,
    /// how hard the kick ducks the rest (sidechain), on top of the style's own: -2 ..= 3, and
    /// PUMP_OFF for none ("more pump", "less pump", "no sidechain")
    #[serde(default)]
    pub pump: i8,
    /// the song laid out in Session View: (scene, beats it plays for), in order
    #[serde(default)]
    pub song: Vec<(usize, f32)>,
    /// while building a song section: (this section, the next) to end it with a fill into the
    /// next, and the parts that sit this section out (they get only the fill, if any)
    #[serde(skip)]
    pub ending: Option<(String, String)>,
    #[serde(skip)]
    pub rest: Vec<&'static str>,
    /// while building a song section: how hard it goes (`Section::push`)
    #[serde(skip)]
    pub push: i8,
    /// the song is on the Arrangement timeline too (songs from before this was kept: it is)
    #[serde(default = "yes")]
    pub timeline: bool,
    /// while building a song: parts whose track already has its sound and effects
    #[serde(skip)]
    pub dressed: std::collections::BTreeSet<String>,
    /// on a deck of the endless mix: four parts, so the bass keeps its own lows (no sub under it)
    #[serde(skip)]
    pub deck: bool,
    /// while editing a song: write only these parts (None = all)
    #[serde(skip)]
    pub only: Option<std::collections::BTreeSet<String>>,
}

fn yes() -> bool {
    true
}

pub const PUMP_OFF: i8 = -9;
/// The producer's sidechain compressor is renamed to this, so it knows its own from yours.
pub const SIDECHAIN: &str = "Lookout Sidechain";

/// How a part ducks under the kick: Live's Compressor keyed from the drums track after its
/// effects, its sidechain EQ a low-pass so only the kick's thump triggers it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Duck {
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    /// in beats, so the swell comes back in time with the groove at any tempo
    pub release_beats: f32,
    pub lowpass_hz: f32,
}

/// The sidechain craft, per style and part. What it encodes:
/// - Dance styles (house, dark techno) pump on purpose: bass and pads duck hard and swell back
///   just before the next kick, the release about half a beat; the pads a little slower.
/// - Trap and witch house: the 808 or bass must get out of the kick's way, so a deep, fast duck
///   (high ratio, short release) on the bass; witch house lets its pads wobble slowly as well.
/// - EBM and industrial: a tight duck on the bass only, short release, so the kick punches
///   through a dense, driven low end without audible pumping; chords barely move.
/// - Pop, hip hop, lofi, jungle, darkwave: gentle, felt-not-heard ducking of the bass (2-3:1),
///   lofi also lets its chords breathe on the beat.
/// - Ambient: none, there's no kick to make room for. Drums and leads never duck.
/// The attack is near zero so the kick's transient leads; the low-pass at ~100-140 Hz keys on the
/// kick, not the hats. `pump` makes it deeper (threshold down 4 dB and ratio x1.35 per step).
pub fn duck(style: Style, part: &str, pump: i8) -> Option<Duck> {
    use Style::*;
    if pump == PUMP_OFF {
        return None;
    }
    // the sample breathes with the chords
    let part = match part {
        "sample" => "chords",
        "sub" => "bass",
        p => p,
    };
    let d = |threshold_db: f32, ratio: f32, release_beats: f32| Some(Duck { threshold_db, ratio, attack_ms: 0.2, release_beats, lowpass_hz: 120.0 });
    let base = match (style, part) {
        (House, "bass") => d(-20.0, 3.0, 0.4),
        (House, "chords") => d(-20.0, 2.5, 0.5),
        (DarkTechno, "bass") => d(-22.0, 4.0, 0.4),
        (DarkTechno, "chords") => d(-22.0, 3.0, 0.5),
        (DarkTechno, "lead") => d(-22.0, 2.5, 0.5),
        (Trap, "bass") => d(-22.0, 5.0, 0.25),
        (WitchHouse, "bass") => d(-22.0, 5.0, 0.3),
        (WitchHouse, "chords") => d(-22.0, 3.0, 0.8),
        (Ebm, "bass") | (Industrial, "bass") => d(-24.0, 4.0, 0.25),
        (Ebm, "chords") | (Industrial, "chords") => d(-18.0, 2.0, 0.3),
        (Lofi, "bass") => d(-20.0, 2.5, 0.35),
        (Lofi, "chords") => d(-20.0, 2.0, 0.5),
        (Pop, "bass") | (HipHop, "bass") | (Jungle, "bass") | (Darkwave, "bass") => d(-20.0, 3.0, 0.3),
        (Pop, "chords") => d(-16.0, 1.8, 0.4),
        (Synthwave, "bass") => d(-22.0, 3.5, 0.35),
        (Synthwave, "chords") => d(-20.0, 2.5, 0.5),
        _ => None,
    };
    // asked for pump on a style that has none here: a moderate duck on bass and chords
    let base = match base {
        None if pump > 0 && (part == "bass" || part == "chords") && style != Ambient => d(-20.0, 2.5, 0.4),
        b => b,
    }?;
    let k = pump.clamp(-2, 3) as f32;
    Some(Duck {
        threshold_db: (base.threshold_db - 4.0 * k).clamp(-40.0, -8.0),
        ratio: (base.ratio * 1.35f32.powf(k)).clamp(1.2, 20.0),
        release_beats: (base.release_beats * (1.0 + 0.1 * k)).clamp(0.15, 1.2),
        ..base
    })
}

/// Put the sidechain on a Lookout track for its part (or take it off): the producer's own
/// compressor goes last in the chain, keyed from the drums track. Returns a report line.
pub fn apply_sidechain(d: &Daw, track: usize, style: Style, part: &str, bpm: f32, pump: i8) -> Option<String> {
    let devs = devices(d, track);
    sidechain_on(d, track, &devs, style, part, bpm, pump)
}

fn sidechain_on(d: &Daw, track: usize, devs: &[String], style: Style, part: &str, bpm: f32, pump: i8) -> Option<String> {
    for (i, dev) in devs.iter().enumerate().rev() {
        if dev == SIDECHAIN {
            d.send("/live/track/delete_device", &[Arg::Int(track as i32), Arg::Int(i as i32)]).ok();
        }
    }
    let duck = duck(style, part, pump)?;
    // (the second deck of the endless mix has drums of its own)
    let names = track_names(d).ok()?;
    let own = if names.get(track).is_some_and(|n| n.ends_with(DECK_B)) { format!("Lookout drums{DECK_B}") } else { "Lookout drums".to_string() };
    let drums = names.iter().position(|n| n.eq_ignore_ascii_case(&own))?;
    if drums == track {
        return None;
    }
    load_sound(d, track, "audio_effects", &["Compressor"]).ok()?;
    let devs = devices(d, track);
    let idx = devs.iter().rposition(|x| x.contains("Compressor"))?;
    let release_ms = duck.release_beats * 60_000.0 / bpm.max(40.0);
    let r = d
        .query(
            "/live/device/sidechain",
            &[
                Arg::Int(track as i32),
                Arg::Int(idx as i32),
                Arg::Int(drums as i32),
                Arg::Float(duck.threshold_db),
                Arg::Float(duck.ratio),
                Arg::Float(duck.attack_ms),
                Arg::Float(release_ms),
                Arg::Float(duck.lowpass_hz),
                Arg::Str(SIDECHAIN.into()),
            ],
        )
        .ok()?;
    let _ = r;
    Some(format!("ducks under the kick ({:.1}:1 at {:.0} dB, release {:.0} ms)", duck.ratio, duck.threshold_db, release_ms))
}

impl Session {
    pub fn new(spec: Spec, slot: usize) -> Session {
        Session { spec, slot, sections: vec![(slot, "main".into())], sounds: Default::default(), mix: Default::default(), desk: Default::default(), remix: PARTS.map(String::from).into(), muted: Default::default(), nofx: Default::default(), pump: 0, song: Vec::new(), ending: None, rest: Vec::new(), push: 0, timeline: true, dressed: Default::default(), deck: false, only: None}
    }
    pub(crate) fn path() -> std::path::PathBuf {
        // tests never touch the real session
        if cfg!(test) {
            return std::env::temp_dir().join(format!("lookout-test-{}", std::process::id())).join("producer.json");
        }
        crate::control::info_path().with_file_name("producer.json")
    }
    pub fn load() -> Option<Session> {
        serde_json::from_str(&std::fs::read_to_string(Self::path()).ok()?).ok()
    }
    pub fn save(&self) {
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, serde_json::to_string_pretty(self).unwrap_or_default());
    }
    pub fn section(&self) -> String {
        self.sections.iter().find(|(s, _)| *s == self.slot).map(|x| x.1.clone()).unwrap_or_else(|| "main".into())
    }
}

/// Effects after each part's instrument, from Live's own audio effects and their presets (all in
/// Live Lite): grit for industrial, crushed drums for EBM, tape for lofi, halls for witch house.
pub fn fx(style: Style, part: &str) -> &'static [&'static str] {
    use Style::*;
    match (style, part) {
        (Industrial, "drums") => &["Drum Buss Gritty"],
        (Industrial, "bass") => &["Gritty Bass"],
        (Industrial, "chords") => &["Dirt & Grit", "Dark Medium Room"],
        (Industrial, "lead") => &["Heavy Tube", "Dub Echo"],
        (Ebm, "drums") => &["Drums Crushed"],
        (Ebm, "bass") => &["Analog Clip"],
        (Ebm, "chords") => &["Ping"],
        (Ebm, "lead") => &["Analog Clip", "16th Ping Pong"],
        (Jungle, "drums") => &["Drums Room"],
        (Jungle, "break") => &["Drums Overdriven"],
        (Jungle, "bass") => &["Soft Shaper"],
        (Jungle, "chords") => &["Dark Hall"],
        (Jungle, "lead") => &["Dub Echo"],
        (Darkwave, "drums") => &["Dark Medium Room"],
        (Darkwave, "bass") => &["Chorus Bass"],
        (Darkwave, "chords") => &["Ensemble Deep"],
        (Darkwave, "lead") => &["Chorus Classic", "Longest Ping Pong"],
        (WitchHouse, "drums") => &["Low Sample Rate"],
        (WitchHouse, "bass") => &["808 Shaper"],
        (WitchHouse, "chords") => &["Tape Flutter", "Dark Hall"],
        (WitchHouse, "lead") => &["Space Reverb"],
        (DarkTechno, "drums") => &["Beat Clipper"],
        (DarkTechno, "bass") => &["Filter Driver"],
        (DarkTechno, "chords") => &["Dub Echo"],
        (DarkTechno, "lead") => &["Rhythmic Space"],
        (Lofi, "drums") => &["Some Dust"],
        (Lofi, "chords") => &["Tape Flutter"],
        (Lofi, "lead") => &["Vintage Tape Channel"],
        (House, "drums") => &["Mix Gel"],
        // (no "Trem Ghost Pump": the sidechain already pumps them)
        (House, "chords") => &["Warm Ensemble"],
        (House, "lead") => &["Ping"],
        (HipHop, "drums") => &["A Bit Warmer"],
        (HipHop, "chords") => &["Tape Flutter"],
        (HipHop, "lead") => &["Slap Back"],
        (Trap, "drums") => &["Beat Clipper"],
        (Trap, "bass") => &["808 Shaper"],
        (Trap, "lead") => &["Ping"],
        (Pop, "drums") => &["Mix Gel"],
        (Pop, "chords") => &["Warm Ensemble"],
        (Pop, "lead") => &["Slap Back"],
        (Synthwave, "drums") => &["Mix Gel"],
        (Synthwave, "chords") => &["Warm Ensemble"],
        (Synthwave, "lead") => &["Slap Back"],
        (Ambient, "chords") => &["Large Hall"],
        (Ambient, "lead") => &["Longest Ping Pong"],
        (_, "break") => &["A Bit Warmer"],
        (Ebm | Industrial | DarkTechno | House, "sample") => &["Dub Echo"],
        (_, "sample") => &["Slap Back"],
        (_, "sub") => &[],
        (_, "kick") => &["808 Shaper"],
        _ => &[],
    }
}

/// Is this device one of the producer's effects (for any style)? Those get swapped on a restyle;
/// anything else on the track is the user's and stays.
pub fn is_our_fx(dev: &str) -> bool {
    // (the tremolo is in older sets)
    crate::engineer::is_desk(dev) || dev.eq_ignore_ascii_case("Trem Ghost Pump") || crate::heavy::FX.iter().any(|n| n.eq_ignore_ascii_case(dev)) || Style::ALL.iter().any(|st| PARTS.iter().any(|p| fx(*st, p).iter().any(|n| n.eq_ignore_ascii_case(dev))))
}

/// Make the effects after the instrument match `want`: remove the producer's old ones, add the new.
pub fn set_fx(d: &Daw, track: usize, want: &[&str]) -> anyhow::Result<Vec<String>> {
    fx_on(d, track, &devices(d, track), want)
}

/// How much of a reverb or delay to mix in, if this effect is one. Live's presets for them are
/// made for return tracks: all echo and none of the sound itself.
fn blend(effect: &str, part: &str) -> Option<f32> {
    let l = effect.to_lowercase();
    let room = ["room", "hall", "reverb"].iter().any(|w| l.contains(w));
    if !room && !["ping", "slap", "echo", "delay"].iter().any(|w| l.contains(w)) {
        return None;
    }
    Some(match part {
        "drums" | "break" => 0.12,
        "bass" => 0.08,
        _ if room => 0.3,
        _ => 0.25,
    })
}

/// What a sound's peak doesn't say about how loud it is, in dB: one that rings on is louder, one
/// that is gone at once is quieter. A club's hook is short notes, so nothing gets to ring there.
fn rings(style: Style, part: &str, hold: f32) -> f32 {
    let r = (hold - 0.4) * 10.0;
    match part {
        "lead" if crate::theory::dance(style) => r.min(0.0),
        "lead" => r,
        "chords" => (r * 2.0).min(0.0),
        _ => 0.0,
    }
}

/// Bring back the dry sound of effects that came all wet.
fn undrown(d: &Daw, track: usize, part: &str, devs: &[String]) {
    // this one adds 4 dB on top of the level the desk just set: the kick hits the ceiling
    if let Some(i) = devs.iter().position(|x| x.eq_ignore_ascii_case("Mix Gel")) {
        let _ = d.send("/live/device/set/parameter/value", &[Arg::Int(track as i32), Arg::Int(i as i32), Arg::Int(7), Arg::Float(0.0)]);
    }
    for (i, dev) in devs.iter().enumerate() {
        let Some(mix) = blend(dev, part).filter(|_| is_our_fx(dev)) else { continue };
        let mut b = Batch::default();
        for what in ["name", "value", "min", "max"] {
            b.ask(&format!("/live/device/get/parameters/{what}"), vec![Arg::Int(track as i32), Arg::Int(i as i32)]);
        }
        let Ok([names, now, lo, hi]) = <[_; 4]>::try_from(d.run(b)) else { continue };
        let (Ok(names), Ok(now), Ok(lo), Ok(hi)) = (names, now, lo, hi) else { continue };
        let at = |v: &[Arg], k: usize| v.get(k).and_then(|a| a.as_f32());
        // what goes into a room is 250 Hz to 6 kHz: low notes ringing on are mud
        for (name, v) in [("In LowCut On", 1.0), ("In Filter Freq", 0.543), ("In Filter Width", 0.48)] {
            if let Some(k) = names.iter().position(|x| x.as_str() == Some(name)) {
                let _ = d.send("/live/device/set/parameter/value", &[Arg::Int(track as i32), Arg::Int(i as i32), Arg::Int(k as i32 - 2), Arg::Float(v)]);
            }
        }
        for (k, _) in names.iter().enumerate().filter(|n| n.1.as_str().is_some_and(|x| x.ends_with("Dry/Wet"))) {
            if let (Some(v), Some(l), Some(h)) = (at(&now, k), at(&lo, k), at(&hi, k)) {
                if h > l && (v - l) / (h - l) > 0.9 {
                    let _ = d.send("/live/device/set/parameter/value", &[Arg::Int(track as i32), Arg::Int(i as i32), Arg::Int(k as i32 - 2), Arg::Float(l + mix * (h - l))]);
                }
            }
        }
    }
}

fn fx_on(d: &Daw, track: usize, devs: &[String], want: &[&str]) -> anyhow::Result<Vec<String>> {
    // the channel strip and the sidechain compressor have their own keepers
    let have: Vec<&String> = devs.iter().filter(|x| is_our_fx(x) && !crate::engineer::is_desk(x)).collect();
    if have.len() == want.len() && have.iter().zip(want).all(|(h, w)| h.eq_ignore_ascii_case(w)) {
        return Ok(want.iter().map(|x| x.to_string()).collect());
    }
    for (i, dev) in devs.iter().enumerate().rev() {
        if is_our_fx(dev) && !crate::engineer::is_desk(dev) {
            d.send("/live/track/delete_device", &[Arg::Int(track as i32), Arg::Int(i as i32)]).ok();
        }
    }
    let mut got = Vec::new();
    for w in want {
        if load_sound(d, track, "audio_effects", &[w]).is_ok() {
            got.push(w.to_string());
        }
    }
    Ok(got)
}

/// A balanced starting mix per style and part: Live fader (0.85 = 0 dB), pan (-1..1), send A
/// (Return A, a reverb in Live's default set).
pub fn base_mix(style: Style, part: &str) -> [f32; 3] {
    let wet = match style {
        Style::Ambient => 0.55,
        Style::Lofi => 0.3,
        Style::Pop | Style::HipHop => 0.2,
        Style::House | Style::Trap => 0.15,
        // dark styles: industrial and EBM dry and in your face, witch house drowned
        Style::Industrial | Style::Ebm => 0.1,
        Style::DarkTechno => 0.18,
        Style::Jungle => 0.22,
        Style::Darkwave => 0.32,
        Style::WitchHouse => 0.5,
        Style::Synthwave => 0.3,
    };
    match part {
        "drums" => [0.82, 0.0, 0.05],
        "kick" => [0.82, 0.0, 0.0],
        "break" => [if matches!(style, Style::Jungle | Style::HipHop | Style::Lofi | Style::Trap) { 0.8 } else { 0.62 }, 0.0, 0.06],
        "bass" | "sub" => [0.78, 0.0, 0.0],
        "chords" => [0.68, -0.15, wet],
        "sample" => [0.68, 0.08, wet * 0.7],
        _ => [0.64, 0.2, wet + 0.1],
    }
}

/// Plain words for sounds: (word, category, browser name).
const SOUND_WORDS: &[(&str, &str, &str)] = &[
    ("boom bap", "drums", "Boom Bap Kit"),
    ("909", "drums", "909 Core Kit"),
    ("808 kit", "drums", "808 Core Kit"),
    ("707", "drums", "707 Core Kit"),
    ("606", "drums", "606 Core Kit"),
    ("lofi kit", "drums", "Lo-Fi Tech Kit"),
    ("808", "sounds", "Sub 808 Bass"),
    ("sub", "sounds", "Basic Sub Sine"),
    ("rhodes", "sounds", "E-Piano Classic"),
    ("e-piano", "sounds", "E-Piano Classic"),
    ("electric piano", "sounds", "E-Piano Classic"),
    ("wurli", "sounds", "E-Piano Wurli"),
    ("piano", "sounds", "Grand Piano"),
    ("organ", "sounds", "Organ Plush"),
    ("strings", "sounds", "Classic Ensemble Pad"),
    ("choir", "sounds", "Choir Pad Avalon"),
    ("pad", "sounds", "Warm Analog Pad"),
    ("bells", "sounds", "Mellow Bells"),
    ("bell", "sounds", "Mellow Bells"),
    ("pluck", "sounds", "Simple Pluck"),
    ("guitar", "sounds", "Guitar Electric Clean"),
    ("flute", "sounds", "Synthetic Flute"),
    ("brass", "sounds", "Basic Synth Brass"),
    ("keys", "sounds", "E-Piano Classic"),
    ("synth", "instruments", "Drift"),
];

/// Which part a word names.
pub(crate) fn part_word(w: &str) -> Option<&'static str> {
    Some(match w {
        "drums" | "drum" | "beat" | "kit" | "hats" | "hat" | "hihats" | "kick" | "snare" | "percussion" => "drums",
        "bass" | "bassline" | "808" | "sub" => "bass",
        "chords" | "chord" | "keys" | "piano" | "rhodes" | "pad" | "pads" | "organ" | "harmony" => "chords",
        "lead" | "melody" | "topline" | "solo" => "lead",
        "break" | "breaks" | "breakbeat" | "amen" | "chops" => "break",
        "sample" | "samples" | "vocal" | "vocals" => "sample",
        _ => return None,
    })
}

fn p_all(t: &[String]) -> bool {
    t.len() == 1 && t[0] == "*"
}

pub fn parts_in(text: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    for w in text.split(|c: char| !c.is_alphanumeric() && c != '-') {
        if let Some(p) = part_word(w) {
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// The sound a phrase asks for: (part it suits, category, browser name or the phrase itself).
fn sound_for(phrase: &str) -> (Option<&'static str>, &'static str, String) {
    let p = phrase.trim();
    // "my felt piano": a preset or rack the artist saved in Live's User Library
    if let Some(own) = p.strip_prefix("my ") {
        if let Some((part, s)) = crate::dig::called(own) {
            return (part, "mine", s.trim_start_matches("mine:").to_string());
        }
        return (None, "user_library", own.to_string());
    }
    if let Some((name, _)) = crate::palette::plugin(p) {
        return (None, "plugins", name.to_string());
    }
    for (w, cat, name) in SOUND_WORDS {
        if p.contains(w) {
            let part = match *cat {
                "drums" => Some("drums"),
                _ if ["808", "sub"].contains(w) => Some("bass"),
                _ => None,
            };
            return (part, cat, name.to_string());
        }
    }
    if p.contains("break") || p.contains("loop") || p.contains("bpm") {
        // a break loop from Live's samples: "the funky break", "games you play", "90s vinyl"
        let words: String = p.split_whitespace().filter(|w| !["one", "loop", "sample"].contains(w)).collect::<Vec<_>>().join(" ");
        return (Some("break"), "samples", words);
    }
    let cat = if p.contains("kit") { "drums" } else { "sounds" };
    (if cat == "drums" { Some("drums") } else { None }, cat, p.to_string())
}

/// Change the session from plain words: "darker", "busier hats", "swap the piano for a pad",
/// "make a chorus", "louder drums", "more reverb on the lead", "no bass", "faster", "in F minor".
/// Returns what changed (empty = nothing understood). Each clause ("louder drums, more reverb on
/// the lead") is its own change, so a move only goes to the part named in its clause.
pub fn revise(sess: &mut Session, request: &str) -> Vec<String> {
    revise_all(sess, request).iter().map(|d| crate::dig::clean(d)).collect()
}

fn revise_all(sess: &mut Session, request: &str) -> Vec<String> {
    // harmony first ("a tritone sub", "ii V I", "richer chords")
    let (mut known, rest) = crate::harmony::direct(sess, request);
    let Some(rest) = rest else { return known };
    // whose sounds ("use my samples", "another kit")
    let whose = crate::dig::direct(sess, &rest);
    if !whose.is_empty() {
        known.extend(whose);
        return known;
    }
    // the sample ("flip it", "reverse the sample"), then the bass line ("a rolling bassline")
    let (did, rest) = crate::flip::direct(sess, &rest);
    known.extend(did);
    let Some(rest) = rest else { return known };
    let (did, rest) = crate::bass::direct(sess, &rest);
    known.extend(did);
    let Some(rest) = rest else { return known };
    let request = rest.as_str();
    // places in the song, complaints and shapes ("the middle drags", "too busy", "a slow burn")
    // the engineer's words first ("muddy", "ghost notes"); what's left of the line goes on
    let (mut mixed, rest) = crate::engineer::direct(sess, request);
    known.append(&mut mixed);
    let mut mixed = known;
    let Some(rest) = rest else { return mixed };
    let request = rest.as_str();
    let mut did = crate::shape::direct(sess, request, true);
    if !did.is_empty() {
        mixed.extend(did);
        return mixed;
    }
    let lower = request.to_lowercase();
    for clause in lower.split([',', ';']).flat_map(|c| c.split(" and ")).flat_map(|c| c.split(" then ")) {
        if !clause.trim().is_empty() {
            did.extend(revise_one(sess, clause));
        }
    }
    if did.is_empty() {
        did = crate::shape::direct(sess, request, false);
    }
    mixed.extend(did);
    mixed
}

pub(crate) fn revise_one(sess: &mut Session, request: &str) -> Vec<String> {
    let t = format!(" {} ", request.to_lowercase().replace([',', '.', '!', '?'], " "));
    let has = |w: &str| t.contains(w);
    let mut did = Vec::new();
    let spec = &mut sess.spec;

    // a new section goes into the next empty scene
    for (word, name) in [("chorus", "chorus"), ("verse", "verse"), ("bridge", "bridge"), ("intro", "intro"), ("outro", "outro"), ("drop", "drop"), ("breakdown", "breakdown"), ("variation", "variation")] {
        // "make the chorus darker" and "groovier in the verse" are about the one there is
        let there = t.split_once(&format!(" the {word} ")).is_some_and(|x| !x.1.trim().is_empty() || x.0.split_whitespace().any(|w| !["make", "write", "give", "me", "now", "do", "can", "could", "you", "please", "ok"].contains(&w))) && !has(" add ") && !has(" new ");
        if has(word) && !there && (has("make") || has("add") || has("write") || has("new") || has("give") || has("now")) {
            let slot = sess.sections.iter().map(|x| x.0).max().unwrap_or(sess.slot) + 1;
            sess.slot = slot;
            sess.sections.push((slot, name.to_string()));
            spec.seed = spec.seed.wrapping_add(17);
            match name {
                "chorus" | "drop" => {
                    spec.energy = (spec.energy + 1).min(2);
                    spec.lead = true;
                    spec.dark = (spec.dark - 1).max(-2);
                }
                "bridge" => spec.shift = (spec.shift + 2) % 4,
                "intro" | "outro" | "breakdown" => {
                    spec.energy = (spec.energy - 1).max(-2);
                    spec.lead = false;
                }
                _ => {}
            }
            did.push(format!("new {name} in scene {}", slot + 1));
            break;
        }
    }

    // sidechain: "more pump", "pump it", "sidechain the bass", "less pump", "no sidechain"
    let pump_word = has("pump") || has("sidechain") || has("side chain") || has("side-chain") || has("ducking") || has(" duck");
    if pump_word {
        if has(" no ") || has("without") || has("remove") || has("turn off") || has(" off ") || has("kill") {
            sess.pump = PUMP_OFF;
            did.push("no sidechain".into());
        } else if has("less") || has("subtle") || has("gentler") || has("softer") || has("lighter") {
            sess.pump = if sess.pump == PUMP_OFF { -1 } else { (sess.pump - 1).max(-2) };
            did.push("gentler sidechain".into());
        } else {
            sess.pump = if sess.pump == PUMP_OFF { 0 } else { (sess.pump + 1).min(3) };
            did.push("more sidechain pump".into());
        }
        return did;
    }

    // swap a sound: "swap the piano for a pad", "change the drums to a 909 kit", "use bells for the lead"
    let swap_verb = [" swap ", " replace ", " change ", " switch ", " use ", " try "].iter().any(|v| t.contains(v));
    let mut swapped = false;
    if swap_verb {
        for conn in [" for ", " with ", " to ", " into ", " on "] {
            if let Some(i) = t.find(conn) {
                let (left, right) = (&t[..i], &t[i + conn.len()..]);
                // "use bells for the lead": the sound comes first
                let (sound_side, part_side) = if t.contains(" use ") || t.contains(" try ") { (left, right) } else { (right, left) };
                let phrase: String = sound_side.split_whitespace().filter(|w| !["a", "an", "the", "some", "swap", "replace", "change", "switch", "use", "try", "please", "it"].contains(w)).collect::<Vec<_>>().join(" ");
                if phrase.is_empty() {
                    continue;
                }
                let (suits, cat, name) = sound_for(&phrase);
                let part = parts_in(part_side).first().copied().or(suits).unwrap_or("chords");
                sess.sounds.insert(part.to_string(), format!("{cat}:{name}"));
                did.push(format!("{part} → {name}"));
                swapped = true;
                break;
            }
        }
    }
    let spec = &mut sess.spec;

    // a new style: "industrial", "make it witch house", "turn it into jungle"
    let words = t.split_whitespace().count();
    if !swapped && (words <= 2 || has("make it ") || has("turn it into") || has(" style") || has("switch to")) {
        if let Some(st) = Style::parse(&t).or_else(|| crate::lingo::genre(&t).map(|g| g.base)).filter(|st| *st != spec.style) {
            spec.style = st;
            spec.bpm = st.default_bpm();
            spec.minor = spec.minor || st.is_dark();
            spec.dark = if st.is_dark() { spec.dark.max(1) } else { spec.dark.min(0) };
            spec.breaks = st == Style::Jungle;
            crate::theory::reroll(spec, &t);
            did.push(format!("style → {} ({:.0} BPM)", st.name(), spec.bpm));
        }
    }

    // worn and imperfect, or tidy again
    if has("wabi") {
        crate::theory::set_wabi(spec, !(has(" no ") || has(" less ") || has(" without ")));
        did.push(if spec.roll.as_ref().is_some_and(|r| r.wabi) { "wabi-sabi: looser, sparer, worn tape" } else { "no wabi-sabi" }.into());
    }

    // mood
    if ["darker", "moodier", "sadder", "more moody", "gloomier", "deeper", "grimier", "grittier", "dirtier", "filthier", "nastier", "murkier", "creepier", "spookier", "more menacing", "more evil"].iter().any(|w| has(w)) {
        spec.dark = (spec.dark + 1).min(2);
        did.push("darker".into());
    }
    if ["brighter", "happier", "lighter", "more uplifting", "sunnier", "shinier", "glossier", "more lush", "lusher", "dreamier", "more euphoric"].iter().any(|w| has(w)) {
        spec.dark = (spec.dark - 1).max(-2);
        did.push("brighter".into());
    }
    // energy
    let mix_words = ["louder", "quieter", "softer", "turn", "reverb", "wet", "dry", "pan", "level", "volume"];
    let is_mix = mix_words.iter().any(|w| has(w));
    // "overly busy", "it's a bit busy": a complaint, not a wish
    let crowded = {
        let w: Vec<&str> = t.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect();
        w.windows(2).any(|p| ["busy", "crowded", "cluttered"].contains(&p[1]) && ["too", "overly", "over", "so", "less", "bit", "little", "kinda", "pretty", "very", "really", "way", "as", "it's", "its", "is", "sounds", "feels"].contains(&p[0]))
    };
    if !crowded && ["busier", "busy", "more energy", "harder", "more drive", "more going on", "pick it up", "more hats", "faster hats", "more chops", "chop it up", "choppier", "more stutter", "slap", "bang", "knock", "punchier", "bouncier", "more bounce", "hit harder", "hits harder", "go harder", "more hype", "groovier", "crispier", "rowdier"].iter().any(|w| has(w)) {
        spec.energy = (spec.energy + 1).min(2);
        did.push("busier".into());
    }
    if crowded || ["sparser", "simpler", "calmer", "chill", "less busy", "laid back", "laid-back", "emptier", "fewer", "stripped", "smoother", "silkier", "more chill", "vibier", "floatier", "airier", "mellower", "softer groove", "lazier"].iter().any(|w| has(w)) && !is_mix {
        spec.energy = (spec.energy - 1).max(-2);
        did.push("sparser".into());
    }
    // tempo and key
    let words: Vec<&str> = t.split_whitespace().collect();
    if let Some(bpm) = words.windows(2).find_map(|w| if w[1].starts_with("bpm") { w[0].parse::<f32>().ok() } else { w[0].strip_suffix("bpm").and_then(|x| x.parse().ok()) }) {
        spec.bpm = bpm.clamp(40.0, 220.0);
        did.push(format!("{bpm:.0} BPM"));
    } else if has("faster") || has("speed up") || has("speed it up") {
        spec.bpm = (spec.bpm + 8.0).min(220.0);
        did.push(format!("{:.0} BPM", spec.bpm));
    } else if has("slower") || has("slow down") || has("slow it down") {
        spec.bpm = (spec.bpm - 8.0).max(40.0);
        did.push(format!("{:.0} BPM", spec.bpm));
    }
    for (i, w) in words.iter().enumerate() {
        if (*w == "in" || *w == "to") && i + 1 < words.len() {
            let w1 = words[i + 1];
            if w1.len() <= 3 && w1.chars().next().map(|c| "abcdefg".contains(c)).unwrap_or(false) {
                if let Some((r, m)) = parse_key(&format!("{} {}", w1, words.get(i + 2).copied().unwrap_or(""))) {
                    spec.root = r;
                    spec.minor = m;
                    spec.heard = None;
                    did.push(format!("key {}", spec.key_name()));
                    break;
                }
            }
        }
    }
    if !did.iter().any(|d| d.starts_with("key")) && spec.heard.is_none() {
        if has(" minor ") && !spec.minor {
            spec.minor = true;
            did.push(format!("key {}", spec.key_name()));
        } else if has(" major ") && spec.minor {
            spec.minor = false;
            did.push(format!("key {}", spec.key_name()));
        }
    }
    // a mode by name: only the scale and the chords move, so you hear what the mode does
    let question = ["what", "why", "how", "is ", "which", "who", "does", "explain"].iter().any(|w| t.trim_start().starts_with(w));
    let told = t.split_whitespace().count() <= 2 || [" make ", " in ", " to ", " into ", " try ", " go ", " switch "].iter().any(|w| t.contains(w));
    if let Some(m) = crate::theory::mode_in(&t).filter(|_| told && !question && spec.heard.is_none() && spec.roll.is_some()) {
        if spec.roll.as_ref().is_some_and(|r| r.mode == m) {
            did.push(format!("it's {} already", m.name()));
        } else {
            crate::theory::set_mode(spec, m);
            did.push(format!("{} {}", spec.key_name().split(' ').next().unwrap_or(""), m.name()));
        }
    }
    // major to minor or back: chords that belong to the new mode
    if spec.roll.as_ref().is_some_and(|r| r.mode.minor() != spec.minor) {
        crate::theory::reroll(spec, &t);
    }
    if let Some(bars) = words.windows(2).find_map(|w| if w[1].starts_with("bar") { w[0].parse::<usize>().ok() } else { None }) {
        spec.bars = bars.clamp(1, 32);
        did.push(format!("{} bars", spec.bars));
    }
    if ["another", "different", "new one", "try again", "again", "reroll", "shuffle"].iter().any(|w| has(w)) && !swapped {
        spec.seed = spec.seed.wrapping_add(101);
        crate::theory::reroll(spec, &t);
        did.push("new take".into());
    }

    // parts in and out
    let named = parts_in(&t);
    let drop = [" no ", " drop the ", " drop ", " remove ", " without ", " mute ", " lose the ", " kill the "].iter().any(|w| t.contains(w));
    let back = [" bring back ", " unmute ", " add ", " put back ", " with a ", " with the "].iter().any(|w| t.contains(w));
    // effects on and off: "no effects", "no effects on the bass", "bring back the effects"
    let fx_talk = has(" effect") || has(" fx ");
    if fx_talk {
        let targets: Vec<String> = if named.is_empty() { vec!["*".into()] } else { named.iter().map(|x| x.to_string()).collect() };
        let off = drop || has(" dry ") || has(" bypass ") || has(" off ");
        for p in &targets {
            if off {
                sess.nofx.insert(p.clone());
            } else if p == "*" {
                sess.nofx.clear();
            } else {
                sess.nofx.remove(p);
                sess.nofx.remove("*");
            }
        }
        let on = if p_all(&targets) { "".to_string() } else { format!(" on the {}", targets.join(", ")) };
        did.push(if off { format!("no effects{on}") } else { format!("effects back{on}") });
    }
    if !swapped && !fx_talk {
        for p in &named {
            if drop && !did.iter().any(|d| d.starts_with("new ")) {
                if *p == "lead" {
                    spec.lead = false;
                } else {
                    sess.muted.insert(p.to_string());
                }
                did.push(format!("no {p}"));
            } else if back && !is_mix {
                if *p == "lead" && !spec.lead {
                    spec.lead = true;
                    did.push("add lead".into());
                } else if sess.muted.remove(*p) {
                    did.push(format!("{p} back"));
                }
            }
        }
    }

    // mix moves need a part (or "everything"/"all" for reverb)
    if is_mix {
        let all = has("everything") || has(" all ") || has(" mix ");
        let targets: Vec<&str> = if named.is_empty() && (all || has("reverb") || has("wet") || has("dry")) { vec!["chords", "lead"] } else { named.clone() };
        for p in targets {
            let m = sess.mix.entry(p.to_string()).or_insert([0.0; 3]);
            let mut what = Vec::new();
            if has("louder") || has("turn up") || has("turn the") && has(" up ") || has("bring up") || has("boost") {
                m[0] += 0.07;
                what.push("louder");
            } else if has("quieter") || has("softer") || has("turn down") || has("turn the") && has(" down ") || has("lower") {
                m[0] -= 0.07;
                what.push("quieter");
            }
            if has("more reverb") || has("wetter") || has("more space") || has("spacier") || has("more verb") {
                m[2] += 0.15;
                what.push("more reverb");
            } else if has("less reverb") || has("drier") || has(" dry ") || has("no reverb") {
                m[2] -= if has("no reverb") { 1.0 } else { 0.15 };
                what.push("less reverb");
            }
            if has("pan") && has("left") {
                m[1] -= 0.3;
                what.push("panned left");
            } else if has("pan") && has("right") {
                m[1] += 0.3;
                what.push("panned right");
            } else if has("center") || has("centre") {
                m[1] = -base_mix(sess.spec.style, p)[1];
                what.push("centred");
            }
            if !what.is_empty() {
                did.push(format!("{p} {}", what.join(", ")));
            }
        }
    }
    did
}


/// A chopped break that knows its slices: groove skeletons put real kick and snare slices where
/// they belong, the loop's own hats and ghosts fill in between, phrases end in snare rolls.
/// Without at least one kick and one snare it falls back to the beat-order chops.
fn chop_by_roles(spec: &Spec, roles: &[crate::breaks::Role]) -> Vec<Note> {
    use crate::breaks::{chop_bar, Role, FILLS, SKELETONS, SPARSE, STRAIGHT};
    if !roles.contains(&Role::Kick) || !roles.contains(&Role::Snare) {
        let mut sp = spec.clone();
        sp.breaks = true;
        return sketch(&sp).parts.into_iter().find(|p| p.name == "break").map(|p| p.notes).unwrap_or_default();
    }
    let again = spec.roll.as_ref().map(|r| r.rechop).unwrap_or(0) as u64;
    let mut rng = Rng(spec.seed.wrapping_add(again * 7919).wrapping_mul(31) | 1);
    let e = spec.energy.clamp(-2, 2);
    let n = roles.len();
    let skeleton = SKELETONS[(rng.next() * SKELETONS.len() as f32) as usize % SKELETONS.len()];
    let mut out = Vec::new();
    for bar in 0..spec.bars {
        let src = ((bar % 4) * 16) % n;
        let pattern = if bar % 4 == 3 || (e >= 2 && bar % 2 == 1) {
            FILLS[(rng.next() * FILLS.len() as f32) as usize % FILLS.len()]
        } else if bar % 4 == 0 && e < 1 {
            STRAIGHT
        } else if e <= -1 {
            SPARSE
        } else if e >= 1 && rng.next() < 0.5 {
            SKELETONS[(rng.next() * SKELETONS.len() as f32) as usize % SKELETONS.len()]
        } else {
            skeleton
        };
        let mut pick = |k: usize| (rng.next() * k as f32) as usize % k.max(1);
        for (at, slice, vel) in chop_bar(roles, src, pattern, &mut pick) {
            let at = at + crate::theory::late(spec, at);
            out.push(Note { pitch: 36 + slice as u8, start: bar as f32 * 4.0 + at, dur: if vel >= 100 { 0.25 } else { 0.2 }, vel });
        }
    }
    out
}

/// Device names on a track.
pub fn devices(d: &Daw, track: usize) -> Vec<String> {
    d.query("/live/track/get/devices/name", &[Arg::Int(track as i32)]).map(|v| strs(&v[1.min(v.len())..])).unwrap_or_default()
}

/// Put `want` ("category:name") on a Lookout track, replacing what the producer loaded before.
pub fn swap_sound(d: &Daw, track: usize, want: &str) -> anyhow::Result<String> {
    let before = devices(d, track);
    let got = swap_on(d, track, want, &before)?;
    if let Some(name) = want.strip_prefix("mine:") {
        crate::dig::ready(d, track, "", name)?;
    }
    Ok(got)
}

fn swap_on(d: &Daw, track: usize, want: &str, before: &[String]) -> anyhow::Result<String> {
    let (cat, name) = want.split_once(':').unwrap_or(("sounds", want));
    let got = load_sound(d, track, cat, &[name])?;
    let mut after = devices(d, track);
    // a busy Live says yes to a sample before it is on the track
    let until = std::time::Instant::now() + std::time::Duration::from_secs(6);
    while cat == "mine" && !after.iter().any(|x| x == name) && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(150));
        after = devices(d, track);
    }
    // Live either replaced the instrument or added the new one after the old ones: drop the old
    if after.len() > before.len() && !before.is_empty() {
        for i in (0..before.len()).rev() {
            d.send("/live/track/delete_device", &[Arg::Int(track as i32), Arg::Int(i as i32)])?;
        }
    }
    Ok(got)
}

/// The one instrument on the track is one the producer picks from, not the user's own choice.
fn played_by_us(_s: &Spec, part: &str, devs: &[String]) -> bool {
    let recent = crate::theory::recent();
    let ours = |dev: &str| crate::dig::ours(dev) || Style::ALL.iter().any(|st| sounds(*st, part).1.iter().chain(crate::theory::more_sounds(*st, part)).any(|n| n.eq_ignore_ascii_case(dev))) || part == crate::flip::PART && crate::flip::ours(dev) || recent.iter().any(|t| t.sounds.iter().any(|n| n.eq_ignore_ascii_case(dev)));
    let inst: Vec<&String> = devs.iter().filter(|x| !is_our_fx(x)).collect();
    inst.len() == 1 && ours(inst[0])
}

/// Give a part's track its sound, effects and sidechain. `devs` is what it has now; returns what
/// it ends up with.
pub(crate) fn dress(d: &Daw, sess: &Session, s: &Spec, part: &str, track: usize, mut devs: Vec<String>, instruments: bool, report: &mut Vec<String>) -> Vec<String> {
    // a break of the artist's is turned to the song's tempo
    let turned = |x: &str| x.strip_prefix("mine:").filter(|_| part == "break").map(|n| format!("mine:{}", crate::dig::at_tempo(n, s.bpm))).unwrap_or_else(|| x.to_string());
    if let Some(want) = &sess.sounds.get(part).map(|x| turned(x)) {
        let wanted = want.split_once(':').map(|x| x.1).unwrap_or(want);
        // already there? ("funky break" is on if the device is "Break Funky 102 bpm")
        let has = |dev: &str| dev.eq_ignore_ascii_case(wanted) || wanted.split_whitespace().all(|w| dev.to_lowercase().contains(&w.to_lowercase()));
        if devs.first().map(|x| !has(x)).unwrap_or(true) {
            match swap_on(d, track, want, &devs) {
                Ok(_) => {
                    if want.starts_with("mine:") {
                        if let Err(e) = crate::dig::ready(d, track, part, wanted) {
                            report.push(format!("  {part}: {e}"));
                        }
                    }
                    devs = devices(d, track)
                }
                Err(_) if want.starts_with("plugins:") => report.push(format!("  {wanted} isn't in Live's Plug-Ins list, so {part} keeps its sound. Get it from {}, then turn on VST3 in Live's Plug-Ins settings", crate::palette::plugin(wanted).map(|p| p.1).unwrap_or("its maker"))),
                Err(e) => report.push(format!("  couldn't load {wanted} on Lookout {part}: {e}")),
            }
        }
    } else if instruments {
        let (cat, names) = sounds(s.style, part);
        // the sound this take rolled first, the style's own if it won't load
        let rolled = s.roll.as_ref().and_then(|r| r.sounds.get(part)).map(|x| turned(x));
        let rolled = rolled.as_deref().and_then(|x| x.split_once(':'));
        let own = rolled.filter(|x| x.0 == "mine").map(|x| x.1);
        if let Some(n) = own.filter(|n| !devs.iter().any(|x| x == n)) {
            // the artist's own sample, unless they put something else there themselves
            if devs.is_empty() || played_by_us(s, part, &devs) {
                match swap_on(d, track, &format!("mine:{n}"), &devs).and_then(|_| crate::dig::ready(d, track, part, n)) {
                    Ok(_) => {}
                    Err(e) => report.push(format!("  couldn't use your {} on {part}, so it gets one of Live's: {e}", crate::dig::plain(n))),
                }
                devs = devices(d, track);
            }
        }
        let got = own.is_some_and(|n| devs.iter().any(|x| x == n));
        let mine = if got { own } else { rolled.filter(|x| x.0 != "mine").map(|x| x.1) };
        let names: &[&str] = &mine.into_iter().chain(names.iter().copied()).collect::<Vec<_>>();
        // a sound the producer picked for another style or take gets this one's sound;
        // anything else on the track (the user's own choice) stays
        let inst: Vec<&String> = devs.iter().filter(|x| !is_our_fx(x)).collect();
        let restyle = inst.len() == 1 && played_by_us(s, part, &devs) && match mine {
            Some(m) => !m.eq_ignore_ascii_case(inst[0]),
            None => !names.iter().any(|n| n.eq_ignore_ascii_case(inst[0])),
        };
        if devs.is_empty() {
            match load_sound(d, track, cat, names) {
                Ok(_) => devs = devices(d, track),
                Err(e) => report.push(format!("  couldn't load a sound on Lookout {part}: {e}")),
            }
        } else if restyle {
            let mut done = false;
            for n in names.iter() {
                if swap_on(d, track, &format!("{cat}:{n}"), &devs).is_ok() {
                    done = true;
                    break;
                }
            }
            if done {
                devs = devices(d, track);
            }
        }
    }
    // effects after the instrument
    if instruments && !devs.is_empty() {
        let want: &[&str] = if sess.nofx.contains(part) || sess.nofx.contains("*") || part == "sub" || part == "bass" && devs.first().is_some_and(|x| crate::dig::ours(x)) { &[] } else { crate::heavy::fx(s, part).or_else(|| s.roll.as_ref().and_then(|r| crate::theory::fx(r.fx, part))).unwrap_or(fx(s.style, part)) };
        let same = devs.iter().filter(|x| is_our_fx(x) && !crate::engineer::is_desk(x)).map(|x| x.to_lowercase()).eq(want.iter().map(|x| x.to_lowercase()));
        if !same && fx_on(d, track, &devs, want).is_ok() {
            devs = devices(d, track);
        }
        undrown(d, track, part, &devs);
        if crate::engineer::desk_on(d, sess, part, track, &devs) {
            devs = devices(d, track);
        }
        crate::heavy::dial(d, track, &devs);
        if let Some(db) = crate::heavy::loudness(s, part).or_else(|| devs.first().and_then(|x| crate::dig::level(x))) {
            crate::engineer::stage(d, s.style, part, track, &devs, db);
        } else if let Some(p) = devs.first().and_then(|x| crate::ears::known().heard.get(x).copied()) {
            crate::engineer::stage(d, s.style, part, track, &devs, p.db + rings(s.style, part, p.hold));
        }
        let pump = if sess.nofx.contains(part) || sess.nofx.contains("*") { PUMP_OFF } else if sess.pump == 0 && part != "sub" && crate::heavy::of(s).is_some() {
            // a double kick would have the bass gasping
            PUMP_OFF
        } else {
            sess.pump
        };
        if let Some(r) = sidechain_on(d, track, &devs, s.style, part, s.bpm, pump) {
            report.push(format!("  {}: {r}", part));
        }
        if duck(s.style, part, pump).is_some() || devs.iter().any(|x| x == SIDECHAIN) {
            devs = devices(d, track);
        }
    }
    devs
}

/// Set a part's volume, pan, reverb and mute.
pub(crate) fn set_mix(d: &Daw, sess: &Session, s: &Spec, part: &str, track: usize) -> (f32, f32, f32, bool) {
    // mix: the style's balance plus what was asked for
    let base = base_mix(s.style, part);
    // the sub goes where the bass goes
    let of = match part {
        "sub" => "bass",
        "kick" => "drums",
        p => p,
    };
    let adj = sess.mix.get(of).copied().unwrap_or([0.0; 3]);
    let vol = (base[0] + adj[0]).clamp(0.0, 1.0);
    let pan = (base[1] + adj[1]).clamp(-1.0, 1.0);
    let verb = (base[2] + adj[2]).clamp(0.0, 1.0);
    let _ = d.send("/live/track/set/volume", &[Arg::Int(track as i32), Arg::Float(vol)]);
    let _ = d.send("/live/track/set/panning", &[Arg::Int(track as i32), Arg::Float(pan)]);
    let _ = d.send("/live/track/set/send", &[Arg::Int(track as i32), Arg::Int(0), Arg::Float(verb)]);
    let muted = sess.muted.contains(of);
    let _ = d.send("/live/track/set/mute", &[Arg::Int(track as i32), Arg::Int(muted as i32)]);
    (vol, pan, verb, muted)
}

/// The section's notes as they go into Live: resting parts out, the ending written in.
pub(crate) fn finished(sess: &Session) -> Sketch {
    // written for the sound that will play it, also one swapped in since
    let mut spec = sess.spec.clone();
    if let Some(r) = spec.roll.as_mut() {
        r.sounds.extend(sess.sounds.clone());
        r.alone = sess.rest.contains(&"bass") || sess.muted.contains("bass");
    }
    let mut sk = sketch(&spec);
    let chops = crate::flip::play(&spec, kind_word(&sess.section()));
    if !chops.is_empty() {
        sk.parts.push(Part { name: crate::flip::PART, notes: chops });
    }
    // a song section: the resting parts drop out, and the last bar or two becomes a fill or a
    // build into the next section
    for p in sk.parts.iter_mut() {
        if sess.rest.contains(&p.name) || p.name == "kick" && sess.rest.contains(&"drums") {
            p.notes.clear();
        }
    }
    crate::engineer::play(&spec, kind_word(&sess.section()), &mut sk.parts);
    // (before the fills, which are everyone's)
    if sess.push < 2 {
        let dance = crate::theory::dance(spec.style);
        // a loop with chords of its own doesn't need the pad under it in a drop; a voice does
        let alone = dance && is_peak(kind_word(&sess.section())) && !crate::flip::sample(&spec).is_some_and(crate::flip::sings);
        take_turns(&mut sk.parts, sk.spec.bars, dance, alone);
    }
    let stab = spec.roll.as_ref().and_then(|r| r.sounds.get("chords")).is_some_and(|x| x.starts_with("mine:"));
    let heavy = crate::heavy::of(&spec).is_some();
    if !stab && !heavy && sk.parts.iter().any(|p| p.name == "bass" && !p.notes.is_empty()) {
        if let Some(p) = sk.parts.iter_mut().find(|p| p.name == "chords") {
            p.notes = off_the_bass(&p.notes);
        }
    }
    if let Some((kind, next)) = &sess.ending {
        let beats = sk.spec.bars as f32 * 4.0;
        let (fb, fparts) = transition(&sk.spec, kind, next);
        let from = beats - fb as f32 * 4.0;
        for f in fparts {
            if let Some(p) = sk.parts.iter_mut().find(|p| p.name == f.name) {
                p.notes.retain(|n| n.start < from);
                p.notes.extend(f.notes.iter().map(|n| Note { start: n.start + from, ..*n }));
            }
        }
    }
    // a section told to go harder or softer is played that way too
    if sess.push != 0 {
        let k = 1.0 + 0.09 * sess.push as f32;
        for n in sk.parts.iter_mut().flat_map(|p| p.notes.iter_mut()) {
            n.vel = (n.vel as f32 * k).round().clamp(1.0, 127.0) as u8;
        }
    }
    for p in sk.parts.iter_mut().filter(|p| ["bass", "chords", "lead"].contains(&p.name)) {
        if let Some(sound) = spec.roll.as_ref().and_then(|r| r.sounds.get(p.name)).and_then(|s| s.split_once(':')) {
            crate::palette::suit(sound.1, sk.spec.bpm, &mut p.notes);
        }
    }
    // the sub is what the drop brings: the rest of a dance song waits for it, a little softer
    let waits = !heavy && crate::theory::club(spec.style) && ["intro", "verse", "prechorus", "breakdown", "bridge", "outro"].contains(&sess.section().as_str()) && sess.push <= 0;
    if waits {
        for n in sk.parts.iter_mut().filter(|p| p.name != "sample").flat_map(|p| p.notes.iter_mut()) {
            n.vel = (n.vel as f32 * 0.82).round().max(1.0) as u8;
        }
    }
    if !sess.deck && sub_under(&spec, None) {
        if let Some(i) = sk.parts.iter().position(|p| p.name == "bass") {
            let notes = if waits { Vec::new() } else { sub_line(&sk.parts[i].notes) };
            sk.parts.insert(i + 1, Part { name: "sub", notes });
        }
    }
    sk
}

/// One voice in front at a time: where a tune and a flipped sample share a section, they trade
/// phrases. A dance track opens on the sample, a song on its tune.
fn take_turns(parts: &mut [Part], bars: usize, sample_first: bool, sample_alone: bool) {
    let plays = |n: &str| parts.iter().any(|p| p.name == n && !p.notes.is_empty());
    if bars < 8 || !plays("lead") || !plays(crate::flip::PART) {
        return;
    }
    let phrase = if bars >= 16 { 32.0 } else { 16.0 };
    for p in parts.iter_mut().filter(|p| p.name == "lead" || p.name == crate::flip::PART) {
        let first = (p.name == "lead") != sample_first;
        p.notes.retain(|n| ((n.start + 0.05) / phrase) as usize % 2 == !first as usize);
    }
    if sample_alone && sample_first {
        for p in parts.iter_mut().filter(|p| p.name == "chords") {
            p.notes.retain(|n| ((n.start + 0.05) / phrase) as usize % 2 == 1);
        }
    }
}

/// Chords with a bass under them: a big chord leaves the root to it, and nothing sits below A3
/// where held notes turn to mud, unless moving it up would rub.
fn off_the_bass(notes: &[Note]) -> Vec<Note> {
    let mut v = notes.to_vec();
    v.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
    let mut out: Vec<Note> = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let n = v[i..].iter().take_while(|x| x.start - v[i].start < 0.06).count();
        let mut c = v[i..i + n].to_vec();
        if c.len() > 3 {
            let on = |pc: u8| c.iter().any(|x| x.pitch % 12 == pc % 12);
            if let Some(k) = (0..c.len()).find(|k| on(c[*k].pitch + 7) && (on(c[*k].pitch + 3) || on(c[*k].pitch + 4))) {
                c.remove(k);
            }
        }
        for k in 0..c.len() {
            let up = c[k].pitch + 12;
            if c[k].pitch < 57 && c.iter().all(|x| x.pitch.abs_diff(up) > 1) {
                c[k].pitch = up;
            }
        }
        out.extend(c);
        i += n;
    }
    out
}

/// The most slices a Simpler plays: one a key, from 36 up.
const SLICES: i32 = 92;

/// Every part a Lookout track can hold.
pub const PARTS: [&str; 8] = ["drums", "kick", "break", "bass", "sub", "chords", "lead", "sample"];

/// Does this take's bass need a sub of its own under it? Bass music does, unless the sound is one.
pub fn sub_under(spec: &Spec, sound: Option<&str>) -> bool {
    let Some(r) = spec.roll.as_ref().filter(|r| !r.wabi && spec.heard.is_none()) else { return false };
    // a heavy band's always: the growl is the bass, the shaking is this
    if crate::heavy::of(spec).is_some() {
        return true;
    }
    if !crate::theory::club(spec.style) && r.bass < crate::bass::FIRST && !matches!(spec.style, Style::Trap | Style::Jungle) {
        return false;
    }
    let sound = sound.or(r.sounds.get("bass").map(|x| x.as_str())).unwrap_or("");
    let name = sound.split_once(':').map(|x| x.1).unwrap_or(sound);
    // (the artist's own basses are picked for theirs)
    let deep = sound.starts_with("mine:") || ["Sub", "808"].iter().any(|w| name.contains(w)) || crate::ears::known().heard.get(name).is_some_and(|p| p.bright < 600.0);
    !deep
}

/// The bass line again as a plain sine an octave or so down: one note at a time, held through
/// the small gaps, between 41 and 78 Hz, where it is felt.
fn sub_line(bass: &[Note]) -> Vec<Note> {
    let mut v: Vec<Note> = Vec::new();
    for n in bass {
        let mut pitch = n.pitch % 12 + 24;
        if pitch < 28 {
            pitch += 12;
        }
        if let Some(l) = v.last_mut() {
            if n.start - l.start < 0.06 {
                continue;
            }
            // up to the next note, never over it
            let gap = n.start - l.start - l.dur;
            if gap < 0.2 {
                l.dur = n.start - l.start - 0.01;
            }
        }
        v.push(Note { pitch, start: n.start, dur: n.dur.max(0.2), vel: 100 });
    }
    v
}

/// Cut the loop on a sample track and play the flip with it: the notes for its slices, what
/// moves its Transpose knob (device, parameter, then beat and value), and what it did.
fn flip_on(d: &Daw, s: &Spec, track: usize, notes: &[Note]) -> anyhow::Result<(Vec<Note>, Option<Vec<Arg>>, String, f32)> {
    let back = s.roll.as_ref().is_some_and(|r| r.reverse);
    let ask = |a: &str, v: &[Arg]| d.query_for(a, v, std::time::Duration::from_secs(8));
    let (t, dev) = (Arg::Int(track as i32), Arg::Int(0));
    let cut = |division: i32| ask("/live/simpler/slice", &[t.clone(), dev.clone(), Arg::Int(division), Arg::Int(1), Arg::Int(back as i32)]);
    let name = crate::flip::sample(s).and_then(|x| x.split_once(':')).map(|x| x.1).unwrap_or("");
    let frames = |v: &[Arg]| v.iter().filter_map(|a| a.as_i32()).map(|x| x.max(0) as usize).collect::<Vec<usize>>();
    let mut v = cut(2)?;
    let path = v.get(3).and_then(|a| a.as_str()).unwrap_or("").to_string();
    let own = crate::dig::ours(name).then(|| crate::breaks::read_audio(std::path::Path::new(&path)).ok().map(|(x, sr)| (x.len(), sr))).flatten();
    let beats = match (own, v.get(2)) {
        // the artist's own runs at its own speed
        (Some((n, sr)), _) => n as f32 / sr * s.bpm / 60.0,
        (_, Some(Arg::Float(b))) => *b,
        _ => 0.0,
    };
    let whose = own;
    // cut where the syllables and notes start, not on a grid that goes through the middle of them
    let own = crate::flip::cuts(&path).unwrap_or_default();
    let mut starts = Vec::new();
    if own.len() >= 6 {
        let mut a = vec![t.clone(), dev.clone()];
        a.extend(own.iter().take(SLICES as usize).map(|x| Arg::Int(*x as i32)));
        starts = ask("/live/simpler/cuts", &a).map(|v| frames(&v[1.min(v.len())..])).unwrap_or_default();
    }
    let by_ear = starts.len() >= 6;
    if let Some((n, _)) = whose {
        // no tempo guessed, nothing stretched; eighths where nothing starts to cut on
        if !by_ear {
            let k = ((beats * 2.0) as usize).clamp(4, SLICES as usize);
            starts = (0..k).map(|i| n * i / k).collect();
        }
        starts = crate::dig::own(d, track, 0, 2, 0.0, -12.0, &starts)?;
    } else if !by_ear {
        // eighths; a long recording in quarters, or its end would be out of reach
        v = cut(2)?;
        if v.get(1).and_then(|a| a.as_i32()).unwrap_or(0) > SLICES {
            v = cut(4)?;
        }
        starts = frames(&v[6.min(v.len())..]);
    }
    let n = starts.len();
    anyhow::ensure!(n > 0, "Live found no slices in it");
    let deaf = |n: usize| crate::flip::Heard { slices: vec![Default::default(); n], key: crate::flip::key_in(name), ..Default::default() };
    let (heard, mut what) = match crate::flip::listen(name, &path, &starts, beats) {
        Ok(h) => {
            let clear = h.slices.iter().filter(|x| x.pitch.is_some()).count();
            let key = h.key.map(|(k, m)| format!(", home note {} {}", NAMES[k as usize % 12], match m { Some(true) => "minor", Some(false) => "major", None => "" })).unwrap_or_default();
            (h, format!("{n} {}, {clear} with a clear pitch{key}", if by_ear { "syllables or notes" } else { "slices" }))
        }
        Err(e) => (deaf(n), format!("{n} slices, unheard ({e})")),
    };
    if back && !path.is_empty() && !path.to_lowercase().contains("reverse") {
        what += ", not reversed (Live wouldn't turn it round)";
    }
    let chops = crate::flip::pick(&heard, s.roll.as_ref().map(|r| r.flip_seed).unwrap_or(s.seed));
    // what the chords are at each beat
    let under = sketch(s);
    let chords: &[Note] = under.parts.iter().find(|p| p.name == "chords").map(|p| &p.notes[..]).unwrap_or(&[]);
    let chord = |t: f32| -> Vec<u8> {
        // stabs leave gaps: the last one played still counts
        let at = chords.iter().map(|n| n.start).filter(|x| *x <= t + 0.06).fold(f32::MIN, f32::max);
        chords.iter().filter(|n| (n.start - at).abs() < 0.12).map(|n| n.pitch % 12).collect()
    };
    let (played, moves) = crate::flip::tune(notes, &heard, &chops, s, &chord);
    let mut b = Batch::default();
    for what in ["name", "min", "max"] {
        b.ask(&format!("/live/device/get/parameters/{what}"), vec![Arg::Int(track as i32), Arg::Int(0)]);
    }
    let [names, lo, hi] = <[_; 3]>::try_from(d.run(b)).map_err(|_| anyhow::anyhow!("no parameters"))?;
    let (names, lo, hi) = (names?, lo?, hi?);
    let knob = names.iter().skip(2).position(|a| a.as_str().is_some_and(|x| x == "Transpose"));
    let range = |v: &[Arg], i: usize| v.get(i + 2).and_then(|a| a.as_f32());
    let tuned = match knob.and_then(|i| Some((i, range(&lo, i)?, range(&hi, i)?))).filter(|k| k.2 > k.1) {
        Some((i, lo, hi)) => {
            let mut a = vec![Arg::Int(0), Arg::Int(i as i32)];
            a.extend(moves.iter().flat_map(|(t, v)| [Arg::Float(*t), Arg::Float((*v as f32 - lo) / (hi - lo))]));
            Some(a)
        }
        None => {
            what += ", at its own pitch (no Transpose knob on it)";
            None
        }
    };
    // as loud as the pieces it plays, not as the whole recording
    let used: Vec<f32> = chops.iter().filter_map(|c| heard.slices.get(*c)).map(|x| x.level).filter(|l| *l > 1e-4).collect();
    let db = if used.is_empty() { heard.db.unwrap_or(-90.0) } else { 20.0 * (used.iter().sum::<f32>() / used.len() as f32).log10() + 4.0 };
    Ok((played, tuned, what, db))
}

/// Build the session's current section in Live: tempo, key, a "Lookout <part>" track per part,
/// a clip each in the section's scene, sounds and mix. With `instruments`, empty tracks get a
/// style-matched factory sound.
pub fn build(sess: &Session, play: bool, instruments: bool) -> anyhow::Result<String> {
    let sk = finished(sess);
    let slot = sess.slot;
    let d = Daw::connect()?;
    let s = &sk.spec;
    let mut b = Batch::default();
    b.ask("/live/song/get/track_names", vec![]);
    b.ask("/live/song/get/num_scenes", vec![]);
    let mut first = d.run(b).into_iter();
    let (names, scenes) = (first.next(), first.next());
    let mut names = strs(&names.unwrap_or_else(|| Ok(Vec::new()))?);
    d.send("/live/song/set/tempo", &[Arg::Float(s.bpm)])?;
    d.send("/live/song/set/root_note", &[Arg::Int(s.root as i32)])?;
    d.send("/live/song/set/scale_name", &[Arg::Str(if s.minor { "Minor".into() } else { "Major".into() })])?;
    let beats = s.bars as f32 * 4.0;
    let section = sess.section();
    let mut report = vec![format!("{} {} {}, {:.0} BPM, {} bars, scene {}: {}", s.key_name(), s.style.name(), section, s.bpm, s.bars, slot + 1, sk.chords.join(" – "))];
    let mut silent = Vec::new();
    let mut automated: Vec<String> = Vec::new();
    if scenes.and_then(|r| r.ok()).and_then(|v| v.first().and_then(|a| a.as_i32())).unwrap_or(0) <= slot as i32 {
        ensure_scene(&d, slot)?;
    }
    let on = |names: &[String], part: &str| names.iter().position(|n| n.eq_ignore_ascii_case(&format!("Lookout {part}")));
    let wanted: Vec<&Part> = sk.parts.iter().filter(|p| sess.only.as_ref().is_none_or(|o| o.contains(p.name))).collect();
    // a part that sits this section out gets no clip
    let (rest, playing): (Vec<&Part>, Vec<&Part>) = wanted.into_iter().partition(|p| p.notes.is_empty() && !sess.rest.is_empty());
    // the tracks first: making one can remove an empty one, which moves the others along
    let mut fresh = Vec::new();
    // (what the song can do without comes last, so it never takes the room of what it can't)
    let extra = |p: &&&Part| p.name == crate::flip::PART || p.name == "sub" || p.name == "kick";
    for p in playing.iter().filter(|p| !extra(p)).chain(playing.iter().filter(extra)) {
        if on(&names, p.name).is_none() {
            // the song stands without its sample; not without its bass
            match ensure_track(&d, &format!("Lookout {}", p.name)) {
                Err(e) if p.name == crate::flip::PART || p.name == "sub" || p.name == "kick" => {
                    report.push(format!("  no {} this time: {e}", p.name));
                    continue;
                }
                r => r?,
            };
            fresh.push(p.name);
            names = track_names(&d)?;
        }
    }
    // what is on them, and which have a clip here already, asked together
    let mut b = Batch::default();
    let mut placed = Vec::new();
    for p in &playing {
        if (p.name == crate::flip::PART || p.name == "sub" || p.name == "kick") && on(&names, p.name).is_none() {
            continue;
        }
        let Some(track) = on(&names, p.name) else { anyhow::bail!("Live has no Lookout {} track", p.name) };
        placed.push((*p, track, b.ask("/live/track/get/devices/name", vec![Arg::Int(track as i32)]), b.ask("/live/clip_slot/get/has_clip", vec![Arg::Int(track as i32), Arg::Int(slot as i32)])));
    }
    // a part left out here (e.g. no lead in the intro) gets an empty slot, so the scene doesn't
    // keep playing an old clip
    let mut gone: Vec<(usize, usize)> = rest.iter().map(|p| p.name).chain((!s.lead).then_some("lead")).chain(PARTS.into_iter().filter(|p| sess.only.is_none() && !sk.parts.iter().any(|x| x.name == *p))).filter_map(|p| on(&names, p)).map(|t| (t, slot)).collect();
    gone.sort();
    gone.dedup();
    let now = d.run(b);
    delete_clips(&d, &gone);
    let mut clips = Vec::new();
    // the sample's Transpose, moving with its chops
    let mut tuned: Option<Vec<Arg>> = None;
    for (p, track, dev, has) in placed {
        let name = format!("Lookout {}", p.name);
        let new = fresh.contains(&p.name);
        let devs = now[dev].as_ref().map(|v| strs(&v[1.min(v.len())..])).unwrap_or_default();
        // a track is dressed once a song, not once a section
        let devs = if sess.dressed.contains(p.name) && !new { devs } else { dress(&d, sess, s, p.name, track, devs, instruments, &mut report) };
        if devs.is_empty() {
            silent.push(name.clone());
        }
        // the break: slice the loop in Simpler, then wrap the steps to the slices it has
        let mut notes = p.notes.clone();
        let mut sliced = String::new();
        if p.name == "break" && !devs.is_empty() {
            // the artist's own break is cut already, on 16ths of the song's tempo
            let own = crate::dig::cuts(&devs[0]).map(|(p, starts)| {
                let mut v = vec![Arg::Int(track as i32), Arg::Int(starts.len() as i32), Arg::Float(starts.len() as f32 / 4.0), Arg::Str(p.to_string_lossy().into_owned()), Arg::Int(0), Arg::Int(44100)];
                v.extend(starts.iter().map(|x| Arg::Int(*x as i32)));
                v
            });
            match own.map(Ok).unwrap_or_else(|| d.query("/live/simpler/slice", &[Arg::Int(track as i32), Arg::Int(0), Arg::Int(0)])) {
                Ok(v) => {
                    let n = v.get(1).and_then(|a| a.as_i32()).unwrap_or(16).max(1) as u32;
                    for x in notes.iter_mut() {
                        x.pitch = 36 + ((x.pitch as u32 - 36) % n).min(91) as u8;
                    }
                    sliced = format!(", {n} slices");
                    // listen to the slices and chop by kick and snare, if the file can be read
                    let path = v.get(3).and_then(|a| a.as_str()).unwrap_or("").to_string();
                    let starts: Vec<usize> = v.iter().skip(6).filter_map(|a| a.as_i32()).map(|x| x.max(0) as usize).collect();
                    if !path.is_empty() && starts.len() == n as usize {
                        match crate::breaks::roles_for(&path, &starts) {
                            Ok(roles) => {
                                if let Ok((x, sr)) = crate::breaks::read_audio(std::path::Path::new(&path)) {
                                    crate::engineer::stage(&d, s.style, p.name, track, &devs, crate::ears::loudness(&x, sr));
                                }
                                notes = chop_by_roles(s, &roles);
                                let map: String = roles.iter().take(32).map(|r| r.letter()).collect();
                                sliced = format!(", {n} slices, heard {} kicks {} snares ({map}…)", roles.iter().filter(|r| **r == crate::breaks::Role::Kick).count(), roles.iter().filter(|r| **r == crate::breaks::Role::Snare).count());
                            }
                            Err(e) => report.push(format!("  couldn't listen to the break ({e}); chopping by beats instead")),
                        }
                    }
                }
                Err(e) => report.push(format!("  couldn't slice the break: {e}")),
            }
        }
        if p.name == crate::flip::PART && !devs.is_empty() {
            match flip_on(&d, s, track, &notes) {
                Ok((played, moves, what, db)) => {
                    crate::engineer::stage(&d, s.style, p.name, track, &devs, db);
                    (notes, sliced) = (played, format!(", {what}"));
                    tuned = moves;
                }
                Err(e) => {
                    // chops played on whole loop would be a mess: better none
                    report.push(format!("  couldn't cut the sample ({e}), so it's left out"));
                    delete_clips(&d, &[(track, slot)]);
                    continue;
                }
            }
        }
        if p.name == "chords" && devs.first().is_some_and(|x| crate::dig::ours(x)) {
            notes = crate::dig::one_key(&notes);
        }
        let clip = Clip { track, slot, beats, name: format!("{} {} {}", s.style.name(), section, p.name), notes };
        clips.push((p.name, clip, devs, yes_clip(&now[has]), new, sliced));
    }
    // the clips, their notes read back, the moving knobs and the mix, all together
    let knobs = crate::automation::knobs(&d, &clips.iter().map(|c| (c.1.track, c.2.clone())).collect::<Vec<_>>());
    // the knobs move with the section (a loop on its own just breathes)
    let kind = sess.ending.as_ref().map(|e| e.0.as_str()).unwrap_or("loop");
    let moving = |i: usize| -> Vec<(Vec<Arg>, String)> {
        let (part, c, devs, ..) = &clips[i];
        let mut m = crate::automation::moves(&knobs[i], c.track, slot, part, kind, beats, s.seed);
        m.extend(crate::engineer::width_move(sess, part, kind_word(&sess.section()), c.track, slot, beats, devs).map(|a| (a, "width".to_string())));
        if let (true, Some(t)) = (*part == crate::flip::PART, &tuned) {
            m.push((vec![Arg::Int(c.track as i32), Arg::Int(slot as i32)].into_iter().chain(t.iter().cloned()).collect(), "pitch, chop by chop".into()));
        }
        m
    };
    let mut b = Batch::default();
    let mut asked = Vec::new();
    for (i, (_, clip, _, has, ..)) in clips.iter().enumerate() {
        let notes = clip.put(&mut b, *has);
        let moves: Vec<(usize, String)> = moving(i).into_iter().map(|(args, what)| (b.ask("/live/clip/automate", args), what)).collect();
        asked.push((notes, moves));
    }
    let mut replies = d.run(b);
    // one that didn't land whole gets a second go on its own
    for i in 0..clips.len() {
        if clips[i].1.check(&replies, &asked[i].0).is_err() {
            let c = &clips[i].1;
            write_clip(&d, c.track, c.slot, c.beats, &c.name, &c.notes)?;
            let mut b = Batch::default();
            let again: Vec<(usize, String)> = moving(i).into_iter().map(|(args, what)| (replies.len() + b.ask("/live/clip/automate", args), what)).collect();
            replies.extend(d.run(b));
            asked[i].1 = again;
        }
    }
    for ((part, clip, devs, _, new, sliced), (_, moves)) in clips.iter().zip(&asked) {
        let moved: Vec<&str> = moves.iter().filter(|m| replies[m.0].is_ok()).map(|m| m.1.as_str()).collect();
        if !moved.is_empty() {
            automated.push(format!("{part}: {}", moved.join(", ")));
        }
        let (vol, pan, verb, muted) = set_mix(&d, sess, s, part, clip.track);
        report.push(format!(
            "  Lookout {part}{}: {} notes{}, vol {:.2} pan {:+.2} verb {:.2}{}",
            if *new { " (new)" } else { "" },
            clip.notes.len(),
            if devs.is_empty() { ", no instrument yet".to_string() } else { format!(" → {}{sliced}", devs.join(", ")) },
            vol,
            pan,
            verb,
            if muted { " (muted)" } else { "" }
        ));
    }
    let gone: Vec<String> = std::mem::take(&mut *removed().lock().unwrap());
    if !gone.is_empty() {
        report.push(format!("  removed empty track{} to stay within Live's {}-track limit: {}", if gone.len() > 1 { "s" } else { "" }, track_limit(), gone.join(", ")));
    }
    if play {
        d.send("/live/scene/fire", &[Arg::Int(slot as i32)])?;
        report.push(format!("  playing scene {}{}", slot + 1, crate::audio::warning(&d)));
    }
    if !automated.is_empty() {
        report.push(format!("  moving: {}", automated.join("; ")));
    }
    if !silent.is_empty() {
        report.push(format!("  needs an instrument to be heard: {} (drums want a Drum Rack kit; the rest any synth)", silent.join(", ")));
    }
    Ok(crate::dig::clean(&report.join("\n")))
}

/// Is this section a lift (where the energy peaks)?
fn is_peak(kind: &str) -> bool {
    kind == "chorus" || kind == "drop"
}

/// The bars at the end of section `prev` that lead into `next`, as clips that replace that part
/// of the timeline: (bars, parts). Into a chorus or drop, two bars of build: a snare roll from
/// 8ths to 16ths to 32nds, chord stabs and pumping bass getting faster and louder, and a lead run
/// climbing the scale; out of a breakdown the last beat is left silent so the drop lands. Into a
/// calmer section, one bar: a fill that tumbles down the toms. The bass and chords keep the chord
/// the section ends on.
pub fn transition(prev: &Spec, prev_kind: &str, next_kind: &str) -> (usize, Vec<Part>) {
    if let Some(t) = crate::heavy::transition(prev, next_kind) {
        return t;
    }
    let sk = sketch(prev);
    let beats = prev.bars as f32 * 4.0;
    let mut rng = Rng(prev.seed.wrapping_mul(7) | 1);
    let peak = is_peak(next_kind);
    let bars = if peak { 2 } else { 1 };
    let len = bars as f32 * 4.0;
    // into a drop from a breakdown: one beat of silence before it hits
    // (on the dance floor always, with the bass and then the kick gone before it)
    let club = crate::theory::club(prev.style) && next_kind == "drop";
    let end = if peak && (prev_kind == "breakdown" || club) { len - 1.0 } else { len };
    // the chord the section ends on: what the chords part starts in its last bar
    let last_bar = |name: &str| -> Vec<u8> {
        let notes: Vec<&Note> = sk.parts.iter().find(|p| p.name == name).map(|p| p.notes.iter().filter(|n| n.start >= beats - 4.0).collect()).unwrap_or_default();
        let first = notes.iter().map(|n| n.start).fold(f32::MAX, f32::min);
        let mut v: Vec<u8> = notes.iter().filter(|n| n.start - first < 0.05).map(|n| n.pitch).collect();
        v.sort();
        v.dedup();
        v
    };
    let chord = last_bar("chords");
    let root = last_bar("bass").first().copied().unwrap_or(36 + prev.root);
    let mut drums = Vec::new();
    let (mut bass, mut chords, mut lead) = (Vec::new(), Vec::new(), Vec::new());
    if peak {
        // the roll: 8ths, then 16ths, then 32nds on the last beat
        let mut t = 0.0;
        while t < end - 1e-3 {
            let step = if t < 4.0 { 0.5 } else if t < len - 1.0 { 0.25 } else { 0.125 };
            let v = 60.0 + 60.0 * (t / len);
            drums.push(Note { pitch: SNARE, start: t, dur: step, vel: hum(&mut rng, v as u8, 4.0) });
            if (t.fract()).abs() < 1e-3 && t < end - 1.0 && !(club && t >= 4.0) {
                drums.push(Note { pitch: KICK, start: t, dur: 0.25, vel: 100 });
            }
            let st = if t < 4.0 { 0.5 } else { 0.25 };
            if (t / st).fract().abs() < 1e-3 {
                // bass pumps the root, up an octave on the last beat
                let p = if t >= len - 1.0 { root + 12 } else { root };
                if !club {
                    bass.push(Note { pitch: p, start: t, dur: st * 0.8, vel: v.min(120.0) as u8 });
                }
                for c in &chord {
                    chords.push(Note { pitch: *c, start: t, dur: st * 0.6, vel: (v * 0.9) as u8 });
                }
            }
            t += step;
        }
        // the lead climbs the scale through the second bar
        let scale = prev.scale();
        let mut k = 0;
        let mut t = 4.0;
        while t < end - 1e-3 {
            let pitch = 60 + prev.root + scale[k % 7] + 12 * (k / 7) as u8;
            lead.push(Note { pitch, start: t, dur: 0.22, vel: (70 + k * 3).min(124) as u8 });
            k += 1;
            t += 0.25;
        }
    } else {
        // a one-bar fill: kick, snares on beat 3, toms tumbling down on beat 4
        drums.push(Note { pitch: KICK, start: 0.0, dur: 0.25, vel: 104 });
        drums.push(Note { pitch: KICK, start: 1.0, dur: 0.25, vel: 96 });
        drums.push(Note { pitch: SNARE, start: 1.0, dur: 0.25, vel: 100 });
        for (i, t) in [2.0, 2.25, 2.5, 2.75].iter().enumerate() {
            drums.push(Note { pitch: SNARE, start: *t, dur: 0.25, vel: 80 + i as u8 * 8 });
        }
        for (i, p) in [TOM + 4, TOM + 2, TOM, TOM - 2].iter().enumerate() {
            drums.push(Note { pitch: *p, start: 3.0 + i as f32 * 0.25, dur: 0.25, vel: 110 - i as u8 * 6 });
        }
    }
    let mut parts = vec![Part { name: "drums", notes: drums }];
    if peak {
        parts.push(Part { name: "bass", notes: bass });
        parts.push(Part { name: "chords", notes: chords });
        parts.push(Part { name: "lead", notes: lead });
    }
    (bars, parts)
}

/// The song form for a sketch: (section, how many times its clip plays in a row). One block is
/// the sketch's length (spec.bars); short sketches play each section twice as many times.
pub fn song_form(spec: &Spec) -> Vec<(&'static str, usize)> {
    let peak = match spec.style {
        Style::Jungle | Style::House | Style::DarkTechno | Style::Ebm | Style::Industrial | Style::Trap => "drop",
        _ => "chorus",
    };
    let k = if spec.bars < 8 { 2 } else { 1 };
    vec![("intro", k), ("verse", 2 * k), (peak, 2 * k), ("breakdown", k), (peak, 2 * k), ("outro", k)]
}

/// The song as it will be built: the form asked for in words (`spec.form`), or the style's usual
/// one with each block the sketch's length.
pub fn song_plan(spec: &Spec) -> Vec<Section> {
    if !spec.form.is_empty() {
        return spec.form.clone();
    }
    song_form(spec).into_iter().map(|(kind, blocks)| Section { kind: kind.to_string(), bars: blocks * spec.bars, ..Default::default() }).collect()
}

/// A section kind as the fixed word the composer knows (unknown words play as a verse).
pub fn kind_word(k: &str) -> &'static str {
    match k {
        "intro" => "intro",
        "prechorus" => "prechorus",
        "chorus" => "chorus",
        "drop" => "drop",
        "breakdown" => "breakdown",
        "bridge" => "bridge",
        "solo" => "solo",
        "outro" => "outro",
        _ => "verse",
    }
}

/// How a section differs from the verse (the sketch as it is), and which parts sit it out.
pub fn section_spec(spec: &Spec, kind: &str) -> (Spec, &'static [&'static str]) {
    let mut s = spec.clone();
    // each section its own chords, so the song goes somewhere: the chorus lifts (VI VII i i in
    // minor, IV V I I in major), the breakdown wanders (iv VI iv V / vi IV vi V), the outro comes
    // home on the last bar. A sketch built from what you played keeps your chords.
    let verse = spec.prog.unwrap_or_else(|| spec.style.progression(spec.minor));
    // a rolled take has its own chords for every section, from the same mode
    s.roll = spec.roll.as_ref().map(|r| crate::theory::section(r, spec.seed, kind));
    let rolled = spec.prog.is_none() && spec.roll.as_ref().is_some_and(|r| !r.prog.is_empty() && r.mode.minor() == spec.minor);
    if spec.heard.is_none() && !rolled {
        s.prog = Some(match kind {
            "chorus" | "drop" => {
                let lift = if spec.minor { [5, 6, 0, 0] } else { [3, 4, 0, 0] };
                if lift == verse { if spec.minor { [5, 2, 6, 0] } else { [3, 0, 4, 5] } } else { lift }
            }
            "breakdown" => if spec.minor { [3, 5, 3, 4] } else { [5, 3, 5, 4] },
            // the pre-chorus leans on IV and V (iv and v / VI and VII) and never lands home
            "prechorus" => if spec.minor { [5, 6, 3, 4] } else { [3, 4, 5, 4] },
            // the bridge goes somewhere new: III VII iv v / vi IV I V
            "bridge" => if spec.minor { [2, 6, 3, 4] } else { [5, 3, 0, 4] },
            "outro" => [verse[0], verse[1], verse[2], 0],
            _ => verse,
        });
    }
    s.crash = kind != "intro" && kind != "breakdown";
    let out: &'static [&'static str] = match kind {
        "intro" => {
            s.energy = (s.energy - 1).max(-2);
            s.lead = false;
            &["bass", "break"]
        }
        "chorus" | "drop" => {
            // the lift comes from who plays; every pattern at its busiest is asked for, not a habit
            s.energy = (s.energy + 1).min(s.energy.max(1));
            s.lead = true;
            s.seed = s.seed.wrapping_add(17);
            &[]
        }
        "breakdown" => {
            s.energy = -2;
            s.lead = true;
            if spec.heard.is_some() {
                s.shift = (s.shift + 2) % 4;
            }
            &["drums", "break", "bass"]
        }
        "outro" => {
            s.energy = (s.energy - 1).max(-2);
            s.lead = false;
            &["break", "lead", "sample"]
        }
        "prechorus" => {
            // tension: no lead yet, the build into the chorus does the rest
            s.lead = false;
            s.seed = s.seed.wrapping_add(5);
            &["break"]
        }
        "bridge" => {
            s.energy = (s.energy - 1).max(-2);
            s.lead = true;
            s.seed = s.seed.wrapping_add(23);
            &["break"]
        }
        "solo" => {
            s.lead = true;
            s.energy = (s.energy + 1).min(s.energy.max(1));
            s.seed = s.seed.wrapping_add(29);
            &[]
        }
        _ => {
            s.lead = false;
            &[]
        }
    };
    // a heavy band's breakdown is where everyone comes down at once
    if let Some(b) = crate::heavy::of(spec) {
        s.lead = kind == "solo" || b.tune && matches!(kind, "chorus" | "drop");
        s.energy = spec.energy;
        s.crash = kind != "intro";
        return (s, &[]);
    }
    (s, out)
}

/// The sky as a noise source: every body's position right now (to a millionth of a degree: the
/// Moon alone moves that far in under a tenth of a second) is folded into the seed, so the same
/// words make a new piece each time, and the Moon's phase leans the mood: near full it's a touch
/// busier, near new a touch darker. Returns what the sky said, for the report.
pub fn sky_spin(spec: &mut Spec, sky: &crate::sky::Sky) -> String {
    let mut h = spec.seed ^ 0x9e37_79b9_7f4a_7c15;
    for b in &sky.bodies {
        let micro = (b.lon * 1e6).round() as i64 as u64 ^ ((b.lat * 1e6).round() as i64 as u64).rotate_left(17);
        h = (h ^ micro).wrapping_mul(0x0100_0000_01b3).rotate_left(23);
    }
    h ^= (sky.moon_lit * 1e9) as u64;
    spec.seed = h.wrapping_mul(0x2545_f491_4f6c_dd1d);
    let lit = sky.moon_lit;
    let mood = if lit > 0.85 {
        spec.energy = (spec.energy + 1).min(2);
        ", full moon: a little busier"
    } else if lit < 0.15 {
        spec.dark = (spec.dark + 1).min(2);
        ", new moon: a little darker"
    } else {
        ""
    };
    let moon = sky.bodies.iter().find(|b| b.name == "moon").map(|b| b.lon).unwrap_or(0.0);
    const SIGNS: [&str; 12] = ["Aries", "Taurus", "Gemini", "Cancer", "Leo", "Virgo", "Libra", "Scorpio", "Sagittarius", "Capricorn", "Aquarius", "Pisces"];
    format!(
        "sky seed: Moon {:.0}% {} in {}{mood}",
        lit * 100.0,
        if sky.moon_waxing { "waxing" } else { "waning" },
        SIGNS[((moon.rem_euclid(360.0)) / 30.0) as usize % 12]
    )
}

/// Is this scene name one of Lookout's song sections ("3 drop · 16 bars")?
pub fn is_song_scene(name: &str) -> bool {
    let mut w = name.split_whitespace();
    w.next().is_some_and(|n| n.parse::<usize>().is_ok()) && name.contains(" · ") && name.ends_with(" bars")
}

/// Where a song of `need` sections can go. Live Lite holds 16 scenes, so a song can't always go
/// below everything: empty scenes and Lookout's own (an earlier song, the sketch's sections) are
/// used again, new scenes are made while Live allows, and your own scenes are never touched.
/// Prefers a block of scenes in a row, top to bottom.
pub fn song_slots(sess: &Session, need: usize) -> anyhow::Result<Vec<usize>> {
    let d = Daw::connect()?;
    let n = d.query("/live/song/get/num_scenes", &[])?.first().and_then(|a| a.as_i32()).unwrap_or(0).max(0) as usize;
    let mut free = Vec::new();
    let mut b = Batch::default();
    for i in 0..n {
        b.ask("/live/scene/get/is_empty", vec![Arg::Int(i as i32)]);
        b.ask("/live/scene/get/name", vec![Arg::Int(i as i32)]);
    }
    for (i, r) in d.run(b).chunks(2).enumerate() {
        let second = |r: &anyhow::Result<Vec<Arg>>| r.as_ref().ok().and_then(|v| v.get(1).cloned());
        let empty = second(&r[0]).and_then(|a| a.as_i32()).unwrap_or(0) != 0;
        let name = second(&r[1]).and_then(|a| a.as_str().map(|x| x.to_string())).unwrap_or_default();
        let ours = is_song_scene(&name) || sess.sections.iter().any(|x| x.0 == i);
        if empty || ours {
            free.push(i);
        }
    }
    // room at the bottom, while Live allows more scenes
    let mut total = n;
    while free.len() < need {
        let _ = d.send("/live/song/create_scene", &[Arg::Int(-1)]);
        let until = std::time::Instant::now() + std::time::Duration::from_millis(1200);
        let mut made = false;
        while std::time::Instant::now() < until {
            let m = d.query("/live/song/get/num_scenes", &[])?.first().and_then(|a| a.as_i32()).unwrap_or(0).max(0) as usize;
            if m > total {
                made = true;
                total = m;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        if !made {
            anyhow::bail!(
                "no room for a {need}-section song: Live holds {total} scenes (Live Lite's limit is 16) and only {} are empty or Lookout's. Delete or empty a few scenes and ask again",
                free.len()
            );
        }
        free.push(total - 1);
    }
    Ok(pick_run(&free, need))
}

/// `need` of the free scenes: the first run of that many in a row if there is one, else the first
/// ones in order.
pub fn pick_run(free: &[usize], need: usize) -> Vec<usize> {
    for w in free.windows(need) {
        if w.windows(2).all(|p| p[1] == p[0] + 1) {
            return w.to_vec();
        }
    }
    free.iter().copied().take(need).collect()
}

/// Section `i` of the plan as a session of its own, ready to build into scene `slot`.
pub(crate) fn section_session(sess: &Session, plan: &[Section], i: usize, slot: usize) -> Session {
    let sec = &plan[i];
    let kind = kind_word(&sec.kind);
    let mut own = sess.spec.clone();
    if sec.turn > 0 {
        own.seed = own.seed.wrapping_add(977 * sec.turn as u64);
    }
    let (mut spec, usual) = section_spec(&own, kind);
    if let (true, Some(r)) = (sec.turn > 0, spec.roll.as_mut()) {
        // rewritten: chords from elsewhere in the mode, the tune turned another way
        let other = crate::theory::section(sess.spec.roll.as_ref().unwrap_or(r), own.seed, "turn");
        if !r.prog.is_empty() {
            r.moves.retain(|m| m != crate::harmony::GIVEN);
            r.prog = other.prog;
            r.pace = other.pace;
        }
        r.treat = (r.treat + sec.turn) % 4;
        r.answer = (r.answer + sec.turn) % 4;
    }
    spec.energy = (spec.energy + sec.push).clamp(-2, 2);
    spec.dark = (spec.dark + sec.dark).clamp(-2, 2);
    // the parts asked for by name ("an intro of pads only") and nothing else
    let out: Vec<&'static str> = if sec.only.is_empty() {
        match sec.push {
            // everyone in for the biggest moments; the thinnest lose the break, then the drums
            2.. => {
                spec.lead = true;
                Vec::new()
            }
            -2 => usual.iter().copied().chain(["break", "lead", "sample"]).collect(),
            ..=-3 => usual.iter().copied().chain(["break", "lead", "sample", "drums"]).collect(),
            _ => usual.to_vec(),
        }
    } else {
        if sec.only.iter().any(|o| o == "lead") {
            spec.lead = true;
        }
        PARTS.into_iter().filter(|p| !sec.only.iter().any(|o| o == p || *p == "kick" && o == "drums")).collect()
    };
    // a key change: this section (and the ones after it) up a step
    spec.root = (spec.root + sec.lift) % 12;
    spec.fade = sec.fade;
    // the bar before a key change pulls into the new key
    if let (Some(r), Some(next)) = (spec.roll.as_mut(), plan.get(i + 1)) {
        r.to = (next.lift + 12 - sec.lift) % 12;
    }
    // the whole section written out once (not a short loop going round), ending in a fill
    // or a build into the next section
    let len = sec.bars.max(1);
    spec.bars = len;
    let mut tmp = sess.clone();
    tmp.spec = spec;
    tmp.slot = slot;
    tmp.sections.retain(|x| x.0 != slot);
    tmp.sections.push((slot, kind.to_string()));
    tmp.ending = plan.get(i + 1).map(|n| (kind.to_string(), kind_word(&n.kind).to_string()));
    tmp.push = sec.push;
    tmp.rest = if out.is_empty() { vec!["-"] } else { out.clone() };
    tmp
}

/// When each part has notes, start to end: (from, to, parts), in beats. A loop is one stretch.
pub fn sounding(sess: &Session) -> Vec<(f32, f32, Vec<&'static str>)> {
    let on = |s: &Session| finished(s).parts.iter().filter(|p| !p.notes.is_empty() && !sess.muted.contains(p.name)).map(|p| p.name).collect::<Vec<_>>();
    if sess.song.is_empty() {
        return vec![(0.0, sess.spec.bars as f32 * 4.0, on(sess))];
    }
    let plan = song_plan(&sess.spec);
    let mut at = 0.0;
    sess.song.iter().enumerate().take(plan.len()).map(|(i, (slot, beats))| {
        at += beats;
        (at - beats, at, on(&section_session(sess, &plan, i, *slot)))
    }).collect()
}

/// What has to be rewritten after a change to a song: for each section, the parts whose notes
/// differ. None = the sections themselves changed, so the song is laid out again.
pub fn song_edits(before: &Session, after: &Session) -> Option<Vec<Vec<&'static str>>> {
    let (was, now) = (song_plan(&before.spec), song_plan(&after.spec));
    let shape = |p: &[Section]| p.iter().map(|s| (s.kind.clone(), s.bars)).collect::<Vec<_>>();
    if shape(&was) != shape(&now) || before.song.len() != now.len() {
        return None;
    }
    Some(
        (0..now.len())
            .map(|i| {
                let a = finished(&section_session(before, &was, i, before.song[i].0));
                let b = finished(&section_session(after, &now, i, before.song[i].0));
                PARTS
                    .into_iter()
                    .filter(|p| {
                        let notes = |s: &Sketch| s.parts.iter().find(|x| x.name == *p).map(|x| x.notes.iter().map(|n| (n.pitch, n.start.to_bits(), n.dur.to_bits(), n.vel)).collect::<Vec<_>>()).unwrap_or_default();
                        // the sample's chops are cut and tuned as they're written: another cut or
                        // direction, or other chords under it, is another clip
                        let cut = |s: &Sketch| s.spec.roll.as_ref().map(|r| (r.sounds.get("sample").cloned(), r.flip_seed, r.reverse, r.repitch));
                        let chords = |s: &Sketch| s.parts.iter().find(|x| x.name == "chords").map(|x| x.notes.iter().map(|n| (n.pitch, n.start.to_bits())).collect::<Vec<_>>());
                        let again = |s: &Sketch| s.spec.roll.as_ref().map(|r| r.rechop);
                        notes(&a) != notes(&b) || *p == "break" && again(&a) != again(&b) || *p == "sample" && !notes(&b).is_empty() && (cut(&a) != cut(&b) || chords(&a) != chords(&b))
                    })
                    .collect()
            })
            .collect(),
    )
}

/// Parts whose channel strip a change moved.
fn remixed(before: &Session, after: &Session) -> std::collections::BTreeSet<String> {
    PARTS.into_iter().filter(|p| crate::engineer::strip(before, p) != crate::engineer::strip(after, p)).map(String::from).collect()
}

/// Parts whose track needs its sound or effects changed.
fn redress(before: &Session, after: &Session) -> Vec<&'static str> {
    let look = |s: &Session, p: &str| {
        let r = s.spec.roll.as_ref();
        (s.sounds.get(p).cloned(), r.and_then(|r| r.sounds.get(p).cloned()), r.map(|r| r.fx).filter(|_| p == "chords" || p == "lead"), s.nofx.contains(p) || s.nofx.contains("*"), s.pump, s.spec.style, crate::engineer::strip(s, p).knobs())
    };
    PARTS.into_iter().filter(|p| look(before, p) != look(after, p)).collect()
}

/// Carry a change out in Live. A sketch is built again; a song is edited where it stands, every
/// section and the timeline, touching only what changed and without firing a scene (which would
/// loop that section over the song).
pub fn apply_change(before: &Session, sess: &mut Session, play: bool) -> anyhow::Result<String> {
    if before.song.is_empty() {
        sess.remix = remixed(before, sess);
        return build(sess, play, true);
    }
    stop_song();
    // "add a bridge": a new section in the song, before the outro (an intro at the top)
    if sess.sections.len() > before.sections.len() {
        let kind = sess.sections.last().map(|x| kind_word(&x.1)).unwrap_or("verse");
        let mut plan = song_plan(&before.spec);
        if plan.len() >= 16 {
            anyhow::bail!("the song already has 16 sections, all that Live Lite holds");
        }
        let bars = plan.iter().find(|s| kind_word(&s.kind) == kind).map(|s| s.bars).unwrap_or(8);
        let at = match kind {
            "intro" => 0,
            "outro" => plan.len(),
            _ => plan.iter().rposition(|s| s.kind == "outro").unwrap_or(plan.len()),
        };
        let lift = plan.get(at.saturating_sub(1)).map(|s| s.lift).unwrap_or(0);
        plan.insert(at, Section { kind: kind.into(), bars, lift, ..Default::default() });
        *sess = before.clone();
        sess.spec.form = plan;
        return session_song(sess, play, before.timeline);
    }
    sess.slot = before.slot;
    let Some(edits) = song_edits(before, sess) else {
        return session_song(sess, play, before.timeline);
    };
    let started = std::time::Instant::now();
    let dress_again = redress(before, sess);
    sess.remix = remixed(before, sess);
    // new sounds and effects have new knobs, so those clips get their curves again; turning an EQ
    // or the sidechain leaves the clips alone, except for the chords' width, which is in them
    let recurve: Vec<&'static str> = dress_again.iter().copied().filter(|p| {
        let same_desk = Session { desk: sess.desk.clone(), pump: sess.pump, ..before.clone() };
        redress(&same_desk, sess).contains(p) || *p == "chords" && crate::engineer::strip(before, p).width != crate::engineer::strip(sess, p).width
    }).collect();
    let mut report = Vec::new();
    let mut tracks: std::collections::BTreeMap<&str, usize> = Default::default();
    {
        let d = Daw::connect()?;
        d.query("/live/application/get/version", &[])?;
        d.send("/live/song/set/tempo", &[Arg::Float(sess.spec.bpm)])?;
        d.send("/live/song/set/root_note", &[Arg::Int(sess.spec.root as i32)])?;
        d.send("/live/song/set/scale_name", &[Arg::Str(if sess.spec.minor { "Minor".into() } else { "Major".into() })])?;
        let names = track_names(&d)?;
        for part in PARTS {
            if let Some(t) = names.iter().position(|n| n.eq_ignore_ascii_case(&format!("Lookout {part}"))) {
                // (a sample that was taken out leaves its track as it is, empty)
                if dress_again.contains(&part) && (part != crate::flip::PART || crate::flip::sample(&sess.spec).is_some()) {
                    dress(&d, sess, &sess.spec, part, t, devices(&d, t), true, &mut report);
                }
                set_mix(&d, sess, &sess.spec, part, t);
                tracks.insert(part, t);
            }
        }
    }
    let plan = song_plan(&sess.spec);
    let mut wrote = 0;
    let mut touched: std::collections::BTreeSet<&str> = Default::default();
    let mut dressed: std::collections::BTreeSet<String> = tracks.keys().map(|k| k.to_string()).collect();
    for (i, parts) in edits.iter().enumerate() {
        let parts: std::collections::BTreeSet<&str> = parts.iter().chain(&recurve).copied().collect();
        if parts.is_empty() {
            continue;
        }
        let mut tmp = section_session(sess, &plan, i, before.song[i].0);
        // a part that has gone from this section (no notes left) leaves no clip behind
        let playing: Vec<&str> = finished(&tmp).parts.iter().filter(|p| !p.notes.is_empty()).map(|p| p.name).collect();
        let gone: Vec<(usize, usize)> = parts.iter().filter(|p| !playing.contains(*p)).filter_map(|p| tracks.get(p)).map(|t| (*t, tmp.slot)).collect();
        if !gone.is_empty() {
            delete_clips(&Daw::connect()?, &gone);
        }
        tmp.dressed = dressed.clone();
        tmp.only = Some(parts.iter().filter(|p| playing.contains(*p)).map(|p| p.to_string()).collect());
        wrote += tmp.only.as_ref().map(|o| o.len()).unwrap_or(0);
        dressed.extend(tmp.only.iter().flatten().cloned());
        touched.extend(parts);
        build(&tmp, false, true)?;
    }
    let d = Daw::connect()?;
    if before.timeline && !touched.is_empty() {
        let names = track_names(&d)?;
        let on: Vec<usize> = names.iter().enumerate().filter(|(_, n)| touched.iter().any(|p| n.eq_ignore_ascii_case(&format!("Lookout {p}")))).map(|x| x.0).collect();
        place_on_timeline(&d, &on, &before.song);
    }
    if play {
        let playing = d.query("/live/song/get/is_playing", &[]).ok().and_then(|v| v.first().and_then(|a| a.as_i32())).unwrap_or(0) != 0;
        if !before.timeline {
            drop(d);
            play_song(before.song.clone());
        } else if playing {
            // keep the place, and let the timeline be heard rather than any looping scene
            let _ = d.send("/live/song/stop_all_clips", &[]);
            let _ = d.send("/live/song/set/back_to_arranger", &[Arg::Int(0)]);
        } else {
            play_timeline_from_top(&d);
        }
    }
    let secs = started.elapsed().as_secs_f32();
    report.insert(0, format!("changed the whole song in place: {wrote} clips over {} sections{}, {secs:.0} s", edits.len(), if before.timeline { ", timeline updated" } else { "" }));
    Ok(crate::dig::clean(&report.join("\n")))
}

/// Put each section's clips end to end on these tracks of the Arrangement. Returns how many.
pub(crate) fn place_on_timeline(d: &Daw, tracks: &[usize], order: &[(usize, f32)]) -> usize {
    let mut b = Batch::default();
    for t in tracks {
        b.ask("/live/arrangement/clear", vec![Arg::Int(*t as i32)]);
    }
    let mut at = 0.0f32;
    for (slot, beats) in order {
        for t in tracks {
            b.ask("/live/arrangement/place", vec![Arg::Int(*t as i32), Arg::Int(*slot as i32), Arg::Float(at)]);
        }
        at += beats;
    }
    // (an empty slot places nothing, and says so with a length of 0)
    d.run(b).iter().skip(tracks.len()).filter(|r| r.as_ref().ok().and_then(|v| v.get(2).and_then(|a| a.as_f32())).unwrap_or(0.0) > 0.0).count()
}

/// Build the whole song in Session View: one scene per section, top to bottom in the order of
/// `song_form` (intro, verse, chorus/drop, breakdown, chorus/drop, outro), named "1 intro · 8
/// bars" and so on, below whatever is already there. Parts that sit a section out get no clip.
/// Live's API has no follow actions, so Lookout plays it through itself (`play_song`).
pub fn session_song(sess: &mut Session, play: bool, timeline: bool) -> anyhow::Result<String> {
    let plan = song_plan(&sess.spec);
    let form: Vec<(&'static str, &Section)> = plan.iter().map(|x| (kind_word(&x.kind), x)).collect();
    let slots = song_slots(sess, form.len())?;
    let first = slots[0];
    let flat = sess.spec.flat_key();
    let mut order = Vec::new();
    let mut lines = Vec::new();
    // an earlier song still playing itself through would keep firing its scenes over this one
    stop_song();
    sess.timeline = timeline;
    let mut dressed = std::collections::BTreeSet::new();
    {
        // reused scenes: clear whatever Lookout left in them before
        let d = Daw::connect()?;
        let names = track_names(&d)?;
        let ours = names.iter().enumerate().filter(|(_, n)| n.starts_with("Lookout ")).map(|x| x.0);
        delete_clips(&d, &ours.flat_map(|t| slots.iter().map(move |s| (t, *s))).collect::<Vec<_>>());
    }
    for (i, (kind, sec)) in form.iter().enumerate() {
        let kind = *kind;
        let slot = slots[i];
        let mut tmp = section_session(sess, &plan, i, slot);
        tmp.dressed = dressed.clone();
        let out = tmp.rest.clone();
        let len = tmp.spec.bars;
        // build() opens its own connection to Live (one reply port), so ours waits
        let built = build(&tmp, false, true)?;
        dressed.extend(finished(&tmp).parts.iter().filter(|p| !p.notes.is_empty()).map(|p| p.name.to_string()));
        let knobs = built.lines().find_map(|l| l.trim().strip_prefix("moving: ")).map(|m| m.split("; ").map(|x| x.split(':').next().unwrap_or("")).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        let d = Daw::connect()?;
        let _ = d.send("/live/scene/set/name", &[Arg::Int(slot as i32), Arg::Str(format!("{} {kind} · {len} bars", i + 1))]);
        sess.sections.retain(|x| x.0 != slot);
        sess.sections.push((slot, kind.to_string()));
        order.push((slot, len as f32 * 4.0));
        let chords: Vec<String> = sketch(&tmp.spec).chords.into_iter().take(4).map(|c| spell(&c, flat || tmp.spec.flat_key())).collect();
        let extra = format!("{}{}", if sec.lift > 0 { format!(", up {} semitone{} to {}", sec.lift, if sec.lift == 1 { "" } else { "s" }, tmp.spec.key_name()) } else { String::new() }, if sec.fade { ", fading out" } else { "" });
        lines.push(format!("  scene {}: {kind}, {len} bars, {}{}{extra}", slot + 1, chords.join(" "), {
            // the parts sitting out (a breakbeat only counts if the song has one)
            let resting: Vec<&str> = out.iter().filter(|p| **p != "-" && **p != "sub" && **p != "kick" && (**p != "break" || sess.spec.breaks) && (**p != "sample" || crate::flip::sample(&sess.spec).is_some())).copied().collect();
            if resting.is_empty() { String::new() } else { format!(" (no {})", resting.join(", ")) }
        }) + &if knobs.is_empty() { String::new() } else { format!(", knobs moving on {knobs}") });
    }
    // the verse: what "make it darker" and friends change next
    sess.slot = form.iter().position(|x| x.0 == "verse").map(|i| slots[i]).unwrap_or(slots[0]);
    sess.song = order.clone();
    // an earlier, longer song's sections left below this one: Lookout's own scenes, so their
    // clips go and the name is cleared (your own scenes are never touched)
    if let Ok(d) = Daw::connect() {
        let n = d.query("/live/song/get/num_scenes", &[]).ok().and_then(|v| v.first().and_then(|a| a.as_i32())).unwrap_or(0).max(0) as usize;
        let names = strs(&d.query("/live/song/get/track_names", &[]).unwrap_or_default());
        let below: Vec<usize> = (0..n).filter(|i| !slots.contains(i)).collect();
        let mut b = Batch::default();
        for i in &below {
            b.ask("/live/scene/get/name", vec![Arg::Int(*i as i32)]);
        }
        for (i, r) in below.into_iter().zip(d.run(b)) {
            let name = r.ok().and_then(|v| v.get(1).and_then(|a| a.as_str().map(|x| x.to_string()))).unwrap_or_default();
            if is_song_scene(&name) {
                let ours = names.iter().enumerate().filter(|(_, tn)| tn.starts_with("Lookout ") && *tn != "Lookout jam");
                delete_clips(&d, &ours.map(|(t, _)| (t, i)).collect::<Vec<_>>());
                let _ = d.send("/live/scene/set/name", &[Arg::Int(i as i32), Arg::Str(String::new())]);
                sess.sections.retain(|x| x.0 != i);
            }
        }
    }
    let total: f32 = order.iter().map(|x| x.1).sum();
    let secs = total * 60.0 / sess.spec.bpm;
    let d = Daw::connect()?;
    if timeline {
        // the same sections, end to end on the Arrangement timeline: you see the whole track
        let names = strs(&d.query("/live/song/get/track_names", &[])?);
        let tracks: Vec<usize> = names.iter().enumerate().filter(|(_, n)| n.starts_with("Lookout ") && *n != "Lookout jam").map(|x| x.0).collect();
        let placed = place_on_timeline(&d, &tracks, &order);
        let _ = d.send("/live/app/show", &[Arg::Str("Arranger".into())]);
        let mut report = vec![format!(
            "wrote the song on the Arrangement timeline: {} {}, {} bars, {}:{:02}, {placed} clips, each section its own chords (the scenes {}–{} hold the same sections, for jamming)",
            sess.spec.key_name(),
            sess.spec.style.name(),
            (total / 4.0).round() as usize,
            secs as u32 / 60,
            secs as u32 % 60,
            first + 1,
            slots[slots.len() - 1] + 1
        )];
        report.extend(lines);
        if play {
            play_timeline_from_top(&d);
            report.push(format!("  playing from the top of the arrangement{}", crate::audio::warning(&d)));
        }
        return Ok(crate::dig::clean(&report.join("\n")));
    }
    let _ = d.send("/live/app/show", &[Arg::Str("Session".into())]);
    let mut report = vec![format!(
        "built the song in Session View: {} {}, {} scenes from scene {}, {} bars, {}:{:02}, each section its own chords",
        sess.spec.key_name(),
        sess.spec.style.name(),
        order.len(),
        first + 1,
        (total / 4.0).round() as usize,
        secs as u32 / 60,
        secs as u32 % 60
    )];
    report.extend(lines);
    if play {
        play_song(order);
        report.push("  playing it through from the top (say \"stop\" to stop, \"play the song\" to hear it again)".into());
    }
    Ok(crate::dig::clean(&report.join("\n")))
}

static SONG_RUN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Stop a song that `play_song` is playing through (the scenes stop where they are).
pub fn stop_song() {
    SONG_RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// When to fire the next scene: two beats before the boundary, so Live's launch quantize
/// (a bar) starts it right on it. Returns the index of the scene that should be launched by song
/// time `t` (beats since the song started), or None once the song is over.
pub fn song_cue(order: &[(usize, f32)], t: f32) -> Option<usize> {
    let mut edge = 0.0;
    for (i, (_, len)) in order.iter().enumerate() {
        edge += len;
        if t < edge - 2.0 {
            return Some(i);
        }
    }
    None
}

/// Play a Session View song through: fire the first scene from the top, then each next one on
/// time, and stop the clips at the end. Runs on its own thread; `stop_song` or stopping Live
/// ends it.
pub fn play_song(order: Vec<(usize, f32)>) {
    use std::sync::atomic::Ordering;
    if order.is_empty() {
        return;
    }
    let run = SONG_RUN.fetch_add(1, Ordering::Relaxed) + 1;
    std::thread::spawn(move || {
        let Ok(d) = Daw::connect() else { return };
        let _ = d.send("/live/song/stop_all_clips", &[]);
        let _ = d.send("/live/song/stop_playing", &[]);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let _ = d.send("/live/song/set/current_song_time", &[Arg::Float(0.0)]);
        let _ = d.send("/live/scene/fire", &[Arg::Int(order[0].0 as i32)]);
        drop(d);
        // the song's own clock: Live's beat position when the first scene started. Between looks
        // at Live (every couple of seconds, so its one reply port stays free for everything
        // else) the position is counted on from the tempo.
        let mut start: Option<f32> = None;
        let mut fired = 0usize;
        let mut tries = 0;
        let mut seen: Option<(std::time::Instant, f32, f32)> = None; // (when, beat, beats per second)
        loop {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if SONG_RUN.load(Ordering::Relaxed) != run {
                return;
            }
            let stale = seen.is_none_or(|x| x.0.elapsed().as_secs_f32() > 2.0);
            if stale {
                let look = Daw::connect().ok().and_then(|d| {
                    let now = d.query_for("/live/song/get/current_song_time", &[], std::time::Duration::from_millis(300)).ok()?.first()?.as_f32()?;
                    let playing = d.query_for("/live/song/get/is_playing", &[], std::time::Duration::from_millis(300)).ok()?.first()?.as_i32()? != 0;
                    let bpm = d.query_for("/live/song/get/tempo", &[], std::time::Duration::from_millis(300)).ok()?.first()?.as_f32()?;
                    Some((now, playing, bpm))
                });
                match look {
                    Some((now, playing, bpm)) => {
                        if start.is_none() {
                            if playing {
                                start = Some((now / 4.0).floor() * 4.0);
                            } else {
                                tries += 1;
                                if tries > 40 {
                                    return; // never started
                                }
                                continue;
                            }
                        } else if !playing {
                            return; // stopped in Live
                        }
                        seen = Some((std::time::Instant::now(), now, bpm / 60.0));
                    }
                    None => continue,
                }
            }
            let (Some(s), Some((at, beat, bps))) = (start, seen) else { continue };
            let now = beat + at.elapsed().as_secs_f32() * bps;
            match song_cue(&order, now - s) {
                Some(i) if i > fired => {
                    fired = i;
                    if let Ok(d) = Daw::connect() {
                        let _ = d.send("/live/scene/fire", &[Arg::Int(order[i].0 as i32)]);
                    }
                }
                Some(_) => {}
                None => {
                    // the end: stop the clips on the last bar line (quantized like a launch)
                    if let Ok(d) = Daw::connect() {
                        let _ = d.send("/live/song/stop_all_clips", &[]);
                    }
                    return;
                }
            }
        }
    });
}

/// Lay the sketch out as a whole song on Live's arrangement timeline: each section is built into
/// its own scene (verse = the sketch), then its clips are copied along the timeline in the order
/// of `song_form`. Replaces what was on the Lookout tracks' timeline; other tracks are untouched.
pub fn arrange(sess: &mut Session, play: bool) -> anyhow::Result<String> {
    let form = song_form(&sess.spec);
    let beats = sess.spec.bars as f32 * 4.0;
    let mut report = Vec::new();
    // a scene per kind of section: reuse one already named that way, else the next empty scene
    let verse_slot = sess.sections.iter().find(|x| x.1 == "verse" || x.1 == "main").map(|x| x.0).unwrap_or(sess.slot);
    let mut slots: Vec<(&str, usize)> = Vec::new();
    for (kind, _) in &form {
        if slots.iter().any(|x| x.0 == *kind) {
            continue;
        }
        let slot = if *kind == "verse" {
            verse_slot
        } else if let Some(x) = sess.sections.iter().find(|x| x.1 == *kind) {
            x.0
        } else {
            let n = sess.sections.iter().map(|x| x.0).max().unwrap_or(0).max(slots.iter().map(|x| x.1).max().unwrap_or(0)) + 1;
            sess.sections.push((n, kind.to_string()));
            n
        };
        slots.push((kind, slot));
    }
    // build() opens its own connection to Live (one reply port), so ours waits until it's done
    for (kind, slot) in &slots {
        let (spec, out) = section_spec(&sess.spec, kind);
        let mut tmp = sess.clone();
        tmp.spec = spec;
        tmp.slot = *slot;
        if !tmp.sections.iter().any(|x| x.0 == *slot) {
            tmp.sections.push((*slot, kind.to_string()));
        }
        let r = build(&tmp, false, true)?;
        {
            let d = Daw::connect()?;
            for part in out {
                if let Ok(Some(t)) = find_track(&d, &format!("Lookout {part}")) {
                    delete_clips(&d, &[(t, *slot)]);
                }
            }
        }
        let first = r.lines().next().unwrap_or("").to_string();
        report.push(format!("  {kind}: scene {}{}, {}", slot + 1, if out.is_empty() { String::new() } else { format!(" (no {})", out.join(", ")) }, first.split(": ").last().unwrap_or("")));
    }
    // the timeline: clear the Lookout tracks, then copy clips block by block
    let d = Daw::connect()?;
    let names = strs(&d.query("/live/song/get/track_names", &[])?);
    let tracks: Vec<usize> = names.iter().enumerate().filter(|(_, n)| n.starts_with("Lookout ") && *n != "Lookout jam").map(|x| x.0).collect();
    for t in &tracks {
        let _ = d.query("/live/arrangement/clear", &[Arg::Int(*t as i32)]);
    }
    let mut at = 0.0f32;
    let mut placed = 0;
    let mut layout = Vec::new();
    for (kind, blocks) in &form {
        let slot = slots.iter().find(|x| x.0 == *kind).map(|x| x.1).unwrap_or(verse_slot);
        layout.push(format!("{kind} ×{blocks}"));
        for b in 0..*blocks {
            for t in &tracks {
                if let Ok(v) = d.query("/live/arrangement/place", &[Arg::Int(*t as i32), Arg::Int(slot as i32), Arg::Float(at + b as f32 * beats)]) {
                    if v.get(2).and_then(|a| a.as_f32()).unwrap_or(0.0) > 0.0 {
                        placed += 1;
                    }
                }
            }
        }
        at += *blocks as f32 * beats;
    }
    // transitions: the last bar or two of each section replaced by a build or a fill, written
    // into a scene of its own ("fill verse→drop") and copied over the timeline
    let mut fills = Vec::new();
    let mut edge = 0.0f32;
    for w in form.windows(2) {
        let ((pk, pb), (nk, _)) = (w[0], w[1]);
        edge += pb as f32 * beats;
        let (pspec, _) = section_spec(&sess.spec, pk);
        let (fbars, fparts) = transition(&pspec, pk, nk);
        let name = format!("fill {pk}→{nk}");
        let slot = match sess.sections.iter().find(|x| x.1 == name) {
            Some(x) => x.0,
            None => {
                let n = sess.sections.iter().map(|x| x.0).max().unwrap_or(0) + 1;
                sess.sections.push((n, name.clone()));
                n
            }
        };
        let flen = fbars as f32 * 4.0;
        let start = edge - flen;
        let mut on = Vec::new();
        for part in &fparts {
            let Some(t) = find_track(&d, &format!("Lookout {}", part.name))? else { continue };
            write_clip(&d, t, slot, flen, &format!("{} {name} {}", sess.spec.style.name(), part.name), &part.notes)?;
            if d.query("/live/arrangement/place", &[Arg::Int(t as i32), Arg::Int(slot as i32), Arg::Float(start)]).is_ok() {
                on.push(part.name);
            }
        }
        fills.push(format!("{pk}→{nk} ({} bar{}: {})", fbars, if fbars > 1 { "s" } else { "" }, if crate::heavy::of(&sess.spec).is_some() { if nk == "breakdown" { "one hit, then nothing" } else { "drum fill" } } else if is_peak(nk) { if pk == "breakdown" { "build, roll, gap" } else { "build and roll" } } else { "tom fill" }));
        let _ = on;
    }
    report.push(format!("  transitions: {}", fills.join(", ")));
    let bars = (at / 4.0).round() as usize;
    let secs = at * 60.0 / sess.spec.bpm;
    report.insert(0, format!("arranged {} {}: {} bars, {}:{:02} — {} ({} clips on the timeline)", sess.spec.key_name(), sess.spec.style.name(), bars, secs as u32 / 60, secs as u32 % 60, layout.join(" → "), placed));
    let _ = d.send("/live/app/show", &[Arg::Str("Arranger".into())]);
    if play {
        play_timeline_from_top(&d);
        report.push(format!("  playing from the top of the arrangement{}", crate::audio::warning(&d)));
    }
    let gone: Vec<String> = std::mem::take(&mut *removed().lock().unwrap());
    if !gone.is_empty() {
        report.push(format!("  removed empty tracks to stay within Live's track limit: {}", gone.join(", ")));
    }
    Ok(crate::dig::clean(&report.join("\n")))
}

/// Play the Arrangement from bar 1. Live starts from wherever it last stopped, but jumps when the
/// playhead is moved during playback: so start, then move to the top (and check it took).
pub(crate) fn play_timeline_from_top(d: &Daw) {
    {
        let _ = d.send("/live/song/stop_all_clips", &[]);
        let _ = d.send("/live/song/set/back_to_arranger", &[Arg::Int(0)]);
        let _ = d.send("/live/song/set/loop", &[Arg::Int(0)]);
        let _ = d.send("/live/song/start_playing", &[]);
        for _ in 0..5 {
            std::thread::sleep(std::time::Duration::from_millis(250));
            let _ = d.send("/live/song/set/current_song_time", &[Arg::Float(0.0)]);
            std::thread::sleep(std::time::Duration::from_millis(250));
            let t = d.query("/live/song/get/current_song_time", &[]).ok().and_then(|v| v.first().and_then(|a| a.as_f32())).unwrap_or(99.0);
            if t < 4.0 {
                break;
            }
        }
    }
}

/// Set up a "Lookout jam" track that plays what the jam sends: input from the loopback port
/// (a name containing `port`), MIDI channel 3, monitoring on, a bass sound.
pub fn jam_track(port: &str, sound: Option<&str>) -> anyhow::Result<String> {
    let mut setup = None;
    if port.eq_ignore_ascii_case(&crate::midisetup::in_port()) && !crate::midisetup::ports_exist() {
        setup = Some(crate::midisetup::ensure(false)?);
        std::thread::sleep(std::time::Duration::from_secs(2)); // give Live a moment to see the new port
    }
    let d = Daw::connect()?;
    let (track, new) = ensure_track(&d, "Lookout jam")?;
    let mut out: Vec<String> = setup.into_iter().collect();
    out.push(format!("Lookout jam is track {}{}", track + 1, if new { " (new)" } else { "" }));
    let types = strs(&d.query("/live/track/get/available_input_routing_types", &[Arg::Int(track as i32)])?[1..]);
    let want = port.to_lowercase();
    let Some(t) = types.iter().find(|x| x.to_lowercase().contains(&want)) else {
        anyhow::bail!("Live has no MIDI input matching \"{port}\" (it has: {}). Turn on Track for that port in Live's Preferences > Link, Tempo & MIDI, or restart Live after making the port.", types.join(", "));
    };
    d.send("/live/track/set/input_routing_type", &[Arg::Int(track as i32), Arg::Str(t.clone())])?;
    let chans = strs(&d.query("/live/track/get/available_input_routing_channels", &[Arg::Int(track as i32)])?[1..]);
    if let Some(c) = chans.iter().find(|c| c.contains('3') && !c.contains("13")) {
        d.send("/live/track/set/input_routing_channel", &[Arg::Int(track as i32), Arg::Str(c.clone())])?;
        out.push(format!("  input {t}, {c}"));
    } else {
        out.push(format!("  input {t} (no channel 3 choice: {})", chans.join(", ")));
    }
    d.send("/live/track/set/current_monitoring_state", &[Arg::Int(track as i32), Arg::Int(0)])?; // 0 = In
    let devs = devices(&d, track);
    if devs.is_empty() || sound.is_some() {
        let name = sound.unwrap_or("Electric Bass Soft");
        let got = if devs.is_empty() { load_sound(&d, track, "sounds", &[name, "Analog Bass", "Deep Bass"])? } else { swap_sound(&d, track, &format!("sounds:{name}"))? };
        out.push(format!("  sound {got}"));
    } else {
        out.push(format!("  sound {}", devs.join(", ")));
    }
    let _ = d.send("/live/track/set/volume", &[Arg::Int(track as i32), Arg::Float(0.78)]);
    out.push("  monitoring In: it plays whatever arrives, no arming needed".into());
    let gone: Vec<String> = std::mem::take(&mut *removed().lock().unwrap());
    if !gone.is_empty() {
        out.push(format!("  removed empty track {} to stay within Live's {}-track limit", gone.join(", "), track_limit()));
    }
    Ok(out.join("\n"))
}

/// A sketch that plays along with what was heard: the heard chord loop, its tempo, in the
/// key those chords suggest.
pub fn spec_from_heard(chords: &[String], bpm: f32, key: Option<&str>, style: Option<Style>, bars: Option<usize>, lead: bool) -> Spec {
    // the key detector (whole notes over time) beats a guess from four chord names; then start
    // the loop on the home chord, since which heard bar is "one" is a guess when every bar changes
    let (root, minor) = key.and_then(parse_key).unwrap_or_else(|| key_from_chords(chords));
    let mut chords = chords.to_vec();
    if let Some(i) = chords.iter().position(|c| chord_pcs_from_name(c).map(|p| p[0] == root && (p.get(1).map(|t| (t + 12 - root) % 12 == 3).unwrap_or(false)) == minor).unwrap_or(false)) {
        chords.rotate_left(i);
    }
    let chords = &chords[..];
    // no style named: the tempo heard picks one
    let style = style.unwrap_or_else(|| crate::lingo::choose("", Some(bpm)).0);
    let n = chords.len().max(1);
    let bars = bars.unwrap_or(if n >= 4 { n } else { 4 / n * n }).clamp(1, 32);
    Spec {
        root,
        minor,
        bpm: if (40.0..=220.0).contains(&bpm) { bpm } else { style.default_bpm() },
        style,
        bars,
        seed: chords.iter().flat_map(|c| c.bytes()).fold(11u64, |h, b| h.wrapping_mul(31).wrapping_add(b as u64)),
        lead,
        energy: 0,
        dark: 0,
        shift: 0,
        heard: Some(chords.to_vec()),
        breaks: style == Style::Jungle,
        crash: false,
        prog: None,
        form: Vec::new(),
        fade: false,
        roll: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(parse_key("D minor"), Some((2, true)));
        assert_eq!(parse_key("Dm"), Some((2, true)));
        assert_eq!(parse_key("F# major"), Some((6, false)));
        assert_eq!(parse_key("Bb"), Some((10, false)));
        assert_eq!(parse_key("c#m"), Some((1, true)));
        assert_eq!(parse_key("Ebmaj"), Some((3, false)));
    }

    #[test]
    fn requests() {
        let s = parse_request("an 85 BPM lofi sketch in D minor, 4 bars");
        assert_eq!((s.root, s.minor, s.bpm, s.style, s.bars), (2, true, 85.0, Style::Lofi, 4));
        let s = parse_request("house track in F major at 126bpm with a lead");
        assert_eq!((s.root, s.minor, s.bpm, s.style, s.lead), (5, false, 126.0, Style::House, true));
        let s = parse_request("trap beat");
        assert_eq!((s.style, s.bpm, s.bars), (Style::Trap, 140.0, 8));
    }

    #[test]
    fn lofi_in_d_minor_has_the_right_chords() {
        let sk = sketch(&parse_request("lofi in D minor"));
        assert_eq!(sk.chords, vec!["Dm7", "Gm7", "Bbmaj7", "Am7"]);
    }

    #[test]
    fn pop_in_c_is_i_v_vi_iv() {
        let sk = sketch(&parse_request("pop in C major"));
        assert_eq!(sk.chords, vec!["C", "G", "Am", "F"]);
    }

    #[test]
    fn every_part_stays_in_key_and_in_range() {
        for style in Style::ALL {
            let spec = Spec { roll: None, root: 2, minor: true, bpm: 90.0, style, bars: 8, seed: 3, lead: true, energy: 0, dark: 0, shift: 0, heard: None, breaks: false, crash: false, prog: None, form: Vec::new(), fade: false };
            let sk = sketch(&spec);
            for p in &sk.parts {
                for n in &p.notes {
                    assert!(n.start >= 0.0 && n.start < 32.5, "{} {} note at {}", style.name(), p.name, n.start);
                    assert!(n.dur > 0.0 && n.vel > 0);
                    if p.name != "drums" && p.name != "break" {
                        let pc = (n.pitch + 12 - 2) % 12;
                        assert!(style.scale(true).contains(&pc), "{} {} note {} is out of the D minor mode", style.name(), p.name, n.pitch);
                    }
                }
            }
        }
    }

    #[test]
    fn voicings_move_smoothly() {
        let sk = sketch(&parse_request("pop in G major"));
        let chords = &sk.parts.iter().find(|p| p.name == "chords").unwrap().notes;
        // the chord tones at the start of each of the first 4 bars
        let mut tops = Vec::new();
        for bar in 0..4 {
            let at: Vec<u8> = chords.iter().filter(|n| (n.start - bar as f32 * 4.0).abs() < 0.2).map(|n| n.pitch).collect();
            tops.push(at.iter().map(|p| *p as f32).sum::<f32>() / at.len() as f32);
        }
        for w in tops.windows(2) {
            assert!((w[0] - w[1]).abs() <= 5.0, "voicing jumped {:.1} semitones", (w[0] - w[1]).abs());
        }
    }

    #[test]
    fn same_request_same_sketch() {
        let a = sketch(&parse_request("hiphop in E minor"));
        let b = sketch(&parse_request("hiphop in E minor"));
        assert_eq!(a.parts[0].notes, b.parts[0].notes);
    }

    fn sess(req: &str) -> Session {
        Session::new(parse_request(req), 0)
    }

    #[test]
    fn chord_names_parse() {
        assert_eq!(chord_pcs_from_name("Am7"), Some(vec![9, 0, 4, 7]));
        assert_eq!(chord_pcs_from_name("F#"), Some(vec![6, 10, 1]));
        assert_eq!(chord_pcs_from_name("Bbmaj7"), Some(vec![10, 2, 5, 9]));
        assert_eq!(chord_pcs_from_name("C/E"), Some(vec![0, 4, 7]));
    }

    #[test]
    fn key_from_a_loop() {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(key_from_chords(&v(&["C", "Am", "F", "G"])), (0, false));
        assert_eq!(key_from_chords(&v(&["Am", "F", "C", "G"])), (9, true));
        assert_eq!(key_from_chords(&v(&["Dm7", "Gm7", "Bbmaj7", "Am7"])), (2, true));
    }

    #[test]
    fn heard_loop_drives_the_sketch() {
        let chords: Vec<String> = ["Em", "C", "G", "D"].iter().map(|s| s.to_string()).collect();
        let spec = spec_from_heard(&chords, 96.0, None, Some(Style::Pop), None, false);
        assert_eq!((spec.root, spec.minor, spec.bars), (4, true, 4)); // E minor: the loop starts and rests on Em
        let sk = sketch(&spec);
        assert_eq!(sk.chords, chords);
        let bass = &sk.parts.iter().find(|p| p.name == "bass").unwrap().notes;
        assert_eq!(bass[0].pitch % 12, 4); // E under Em
    }

    #[test]
    fn heard_loop_starts_on_the_detected_home_chord() {
        let chords: Vec<String> = ["Am", "F", "C", "G"].iter().map(|s| s.to_string()).collect();
        let spec = spec_from_heard(&chords, 100.0, Some("C major"), None, None, false);
        assert_eq!((spec.root, spec.minor), (0, false));
        assert_eq!(spec.heard.as_deref(), Some(&["C".to_string(), "G".into(), "Am".into(), "F".into()][..]));
    }

    #[test]
    fn plain_word_changes() {
        let mut s = sess("lofi in D minor at 85 bpm");
        assert_eq!(revise(&mut s, "darker, and busier hats"), vec!["darker", "busier"]);
        for w in ["it's a bit overly busy", "too busy", "this is so busy", "less busy", "it sounds crowded"] {
            let mut s = Session::new(parse_request("jungle"), 0);
            let was = s.spec.energy;
            revise(&mut s, w);
            assert!(s.spec.energy < was, "{w}");
        }
        assert_eq!((s.spec.dark, s.spec.energy), (1, 1));
        assert_eq!(revise(&mut s, "swap the piano for a pad"), vec!["chords → Warm Analog Pad"]);
        assert_eq!(s.sounds.get("chords").map(|x| x.as_str()), Some("sounds:Warm Analog Pad"));
        revise(&mut s, "change the drums to a 909 kit");
        assert_eq!(s.sounds.get("drums").map(|x| x.as_str()), Some("drums:909 Core Kit"));
        revise(&mut s, "use bells for the lead");
        assert_eq!(s.sounds.get("lead").map(|x| x.as_str()), Some("sounds:Mellow Bells"));
        assert_eq!(revise(&mut s, "faster"), vec!["93 BPM"]);
        assert_eq!(revise(&mut s, "in F major"), vec!["key F major"]);
        assert_eq!(revise(&mut s, "no bass"), vec!["no bass"]);
        assert!(s.muted.contains("bass"));
        assert_eq!(revise(&mut s, "bring back the bass"), vec!["bass back"]);
        assert!(s.muted.is_empty());
        assert_eq!(revise(&mut s, "louder drums, more reverb on the lead"), vec!["drums louder", "lead more reverb"]);
        assert_eq!(revise(&mut s, "pan the chords left"), vec!["chords panned left"]);
        assert!((s.mix["drums"][0] - 0.07).abs() < 1e-6 && (s.mix["lead"][2] - 0.15).abs() < 1e-6 && (s.mix["chords"][1] + 0.3).abs() < 1e-6);
        let r = revise(&mut s, "make a chorus");
        assert_eq!(r, vec!["new chorus in scene 2"]);
        assert_eq!((s.slot, s.spec.lead, s.section()), (1, true, "chorus".to_string()));
        assert!(revise(&mut s, "hmm").is_empty());
    }

    #[test]
    fn energy_and_darkness_change_the_notes() {
        let base = parse_request("hiphop in C minor");
        let count = |sp: &Spec, pitch: u8| sketch(sp).parts.iter().find(|p| p.name == "drums").unwrap().notes.iter().filter(|n| n.pitch == pitch).count();
        let mut busy = base.clone();
        busy.energy = 1;
        let mut sparse = base.clone();
        sparse.energy = -1;
        assert!(count(&busy, HAT) > count(&base, HAT) && count(&base, HAT) > count(&sparse, HAT));
        let mut dark = base.clone();
        dark.dark = 2;
        let avg = |sp: &Spec| {
            let sk = sketch(sp);
            let n = &sk.parts.iter().find(|p| p.name == "chords").unwrap().notes;
            n.iter().map(|x| x.pitch as f32).sum::<f32>() / n.len() as f32
        };
        assert!(avg(&dark) < avg(&base) - 3.0, "{} vs {}", avg(&dark), avg(&base));
    }

    #[test]
    fn session_round_trips() {
        let mut s = sess("trap in F minor");
        revise(&mut s, "darker, swap the chords for bells");
        let back: Session = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!((back.spec.dark, back.sounds.len(), back.spec.style), (1, 1, Style::Trap));
    }

    #[test]
    fn dark_styles_are_recognised() {
        for (req, st) in [("industrial", Style::Industrial), ("some EBM", Style::Ebm), ("aggrotech banger", Style::Ebm), ("jungle", Style::Jungle), ("drum and bass", Style::Jungle), ("goth darkwave", Style::Darkwave), ("post-punk", Style::Darkwave), ("witch house", Style::WitchHouse), ("dark techno", Style::DarkTechno), ("techno", Style::DarkTechno), ("house", Style::House)] {
            assert_eq!(parse_request(req).style, st, "{req}");
        }
        let s = parse_request("jungle");
        assert_eq!((s.bpm, s.root, s.minor, s.dark), (170.0, 5, true, 1)); // F minor, darker by default
    }

    #[test]
    fn industrial_lurches_to_the_flat_second() {
        let sk = sketch(&parse_request("industrial in E"));
        assert_eq!(sk.chords, vec!["E5", "F5", "E5", "D5"]); // i bII i bVII as power chords
    }

    #[test]
    fn ebm_bass_rests_under_the_kick() {
        let sk = sketch(&parse_request("ebm in A minor"));
        let bass = &sk.parts.iter().find(|p| p.name == "bass").unwrap().notes;
        assert!(bass.iter().all(|n| (n.start * 4.0).round() as i32 % 4 != 0), "a bass note on a beat");
        assert_eq!(bass.len(), 12 * 8);
    }

    #[test]
    fn witch_house_uses_the_major_five() {
        let sk = sketch(&parse_request("witch house in C# minor"));
        assert_eq!(sk.chords, vec!["C#m", "F#m", "G#", "C#m"]);
    }

    #[test]
    fn every_dark_style_has_sounds_for_every_part() {
        for st in Style::ALL.into_iter().filter(|s| s.is_dark()) {
            for part in ["drums", "bass", "chords", "lead"] {
                let (cat, names) = sounds(st, part);
                assert!(!names.is_empty() && (cat == "drums") == (part == "drums"), "{} {part}", st.name());
            }
        }
    }

    #[test]
    fn no_doubled_notes_in_any_style() {
        for st in Style::ALL {
            let mut spec = parse_request(st.name());
            spec.lead = true;
            for e in [-2i8, 0, 2] {
                spec.energy = e;
                for p in sketch(&spec).parts {
                    let mut ns = p.notes.clone();
                    ns.sort_by(|a, b| a.pitch.cmp(&b.pitch).then(a.start.total_cmp(&b.start)));
                    for w in ns.windows(2) {
                        assert!(!(w[0].pitch == w[1].pitch && (w[0].start - w[1].start).abs() < 0.02), "{} {} doubled at {}", st.name(), p.name, w[0].start);
                    }
                }
            }
        }
    }

    #[test]
    fn jungle_chops_a_break() {
        let sk = sketch(&parse_request("jungle, 8 bars"));
        let brk = &sk.parts.iter().find(|p| p.name == "break").expect("jungle has a break").notes;
        // the first bar plays the loop straight: slices 0..15 in order on the 16ths
        let first: Vec<u8> = brk.iter().filter(|n| n.start < 4.0).map(|n| n.pitch).collect();
        assert_eq!(first, (36..52).collect::<Vec<u8>>());
        // the end of each 4-bar phrase stutters in 32nds
        assert_eq!(brk.iter().filter(|n| n.start >= 15.0 && n.start < 16.0).count(), 8);
        // and the kit underneath is only kicks
        let kit = &sk.parts.iter().find(|p| p.name == "drums").unwrap().notes;
        assert!(kit.iter().all(|n| n.pitch == KICK));
        let mut s = Session::new(parse_request("jungle"), 0);
        assert_eq!(revise(&mut s, "swap the break for the funky break"), vec!["break → funky break"]);
        assert_eq!(s.sounds.get("break").map(|x| x.as_str()), Some("samples:funky break"));
        assert!(!sketch(&parse_request("house")).parts.iter().any(|p| p.name == "break"));
        assert!(sketch(&parse_request("house with chopped breaks")).parts.iter().any(|p| p.name == "break"));
    }

    #[test]
    fn a_club_bass_gets_a_sub_and_a_club_beat_swings_its_16ths() {
        let mut spec = crate::studio::compose("a speed garage beat, no samples", false, &crate::sky::now(), &[]).spec;
        let r = spec.roll.as_mut().unwrap();
        (r.swing, r.wabi) = (0.06, false);
        r.sounds.insert("bass".into(), "sounds:Reese Classic".into());
        let s = finished(&Session::new(spec.clone(), 0));
        let at = |p: &str| s.parts.iter().find(|x| x.name == p).map(|x| x.notes.clone()).unwrap_or_default();
        let (bass, sub) = (at("bass"), at("sub"));
        assert!(!sub.is_empty() && sub.iter().all(|n| (28..40).contains(&n.pitch) && bass.iter().any(|b| b.pitch % 12 == n.pitch % 12 && (b.start - n.start).abs() < 0.01)));
        assert!(sub.windows(2).all(|w| w[0].start + w[0].dur <= w[1].start + 0.2), "one note at a time");
        // the offbeat stays on its place, the 16ths between are late
        assert_eq!((crate::theory::late(&spec, 0.5), crate::theory::late(&spec, 1.0)), (0.0, 0.0));
        assert_eq!((crate::theory::late(&spec, 0.25), crate::theory::late(&spec, 2.75)), (0.06, 0.06));
        spec.roll.as_mut().unwrap().sounds.insert("bass".into(), "sounds:Basic Sub Sine".into());
        assert!(!finished(&Session::new(spec, 0)).parts.iter().any(|p| p.name == "sub"), "a sub needs no sub");
    }

    #[test]
    fn the_drop_is_where_the_sub_comes_in() {
        for seed in 0..12 {
            let mut spec = crate::studio::compose("make a speed garage song", true, &crate::sky::now(), &[]).spec;
            spec.seed = seed;
            let r = spec.roll.as_mut().unwrap();
            (r.wabi, r.bass) = (false, crate::bass::REESE);
            r.sounds.insert("bass".into(), "sounds:Reese Classic".into());
            let sess = Session::new(spec.clone(), 0);
            let plan = song_plan(&spec);
            for (i, sec) in plan.iter().enumerate() {
                let s = finished(&section_session(&sess, &plan, i, i));
                let has = |p: &str| s.parts.iter().any(|x| x.name == p && !x.notes.is_empty());
                assert_eq!(has("sub"), has("bass") && ["drop", "chorus", "solo"].contains(&sec.kind.as_str()), "{}", sec.kind);
            }
        }
    }

    #[test]
    fn short_sounds_are_not_taken_for_loud_ones() {
        assert_eq!(rings(Style::House, "lead", 0.84), 0.0);
        assert!(rings(Style::Synthwave, "lead", 0.84) > 4.0);
        assert!(rings(Style::House, "chords", 0.05) < -3.0 && rings(Style::House, "chords", 0.9) == 0.0);
        assert!(is_our_fx("Trem Ghost Pump") && !fx(Style::House, "chords").contains(&"Trem Ghost Pump"));
    }

    #[test]
    fn sidechain_follows_the_style() {
        // dance styles pump bass and pads; trap ducks the 808 hard and fast; ambient never ducks
        let h = duck(Style::House, "bass", 0).unwrap();
        // about 10 dB under a loud kick: it breathes, it doesn't vanish
        let dip = |d: &Duck| -d.threshold_db * (1.0 - 1.0 / d.ratio);
        assert!((8.0..15.0).contains(&dip(&h)) && h.release_beats > 0.35);
        for st in Style::ALL {
            for p in PARTS {
                assert!(duck(st, p, 0).is_none_or(|d| dip(&d) < 19.0), "{st:?} {p}");
            }
        }
        assert!(duck(Style::House, "chords", 0).is_some());
        let t = duck(Style::Trap, "bass", 0).unwrap();
        assert!(t.ratio >= 5.0 && t.release_beats <= 0.3);
        assert!(duck(Style::Ambient, "chords", 0).is_none() && duck(Style::Ambient, "chords", 2).is_none());
        assert!(duck(Style::House, "drums", 3).is_none());
        // more pump: deeper and harder; off: nothing
        let more = duck(Style::House, "bass", 2).unwrap();
        assert!(more.ratio > h.ratio && more.threshold_db < h.threshold_db);
        assert!(duck(Style::House, "bass", PUMP_OFF).is_none());
        // a style with no lead ducking gets none even when asked
        assert!(duck(Style::Pop, "lead", 2).is_none());
    }

    #[test]
    fn plain_words_change_the_pump() {
        let mut s = Session::new(parse_request("house"), 0);
        assert_eq!(revise(&mut s, "more pump"), vec!["more sidechain pump"]);
        assert_eq!(s.pump, 1);
        revise(&mut s, "sidechain it harder");
        assert_eq!(s.pump, 2);
        revise(&mut s, "less pump");
        assert_eq!(s.pump, 1);
        revise(&mut s, "no sidechain");
        assert_eq!(s.pump, PUMP_OFF);
        revise(&mut s, "pump the bass");
        assert_eq!(s.pump, 0);
    }

    #[test]
    fn plain_words_ask_for_a_beat() {
        assert!(wants_sketch("make a lofi hiphop beat in ableton"));
        assert!(wants_sketch("produce a dark techno track at 130 bpm"));
        assert!(wants_sketch("give me a jungle loop"));
        assert!(!wants_sketch("make it darker"));
        assert!(!wants_sketch("listen to this track and make a jam in ableton"));
        assert!(!wants_sketch("what note is this"));
        assert!(!wants_sketch("/sketch lofi"));
    }

    #[test]
    fn the_sky_makes_each_take_different() {
        let base = parse_request("make a lofi song in a minor");
        let mut a = base.clone();
        let mut b = base.clone();
        let say = sky_spin(&mut a, &crate::sky::at(9_480.25));
        sky_spin(&mut b, &crate::sky::at(9_480.25 + 1.0 / 86_400.0)); // one second later
        assert_ne!(a.seed, b.seed, "a second later, a different piece");
        assert_ne!(sketch(&a).parts[0].notes, sketch(&b).parts[0].notes);
        // the same instant, the same piece (so a take can be made again)
        let mut c = base.clone();
        sky_spin(&mut c, &crate::sky::at(9_480.25));
        assert_eq!(a.seed, c.seed);
        assert!(say.starts_with("sky seed: Moon "), "{say}");
        // key, tempo and style still come from the words
        assert_eq!((a.root, a.minor, a.style), (base.root, base.minor, base.style));
    }

    #[test]
    fn a_song_finds_room_and_each_section_has_its_own_chords() {
        assert_eq!(pick_run(&[1, 3, 4, 5, 6, 7, 8, 12], 6), vec![3, 4, 5, 6, 7, 8]);
        assert_eq!(pick_run(&[1, 3, 5, 7, 9, 11], 6), vec![1, 3, 5, 7, 9, 11]);
        assert!(is_song_scene("3 drop · 16 bars") && !is_song_scene("Verse") && !is_song_scene("drop · 16 bars"));
        let spec = parse_request("make a lofi song in a minor");
        let chords = |kind: &str| sketch(&section_spec(&spec, kind).0).chords[..4].to_vec();
        assert_ne!(chords("verse"), chords("chorus"), "the chorus has its own chords");
        assert_ne!(chords("verse"), chords("breakdown"));
        assert_eq!(chords("chorus")[0].trim_end_matches('7').trim_end_matches("maj"), "F", "VI first: {:?}", chords("chorus"));
        assert!(chords("outro")[3].starts_with("Am"), "the outro comes home: {:?}", chords("outro"));
    }

    #[test]
    fn a_session_song_fires_each_scene_two_beats_early() {
        let order = [(4, 32.0), (5, 64.0), (6, 32.0)];
        assert_eq!(song_cue(&order, 0.0), Some(0));
        assert_eq!(song_cue(&order, 29.9), Some(0));
        assert_eq!(song_cue(&order, 30.0), Some(1), "two beats before bar 9");
        assert_eq!(song_cue(&order, 93.9), Some(1));
        assert_eq!(song_cue(&order, 94.0), Some(2));
        assert_eq!(song_cue(&order, 126.0), None, "and stops at the end");
    }

    #[test]
    fn songs_have_a_shape() {
        let jungle = parse_request("jungle, 8 bars");
        let form = song_form(&jungle);
        assert_eq!(form.iter().map(|x| x.0).collect::<Vec<_>>(), ["intro", "verse", "drop", "breakdown", "drop", "outro"]);
        assert_eq!(form.iter().map(|x| x.1).sum::<usize>(), 9);
        assert_eq!(song_form(&parse_request("lofi, 4 bars")).iter().map(|x| x.1).sum::<usize>(), 18);
        let (drop, out) = section_spec(&jungle, "drop");
        assert!(drop.lead && drop.energy > jungle.energy && out.is_empty());
        let (bd, out) = section_spec(&jungle, "breakdown");
        assert!(out.contains(&"drums") && out.contains(&"break") && bd.energy == -2);
        // the breakdown keeps something to play
        let sk = sketch(&bd);
        assert!(sk.parts.iter().any(|p| !out.contains(&p.name) && !p.notes.is_empty()));
    }

    #[test]
    fn effects_and_styles_in_plain_words() {
        let mut s = Session::new(parse_request("jungle"), 0);
        assert_eq!(revise(&mut s, "no effects on the bass"), vec!["no effects on the bass"]);
        assert!(s.nofx.contains("bass") && !s.muted.contains("bass"));
        assert_eq!(revise(&mut s, "bring back the effects"), vec!["effects back"]);
        assert!(s.nofx.is_empty());
        assert_eq!(revise(&mut s, "industrial"), vec!["style → industrial (122 BPM)"]);
        assert!(!s.spec.breaks);
        // "pad" alone is a sound, not ambient
        assert_eq!(revise(&mut s, "swap the chords for a pad"), vec!["chords → Warm Analog Pad"]);
        assert_eq!(s.spec.style, Style::Industrial);
        for st in Style::ALL {
            for p in ["drums", "bass", "chords", "lead", "break"] {
                assert!(fx(st, p).len() <= 2);
            }
        }
        assert!(is_our_fx("Drum Buss Gritty") && !is_our_fx("Reverb"));
    }

    #[test]
    fn transitions_build_into_the_drop() {
        let spec = parse_request("jungle, 8 bars");
        let (bars, parts) = transition(&spec, "verse", "drop");
        assert_eq!(bars, 2);
        let drums = &parts.iter().find(|p| p.name == "drums").unwrap().notes;
        let snares: Vec<&Note> = drums.iter().filter(|n| n.pitch == SNARE).collect();
        // 8 eighths, 12 sixteenths, 8 thirty-seconds, getting louder
        assert_eq!(snares.len(), 28);
        assert!(snares.last().unwrap().vel > snares[0].vel + 30);
        let lead = &parts.iter().find(|p| p.name == "lead").unwrap().notes;
        assert!(lead.windows(2).all(|w| w[1].pitch > w[0].pitch));
        // every lead note is in F minor
        assert!(lead.iter().all(|n| spec.style.scale(true).contains(&((n.pitch + 12 - 5) % 12))));
        // out of a breakdown the last beat is silent
        let (_, parts) = transition(&spec, "breakdown", "drop");
        assert!(parts.iter().all(|p| p.notes.iter().all(|n| n.start < 7.0)));
        // into an outro: a one-bar tom fill, drums only
        let (bars, parts) = transition(&spec, "drop", "outro");
        assert_eq!((bars, parts.len()), (1, 1));
        assert!(parts[0].notes.iter().any(|n| n.pitch == TOM - 2));
        // sections open on a crash, except the intro and the breakdown
        let (drop, _) = section_spec(&spec, "drop");
        assert!(sketch(&drop).parts[0].notes.iter().any(|n| n.pitch == CRASH && n.start == 0.0));
        let (intro, _) = section_spec(&spec, "intro");
        assert!(!sketch(&intro).parts[0].notes.iter().any(|n| n.pitch == CRASH && n.start == 0.0));
    }

    #[test]
    fn club_music_has_a_bass_that_sits_and_a_hook_that_repeats() {
        for seed in 0..40u64 {
            let mut spec = crate::studio::compose("make a jungle song", true, &crate::sky::now(), &[]).spec;
            (spec.seed, spec.bars, spec.lead) = (spec.seed ^ seed, 8, true);
            spec.roll.as_mut().unwrap().wabi = false;
            let sk = sketch(&spec);
            let of = |p: &str| &sk.parts.iter().find(|x| x.name == p).unwrap().notes;
            // the longest-sounding note of the bass is the key note, by far
            let all: f32 = of("bass").iter().map(|n| n.dur).sum();
            let home: f32 = of("bass").iter().filter(|n| n.pitch % 12 == spec.root).map(|n| n.dur).sum();
            assert!(home / all > 0.5, "{home} of {all}");
            // the hook: no wide leaps, not a stream of notes, and it comes back
            let lead = of("lead");
            assert!(!lead.is_empty() && lead.len() <= 28, "{}", lead.len());
            let same = |w: &[Note]| (w[0].start + 0.05) as usize / 4 == (w[1].start + 0.05) as usize / 4;
            assert!(lead.windows(2).all(|w| w[0].pitch.abs_diff(w[1].pitch) <= if same(w) { 7 } else { 12 }), "{:?}", lead.iter().map(|n| (n.start, n.pitch)).collect::<Vec<_>>());
            let bar = |b: f32| lead.iter().filter(|n| (b * 4.0 - 0.05..b * 4.0 + 3.95).contains(&n.start)).map(|n| n.pitch % 12).collect::<Vec<_>>();
            assert_eq!(bar(0.0).len(), bar(2.0).len());
        }
    }

    #[test]
    fn a_song_leaves_room() {
        for seed in 0..30u64 {
            for words in ["make a jungle song", "make a house song", "make a pop song"] {
                let mut spec = crate::studio::compose(words, true, &crate::sky::now(), &[]).spec;
                spec.seed ^= seed;
                let sess = Session::new(spec.clone(), 0);
                let plan = song_plan(&spec);
                for i in 0..plan.len() {
                    let s = finished(&section_session(&sess, &plan, i, i));
                    let of = |p: &str| s.parts.iter().find(|x| x.name == p).map(|x| x.notes.clone()).unwrap_or_default();
                    // (the last two bars belong to the fill)
                    let end = s.spec.bars as f32 * 4.0 - 8.0;
                    let bars = |p: &str| of(p).iter().filter(|n| n.start < end).map(|n| (n.start + 0.05) as usize / 4).collect::<std::collections::BTreeSet<_>>();
                    if s.spec.bars >= 8 && plan[i].push < 2 {
                        assert!(bars("lead").is_disjoint(&bars("sample")), "{words}: {}", plan[i].kind);
                    }
                }
            }
        }
        let n = |pitch, start| Note { pitch, start, dur: 1.0, vel: 90 };
        // Bbm7 low down: the root goes to the bass, the low F goes up
        let c = off_the_bass(&[n(53, 0.0), n(56, 0.0), n(58, 0.0), n(61, 0.0)]);
        assert_eq!(c.iter().map(|x| x.pitch).collect::<Vec<_>>(), [65, 68, 61]);
    }

    #[test]
    fn reverbs_leave_the_sound_itself() {
        assert_eq!(blend("Drums Room", "drums"), Some(0.12));
        assert_eq!(blend("Dark Hall", "chords"), Some(0.3));
        assert!(blend("Slap Back", "sample").is_some());
        // these are meant to be all the way in
        assert!(["Drums Overdriven", "Mix Gel", "Tape Flutter", "Channel EQ", "Warm Ensemble"].iter().all(|x| blend(x, "drums").is_none()));
    }
}
