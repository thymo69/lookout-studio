//! Listen to a track and recreate it in Ableton Live. NoiseNerd (the same author's audio-to-
//! project engine) does the listening: tempo and beat grid with swing, kick / snare / hat hits,
//! the bass line, the melody with up to four notes at once, and the key. Lookout turns that into
//! Live clips: drums, bass, chords (the melody's lower voices) and lead (its top voice), each as
//! long as the song, so the song's own structure (intro, drops, breaks) comes along for free.
//! Sounds come from the producer's tables for a style (given, or guessed from tempo and key).

use crate::osc::{Arg, Daw};
use crate::producer::{self, Note, Style};
use noisenerd::analysis::{self, bass, key, melody, DrumTranscription, TempoEstimate};
use noisenerd::audio::AudioClip;

/// What was heard, as notes in beats from the first bar.
#[derive(Debug, Clone)]
pub struct Heard {
    pub name: String,
    pub secs: f32,
    pub bpm: f32,
    pub tempo_confidence: f32,
    pub swing: Option<f32>,
    pub root: u8,
    pub minor: bool,
    pub key_name: String,
    pub bars: usize,
    /// part name → notes ("drums", "bass", "chords", "lead")
    pub parts: Vec<(&'static str, Vec<Note>)>,
    /// a chord name per bar, from the bass and melody together
    pub chords: Vec<String>,
    /// heard on separated parts (Demucs) rather than the full mix
    pub isolated: bool,
}

/// Where 16th step `step` falls, in beats: whole beats plus the swung position inside the beat.
fn beat_of(step: usize, pos: &[f32; 4]) -> f32 {
    (step / 4) as f32 + pos[step % 4]
}

/// Notes from NoiseNerd's grids. Melody notes are split per onset: the highest note that starts
/// at a step is the lead, the rest are chords.
pub fn notes_from(d: &DrumTranscription, bass: &bass::BassGrid, mel: &melody::MelodyGrid) -> Vec<(&'static str, Vec<Note>)> {
    use noisenerd::analysis::drums::LANES;
    let pos = d.beat_positions;
    let bars = d.bars();
    let mut drums = Vec::new();
    for (step, cell) in d.bar_range(0, bars).cells.iter().enumerate() {
        for (lane, v) in LANES.iter().zip(cell) {
            if let Some(v) = v {
                drums.push(Note { pitch: lane.gm_note(), start: beat_of(step, &pos), dur: 0.125, vel: (*v).clamp(1, 127) });
            }
        }
    }
    let len_beats = |step: usize, len: usize| (beat_of(step + len.max(1), &pos) - beat_of(step, &pos)).max(0.1);
    let bass_notes: Vec<Note> = bass.notes.iter().map(|n| Note { pitch: n.midi, start: beat_of(n.step, &pos), dur: len_beats(n.step, n.len) * 0.95, vel: n.velocity.clamp(1, 127) }).collect();
    let mut lead = Vec::new();
    let mut chords = Vec::new();
    let mut by_step: std::collections::BTreeMap<usize, Vec<&melody::MelodyGridNote>> = Default::default();
    for n in &mel.notes {
        by_step.entry(n.step).or_default().push(n);
    }
    for (step, mut ns) in by_step {
        ns.sort_by_key(|n| std::cmp::Reverse(n.midi));
        for (i, n) in ns.iter().enumerate() {
            let note = Note { pitch: n.midi, start: beat_of(step, &pos), dur: len_beats(step, n.len) * 0.95, vel: n.velocity.clamp(1, 127) };
            if i == 0 { lead.push(note) } else { chords.push(note) }
        }
    }
    vec![("drums", drums), ("bass", bass_notes), ("chords", chords), ("lead", lead)]
}

/// Tidy what the transcriber hands over:
/// - bass notes that leaked into chords or lead (low, and the bass plays that pitch class then) go;
/// - a lead note that drops well below its neighbours onto a chord tone was a chord tone showing
///   through a rest in the lead: it moves to chords;
/// - a held chord tone that was heard as several pieces in a bar is joined into one note.
pub fn tidy(parts: &mut [(&'static str, Vec<Note>)]) {
    let get = |parts: &[(&'static str, Vec<Note>)], n: &str| parts.iter().position(|p| p.0 == n);
    let (Some(bi), Some(ci), Some(li)) = (get(parts, "bass"), get(parts, "chords"), get(parts, "lead")) else { return };
    let bass = parts[bi].1.clone();
    let bass_at = |n: &Note| bass.iter().any(|b| b.pitch % 12 == n.pitch % 12 && b.start <= n.start + 0.13 && b.start + b.dur >= n.start - 0.13);
    for i in [ci, li] {
        parts[i].1.retain(|n| !(n.pitch < 52 && bass_at(n)));
    }
    // chord pitch classes per bar
    let bar_pcs = |chords: &[Note], bar: usize| -> Vec<u8> { chords.iter().filter(|c| (c.start / 4.0) as usize == bar).map(|c| c.pitch % 12).collect() };
    let lead = parts[li].1.clone();
    let mut moved = Vec::new();
    let mut keep = Vec::new();
    for (k, n) in lead.iter().enumerate() {
        let mut nb: Vec<u8> = lead[k.saturating_sub(3)..(k + 4).min(lead.len())].iter().enumerate().filter(|(j, _)| *j + k.saturating_sub(3) != k).map(|(_, x)| x.pitch).collect();
        nb.sort();
        let med = nb.get(nb.len() / 2).copied().unwrap_or(n.pitch);
        if nb.len() >= 3 && n.pitch + 7 < med && bar_pcs(&parts[ci].1, (n.start / 4.0) as usize).contains(&(n.pitch % 12)) {
            moved.push(n.clone());
        } else {
            keep.push(n.clone());
        }
    }
    // a lead note far off the tune around it (harmonics, bleed) goes
    let k2 = keep.clone();
    keep.retain(|n| {
        let i = k2.iter().position(|x| std::ptr::eq(x, n) || (x.start == n.start && x.pitch == n.pitch)).unwrap_or(0);
        let mut nb: Vec<u8> = k2[i.saturating_sub(6)..(i + 7).min(k2.len())].iter().map(|x| x.pitch).collect();
        nb.sort();
        let med = nb[nb.len() / 2] as i32;
        nb.len() < 5 || (n.pitch as i32 - med).abs() <= 14
    });
    parts[li].1 = keep;
    parts[ci].1.extend(moved);
    // join pieces of one held chord tone inside a bar
    let c = &mut parts[ci].1;
    c.sort_by(|a, b| a.pitch.cmp(&b.pitch).then(a.start.partial_cmp(&b.start).unwrap()));
    let mut out: Vec<Note> = Vec::new();
    for n in c.drain(..) {
        if let Some(p) = out.last_mut() {
            if p.pitch == n.pitch && (p.start / 4.0).floor() == (n.start / 4.0).floor() && n.start <= p.start + p.dur + 0.3 {
                p.dur = (n.start + n.dur - p.start).max(p.dur);
                continue;
            }
        }
        out.push(n);
    }
    out.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap().then(a.pitch.cmp(&b.pitch)));
    *c = out;
}

/// Is pitch class `pc` in the key? Minor allows the raised 7th (the major V chord).
pub fn in_key(pc: u8, root: u8, minor: bool) -> bool {
    let i = (pc + 12 - root % 12) % 12;
    if minor { [0, 2, 3, 5, 7, 8, 10, 11].contains(&i) } else { [0, 2, 4, 5, 7, 9, 11].contains(&i) }
}

/// One bar's chord: a major or minor triad, and the bass note when it isn't the root.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarChord {
    pub root: u8,
    pub minor: bool,
    pub bass: Option<u8>,
}

impl BarChord {
    pub fn tones(&self) -> [u8; 3] {
        [self.root, (self.root + if self.minor { 3 } else { 4 }) % 12, (self.root + 7) % 12]
    }
    pub fn name(&self) -> String {
        let t = self.tones();
        let mut notes = vec![60 + t[0], 60 + t[0] + if self.minor { 3 } else { 4 }, 67 + t[0]];
        if let Some(b) = self.bass {
            notes.insert(0, 36 + b);
        }
        crate::chords::name_chord(&notes).unwrap_or_else(|| "·".into())
    }
}

/// The chord of each bar, from every bass and melody note weighted by how long it sounds there.
/// With the song's key known, a chord that leaves the key needs clearly stronger evidence: in a
/// D major song a C natural heard faintly over an A chord doesn't turn it into A minor, while a
/// real C major chord (with the bass on C) still reads as C.
const KEY_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const MAJOR_PROFILE: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR_PROFILE: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

/// How well each of the 24 keys explains the notes heard, highest first: (tonic, minor, score).
/// Two kinds of evidence: the notes' pitch classes against the Krumhansl key profiles (bass
/// counted more, most of all on the downbeat), and what the bar chords do in that key. Bars on
/// the home chord count most, then the V chord (a major V in a minor key is its giveaway: the
/// raised 7th), then IV/iv; a chord with notes from outside the key counts against it.
/// The key the audio suggested (`hint`) gets a small nudge.
pub fn key_scores(parts: &[(&'static str, Vec<Note>)], bars: usize, hint: Option<(u8, bool)>) -> Vec<(u8, bool, f32)> {
    let mut hist = [0.0f32; 12];
    for (name, notes) in parts.iter().filter(|p| p.0 != "drums") {
        for n in notes {
            let w = match *name {
                "bass" => 1.5 + if (n.start % 4.0) < 0.15 { 1.0 } else { 0.0 },
                "lead" => 0.7,
                _ => 1.0,
            };
            hist[(n.pitch % 12) as usize] += n.dur.min(4.0) * w;
        }
    }
    let triads = bar_triads(parts, bars, None);
    let heard = triads.iter().flatten().count().max(1) as f32;
    let corr = |prof: &[f32; 12], tonic: usize| -> f32 {
        let x: Vec<f32> = (0..12).map(|pc| hist[pc]).collect();
        let y: Vec<f32> = (0..12).map(|pc| prof[(pc + 12 - tonic) % 12]).collect();
        let (mx, my) = (x.iter().sum::<f32>() / 12.0, y.iter().sum::<f32>() / 12.0);
        let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
        for i in 0..12 {
            sxy += (x[i] - mx) * (y[i] - my);
            sxx += (x[i] - mx).powi(2);
            syy += (y[i] - my).powi(2);
        }
        if sxx <= 0.0 { 0.0 } else { sxy / (sxx * syy).sqrt() }
    };
    let mut out = Vec::with_capacity(24);
    for tonic in 0..12u8 {
        for minor in [false, true] {
            let mut func = 0.0;
            for c in triads.iter().flatten() {
                let deg = (c.root + 12 - tonic) % 12;
                if deg == 0 && c.minor == minor {
                    func += 0.6; // the home chord
                } else if deg == 7 && !c.minor {
                    func += 0.3; // V
                } else if deg == 5 && c.minor == minor {
                    func += 0.1; // iv / IV
                }
                // harmonic minor: the major V is in the key
                let inside = c.tones().iter().all(|t| in_key(*t, tonic, minor) || (minor && deg == 7 && !c.minor));
                if !inside {
                    func -= 0.5;
                }
            }
            let mut score = corr(if minor { &MINOR_PROFILE } else { &MAJOR_PROFILE }, tonic as usize) + func / heard;
            if hint == Some((tonic, minor)) {
                score += 0.08;
            }
            out.push((tonic, minor, score));
        }
    }
    out.sort_by(|a, b| b.2.total_cmp(&a.2));
    out
}

/// The song's key from what was heard (see `key_scores`), named like "A minor".
pub fn key_from_parts(parts: &[(&'static str, Vec<Note>)], bars: usize, hint: Option<(u8, bool)>) -> (u8, bool, String) {
    let s = key_scores(parts, bars, hint);
    match s.first() {
        Some(&(t, m, _)) if parts.iter().any(|p| p.0 != "drums" && !p.1.is_empty()) => (t, m, format!("{} {}", KEY_NAMES[t as usize], if m { "minor" } else { "major" })),
        _ => match hint {
            Some((t, m)) => (t, m, format!("{} {}", KEY_NAMES[t as usize % 12], if m { "minor" } else { "major" })),
            None => (0, true, "unclear".into()),
        },
    }
}

pub fn bar_triads(parts: &[(&'static str, Vec<Note>)], bars: usize, key: Option<(u8, bool)>) -> Vec<Option<BarChord>> {
    (0..bars)
        .map(|bar| {
            let (a, b) = (bar as f32 * 4.0, bar as f32 * 4.0 + 4.0);
            let mut w = [0.0f32; 12];
            let mut low: Option<(u8, f32)> = None;
            for (name, notes) in parts.iter().filter(|p| p.0 != "drums") {
                for n in notes {
                    let o = (n.start + n.dur).min(b) - n.start.max(a);
                    if o > 0.0 {
                        let k = if *name == "bass" { 1.5 } else { 1.0 };
                        w[(n.pitch % 12) as usize] += o * k;
                        if *name == "bass" && low.is_none_or(|l| o > l.1) {
                            low = Some((n.pitch, o));
                        }
                    }
                }
            }
            if w.iter().all(|x| *x <= 0.0) {
                return None;
            }
            let total: f32 = w.iter().sum();
            let bass_pc = low.map(|l| (l.0 % 12) as usize);
            let mut best = (f32::MIN, 0usize, false);
            for r in 0..12 {
                for minor in [false, true] {
                    let third = (r + if minor { 3 } else { 4 }) % 12;
                    let fifth = (r + 7) % 12;
                    let mut fit = w[r] + w[third] + 0.8 * w[fifth] - 0.5 * (0..12).filter(|i| ![r, third, fifth].contains(i)).map(|i| w[i]).sum::<f32>() / 3.0;
                    if bass_pc == Some(r) {
                        fit += 0.25 * total;
                    }
                    if let Some((k, km)) = key {
                        // each tone outside the key costs a share of the bar's notes
                        fit -= [r, third, fifth].iter().filter(|t| !in_key(**t as u8, k, km)).count() as f32 * 0.12 * total;
                    }
                    if fit > best.0 {
                        best = (fit, r, minor);
                    }
                }
            }
            let c = BarChord { root: best.1 as u8, minor: best.2, bass: None };
            let t = c.tones();
            let bass = bass_pc.map(|b| b as u8).filter(|b| *b != t[0] && t[1..].contains(b)); // inversion: bass on the 3rd or 5th
            Some(BarChord { bass, ..c })
        })
        .collect()
}

/// Chord names per bar (· where nothing plays).
pub fn bar_chords(parts: &[(&'static str, Vec<Note>)], bars: usize, key: Option<(u8, bool)>) -> Vec<String> {
    bar_triads(parts, bars, key).iter().map(|c| c.map(|c| c.name()).unwrap_or_else(|| "·".into())).collect()
}

/// Chord-part notes outside both the key and their bar's chord were misheard (bleed, a sung
/// note, a harmonic): move each to the nearest tone of the bar's chord. Notes in the key stay,
/// so 7ths and sus notes survive.
pub fn snap_chords(parts: &mut [(&'static str, Vec<Note>)], triads: &[Option<BarChord>], key: (u8, bool)) -> usize {
    let Some(ci) = parts.iter().position(|p| p.0 == "chords") else { return 0 };
    let mut moved = 0;
    for n in parts[ci].1.iter_mut() {
        let Some(Some(c)) = triads.get((n.start / 4.0) as usize) else { continue };
        let pc = n.pitch % 12;
        let t = c.tones();
        if t.contains(&pc) || in_key(pc, key.0, key.1) {
            continue;
        }
        let d = |x: u8| { let up = (x + 12 - pc) % 12; if up <= 6 { up as i32 } else { up as i32 - 12 } };
        let step = t.iter().map(|x| d(*x)).min_by_key(|v| (v.abs(), *v > 0)).unwrap();
        n.pitch = (n.pitch as i32 + step).clamp(0, 127) as u8;
        moved += 1;
    }
    // a chord hit with no third (power chords, or the third lost in the mix) is ambiguous
    // between major and minor: give it the third of its bar's chord, close to the notes heard
    let c = &mut parts[ci].1;
    c.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap().then(a.pitch.cmp(&b.pitch)));
    let mut add = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let j = (i..c.len()).find(|j| (c[*j].start - c[i].start).abs() > 0.05).unwrap_or(c.len());
        let g = &c[i..j];
        if let Some(Some(ch)) = triads.get((g[0].start / 4.0) as usize) {
            let third = ch.tones()[1];
            if g.len() >= 2 && in_key(third, key.0, key.1) && !g.iter().any(|n| n.pitch % 12 == third) {
                let centre = g.iter().map(|n| n.pitch as i32).sum::<i32>() / g.len() as i32;
                let p = (0..11).map(|o| o * 12 + third as i32).min_by_key(|p| (p - centre).abs()).unwrap();
                let lead = g.iter().max_by_key(|n| n.vel).unwrap();
                add.push(Note { pitch: p.clamp(48, 84) as u8, start: lead.start, dur: g.iter().map(|n| n.dur).fold(0.0, f32::max), vel: (lead.vel as f32 * 0.85) as u8 });
            }
        }
        i = j;
    }
    // mostly single notes (a sparse or lost chord part): hold each bar's chord under them, so the
    // harmony the bass and melody imply is actually heard
    let mut groups = 0;
    let mut multi = 0;
    let mut i = 0;
    while i < c.len() {
        let j = (i..c.len()).find(|j| (c[*j].start - c[i].start).abs() > 0.05).unwrap_or(c.len());
        groups += 1;
        if j - i >= 2 {
            multi += 1;
        }
        i = j;
    }
    if groups > 0 && multi * 10 < groups * 3 {
        for (bar, ch) in triads.iter().enumerate() {
            let Some(ch) = ch else { continue };
            let t = ch.tones();
            let root = 48 + t[0] as i32 + if t[0] < 5 { 12 } else { 0 }; // C3..E4
            let mut pad = vec![root, root + 7];
            if in_key(t[1], key.0, key.1) {
                pad.push(root + if ch.minor { 3 } else { 4 });
            }
            for p in pad {
                add.push(Note { pitch: p as u8, start: bar as f32 * 4.0, dur: 3.9, vel: 62 });
            }
        }
    }
    c.extend(add);
    c.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap().then(a.pitch.cmp(&b.pitch)));
    c.dedup_by(|a, b| a.pitch == b.pitch && (a.start - b.start).abs() < 0.01);
    moved
}

/// A style for the sounds when none is asked for: from tempo and key.
#[cfg(test)]
pub fn guess_style(bpm: f32, minor: bool) -> Style {
    guess_style_heard(bpm, minor, true)
}

/// The style for what was heard.
pub fn guess_for(h: &Heard) -> Style {
    let four = h.parts.iter().find(|p| p.0 == "drums").is_some_and(|p| four_on_the_floor(&p.1, h.bars));
    guess_style_heard(h.bpm, h.minor, four)
}

/// Kick on every beat in most bars?
pub fn four_on_the_floor(drums: &[Note], bars: usize) -> bool {
    let full = (0..bars).filter(|b| (0..4).all(|q| drums.iter().any(|n| (n.pitch == 36 || n.pitch == 35) && (n.start - (*b * 4 + q) as f32).abs() < 0.13))).count();
    bars > 0 && full * 10 >= bars * 6
}

/// The style from tempo, key and whether the kick runs four to the floor (dance music) or not.
pub fn guess_style_heard(bpm: f32, minor: bool, four: bool) -> Style {
    if !four && (95.0..155.0).contains(&bpm) {
        return if minor { Style::Darkwave } else { Style::Pop };
    }
    match bpm {
        b if b >= 155.0 => Style::Jungle,
        b if b >= 135.0 => if minor { Style::DarkTechno } else { Style::Trap },
        b if b >= 115.0 => if minor { Style::DarkTechno } else { Style::House },
        b if b >= 100.0 => Style::Pop,
        b if b >= 80.0 => Style::HipHop,
        // slow: beats if there's a backbeat's worth of tempo, else washes
        b if b >= 66.0 => Style::HipHop,
        _ => Style::Ambient,
    }
}

/// Where a plain-words request wants to listen.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// what the PC is playing, for this many seconds
    Playing(f32),
    File(String),
}

/// How long a rebuild listens when the words don't say (seconds; the tray's "Rebuild length").
static REBUILD_SECS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(45);
pub const LENGTHS: [u32; 6] = [15, 30, 45, 60, 90, 120];
pub fn default_secs() -> f32 {
    REBUILD_SECS.load(std::sync::atomic::Ordering::Relaxed) as f32
}
pub fn set_default_secs(s: u32) {
    REBUILD_SECS.store(s.clamp(8, 600), std::sync::atomic::Ordering::Relaxed);
}

/// "as an 8 bar loop", "4 bars", "a 16-bar loop": how long the loop should be, in bars.
pub fn loop_bars_in(q: &str) -> Option<usize> {
    let l = q.to_lowercase().replace('-', " ");
    let words: Vec<&str> = l.split_whitespace().collect();
    let num = |w: &str| -> Option<usize> {
        w.parse().ok().or(match w {
            "one" | "a" => Some(1),
            "two" => Some(2),
            "four" => Some(4),
            "eight" => Some(8),
            "sixteen" => Some(16),
            _ => None,
        })
    };
    words.windows(2).find_map(|p| if p[1].starts_with("bar") { num(p[0]) } else { None }).filter(|n| (1..=64).contains(n))
}

/// A plain-words request to listen to a track and rebuild it in Live: "listen to this track and
/// make a jam in ableton", "recreate this song as industrial", "remake C:\music\song.mp3".
/// Returns where to listen and the style asked for, if any.
pub fn intent(q: &str) -> Option<(Source, Option<Style>)> {
    let l = q.to_lowercase();
    if l.starts_with('/') {
        return None;
    }
    let has = |w: &[&str]| w.iter().any(|x| l.contains(x));
    let rebuild = has(&["recreate", "re-create", "remake", "rebuild", "copy this", "copy the"]);
    let hear = has(&["listen", "hear "]) && has(&["track", "song", "this", "playing", "music", "tune"]);
    let make = has(&["ableton", " live", "jam", "make", "build", "project", "session"]);
    let jam_of = l.contains("jam") && has(&["ableton", "from this", "of this", "track", "song", "playing"]);
    if !(rebuild || (hear && make) || jam_of) {
        return None;
    }
    // a file path: from a drive letter to an audio extension (paths can have spaces)
    let file = ["mp3", "wav", "flac", "ogg"].iter().find_map(|ext| {
        let end = l.find(&format!(".{ext}"))? + ext.len() + 1;
        let start = l[..end].rfind(":\\").or_else(|| l[..end].rfind(":/"))?.checked_sub(1)?;
        Some(q[start..end].trim_matches('"').to_string())
    });
    // seconds: "for 90 seconds", "2 minutes", "60s"
    let words: Vec<&str> = l.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).collect();
    let mut secs = None;
    for (i, w) in words.iter().enumerate() {
        // "a minute", "half a minute", "two minutes"
        if w.starts_with("min") && i > 0 {
            let before = words[i - 1];
            let n = match before { "a" | "one" => Some(1.0), "two" => Some(2.0), "three" => Some(3.0), _ => None };
            if let Some(n) = n {
                secs = Some(if i > 1 && words[i - 2] == "half" { 30.0 } else { n * 60.0 });
                continue;
            }
        }
        let (num, unit) = match w.find(|c: char| !c.is_ascii_digit() && c != '.') {
            Some(k) if k > 0 => (&w[..k], &w[k..]),
            None => (*w, words.get(i + 1).copied().unwrap_or("")),
            _ => continue,
        };
        if let Ok(n) = num.parse::<f32>() {
            if unit.starts_with("min") {
                secs = Some(n * 60.0);
            } else if unit.starts_with('s') {
                secs = Some(n);
            }
        }
    }
    let style = words.iter().filter(|w| !w.contains('\\') && !w.contains('/')).find_map(|w| Style::parse(w.trim_matches(|c: char| !c.is_alphanumeric())));
    let src = match file {
        Some(f) => Source::File(f),
        None => Source::Playing(secs.unwrap_or_else(default_secs).clamp(8.0, 600.0)),
    };
    Some((src, style))
}

/// Listen and rebuild, telling `say` how it's going. Stops Live's playback first, so a
/// recording hears the song and not Live.
pub fn run(src: Source, style: Option<Style>, say: &dyn Fn(String)) -> anyhow::Result<String> {
    run_loop(src, style, None, say)
}

/// As `run`, with the loop length asked for (bars), if any.
pub fn run_loop(src: Source, style: Option<Style>, loop_bars: Option<usize>, say: &dyn Fn(String)) -> anyhow::Result<String> {
    // Live has to be there before we spend a minute listening
    match Daw::connect().and_then(|d| d.query("/live/application/get/version", &[]).map(|_| ())) {
        Ok(()) => {}
        Err(e) => anyhow::bail!("open Ableton Live first (with the AbletonOSC control surface on), then try again ({e})"),
    }
    let clip = match &src {
        Source::Playing(secs) => {
            if let Ok(d) = Daw::connect() {
                let _ = d.send("/live/song/stop_all_clips", &[]);
                let _ = d.send("/live/song/stop_playing", &[]);
            }
            let device = std::env::var("LOOKOUT_DAW_OUT").unwrap_or_else(|_| "default".into());
            say(format!("listening to what's playing for {secs:.0} s: play the song now, from where you want it to start"));
            record(&device, *secs)?
        }
        Source::File(f) => {
            say(format!("reading {f}"));
            noisenerd::audio::load_file(std::path::Path::new(f))?
        }
    };
    if clip.samples.iter().fold(0f32, |m, v| m.max(v.abs())) < 1e-4 {
        anyhow::bail!("heard only silence: is the song playing through the default output (Windows sound settings)?");
    }
    let stems = demucs_model().is_some() && std::env::var("LOOKOUT_NO_STEMS").is_err();
    say(if stems {
        format!("heard {:.0} s; picking out drums, bass and melody (about {:.0} s)", clip.duration(), clip.duration() * 0.6 + 5.0)
    } else {
        format!("heard {:.0} s; finding the beat, bass and melody", clip.duration())
    });
    let h = listen(&clip)?;
    let st = style.unwrap_or_else(|| guess_for(&h));
    let h = seamless(&h, loop_bars);
    say(format!("{:.0} BPM, {}: {} {}-bar loop, building it in Ableton with {} sounds", h.bpm, h.key_name, if h.bars == 8 || h.bars == 11 || h.bars == 18 { "an" } else { "a" }, h.bars, st.name()));
    build(&h, st, true)
}

/// Which bars of `h` make the best loop: `bars` long if asked, else the length (1, 2, 4, 8 or 16
/// bars) and start whose notes the following bars repeat most closely, so the clip's end runs back
/// into its start as the song itself would. Ties go to the longer loop.
pub fn best_loop(h: &Heard, bars: Option<usize>) -> (usize, usize, f32) {
    let total = h.bars.max(1);
    // each part's notes in a window as (part, pitch, sixteenth): drums by drum, the rest by pitch
    // class (an octave slip is still the same part of the tune)
    let cells = |pi: usize, from: usize, len: usize| -> Vec<(u8, i32)> {
        let (a, b) = (from as f32 * 4.0, (from + len) as f32 * 4.0);
        let (part, notes) = &h.parts[pi];
        let mut v: Vec<(u8, i32)> = notes
            .iter()
            .filter(|n| n.start >= a - 0.12 && n.start < b - 0.12)
            .map(|n| (if *part == "drums" { n.pitch } else { n.pitch % 12 }, ((n.start - a) * 4.0).round() as i32))
            .collect();
        v.sort();
        v.dedup();
        v
    };
    // how alike two windows are, part by part, forgiving a sixteenth either way (a listening
    // error, a push). The drums count half: a beat that repeats every bar makes any length look
    // like a loop, so the bass, chords and tune have to agree.
    let alike = |x: usize, y: usize, len: usize| -> Option<f32> {
        let (mut sum, mut weight) = (0.0, 0.0);
        for pi in 0..h.parts.len() {
            let (p, q) = (cells(pi, x, len), cells(pi, y, len));
            if p.len() + q.len() < 2 {
                continue;
            }
            let hit = |a: &Vec<(u8, i32)>, b: &Vec<(u8, i32)>| a.iter().filter(|c| (-1..=1).any(|d| b.binary_search(&(c.0, c.1 + d)).is_ok())).count();
            let w = if h.parts[pi].0 == "drums" { 0.5 } else { 1.0 };
            sum += w * (hit(&p, &q) + hit(&q, &p)) as f32 / (p.len() + q.len()) as f32;
            weight += w;
        }
        if weight > 0.0 { Some(sum / weight) } else { None }
    };
    // the last bar is usually cut off where the recording stopped (a cut-off first bar just has
    // fewer notes, which scores it down on its own)
    let (lo, hi) = if total >= 6 { (0, total - 1) } else { (0, total) };
    let lens: Vec<usize> = match bars {
        Some(b) => vec![b.clamp(1, total)],
        None => [16usize, 8, 4, 2, 1].into_iter().filter(|&l| l <= hi - lo).collect(),
    };
    let lens = if lens.is_empty() { vec![total] } else { lens };
    let mut all = Vec::new();
    for &len in &lens {
        let (lo, hi) = if len <= hi - lo { (lo, hi) } else { (0, total) };
        for from in lo..=(hi - len) {
            // how well it repeats: against every other whole turn of it in what was heard
            let mut sum = 0.0;
            let mut n = 0;
            let mut k = from % len;
            while k + len <= hi {
                if k != from && k >= lo {
                    if let Some(a) = alike(from, k, len) {
                        sum += a;
                        n += 1;
                    }
                }
                k += len;
            }
            // too short a recording to hear it twice: compare what there is of the next turn
            // (at least half of it), else what came before it
            if n == 0 {
                let after = hi.saturating_sub(from + len);
                let before = from.saturating_sub(lo);
                let m = after.max(before).min(len);
                if m * 2 >= len {
                    let other = if after >= before { from + len } else { from - m };
                    let start = if after >= before { from } else { from + len - m };
                    if let Some(a) = alike(start, other, m) {
                        sum += a - 0.05; // a little less sure than a whole second turn
                        n = 1;
                    }
                }
            }
            let s = if n > 0 { sum / n as f32 } else { 0.3 };
            // songs think in 4- and 8-bar phrases; a 1- or 2-bar loop has to be clearly right
            let prior = match len { 1 => -0.15, 2 => -0.07, 4 => 0.0, 8 => 0.03, _ => 0.0 };
            all.push((from, len, s + prior));
        }
    }
    let top = all.iter().map(|x| x.2).fold(f32::MIN, f32::max);
    let len = all.iter().find(|x| x.2 >= top - 1e-4).map(|x| x.1).unwrap_or(lens[0]);
    if std::env::var("LOOKOUT_LOOP_DEBUG").is_ok() {
        for l in &lens {
            let b = all.iter().filter(|x| x.1 == *l).map(|x| x.2).fold(f32::MIN, f32::max);
            eprintln!("loop {l} bars: best {b:.2}");
        }
    }
    // every turn of a repeating groove repeats as well as the others: start at the earliest one
    // that's about as good, which is where the phrase first comes in (after an intro)
    // and of those, one that starts on the home chord (the key's tonic), as most phrases do
    let tonic = h.key_name.split_whitespace().next().unwrap_or("").to_string();
    let home = |from: usize| {
        h.chords.get(from).is_some_and(|c| c.starts_with(&tonic) && !c[tonic.len()..].starts_with(['#', 'b', '♯', '♭']))
    };
    // (starting on the home chord is worth a little similarity: up to 0.08)
    let near: Vec<&(usize, usize, f32)> = all.iter().filter(|x| x.1 == len && x.2 >= top - 0.03).collect();
    // the first bar of the home chord, not the second of a pair
    let arrives = |from: usize| home(from) && (from == 0 || !home(from - 1));
    let mut homes: Vec<&(usize, usize, f32)> = all.iter().filter(|x| x.1 == len && x.2 >= top - 0.08 && arrives(x.0)).collect();
    if homes.is_empty() {
        homes = all.iter().filter(|x| x.1 == len && x.2 >= top - 0.08 && home(x.0)).collect();
    }
    // an arrival we heard the bar before is surer than one at the very start of the recording
    **homes.iter().min_by_key(|x| (x.0 == 0, x.0)).or(near.iter().min_by_key(|x| x.0)).unwrap_or(&&(0, len, top))
}

/// Cut `h` down to one seamless loop (see `best_loop`): notes moved to start at 0, a hit played a
/// hair early for the downbeat after the loop wraps round to its start, notes still ringing at the
/// loop's start come in held, and nothing runs past the end.
pub fn seamless(h: &Heard, bars: Option<usize>) -> Heard {
    let (from, len, _) = best_loop(h, bars);
    let (a, b) = (from as f32 * 4.0, (from + len) as f32 * 4.0);
    let span = b - a;
    let early = 0.12;
    let mut out = h.clone();
    for (part, notes) in out.parts.iter_mut() {
        let mut v = Vec::new();
        for n in notes.iter() {
            let mut start = n.start - a;
            if start >= span - early && start < span + early {
                start = 0.0; // the next downbeat, a little early: it's this loop's first beat
            } else if start < 0.0 && start >= -early {
                start = 0.0;
            } else if start < 0.0 {
                // held over from before the loop (a pad, a long bass note): comes in held
                let left = n.start + n.dur - a;
                if *part != "drums" && left >= 0.5 {
                    v.push(Note { pitch: n.pitch, start: 0.0, dur: left.min(span), vel: n.vel });
                }
                continue;
            } else if start >= span {
                continue;
            }
            let dur = n.dur.min(span - start - 0.01).max(0.05);
            v.push(Note { pitch: n.pitch, start, dur, vel: n.vel });
        }
        v.sort_by(|x, y| x.start.total_cmp(&y.start).then(x.pitch.cmp(&y.pitch)));
        v.dedup_by(|x, y| x.pitch == y.pitch && (x.start - y.start).abs() < 0.05);
        *notes = v;
    }
    out.chords = h.chords.iter().skip(from).take(len).cloned().collect();
    out.bars = len;
    out.secs = span * 60.0 / h.bpm.max(1.0);
    out.name = format!("{} (bars {}–{})", h.name, from + 1, from + len);
    // a loop turns round on itself, so it can start anywhere in it: start where the home chord
    // arrives (a recording too short to hold the loop from there still gets it right)
    let tonic = h.key_name.split_whitespace().next().unwrap_or("").to_string();
    let home = |c: &String| c.starts_with(&tonic) && !c[tonic.len()..].starts_with(['#', 'b', '♯', '♭']) && !tonic.is_empty();
    let n = out.chords.len();
    let arrives = |j: usize| home(&out.chords[j]) && !home(&out.chords[(j + n - 1) % n]);
    if n > 1 && !arrives(0) {
        if let Some(j) = (1..n).find(|&j| arrives(j)) {
            let shift = j as f32 * 4.0;
            for (part, notes) in out.parts.iter_mut() {
                let mut v = Vec::new();
                for x in notes.iter() {
                    let end = x.start + x.dur;
                    let start = (x.start - shift).rem_euclid(span);
                    if x.start < shift && end > shift + 0.05 {
                        // rings across the new start: its tail opens the loop, its head closes it
                        if *part != "drums" {
                            v.push(Note { start: 0.0, dur: end - shift, ..*x });
                        }
                        v.push(Note { start, dur: (shift - x.start - 0.01).max(0.05), ..*x });
                    } else {
                        v.push(Note { start, dur: x.dur.min(span - start - 0.01).max(0.05), ..*x });
                    }
                }
                v.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
                *notes = v;
            }
            out.chords.rotate_left(j);
            out.name = format!("{} (bars {}–{}, from bar {})", h.name, from + 1, from + len, from + j + 1);
        }
    }
    out
}

/// Two groups in some values (log scale, 2-means): (threshold, how far apart the group centres are).
fn split(vals: &[f32]) -> (f32, f32) {
    // near-silent values would pull a group of their own: floor them at a twentieth of the median
    let mut sorted = vals.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let floor = (sorted.get(sorted.len() / 2).copied().unwrap_or(0.0) * 0.05).max(1e-9);
    let l: Vec<f32> = vals.iter().map(|v| v.max(floor).ln()).collect();
    let (mut lo, mut hi) = (l.iter().cloned().fold(f32::MAX, f32::min), l.iter().cloned().fold(f32::MIN, f32::max));
    for _ in 0..20 {
        let mid = (lo + hi) / 2.0;
        let (a, b): (Vec<f32>, Vec<f32>) = l.iter().partition(|v| **v < mid);
        if a.is_empty() || b.is_empty() {
            break;
        }
        lo = a.iter().sum::<f32>() / a.len() as f32;
        hi = b.iter().sum::<f32>() / b.len() as f32;
    }
    (((lo + hi) / 2.0).exp(), (hi - lo).exp())
}

/// Check NoiseNerd's drum hits against the band energies on the beat grid, which is cleaner on a
/// full mix: hats where the top band clearly jumps; snares only where the noise stands out over
/// the hats; on a bass-note onset a kick needs much more low end than a bass note alone gives.
fn refine_drums(drums: Vec<Note>, f: &analysis::drums::BandFeatures, t: &TempoEstimate, d: &DrumTranscription, bass: &[Note]) -> Vec<Note> {
    let steps = d.total_steps.max(16);
    let flux_at = |step: usize| {
        let time = t.first_beat + (d.bar00_beat as f32 + (step / 4) as f32 + d.beat_positions[step % 4]) * t.beat_period;
        let fr = ((time - f.time_offset) * f.frame_rate).round() as isize;
        let mut mx = [0f32; 4];
        for k in (fr - 2).max(0)..=fr + 2 {
            if let Some(v) = f.flux.get(k as usize) {
                for b in 0..4 {
                    mx[b] = mx[b].max(v[b]);
                }
            }
        }
        mx
    };
    let fl: Vec<[f32; 4]> = (0..steps).map(flux_at).collect();
    let at = |n: &Note| -> usize { ((n.start * 4.0).round() as usize).min(steps - 1) };
    let vel = |v: f32, top: f32| (40.0 + 87.0 * (v / top.max(1e-9)).sqrt().min(1.0)) as u8;
    let (kick, snare, hat) = (|p: u8| p == 35 || p == 36, |p: u8| (37..=40).contains(&p), |p: u8| p == 42 || p == 44);
    let mut out: Vec<Note> = Vec::new();

    // hats: a clean on/off split in the top band replaces the closed hats
    let hv: Vec<f32> = fl.iter().map(|x| x[3]).collect();
    let (hth, hsep) = split(&hv);
    let mut hat_steps: Vec<usize> = (0..steps).filter(|s| hv[*s] > hth).collect();
    // a faint bleed between real hats isn't a hat: well under the usual hat level
    let mut hs: Vec<f32> = hat_steps.iter().map(|s| hv[*s]).collect();
    hs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let hat_med = hs.get(hs.len() / 2).copied().unwrap_or(0.0);
    hat_steps.retain(|s| hv[*s] > 0.25 * hat_med);
    let grid_hats = hsep >= 4.0 && hat_steps.len() * 10 >= steps;
    if grid_hats {
        let top = hat_steps.iter().map(|s| hv[*s]).fold(0.0, f32::max);
        for s in &hat_steps {
            out.push(Note { pitch: 42, start: beat_of(*s, &d.beat_positions), dur: 0.125, vel: vel(hv[*s], top) });
        }
    }
    // snares: noise and top band together, well over the plain hat steps
    let sn = |s: usize| fl[s][2] + fl[s][3];
    let mut base: Vec<f32> = if grid_hats { hat_steps.iter().map(|s| sn(*s)).collect() } else { (0..steps).map(sn).collect() };
    base.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let sn_med = base.get(base.len() / 2).copied().unwrap_or(0.0);
    // kicks: bass onsets set how much low end a bass note alone brings
    let bass_on: std::collections::HashSet<usize> = bass.iter().map(at).collect();
    let mut bk: Vec<f32> = bass_on.iter().filter(|s| **s < steps).map(|s| fl[*s][0]).collect();
    bk.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let b_med = bk.get(bk.len() / 2).copied();
    let kick_top = fl.iter().map(|x| x[0]).fold(0.0, f32::max);
    // snares: where the snare-body band splits cleanly into two groups, only the strong one is a snare
    let snare_steps: Vec<usize> = drums.iter().filter(|n| snare(n.pitch)).map(at).collect();
    let body: Vec<f32> = snare_steps.iter().map(|s| fl[*s][1]).collect();
    let (bth, bsep) = if body.len() >= 4 { split(&body) } else { (0.0, 1.0) };
    let body_ok = |s: usize| bsep < 1.8 || fl[s][1] >= bth;
    if std::env::var("RECREATE_DEBUG").is_ok() {
        let mut b2 = body.clone();
        b2.sort_by(|a, b| a.partial_cmp(b).unwrap());
        eprintln!("snare body: {} candidates, split at {:.0} (groups {bsep:.2}× apart); deciles {:?}; sn_med {:.0}", body.len(), bth * 1e3, (0..10).map(|i| (b2[i * b2.len() / 10] * 1e3) as i32).collect::<Vec<_>>(), sn_med * 1e3);
        eprintln!("steps 128..160 snare cand: {:?}", snare_steps.iter().filter(|s| (128..160).contains(*s)).map(|s| (*s, (fl[*s][1]*1e3) as i32, (sn(*s)*1e3) as i32)).collect::<Vec<_>>());
    }
    let real_snare: std::collections::HashSet<usize> = snare_steps.iter().copied().filter(|s| body_ok(*s) && sn(*s) >= 1.6 * sn_med).collect();
    // a kick on a snare step needs real low end, against the kicks that stand alone
    let mut lone: Vec<f32> = drums.iter().filter(|n| kick(n.pitch)).map(at).filter(|s| !real_snare.contains(s)).map(|s| fl[s][0]).collect();
    lone.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let lone_med = if lone.len() >= 4 { Some(lone[lone.len() / 2]) } else { None };
    for n in drums {
        let s = at(&n);
        if hat(n.pitch) && grid_hats {
            continue;
        }
        if snare(n.pitch) && !real_snare.contains(&s) {
            continue;
        }
        if kick(n.pitch) {
            if real_snare.contains(&s) && lone_med.is_some_and(|m| fl[s][0] < 0.6 * m) {
                continue;
            }
            if let Some(m) = b_med {
                let need = if bass_on.contains(&s) { 1.6 * m } else { 0.5 * m };
                if fl[s][0] < need {
                    continue;
                }
            }
            out.push(Note { vel: vel(fl[s][0], kick_top), ..n });
            continue;
        }
        out.push(n);
    }
    // the low end alone can show a kick NoiseNerd missed (no bass note there)
    if let Some(m) = b_med {
        for s in 0..steps {
            if !bass_on.contains(&s) && fl[s][0] > 0.8 * m && !out.iter().any(|n| kick(n.pitch) && at(n) == s) {
                out.push(Note { pitch: 36, start: beat_of(s, &d.beat_positions), dur: 0.125, vel: vel(fl[s][0], kick_top) });
            }
        }
    }
    out.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap().then(a.pitch.cmp(&b.pitch)));
    out.dedup_by(|a, b| a.pitch == b.pitch && (a.start - b.start).abs() < 0.01);
    out
}

/// Where the HTDemucs model is: NOISENERD_MODEL, NoiseNerd's own places, or a NoiseNerd checkout
/// next to this one.
pub fn demucs_model() -> Option<std::path::PathBuf> {
    std::env::var("NOISENERD_MODEL")
        .ok()
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(noisenerd::separate::find_model)
        .or_else(|| {
            let exe = std::env::current_exe().ok()?;
            exe.ancestors().map(|d| d.join("noisenerd").join("models").join("htdemucs.onnx")).find(|p| p.is_file()).or_else(|| {
                exe.ancestors().map(|d| d.join("..").join("noisenerd").join("models").join("htdemucs.onnx")).find(|p| p.is_file())
            })
        })
}

/// Split the song into drums, bass, other and vocals (HTDemucs), when the model is here.
pub fn separate(clip: &AudioClip) -> Option<noisenerd::separate::Stems> {
    let m = demucs_model()?;
    let sep = noisenerd::separate::Separator::load(&m).ok()?;
    sep.separate(clip, &noisenerd::separate::Progress::default()).ok()
}

/// Listen to a clip (whole song or a recording) with NoiseNerd: on separated parts when the
/// Demucs model is here (much cleaner: bass stops showing as kicks, keys as hats), else the mix.
pub fn listen(clip: &AudioClip) -> anyhow::Result<Heard> {
    let stems = if std::env::var("LOOKOUT_NO_STEMS").is_ok() { None } else { separate(clip) };
    listen_with(clip, stems.as_ref())
}

pub fn listen_with(clip: &AudioClip, stems: Option<&noisenerd::separate::Stems>) -> anyhow::Result<Heard> {
    let drum_clip = stems.and_then(|s| s.mono_clip("drums", "drums"));
    let dclip = drum_clip.as_ref().unwrap_or(clip);
    let a = analysis::analyze(dclip);
    let (Some(t), Some(d)) = (a.tempo.as_ref(), a.drums.as_ref()) else {
        anyhow::bail!("couldn't find a beat in {} ({:.0} s): try a longer stretch with drums", clip.name, clip.duration());
    };
    let line = match stems.and_then(|s| s.mono_clip("bass", "bass")) {
        Some(b) => bass::track(&b, true),
        None => bass::track(clip, false),
    };
    let harmony = stems.and_then(|s| s.mono_mix(&["other", "vocals"], &clip.name));
    let k = key::estimate_key(harmony.as_ref().unwrap_or(clip), Some(&line));
    let bass_grid = line.to_grid(t, d);
    let mel = match stems {
        Some(s) => melody::transcribe_stems(s, &clip.name)?,
        None => melody::transcribe(clip, false)?.without_bass(&line),
    };
    let mel_grid = mel.to_grid(t, d);
    let mut h = heard_from(clip, t, a.swing.as_ref().map(|s| s.percent()), d, &bass_grid, &mel_grid, k.as_ref().map(|k| (k.key.tonic, k.key.minor, k.name())));
    let f = analysis::drums::band_features(&dclip.samples, dclip.sample_rate);
    // on the drum part alone the low end is all kick: no bass to tell apart
    let bass_notes = if stems.is_some() { vec![] } else { h.parts[1].1.clone() };
    h.isolated = stems.is_some();
    h.parts[0].1 = refine_drums(std::mem::take(&mut h.parts[0].1), &f, t, d, &bass_notes);
    Ok(h)
}

fn heard_from(clip: &AudioClip, t: &TempoEstimate, swing: Option<f32>, d: &DrumTranscription, b: &bass::BassGrid, m: &melody::MelodyGrid, k: Option<(u8, bool, String)>) -> Heard {
    let mut parts = notes_from(d, b, m);
    tidy(&mut parts);
    let bars = d.bars().max(1);
    let (root, minor, key_name) = key_from_parts(&parts, bars, k.as_ref().map(|k| (k.0 % 12, k.1)));
    Heard {
        name: clip.name.clone(),
        secs: clip.duration(),
        bpm: t.bpm,
        tempo_confidence: t.confidence,
        swing,
        root: root % 12,
        minor,
        key_name,
        bars,
        chords: {
            let key = (root % 12, minor);
            let triads = bar_triads(&parts, bars, Some(key));
            snap_chords(&mut parts, &triads, key);
            bar_chords(&parts, bars, Some(key))
        },
        isolated: false,
        parts,
    }
}

/// Record what an output plays (`loopback:` name, or "default") or an input, for `secs`.
pub fn record(device: &str, secs: f32) -> anyhow::Result<AudioClip> {
    let want = device.trim_start_matches("loopback:").to_lowercase();
    let loop_wanted = device.starts_with("loopback:") || device == "default";
    let choices = noisenerd::audio::list_inputs();
    let pick = choices
        .iter()
        .find(|c| {
            let l = c.label.to_lowercase();
            let is_loop = l.contains("loopback");
            is_loop == loop_wanted && (want == "default" && l.contains("default") || want != "default" && l.contains(&want))
        })
        .ok_or_else(|| anyhow::anyhow!("no audio source matching \"{device}\" (try loopback:NAME for what an output plays)"))?;
    let rec = noisenerd::audio::LiveRecorder::start(pick)?;
    std::thread::sleep(std::time::Duration::from_secs_f32(secs.clamp(10.0, 600.0)));
    let mut clip = rec.stop();
    clip.name = format!("recording from {}", pick.label);
    // keep a copy to listen to again (LOOKOUT_RECORD_SAVE=path.wav)
    if let Ok(path) = std::env::var("LOOKOUT_RECORD_SAVE") {
        let spec = hound::WavSpec { channels: 1, sample_rate: clip.sample_rate, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
        if let Ok(mut w) = hound::WavWriter::create(&path, spec) {
            for v in &clip.samples {
                let _ = w.write_sample(*v);
            }
            let _ = w.finalize();
        }
    }
    Ok(clip)
}

/// Pitch classes of a heard chord name, for the summary ("Am", "F/C").
fn summary_chords(c: &[String]) -> String {
    // collapse repeats: "Am ×4 – F ×2"
    let mut out: Vec<(String, usize)> = Vec::new();
    for x in c.iter().take(32) {
        match out.last_mut() {
            Some((y, n)) if y == x => *n += 1,
            _ => out.push((x.clone(), 1)),
        }
    }
    out.iter().map(|(x, n)| if *n > 1 { format!("{x} ×{n}") } else { x.clone() }).collect::<Vec<_>>().join(" – ")
}

/// What was heard, in words (for a dry run).
pub fn describe(h: &Heard, style: Style) -> String {
    let mut out = vec![format!(
        "{}: {:.0} s, {:.1} BPM (confidence {:.0}%){}, {}, {} bars; sounds would be {}",
        h.name,
        h.secs,
        h.bpm,
        h.tempo_confidence * 100.0,
        h.swing.filter(|s| (*s - 50.0).abs() > 3.0).map(|s| format!(", swing {s:.0}%")).unwrap_or_default(),
        h.key_name,
        h.bars,
        style.name()
    )];
    out.push(format!("  chords: {}", summary_chords(&h.chords)));
    for (p, n) in &h.parts {
        out.push(format!("  {p}: {} notes", n.len()));
    }
    out.join("\n")
}

/// Put what was heard into Live: tempo, key, one song-long clip per part in a scene of its own,
/// the same clips on the arrangement timeline from bar 1, sounds for `style`.
pub fn build(h: &Heard, style: Style, play: bool) -> anyhow::Result<String> {
    let d = Daw::connect()?;
    d.query("/live/application/get/version", &[])?;
    d.send("/live/song/set/tempo", &[Arg::Float(h.bpm)])?;
    d.send("/live/song/set/root_note", &[Arg::Int(h.root as i32)])?;
    d.send("/live/song/set/scale_name", &[Arg::Str(if h.minor { "Minor".into() } else { "Major".into() })])?;
    let beats = h.bars as f32 * 4.0;
    // a fresh scene after everything there
    let slot = d.query("/live/song/get/num_scenes", &[])?.first().and_then(|a| a.as_i32()).unwrap_or(0).max(0) as usize;
    let mut report = vec![format!(
        "recreated {}: {:.0} s, {:.1} BPM (confidence {:.0}%){}, {}, {} bars, scene {}",
        h.name,
        h.secs,
        h.bpm,
        h.tempo_confidence * 100.0,
        h.swing.filter(|s| (*s - 50.0).abs() > 3.0).map(|s| format!(", swing {s:.0}%")).unwrap_or_default(),
        h.key_name,
        h.bars,
        slot + 1
    )];
    report.push(format!("  chords: {}{}", summary_chords(&h.chords), if h.chords.len() > 32 { " …" } else { "" }));
    report.push(if h.isolated { "  heard on separated parts (Demucs)".into() } else { "  heard on the full mix (no Demucs model found: drums and chords are rougher)".into() });
    let mut placed = Vec::new();
    for (part, notes) in &h.parts {
        if notes.is_empty() {
            report.push(format!("  {part}: nothing heard"));
            continue;
        }
        let name = format!("Lookout {part}");
        let (track, _) = producer::ensure_track(&d, &name)?;
        let mut devs = producer::devices(&d, track);
        let (cat, names) = producer::sounds(style, part);
        let inst: Vec<&String> = devs.iter().filter(|x| !producer::is_our_fx(x)).collect();
        if inst.is_empty() || !names.iter().any(|n| n.eq_ignore_ascii_case(inst[0])) {
            for n in names.iter() {
                if producer::swap_sound(&d, track, &format!("{cat}:{n}")).is_ok() {
                    break;
                }
            }
            let _ = producer::set_fx(&d, track, producer::fx(style, part));
            let _ = producer::apply_sidechain(&d, track, style, part, h.bpm, 0);
            devs = producer::devices(&d, track);
        }
        producer::write_clip(&d, track, slot, beats, &format!("{} {part}", h.name), notes)?;
        let base = producer::base_mix(style, part);
        let _ = d.send("/live/track/set/volume", &[Arg::Int(track as i32), Arg::Float(base[0])]);
        let _ = d.send("/live/track/set/mute", &[Arg::Int(track as i32), Arg::Int(0)]);
        let range = notes.iter().map(|n| n.pitch).fold((127u8, 0u8), |r, p| (r.0.min(p), r.1.max(p)));
        report.push(format!(
            "  {part}: {} notes{} → {}",
            notes.len(),
            if *part == "drums" { String::new() } else { format!(", {}–{}", crate::live::note_name(range.0), crate::live::note_name(range.1)) },
            devs.join(", ")
        ));
        placed.push(track);
    }
    // the timeline: the Lookout tracks get the recreation from bar 1
    for t in &placed {
        let _ = d.query("/live/arrangement/clear", &[Arg::Int(*t as i32)]);
        let _ = d.query("/live/arrangement/place", &[Arg::Int(*t as i32), Arg::Int(slot as i32), Arg::Float(0.0)]);
    }
    // a part with nothing heard shouldn't keep playing an older clip
    for part in ["drums", "bass", "chords", "lead", "break"] {
        if h.parts.iter().any(|p| p.0 == part && !p.1.is_empty()) {
            continue;
        }
        if let Ok(Some(t)) = producer::find_track(&d, &format!("Lookout {part}")) {
            let _ = d.query("/live/arrangement/clear", &[Arg::Int(t as i32)]);
        }
    }
    let gone = producer::take_removed();
    if !gone.is_empty() {
        report.push(format!("  removed empty tracks to stay within Live's track limit: {}", gone.join(", ")));
    }
    report.push(format!("  sounds: {} (say \"make it industrial\"-style words to /recreate for others)", style.name()));
    if play {
        d.send("/live/scene/fire", &[Arg::Int(slot as i32)])?;
        report.push(format!("  playing scene {} (the same is on the arrangement from bar 1)", slot + 1));
    }
    Ok(report.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_comes_from_what_the_chords_do() {
        // Am Am F F G G E E (the E major is A minor's V): not C major, not E minor
        let n = |pitch: u8, start: f32, dur: f32| Note { pitch, start, dur, vel: 100 };
        let prog: [(u8, [u8; 3]); 8] = [(45, [57, 60, 64]), (45, [57, 60, 64]), (41, [53, 57, 60]), (41, [53, 57, 60]), (43, [55, 59, 62]), (43, [55, 59, 62]), (40, [56, 59, 64]), (40, [56, 59, 64])];
        let (mut bass, mut chords) = (Vec::new(), Vec::new());
        for (bar, (b, tri)) in prog.iter().enumerate() {
            let at = bar as f32 * 4.0;
            bass.push(n(*b, at, 2.0));
            bass.push(n(*b, at + 2.0, 2.0));
            for p in tri {
                chords.push(n(*p, at, 4.0));
            }
        }
        let parts = vec![("drums", vec![]), ("bass", bass), ("chords", chords), ("lead", vec![])];
        // even when the audio leans to the relative major
        let (t, m, name) = key_from_parts(&parts, 8, Some((0, false)));
        assert_eq!((t, m), (9, true), "heard {name}");
        // and a plain C major I-IV-V-I stays C major
        let prog = [(48u8, [60u8, 64, 67]), (41, [53, 57, 60]), (43, [55, 59, 62]), (48, [60, 64, 67])];
        let (mut bass, mut chords) = (Vec::new(), Vec::new());
        for (bar, (b, tri)) in prog.iter().enumerate() {
            bass.push(n(*b, bar as f32 * 4.0, 4.0));
            for p in tri {
                chords.push(n(*p, bar as f32 * 4.0, 4.0));
            }
        }
        let parts = vec![("bass", bass), ("chords", chords)];
        assert_eq!(key_from_parts(&parts, 4, Some((9, true))).2, "C major");
    }

    #[test]
    fn a_rebuild_is_one_seamless_loop() {
        // 2 bars of a sparse intro, then a 4-bar groove repeated 3 times (14 bars, as heard)
        let n = |pitch: u8, start: f32, dur: f32| Note { pitch, start, dur, vel: 100 };
        let mut drums = vec![n(36, 0.0, 0.25), n(38, 6.0, 0.25)];
        let mut bass = Vec::new();
        let roots = [45u8, 41, 48, 43];
        for rep in 0..3 {
            for bar in 0..4 {
                let b = (2 + rep * 4 + bar) as f32 * 4.0;
                for q in 0..4 {
                    // the kick on the first downbeat is played a hair early
                    let at = if bar == 0 && q == 0 && rep > 0 { b - 0.05 } else { b + q as f32 };
                    drums.push(n(36, at, 0.25));
                }
                drums.push(n(38, b + 1.0, 0.25));
                drums.push(n(38, b + 3.0, 0.25));
                // the bass holds two beats past the bar on the last bar: it must not overrun
                bass.push(n(roots[bar], b, if bar == 3 { 6.0 } else { 4.0 }));
            }
        }
        let h = Heard {
            name: "song".into(), secs: 30.0, bpm: 112.0, tempo_confidence: 0.9, swing: None,
            root: 9, minor: true, key_name: "A minor".into(), bars: 14,
            parts: vec![("drums", drums), ("bass", bass)],
            chords: (0..14).map(|i| format!("c{i}")).collect(), isolated: false,
        };
        let l = seamless(&h, None);
        assert_eq!(l.bars, 4, "the groove is 4 bars: {}", l.name);
        let (from, _, _) = best_loop(&h, None);
        assert_eq!((from - 2) % 4, 0, "it starts on the groove's first bar, not mid-phrase ({})", l.name);
        let span = 16.0;
        for (part, notes) in &l.parts {
            assert!(notes.iter().all(|n| n.start >= 0.0 && n.start + n.dur <= span + 1e-3), "{part} runs past the loop");
        }
        let drums = &l.parts[0].1;
        assert!(drums.iter().any(|x| x.pitch == 36 && x.start == 0.0), "the loop starts on the kick");
        assert_eq!(drums.iter().filter(|x| x.pitch == 36).count(), 16, "one kick per beat, the early one wrapped, none doubled");
        assert_eq!(l.chords.len(), 4);
        // asked for 8 bars: 8 it is
        assert_eq!(seamless(&h, Some(8)).bars, 8);
        // the home chord arrives mid-loop: the loop is turned to start there, notes and all
        let mut h2 = h.clone();
        h2.key_name = "F major".into();
        // the groove's bass is A F C G from bar 3: name its chords to match
        h2.chords = (0..14).map(|i| ["Am", "F", "C", "G"][(i + 2) % 4].to_string()).collect();
        let r = seamless(&h2, Some(4));
        assert_eq!(r.chords.first().map(|c| c.as_str()), Some("F"), "{:?}", r.chords);
        let bass = &r.parts[1].1;
        assert!(bass.iter().all(|x| x.start >= 0.0 && x.start + x.dur <= 16.0 + 1e-3));
        assert_eq!(bass.first().map(|x| x.pitch), Some(41), "the bass bar that belongs to the home chord comes first");
        // the whole heard stretch is one loop, and F only arrives in its third bar: turn it
        let mut h3 = h2.clone();
        h3.bars = 4;
        h3.parts = vec![("drums", vec![]), ("bass", (0..4).map(|b| n([45u8, 43, 41, 40][b], b as f32 * 4.0, 4.0)).collect())];
        h3.chords = ["Am", "G", "F", "E"].iter().map(|c| c.to_string()).collect();
        let r = seamless(&h3, Some(4));
        assert_eq!(r.chords, ["F", "E", "Am", "G"]);
        assert_eq!(r.parts[1].1.iter().map(|x| (x.pitch, x.start)).collect::<Vec<_>>(), [(41, 0.0), (40, 4.0), (45, 8.0), (43, 12.0)]);
    }

    #[test]
    fn loop_and_listening_lengths_from_words() {
        assert_eq!(loop_bars_in("rebuild this as an 8 bar loop"), Some(8));
        assert_eq!(loop_bars_in("make a four-bar loop of this"), Some(4));
        assert_eq!(loop_bars_in("rebuild this"), None);
        let secs = |q: &str| match intent(q) { Some((Source::Playing(s), _)) => s, _ => -1.0 };
        assert_eq!(secs("listen for 20 seconds and rebuild this"), 20.0);
        assert_eq!(secs("listen for half a minute and rebuild this"), 30.0);
        assert_eq!(secs("rebuild what's playing for two minutes"), 120.0);
        assert_eq!(secs("rebuild this"), default_secs());
    }

    #[test]
    fn swung_steps_land_late() {
        let straight = [0.0, 0.25, 0.5, 0.75];
        let swung = [0.0, 0.3, 0.5, 0.8];
        assert_eq!(beat_of(5, &straight), 1.25);
        assert!((beat_of(5, &swung) - 1.3).abs() < 1e-6);
        assert_eq!(beat_of(16, &swung), 4.0);
    }

    #[test]
    fn chords_per_bar_from_bass_and_melody() {
        let n = |pitch: u8, start: f32, dur: f32| Note { pitch, start, dur, vel: 100 };
        let parts = vec![
            ("drums", vec![n(36, 0.0, 0.1)]),
            ("bass", vec![n(45, 0.0, 4.0), n(41, 4.0, 4.0)]),
            ("chords", vec![n(60, 0.0, 4.0), n(64, 0.0, 4.0), n(60, 4.0, 4.0), n(65, 4.0, 4.0)]),
            ("lead", vec![n(76, 0.0, 2.0), n(69, 4.0, 4.0)]),
        ];
        assert_eq!(bar_chords(&parts, 2, None), vec!["Am", "F"]);
        assert_eq!(bar_chords(&parts, 2, Some((9, true))), vec!["Am", "F"]);
    }

    #[test]
    fn the_key_keeps_a_major_chord_major() {
        let n = |pitch: u8, start: f32, dur: f32| Note { pitch, start, dur, vel: 100 };
        // D major song, an A bar: A in the bass, E and a faint C# held, a stray C natural sung over it
        let mut parts = vec![
            ("drums", vec![]),
            ("bass", vec![n(45, 0.0, 4.0), n(36, 4.0, 4.0)]),
            ("chords", vec![n(64, 0.0, 4.0), n(61, 0.0, 1.0), n(60, 1.0, 1.5), n(67, 4.0, 4.0), n(64, 4.0, 4.0), n(60, 4.0, 4.0)]),
            ("lead", vec![n(69, 0.0, 2.0)]),
        ];
        assert_eq!(bar_chords(&parts, 2, None)[0], "Am");
        let key = (2, false);
        let t = bar_triads(&parts, 2, Some(key));
        assert_eq!(bar_chords(&parts, 2, Some(key)), vec!["A", "C"], "a real C chord with C in the bass stays");
        assert_eq!(snap_chords(&mut parts, &t, key), 1);
        // the C bar (C and G heard, no E) gets its third
        assert!(parts[2].1.iter().any(|x| x.pitch % 12 == 4 && x.start == 4.0));
        assert!(parts[2].1.iter().any(|x| x.pitch == 61 && x.start == 1.0), "the stray C natural moves up to C#");
    }

    #[test]
    fn plain_words_ask_for_a_recreation() {
        let p = |q: &str| intent(q);
        assert_eq!(p("listen to this track and make a jam in ableton"), Some((Source::Playing(45.0), None)));
        assert_eq!(p("recreate this song as industrial"), Some((Source::Playing(45.0), Some(Style::Industrial))));
        assert_eq!(p("listen to what's playing for 90 seconds and build it in live"), Some((Source::Playing(90.0), None)));
        assert_eq!(p("make a jam from this song, 2 minutes, jungle"), Some((Source::Playing(120.0), Some(Style::Jungle))));
        assert_eq!(p("remake C:\\Music\\My Song.mp3 as house"), Some((Source::File("C:\\Music\\My Song.mp3".into()), Some(Style::House))));
        // not this feature
        assert_eq!(p("what note is this"), None);
        assert_eq!(p("make it darker"), None);
        assert_eq!(p("listen"), None);
        assert_eq!(p("/jam on"), None);
    }

    #[test]
    fn styles_from_tempo() {
        assert_eq!(guess_style(172.0, true), Style::Jungle);
        assert_eq!(guess_style(124.0, false), Style::House);
        assert_eq!(guess_style(90.0, true), Style::HipHop);
    }

    /// The notes NoiseNerd's melody demo 1 was rendered from (examples/melody_demos.rs), in beats.
    fn demo1_truth(loops: usize) -> Vec<(&'static str, Vec<Note>)> {
        let n = |pitch: u8, step: f32, len: f32| Note { pitch, start: step / 4.0, dur: len / 4.0, vel: 100 };
        let hook: [&[(usize, usize, u8)]; 4] = [
            &[(0, 2, 76), (2, 2, 72), (4, 4, 69), (10, 2, 72), (12, 4, 74), (16, 6, 76), (24, 4, 72), (28, 4, 71)],
            &[(0, 2, 77), (2, 2, 72), (4, 4, 69), (10, 2, 72), (12, 4, 74), (16, 6, 77), (24, 4, 76), (28, 4, 74)],
            &[(0, 2, 79), (2, 2, 74), (4, 4, 71), (10, 2, 74), (12, 4, 76), (16, 6, 79), (24, 4, 77), (28, 4, 74)],
            &[(0, 2, 76), (2, 2, 71), (4, 4, 68), (10, 2, 71), (12, 4, 74), (16, 8, 76), (26, 2, 74), (28, 4, 71)],
        ];
        let roots = [33u8, 29, 31, 28];
        let chords: [&[u8]; 4] = [&[57, 60, 64], &[53, 57, 60], &[55, 59, 62], &[52, 56, 59]];
        let (mut d, mut b, mut c, mut l) = (vec![], vec![], vec![], vec![]);
        for bar in 0..8 * loops {
            let o = (bar * 16) as f32;
            for (s, p) in [(0, 36), (10, 36), (4, 38), (12, 38)] {
                d.push(n(p, o + s as f32, 1.0));
            }
            for s in (0..16).step_by(2) {
                d.push(n(42, o + s as f32, 1.0));
            }
            let r = roots[(bar % 8) / 2];
            for (s, len, p) in [(0, 3, r), (4, 2, r), (6, 2, r + 12), (8, 4, r), (12, 2, r + 7), (14, 2, r + 3)] {
                b.push(n(p, o + s as f32, len as f32));
            }
            for p in chords[(bar % 8) / 2] {
                c.push(n(*p, o, 16.0));
            }
            if bar % 2 == 0 {
                for (s, len, p) in hook[(bar % 8) / 2] {
                    l.push(n(*p, o + *s as f32, *len as f32));
                }
            }
        }
        vec![("drums", d), ("bass", b), ("chords", c), ("lead", l)]
    }

    /// F1 of heard against true notes: onset within a 16th, same pitch (pitch class for chords,
    /// drums by kick/snare/hat). Tries whole-16th shifts of the heard grid and keeps the best.
    fn score(heard: &[(&'static str, Vec<Note>)], truth: &[(&'static str, Vec<Note>)]) -> Vec<(&'static str, f32, i32)> {
        let lane = |p: u8| match p { 35 | 36 => 0, 37..=40 => 1, _ => 2 };
        truth
            .iter()
            .map(|(part, tn)| {
                let hn = &heard.iter().find(|h| h.0 == *part).unwrap().1;
                let same = |a: &Note, b: &Note| match *part {
                    "drums" => lane(a.pitch) == lane(b.pitch),
                    "chords" => a.pitch % 12 == b.pitch % 12,
                    _ => a.pitch == b.pitch,
                };
                let mut best = (0.0f32, 0i32);
                for shift in -8..=8 {
                    let sh = shift as f32 * 0.25;
                    let mut used = vec![false; tn.len()];
                    let mut hit = 0;
                    for h in hn {
                        if let Some(i) = (0..tn.len()).find(|i| !used[*i] && (h.start + sh - tn[*i].start).abs() < 0.13 && same(h, &tn[*i])) {
                            used[i] = true;
                            hit += 1;
                        }
                    }
                    let f1 = if hn.is_empty() || tn.is_empty() { 0.0 } else { 2.0 * hit as f32 / (hn.len() + tn.len()) as f32 };
                    if f1 > best.0 {
                        best = (f1, shift);
                    }
                }
                (*part, best.0, best.1)
            })
            .collect()
    }

    #[test]
    #[ignore]
    fn the_demo_song_loops_on_its_phrase() {
        // NOISENERD_DEMO=…/noisenerd/demo cargo test --release the_demo_song_loops -- --ignored --nocapture
        let dir = std::path::PathBuf::from(std::env::var("NOISENERD_DEMO").unwrap());
        let clip = noisenerd::audio::load_file(&dir.join("demo-melody-1.wav")).unwrap();
        let bar8 = (clip.sample_rate as f32 * clip.duration().min(8.0 * 4.0 * 60.0 / 100.0)) as usize;
        let mut c = clip.clone();
        // a recording that starts 1.3 s into the song and runs three times round
        let s = &clip.samples[..bar8.min(clip.samples.len())];
        let off = (clip.sample_rate as f32 * 1.3) as usize;
        c.samples = s.repeat(3)[off..].to_vec();
        let h = listen_with(&c, None).unwrap();
        // and a 30 s recording of it, as from the tray
        let mut short = c.clone();
        short.samples.truncate((clip.sample_rate as f32 * 30.0) as usize);
        let hs = listen_with(&short, None).unwrap();
        let ls = seamless(&hs, None);
        println!("30 s: heard {} bars, loop {} ({} bars), chords {:?}", hs.bars, ls.name, ls.bars, ls.chords);
        assert_eq!(ls.bars, 8, "30 s is enough to find the 8-bar phrase");
        assert!(ls.chords.first().is_some_and(|c| c == "Am") && ls.chords.get(1).is_some_and(|c| c == "Am"), "the loop starts where the home chord arrives: {:?}", ls.chords);
        let l = seamless(&h, None);
        println!("heard {} bars at {:.1} BPM, key {}; all chords {:?}", h.bars, h.bpm, h.key_name, h.chords);
        println!("loop: {} ({} bars), chords {:?}", l.name, l.bars, l.chords);
        for (p, n) in &l.parts {
            println!("  {p}: {} notes, last ends at {:.2} of {}", n.len(), n.iter().map(|x| x.start + x.dur).fold(0.0, f32::max), l.bars * 4);
        }
        assert!(l.bars == 8 || l.bars == 4, "the demo repeats every 8 bars");
    }

    #[test]
    #[ignore]
    fn score_the_listening() {
        // NOISENERD_DEMO=…/noisenerd/demo cargo test --release score_the_listening -- --ignored --nocapture
        let dir = std::path::PathBuf::from(std::env::var("NOISENERD_DEMO").unwrap());
        let clip = noisenerd::audio::load_file(&dir.join("demo-melody-1.wav")).unwrap();
        let model = demucs_model();
        println!("demucs model: {model:?}");
        for (loops, iso) in [(1usize, false), (1, true), (4, false), (4, true)] {
            if iso && model.is_none() {
                continue;
            }
            let mut c = clip.clone();
            // exactly 8 bars per repeat (the file has 0.7 s of tail after them)
            let bar8 = (8.0 * 4.0 * 60.0 / 110.0 * c.sample_rate as f32).round() as usize;
            c.samples = if loops == 1 { c.samples.clone() } else { c.samples[..bar8].repeat(loops) };
            let t0 = std::time::Instant::now();
            let stems = if iso { separate(&c) } else { None };
            let h = listen_with(&c, stems.as_ref()).unwrap();
            print!("{} {:.0}s ", if iso { "stems" } else { "mix  " }, t0.elapsed().as_secs_f32());
            let s = score(&h.parts, &demo1_truth(loops));
            println!(
                "×{loops}: {:.1} BPM, {} (want A minor), {} bars (want {}), {}",
                h.bpm,
                h.key_name,
                h.bars,
                8 * loops,
                s.iter().map(|(p, f, sh)| format!("{p} {:.0}% (shift {sh})", f * 100.0)).collect::<Vec<_>>().join(", ")
            );
            println!("   chords: {}", summary_chords(&h.chords));
            if loops == 1 {
                for i in [2usize, 3] {
                    println!("   {} w/ len: {}", h.parts[i].0, h.parts[i].1.iter().filter(|n| n.start < 8.0).map(|n| format!("{}@{:.2}+{:.2}", n.pitch, n.start, n.dur)).collect::<Vec<_>>().join(" "));
                }
            }
            if loops == 1 && !iso {
                let lane = |p: u8| match p { 35 | 36 => "kick", 37..=40 => "snare", _ => "hat" };
                let d = &h.parts[0].1;
                for l in ["kick", "snare", "hat"] {
                    let v: Vec<String> = d.iter().filter(|n| lane(n.pitch) == l && n.start < 8.0).map(|n| format!("{:.2}", n.start)).collect();
                    println!("   {l} (want {}): {}", match l { "kick" => "0 2.5 4 6.5", "snare" => "1 3 5 7", _ => "every 0.5" }, v.join(" "));
                }
                let show = |i: usize| h.parts[i].1.iter().filter(|n| n.start < 8.0).map(|n| format!("{}@{:.2}", n.pitch, n.start)).collect::<Vec<_>>().join(" ");
                println!("   bass: {}", show(1));
                println!("   chords: {}", show(2));
                println!("   lead: {}", show(3));
            }
        }
    }

    #[test]
    #[ignore]
    fn band_flux_on_the_grid() {
        let clip = match std::env::var("RECREATE_FILE") {
            Ok(p) => noisenerd::audio::load_file(std::path::Path::new(&p)).unwrap(),
            Err(_) => noisenerd::audio::load_file(&std::path::PathBuf::from(std::env::var("NOISENERD_DEMO").unwrap()).join("demo-melody-1.wav")).unwrap(),
        };
        let clip = if std::env::var("STEMS").is_ok() { separate(&clip).unwrap().mono_clip("drums", "drums").unwrap() } else { clip };
        let a = analysis::analyze(&clip);
        let from = std::env::var("FROM_STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(0usize);
        let (t, d) = (a.tempo.unwrap(), a.drums.unwrap());
        let f = analysis::drums::band_features(&clip.samples, clip.sample_rate);
        println!("bands: kick, snare body, snare noise, hat; flux ×1000 (max ±2 frames), level ×1000");
        for step in from..from + 32 {
            let time = t.first_beat + (d.bar00_beat as f32 + (step / 4) as f32 + d.beat_positions[step % 4]) * t.beat_period;
            let fr = ((time - f.time_offset) * f.frame_rate).round() as isize;
            let mut mx = [0f32; 4];
            for k in fr - 2..=fr + 2 {
                if let Some(v) = f.flux.get(k.max(0) as usize) {
                    for b in 0..4 { mx[b] = mx[b].max(v[b]); }
                }
            }
            let lv = f.level.get(fr.max(0) as usize).copied().unwrap_or_default();
            println!("{step:2} t={time:5.2}  flux {:6.1} {:6.1} {:6.1} {:6.1}   level {:6.1} {:6.1} {:6.1} {:6.1}", mx[0]*1e3, mx[1]*1e3, mx[2]*1e3, mx[3]*1e3, lv[0]*1e3, lv[1]*1e3, lv[2]*1e3, lv[3]*1e3);
        }
    }

    /// Record what the PC plays for RECORD_SECS (default 4) into LOOKOUT_RECORD_SAVE, e.g. to
    /// check a mix move by ear or by numbers.
    #[test]
    #[ignore]
    fn record_what_plays() {
        let secs = std::env::var("RECORD_SECS").ok().and_then(|x| x.parse().ok()).unwrap_or(4.0);
        let clip = record("default", secs).unwrap();
        assert!(clip.samples.len() > 0);
    }

    #[test]
    #[ignore]
    fn listen_to_a_file() {
        // RECREATE_FILE=path cargo test --release listen_to_a_file -- --ignored --nocapture
        let p = std::env::var("RECREATE_FILE").unwrap();
        let clip = noisenerd::audio::load_file(std::path::Path::new(&p)).unwrap();
        let h = listen(&clip).unwrap();
        println!("{} {:.1} BPM {} {} bars", h.name, h.bpm, h.key_name, h.bars);
        for (p, n) in &h.parts {
            println!("{p}: {} notes, first {:?}", n.len(), n.iter().take(4).map(|x| (x.pitch, x.start)).collect::<Vec<_>>());
        }
        println!("chords: {}", summary_chords(&h.chords));
        const PC: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
        for (p, notes) in h.parts.iter().skip(1) {
            let mut w = [0f32; 12];
            for n in notes { w[(n.pitch % 12) as usize] += n.dur; }
            let tot: f32 = w.iter().sum();
            let mut v: Vec<(usize, f32)> = (0..12).map(|i| (i, w[i] / tot.max(1e-6))).collect();
            v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            println!("{p} pitch classes by time: {}", v.iter().filter(|x| x.1 > 0.02).map(|(i, f)| format!("{}{} {:.0}%", PC[*i], if in_key(*i as u8, h.root, h.minor) { "" } else { "*" }, f * 100.0)).collect::<Vec<_>>().join(", "));
        }
        let mut hist = std::collections::BTreeMap::new();
        for n in &h.parts[3].1 { *hist.entry(n.pitch / 12).or_insert(0) += 1; }
        println!("lead notes per octave (C-octave number): {hist:?}");
        let mut lanes = std::collections::BTreeMap::new();
        for n in &h.parts[0].1 { *lanes.entry(n.pitch).or_insert(0) += 1; }
        println!("drum notes per GM pitch: {lanes:?}");
        let bar = |p: usize, b: usize| h.parts[p].1.iter().filter(|n| (n.start / 4.0) as usize == b).map(|n| format!("{}@{:.2}", n.pitch, n.start - 4.0 * b as f32)).collect::<Vec<_>>().join(" ");
        for b in 8..10 {
            println!("bar {b} drums: {}", bar(0, b));
            println!("bar {b} bass: {}", bar(1, b));
            println!("bar {b} lead: {}", bar(3, b));
        }
    }
}
