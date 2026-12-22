//! Reading a whole brief. `producer::parse_request` gets the style, key, tempo and length from a
//! request; this reads the rest of what an artist (or an exhibition brief) asks for: the song's
//! form in their order ("intro, verse, pre-chorus, chorus, bridge…"), how long it should run
//! ("about four minutes"), long or short sections, sections that only some parts play in ("an
//! intro of pads only"), a key change, a fade-out, a progression ("ii-V-i", "Am F C G"), the
//! instruments ("rhodes, upright bass, brushed drums"), the mood ("melancholic", "hopeful,
//! triumphant") and genres the producer has no style for. It says what it understood and, just
//! as plainly, what it couldn't do.

use crate::producer::{self, Section, Spec};
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub struct Brief {
    /// part -> "category:browser name", for `Session::sounds`
    pub sounds: BTreeMap<String, String>,
    /// what was understood, in words for the report
    pub heard: Vec<String>,
    /// what was asked for and couldn't be done (or was done only roughly)
    pub unmet: Vec<String>,
}

impl Brief {
    pub fn report(&self) -> String {
        let mut s = String::new();
        if !self.heard.is_empty() {
            s.push_str(&format!("understood: {}", self.heard.join(" · ")));
        }
        if !self.unmet.is_empty() {
            if !s.is_empty() {
                s.push('\n');
            }
            s.push_str(&format!("couldn't quite: {}", self.unmet.join(" · ")));
        }
        s
    }
}

/// Words with their byte offsets, lower case; hyphens and apostrophes stay inside words.
fn words(t: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in t.char_indices() {
        let inside = c.is_alphanumeric() || c == '-' || c == '\'' || c == '#' || c == '°' || c == 'ø';
        match (inside, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push((s, &t[s..i]));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, &t[s..]));
    }
    out
}

/// A section word ("pre-chorus", "choruses", "middle eight") at word `i`: (kind, words used).
fn section_at(w: &[(usize, &str)], i: usize) -> Option<(&'static str, usize)> {
    let at = |k: usize| w.get(i + k).map(|x| x.1.trim_matches('-')).unwrap_or("");
    Some(match at(0) {
        "intro" | "intros" | "introduction" => ("intro", 1),
        "verse" | "verses" => ("verse", 1),
        "pre-chorus" | "prechorus" | "pre-choruses" | "build-up" | "buildup" => ("prechorus", 1),
        "pre" if at(1).starts_with("chorus") => ("prechorus", 2),
        "build" if at(1) == "up" => ("prechorus", 2),
        "chorus" | "choruses" | "refrain" => ("chorus", 1),
        "drop" | "drops" => ("drop", 1),
        "breakdown" | "breakdowns" | "break-down" => ("breakdown", 1),
        "break" if at(1) == "down" => ("breakdown", 2),
        "bridge" | "middle-eight" | "middle-8" => ("bridge", 1),
        "middle" if at(1) == "eight" || at(1) == "8" => ("bridge", 2),
        "solo" | "solos" => ("solo", 1),
        "outro" | "outros" | "coda" => ("outro", 1),
        _ => return None,
    })
}

/// The usual length of a section in bars (before a target length stretches the song).
fn base_bars(kind: &str) -> usize {
    match kind {
        "verse" | "chorus" | "drop" => 16,
        _ => 8,
    }
}

/// How long the song should run, in seconds: "about 4 minutes", "a 3-minute song", "3:30",
/// "two and a half minutes", "90 seconds".
pub fn target_secs(t: &str) -> Option<f32> {
    let w: Vec<&str> = words(t).into_iter().map(|x| x.1).collect();
    let num = |s: &str| -> Option<f32> {
        if let Ok(v) = s.parse::<f32>() {
            return Some(v);
        }
        Some(match s {
            "one" | "a" => 1.0,
            "two" => 2.0,
            "three" => 3.0,
            "four" => 4.0,
            "five" => 5.0,
            "six" => 6.0,
            "seven" => 7.0,
            "eight" => 8.0,
            "ten" => 10.0,
            _ => return None,
        })
    };
    for (i, x) in w.iter().enumerate() {
        // "3-minute", "4-min"
        if let Some((n, unit)) = x.split_once('-') {
            if unit.starts_with("min") && !unit.starts_with("minor") {
                if let Some(n) = num(n) {
                    return Some(n * 60.0);
                }
            }
        }
        // ("in A minor" and "in A min" are keys, not a minute)
        if x.starts_with("min") && !x.starts_with("minor") && !(*x == "min" && w.get(i - i.min(1)) == Some(&"a")) && i > 0 {
            // "four minutes", "two and a half minutes", "3 1/2 minutes"
            let mut n = num(w[i - 1]);
            if w[i - 1] == "half" && i >= 4 && w[i - 2] == "a" && w[i - 3] == "and" {
                n = num(w[i - 4]).map(|v| v + 0.5);
            }
            if let Some(n) = n.filter(|n| (0.5..=20.0).contains(n)) {
                return Some(n * 60.0);
            }
        }
        if x.starts_with("sec") && i > 0 {
            if let Some(n) = num(w[i - 1]).filter(|n| (20.0..=600.0).contains(n)) {
                return Some(n);
            }
        }
    }
    // "3:30"
    for x in t.split_whitespace() {
        let x = x.trim_matches(|c: char| !c.is_ascii_digit() && c != ':');
        if let Some((m, s)) = x.split_once(':') {
            if let (Ok(m), Ok(s)) = (m.parse::<f32>(), s.parse::<f32>()) {
                if (1.0..=20.0).contains(&m) && s < 60.0 && s.fract() == 0.0 {
                    return Some(m * 60.0 + s);
                }
            }
        }
    }
    None
}

/// Roman numerals ("ii-V-i", "I V vi IV", "bVII") as scale degrees, with whether each was
/// written upper case (major) or lower (minor). Needs at least two in a row.
pub fn numerals(t: &str) -> Option<Vec<(usize, bool)>> {
    let raw: Vec<&str> = t.split(|c: char| c.is_whitespace() || c == ',' || c == '-' || c == '–' || c == '—' || c == '/' || c == '|').filter(|x| !x.is_empty()).collect();
    let parse = |s: &str| -> Option<(usize, bool)> {
        let s = s.trim_matches(|c: char| c == '.' || c == '(' || c == ')' || c == ':' || c == '"');
        let s = s.trim_start_matches(['b', '♭', '#']);
        let core: String = s.chars().take_while(|c| "ivIV".contains(*c)).collect();
        let suffix = &s[core.len()..];
        if core.is_empty() || !["", "7", "maj7", "m7", "°", "dim", "ø", "ø7", "9", "6", "sus4", "sus2"].contains(&suffix) {
            return None;
        }
        let upper = core.chars().all(|c| c.is_ascii_uppercase());
        if !upper && !core.chars().all(|c| c.is_ascii_lowercase()) {
            return None;
        }
        let d = ["i", "ii", "iii", "iv", "v", "vi", "vii"].iter().position(|n| *n == core.to_lowercase())?;
        Some((d, upper))
    };
    let mut best: Vec<(usize, bool)> = Vec::new();
    let mut run: Vec<(usize, bool)> = Vec::new();
    for w in raw.iter().chain(std::iter::once(&"")) {
        match parse(w) {
            // a lone "I" is a pronoun, not a chord: only runs of two or more count
            Some(x) => run.push(x),
            None => {
                if run.len() >= 2 && run.len() > best.len() {
                    best = run.clone();
                }
                run.clear();
            }
        }
    }
    if best.len() >= 2 {
        Some(best)
    } else {
        None
    }
}

/// Chord names written out in a row ("Am F C G", "Dm7 G7 Cmaj7"): three or more.
pub fn chord_names(text: &str) -> Option<Vec<String>> {
    let ok = |s: &str| -> bool {
        let mut c = s.chars();
        let Some(l) = c.next() else { return false };
        if !('A'..='G').contains(&l) {
            return false;
        }
        let rest: String = c.collect();
        let rest = rest.strip_prefix(['#', 'b']).unwrap_or(&rest);
        ["", "m", "maj7", "m7", "7", "min", "dim", "sus2", "sus4", "add9", "6", "9", "m9", "maj9", "m6", "5"].contains(&rest)
    };
    let mut run = Vec::new();
    let mut best: Vec<String> = Vec::new();
    for w in text.split(|c: char| c.is_whitespace() || c == ',' || c == '-' || c == '–' || c == '|').map(|x| x.trim_matches(|c: char| c == '.' || c == '(' || c == ')' || c == '"')).chain(std::iter::once("")) {
        if !w.is_empty() && ok(w) {
            run.push(w.to_string());
        } else {
            if run.len() >= 3 && run.len() > best.len() {
                best = run.clone();
            }
            run.clear();
        }
    }
    if best.len() >= 3 {
        Some(best)
    } else {
        None
    }
}

/// How an instrument wish is spelled and where it goes: (words, part or "melodic", browser
/// category, browser name, a note when it's only the closest thing, prefers chords).
struct Inst {
    words: &'static [&'static str],
    part: &'static str,
    cat: &'static str,
    name: &'static str,
    closest: &'static str,
    /// for melodic sounds: true = sustained (wants the chords part), false = plays lines (lead),
    /// None-like via `either`
    chords: bool,
    either: bool,
}

const fn i(words: &'static [&'static str], part: &'static str, cat: &'static str, name: &'static str, closest: &'static str, chords: bool, either: bool) -> Inst {
    Inst { words, part, cat, name, closest, chords, either }
}

/// Longest phrases first, so "upright bass" isn't read as a bass and "grand piano" as a piano.
const INSTRUMENTS: &[Inst] = &[
    i(&["wobble bass", "wobbles", "wobble", "wubs", "wub"], "bass", "sounds", "Dub Wob Bass", "", false, false),
    i(&["sliding 808s", "sliding 808", "808 slides", "808 glides", "talking 808"], "bass", "sounds", "Talking 808 Bass", "", false, false),
    i(&["log drums", "log drum"], "bass", "sounds", "FM Knock Bass", "the log drum: FM Knock Bass", false, false),
    i(&["supersaws", "supersaw"], "melodic", "sounds", "Superstring Lead", "", false, false),
    i(&["pizzicato", "pizz strings", "pizz"], "melodic", "sounds", "Ac Strings Pizz Basic", "", false, false),
    i(&["chord stabs", "stabs", "stab"], "melodic", "sounds", "Chord Key Stabs", "", true, false),
    i(&["hoover", "hoovers", "rave stabs"], "melodic", "sounds", "Rave Signal", "", false, false),
    i(&["upright bass", "double bass", "acoustic bass", "jazz bass", "standup bass"], "bass", "sounds", "Upright Bass", "", false, false),
    i(&["slap bass", "slap bassline", "funky slap"], "bass", "sounds", "Electric Bass Raw", "no slap bass in Live Lite: Electric Bass Raw", false, false),
    i(&["funky bass", "funk bass", "electric bass"], "bass", "sounds", "Electric Bass Raw", "", false, false),
    i(&["fretless"], "bass", "sounds", "Electric Bass Soft", "", false, false),
    i(&["piano bass"], "bass", "sounds", "Piano Bass", "", false, false),
    i(&["reese"], "bass", "sounds", "Reese Classic", "", false, false),
    i(&["acid bass", "303"], "bass", "sounds", "Basic 303 Bass", "", false, false),
    i(&["808s", "808 bass"], "bass", "sounds", "Sub 808 Bass", "", false, false),
    i(&["sub bass"], "bass", "sounds", "Basic Sub Sine", "", false, false),
    i(&["synth bass", "analog bass"], "bass", "sounds", "Analog Bass", "", false, false),
    i(&["brushed drums", "brushes", "brushed", "brush kit"], "drums", "drums", "Dry Session Kit", "no brush kit in Live Lite: Dry Session Kit (acoustic)", false, false),
    i(&["acoustic drums", "live drums", "real drums", "acoustic kit"], "drums", "drums", "Dry Session Kit", "", false, false),
    i(&["gated drums", "gated reverb", "gated snare", "80s drums", "linn"], "drums", "drums", "LD Core Kit", "gated reverb isn't a kit: LD Core Kit (an 80s drum machine) and a hard snare", false, false),
    i(&["909"], "drums", "drums", "909 Core Kit", "", false, false),
    i(&["808 kit", "808 drums"], "drums", "drums", "808 Core Kit", "", false, false),
    i(&["707"], "drums", "drums", "707 Core Kit", "", false, false),
    i(&["606"], "drums", "drums", "606 Core Kit", "", false, false),
    i(&["boom bap kit", "boom bap drums"], "drums", "drums", "Boom Bap Kit", "", false, false),
    i(&["upright piano"], "melodic", "sounds", "Ac Piano Upright", "", false, true),
    i(&["grand piano"], "melodic", "sounds", "Grand Piano", "", false, true),
    i(&["rhodes", "e-piano", "electric piano", "epiano"], "melodic", "sounds", "E-Piano Classic", "", true, false),
    i(&["wurli", "wurlitzer"], "melodic", "sounds", "E-Piano Wurli", "", true, false),
    i(&["harpsichord"], "melodic", "sounds", "Harpsichord", "", false, true),
    i(&["piano"], "melodic", "sounds", "Grand Piano", "", false, true),
    i(&["string machine", "synth strings"], "melodic", "sounds", "String Machine", "", true, false),
    i(&["strings", "string section", "orchestra", "violins", "violin"], "melodic", "sounds", "Ac Strings Orch", "", true, false),
    i(&["cello"], "melodic", "sounds", "MPE Cello Bow", "", false, false),
    i(&["choir", "voices", "vocal pad"], "melodic", "sounds", "Choir Pad Avalon", "", true, false),
    i(&["organ"], "melodic", "sounds", "Organ Plush", "", true, false),
    i(&["pads", "pad"], "melodic", "sounds", "Warm Analog Pad", "", true, false),
    i(&["harp"], "melodic", "sounds", "Harp Concert", "", false, false),
    i(&["nylon guitar", "acoustic guitar", "classical guitar"], "melodic", "sounds", "Guitar Acoustic", "", false, true),
    i(&["guitar"], "melodic", "sounds", "Guitar Electric Clean", "", false, true),
    i(&["trumpet", "trumpets"], "melodic", "sounds", "Some Trumpets", "", false, false),
    i(&["flugelhorn"], "melodic", "sounds", "Ac Flugelhorn", "", false, false),
    i(&["horns", "horn section"], "melodic", "sounds", "Horns Mellow", "", false, true),
    i(&["brass"], "melodic", "sounds", "Basic Synth Brass", "", true, false),
    i(&["marimba"], "melodic", "sounds", "Basic Bright Marimba", "", false, false),
    i(&["mallets", "mallet", "vibraphone", "vibes"], "melodic", "sounds", "Basic Mallet", "", false, false),
    i(&["bells", "bell"], "melodic", "sounds", "Mellow Bells", "", false, false),
    i(&["sitar"], "melodic", "sounds", "Sitar", "", false, false),
    i(&["arpeggio", "arpeggios", "arps", "arp"], "melodic", "sounds", "Basic Retro Arp", "", false, false),
    i(&["plucks", "pluck"], "melodic", "sounds", "Simple Pluck", "", false, false),
    i(&["flute"], "melodic", "sounds", "Synthetic Flute", "", false, false),
    i(&["saxophone", "sax"], "melodic", "sounds", "Horns Mellow", "no saxophone in Live Lite: Horns Mellow", false, false),
];

/// Read the whole brief into `spec` (already filled in by `parse_request`).
pub fn read(text: &str, spec: &mut Spec) -> Brief {
    let mut b = Brief::default();
    let t = text.to_lowercase();
    let w = words(&t);
    let has_word = |x: &str| w.iter().any(|(_, y)| y.trim_matches('-') == x);
    let has = |x: &str| t.contains(x);
    let negated = |pos: usize| {
        let before = &t[..pos];
        let tail: Vec<&str> = before.split_whitespace().rev().take(2).collect();
        tail.first().is_some_and(|x| ["no", "without", "not"].contains(x)) || tail.get(1).is_some_and(|x| ["no", "without"].contains(x))
    };
    let key_given = key_in(&t);

    // ---- style: named, a subgenre, the closest to a genre there's no style for, a cue, or
    // (nothing in the words) the caller's pick
    let (_, why, genre) = crate::lingo::choose(text, producer::bpm_bars_in(text).0);
    if let crate::lingo::Why::Nearby(_) = why {
        b.unmet.push(crate::lingo::describe(spec.style, &why, genre));
    }
    b.heard.push(format!(
        "{} in {} at {:.0} BPM",
        if matches!(why, crate::lingo::Why::Nearby(_) | crate::lingo::Why::Named) { spec.style.name().to_string() } else { crate::lingo::describe(spec.style, &why, genre) },
        spec.key_name(),
        spec.bpm
    ));

    // ---- mood
    let mut moods = Vec::new();
    const SAD: &[&str] = &["melancholic", "melancholy", "sad", "moody", "somber", "sombre", "haunting", "gloomy", "bittersweet", "mournful", "wistful", "lonely", "brooding", "grimy", "gritty", "murky", "eerie", "creepy", "spooky", "menacing", "dirty", "filthy", "nasty"];
    const BRIGHT: &[&str] = &["hopeful", "uplifting", "happy", "joyful", "joyous", "bright", "sunny", "cheerful", "triumphant", "euphoric", "optimistic", "celebratory", "shiny", "glossy", "sparkly", "summery", "feel-good"];
    const BUSY: &[&str] = &["energetic", "driving", "epic", "triumphant", "intense", "hype", "euphoric", "pumping", "powerful", "anthemic", "explosive", "slap", "slaps", "bang", "bangs", "banger", "knock", "knocks", "hard-hitting", "punchy", "heavy", "turnt", "rowdy", "bouncy", "groovy", "crispy", "snappy"];
    const CALM: &[&str] = &["chill", "calm", "soft", "gentle", "relaxed", "mellow", "dreamy", "laid-back", "peaceful", "tender", "intimate", "quiet", "delicate", "smooth", "silky", "buttery", "vibey", "floaty", "airy", "spacey", "sleepy", "cozy", "lazy"];
    let any = |list: &[&'static str]| -> Option<&'static str> { list.iter().copied().find(|x| has_word(x)) };
    if let Some(m) = any(SAD) {
        spec.dark = (spec.dark + 1).min(2);
        if key_given.is_none() && !spec.style.is_dark() {
            spec.minor = true;
        }
        moods.push(format!("{m} (darker{})", if key_given.is_none() { ", minor" } else { "" }));
    } else if let Some(m) = any(BRIGHT) {
        spec.dark = (spec.dark - 1).max(-2);
        if key_given.is_none() && !spec.style.is_dark() {
            spec.minor = false;
        }
        moods.push(format!("{m} (brighter{})", if key_given.is_none() && !spec.style.is_dark() { ", major" } else { "" }));
    }
    // the first mood word for energy, not the opening of a section: "a quiet breakdown" is about
    // the breakdown, so only words outside section clauses count
    let section_clause = |pos: usize| -> bool {
        // within four words before a section word
        let idx = w.iter().position(|x| x.0 == pos).unwrap_or(0);
        (idx + 1..(idx + 5).min(w.len())).any(|k| section_at(&w, k).is_some())
    };
    let first_mood = |list: &[&str]| w.iter().find(|(p, x)| list.contains(x) && !section_clause(*p)).map(|x| x.1);
    if let Some(m) = first_mood(BUSY) {
        spec.energy = (spec.energy + 1).min(2);
        moods.push(format!("{m} (busier)"));
    } else if let Some(m) = first_mood(CALM) {
        spec.energy = (spec.energy - 1).max(-2);
        moods.push(format!("{m} (sparser)"));
    }
    if key_given.is_none() && has_word("major") && spec.minor && !spec.style.is_dark() {
        spec.minor = false;
    }
    if !moods.is_empty() {
        b.heard.push(format!("mood: {}", moods.join(", ")));
    }

    // ---- the progression
    if let Some(ns) = numerals(text) {
        let scale = spec.style.scale(spec.minor);
        let mut prog = [0usize; 4];
        for k in 0..4 {
            prog[k] = match ns.len() {
                2 => ns[k % 2].0,
                3 => ns[k.min(2)].0,
                _ => ns[k.min(ns.len() - 1)].0,
            };
        }
        spec.prog = Some(prog);
        spec.heard = None;
        let shown: Vec<String> = text.split(|c: char| c.is_whitespace() || c == ',').filter(|x| numerals(&format!("{x} {x}")).is_some()).take(ns.len()).map(|x| x.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '♭').to_string()).collect();
        b.heard.push(format!("progression {}", if shown.is_empty() { "as written".into() } else { shown.join(" ") }));
        if ns.len() > 4 {
            b.unmet.push(format!("a section loops four chords: the first four of your {}", ns.len()));
        }
        // the key's own chords: an upper-case V in minor plays minor here
        let bad: Vec<String> = ns
            .iter()
            .filter(|(d, upper)| {
                let third = (scale[(d + 2) % 7] + 12 - scale[*d]) % 12;
                *upper != (third == 4)
            })
            .map(|(d, upper)| {
                let n = ["i", "ii", "iii", "iv", "v", "vi", "vii"][*d];
                if *upper { n.to_uppercase() } else { n.to_string() }
            })
            .collect();
        if !bad.is_empty() {
            b.unmet.push(format!("{} played with the key's own chord quality (no borrowed chords yet)", bad.join(", ")));
        }
    } else if let Some(names) = chord_names(text) {
        if key_given.is_none() {
            let (r, m) = producer::key_from_chords(&names);
            spec.root = r;
            spec.minor = m;
        }
        let scale = spec.style.scale(spec.minor);
        let degs: Vec<Option<usize>> = names.iter().map(|n| producer::chord_pcs_from_name(n).and_then(|p| scale.iter().position(|s| (spec.root + s) % 12 == p[0]))).collect();
        if degs.iter().all(|d| d.is_some()) && names.len() <= 4 {
            let d: Vec<usize> = degs.into_iter().flatten().collect();
            spec.prog = Some([d[0], d[1 % d.len()], d[2 % d.len()], d[3 % d.len()]]);
            spec.heard = None;
            b.heard.push(format!("chords {} (in {})", names.join(" "), spec.key_name()));
        } else {
            spec.heard = Some(names.clone());
            b.heard.push(format!("chords {} exactly, in every section", names.join(" ")));
        }
    }

    // ---- instruments
    let mut found: Vec<(usize, &Inst, usize)> = Vec::new(); // (first position, instrument, mentions)
    let mut taken: Vec<(usize, usize)> = Vec::new();
    for inst in INSTRUMENTS {
        let mut first = None;
        let mut count = 0;
        for word in inst.words {
            let mut from = 0;
            while let Some(k) = t[from..].find(word) {
                let at = from + k;
                let end = at + word.len();
                from = end;
                let edge_ok = t[..at].chars().last().is_none_or(|c| !c.is_alphanumeric()) && t[end..].chars().next().is_none_or(|c| !c.is_alphanumeric());
                if !edge_ok || taken.iter().any(|(a, e)| at < *e && end > *a) || negated(at) {
                    continue;
                }
                taken.push((at, end));
                count += 1;
                first = Some(first.map_or(at, |f: usize| f.min(at)));
            }
        }
        if let Some(f) = first {
            found.push((f, inst, count));
        }
    }
    // the same sound by two names ("piano", "grand piano") counts as one, mentioned twice
    let mut merged: Vec<(usize, &Inst, usize)> = Vec::new();
    for (pos, inst, n) in found {
        if let Some(m) = merged.iter_mut().find(|m| m.1.name == inst.name && m.1.part == inst.part) {
            m.0 = m.0.min(pos);
            m.2 += n;
        } else {
            merged.push((pos, inst, n));
        }
    }
    let mut found = merged;
    found.sort_by_key(|x| x.0);
    let mut placed: Vec<String> = Vec::new();
    let mut put = |b: &mut Brief, part: &str, inst: &Inst| {
        if b.sounds.contains_key(part) {
            return false;
        }
        b.sounds.insert(part.to_string(), format!("{}:{}", inst.cat, inst.name));
        placed.push(format!("{} on the {part}", inst.words[0]));
        if !inst.closest.is_empty() {
            b.unmet.push(inst.closest.to_string());
        }
        true
    };
    for (_, inst, _) in found.iter().filter(|x| x.1.part != "melodic") {
        if !put(&mut b, inst.part, inst) {
            b.unmet.push(format!("one sound per part: {} left out", inst.words[0]));
        }
    }
    // melodic sounds: the most-mentioned first; sustained ones take the chords, line players
    // the lead, either-way ones (piano, guitar) whatever's left
    let mut mel: Vec<&(usize, &Inst, usize)> = found.iter().filter(|x| x.1.part == "melodic").collect();
    mel.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    // a sound named right by "lead" or "melody" ("a piano lead", "melody on flute") goes there
    let named_lead = |inst: &Inst| inst.words.iter().any(|x| has(&format!("{x} lead")) || has(&format!("{x} melody")) || has(&format!("lead on {x}")) || has(&format!("lead on the {x}")) || has(&format!("melody on {x}")) || has(&format!("melody on the {x}")));
    let mut left: Vec<&Inst> = Vec::new();
    for (_, inst, _) in &mel {
        let want = if named_lead(inst) { "lead" } else if inst.either { "" } else if inst.chords { "chords" } else { "lead" };
        if want.is_empty() || !put(&mut b, want, inst) {
            left.push(inst);
        }
    }
    // what's left: line players and either-way sounds before sustained ones, so a pad doesn't
    // end up playing the lead while the piano waits
    left.sort_by_key(|x| x.chords && !x.either);
    for inst in left {
        let ok = if inst.chords && !inst.either { put(&mut b, "chords", inst) } else { put(&mut b, "chords", inst) || put(&mut b, "lead", inst) };
        if !ok {
            b.unmet.push(format!("only two melodic parts (chords, lead): no room for {}", inst.words[0]));
        }
    }
    // the subgenre's own sounds where the words didn't pick one
    if let Some(gn) = genre {
        let mut got = Vec::new();
        for (part, sound) in gn.sounds {
            if !b.sounds.contains_key(*part) {
                b.sounds.insert(part.to_string(), sound.to_string());
                got.push(format!("{} on the {part}", sound.split(':').nth(1).unwrap_or(sound)));
            }
        }
        if !got.is_empty() {
            b.heard.push(format!("{} sounds: {}", gn.names[0], got.join(", ")));
        }
    }
    if b.sounds.contains_key("lead") {
        spec.lead = true;
    }
    if !placed.is_empty() {
        b.heard.push(placed.join(", "));
    }

    // ---- the form
    // every section word, in order, with the parts its clause keeps if it says "only"/"just"
    let part_for = |word: &str| -> Option<&'static str> {
        for inst in INSTRUMENTS {
            if inst.words.iter().any(|x| word.starts_with(x) || x.split(' ').next_back() == Some(word)) {
                let name = format!("{}:{}", inst.cat, inst.name);
                if let Some((p, _)) = b.sounds.iter().find(|(_, v)| **v == name) {
                    return ["drums", "bass", "chords", "lead"].into_iter().find(|x| x == p);
                }
            }
        }
        producer::part_word(word.trim_end_matches('s')).or(producer::part_word(word))
    };
    let mut mentions: Vec<(&'static str, usize, Vec<String>, i8)> = Vec::new();
    let mut k = 0;
    while k < w.len() {
        if let Some((kind, used)) = section_at(&w, k) {
            if negated(w[k].0) {
                k += used;
                continue;
            }
            // the clause: from the word to the next punctuation or section word
            let start = w[k].0;
            let rest = &t[start..];
            let stop = rest.find(['.', ',', ';', ':', '!', '?']).unwrap_or(rest.len());
            let mut clause = &rest[..stop];
            let cw = words(clause);
            if let Some(n) = (1..cw.len()).find(|j| section_at(&cw, *j).is_some()) {
                clause = &clause[..cw[n].0];
            }
            let mut only = Vec::new();
            if [" only", " just ", "nothing but", " alone", " solely"].iter().any(|x| clause.contains(x) || format!("{clause} ").contains(x)) {
                for (_, x) in words(clause) {
                    if let Some(p) = part_for(x) {
                        if !only.contains(&p.to_string()) {
                            only.push(p.to_string());
                        }
                    }
                }
            }
            // "long intro", "short outro", "extended breakdown" (up to three words before)
            let before: Vec<&str> = w[k.saturating_sub(3)..k].iter().map(|x| x.1).collect();
            let size = if before.iter().any(|x| ["long", "longer", "extended", "slow", "lengthy", "big", "expansive"].contains(x)) {
                1
            } else if before.iter().any(|x| ["short", "quick", "brief", "tiny"].contains(x)) {
                -1
            } else {
                0
            };
            mentions.push((kind, start, only, size));
            k += used;
        } else {
            k += 1;
        }
    }
    let distinct: std::collections::BTreeSet<&str> = mentions.iter().map(|m| m.0).collect();
    let peak = producer::song_form(spec).iter().map(|x| x.0).find(|k| *k == "drop").unwrap_or("chorus");
    let mut form: Vec<Section> = Vec::new();
    let sec = |kind: &str, only: Vec<String>, size: i8| Section {
        kind: kind.to_string(),
        bars: match size {
            1 => base_bars(kind) * 2,
            -1 => (base_bars(kind) / 2).max(4),
            _ => base_bars(kind),
        },
        lift: 0,
        fade: false,
        only,
    };
    let explicit = distinct.len() >= 3;
    let bent = !mentions.is_empty() || target_secs(&t).is_some() || has("key change") || has("modulat") || has("fade");
    let fits = bent && !spec.form.is_empty() && distinct.iter().all(|k| spec.form.iter().any(|s| s.kind == *k));
    if explicit {
        // the form as written: each mention a section, repeats next to each other merged
        for (kind, _, only, size) in &mentions {
            if form.last().is_some_and(|l: &Section| l.kind == *kind) {
                let l = form.last_mut().unwrap();
                if l.only.is_empty() {
                    l.only = only.clone();
                }
                continue;
            }
            form.push(sec(kind, only.clone(), *size));
        }
    } else if fits {
        // this take's own form, bent to the sections, length, key change or fade asked for
        form = spec.form.clone();
        for (kind, _, only, size) in &mentions {
            for s in form.iter_mut().filter(|s| s.kind == *kind) {
                if !only.is_empty() {
                    s.only = only.clone();
                }
                s.bars = match size {
                    1 => (s.bars * 2).clamp(base_bars(kind) * 2, 32),
                    -1 => (s.bars / 2).max(4),
                    _ => s.bars,
                };
            }
        }
    } else if bent {
        // the usual form, with the sections named fitted in
        let usual: Vec<&str> = producer::song_form(spec).iter().map(|x| x.0).collect();
        let named = |k: &str| mentions.iter().find(|m| m.0 == k);
        for kind in usual {
            let kind = if (kind == "chorus" || kind == "drop") && named("chorus").is_some() && named("drop").is_none() { "chorus" } else { kind };
            if kind == "breakdown" && named("bridge").is_some() && named("breakdown").is_none() {
                let m = named("bridge").unwrap();
                form.push(sec("bridge", m.2.clone(), m.3));
                continue;
            }
            if (kind == "chorus" || kind == "drop") && named("prechorus").is_some() {
                let m = named("prechorus").unwrap();
                form.push(sec("prechorus", m.2.clone(), m.3));
            }
            if kind == "outro" && named("solo").is_some() {
                let m = named("solo").unwrap();
                form.push(sec("solo", m.2.clone(), m.3));
            }
            let (only, size) = named(kind).map(|m| (m.2.clone(), m.3)).unwrap_or_default();
            form.push(sec(kind, only, size));
        }
        let _ = peak;
    }
    // a form that leaves out what the words named doesn't happen: Live Lite holds 16 scenes
    if form.len() > 16 {
        b.unmet.push(format!("Live Lite holds 16 scenes: the first 16 of your {} sections", form.len()));
        form.truncate(16);
    }
    if !form.is_empty() {
        // a key change: the last chorus (and what follows) up a whole step, or a half step
        if has("key change") || has("modulat") || has("change key") || has("up a key") || has("key up") || has("truck driver") || has("lift the key") || has("change of key") {
            let step = if has("half step") || has("half-step") || has("semitone") { 1 } else { 2 };
            let last_peak = form.iter().rposition(|s| s.kind == "chorus" || s.kind == "drop").or_else(|| form.iter().rposition(|s| s.kind != "outro")).unwrap_or(0);
            for s in form.iter_mut().skip(last_peak) {
                s.lift = step;
            }
            b.heard.push(format!("key change up {} for the last {}", if step == 1 { "a half step" } else { "a whole step" }, form[last_peak].kind));
        }
        if has("fade out") || has("fades out") || has("fading out") || has("fade-out") || has("fades away") || has("fade away") {
            if let Some(l) = form.last_mut() {
                l.fade = true;
                b.heard.push(format!("the {} fades out", l.kind));
            }
        }
        // stretch or squeeze to the length asked for, four bars at a time
        let mut said_len = String::new();
        if let Some(secs) = target_secs(&t) {
            let want = (secs * spec.bpm / 240.0).round().max(8.0);
            let have: usize = form.iter().map(|s| s.bars).sum();
            let f = want / have as f32;
            for s in form.iter_mut() {
                s.bars = (((s.bars as f32 * f) / 4.0).round() as usize * 4).clamp(4, 64);
            }
            // settle the rest on the longest sections
            for _ in 0..64 {
                let total: f32 = form.iter().map(|s| s.bars).sum::<usize>() as f32;
                let diff = want - total;
                if diff.abs() < 4.0 {
                    break;
                }
                let i = if diff > 0.0 { form.iter().enumerate().filter(|x| x.1.bars < 64).max_by_key(|x| (x.1.bars, usize::MAX - x.0)) } else { form.iter().enumerate().filter(|x| x.1.bars > 4).max_by_key(|x| (x.1.bars, x.0)) }.map(|x| x.0);
                let Some(i) = i else { break };
                if diff > 0.0 {
                    form[i].bars += 4;
                } else {
                    form[i].bars -= 4;
                }
            }
            said_len = format!(", aiming for {}:{:02}", secs as u32 / 60, secs as u32 % 60);
        }
        let total: usize = form.iter().map(|s| s.bars).sum();
        let secs = total as f32 * 240.0 / spec.bpm;
        b.heard.push(format!(
            "form {}: {}, {total} bars ≈ {}:{:02}{said_len}",
            if explicit { "as written" } else { if fits { "this take's own, with your changes" } else { "the usual, with your changes" } },
            form.iter().map(|s| format!("{} {}{}", s.kind, s.bars, if s.only.is_empty() { String::new() } else { format!(" ({} only)", s.only.join("+")) })).collect::<Vec<_>>().join(" · "),
            secs as u32 / 60,
            secs as u32 % 60
        ));
        spec.form = form;
    }
    b
}

/// How many section words a request names ("intro", "pre-chorus", "bridge"…), repeats counted.
pub fn section_count(text: &str) -> usize {
    let t = text.to_lowercase();
    let w = words(&t);
    (0..w.len()).filter(|i| section_at(&w, *i).is_some()).count()
}

/// The nouns that ask for a whole song rather than a loop.
pub const SONG_NOUNS: &[&str] = &["song", "piece", "anthem", "composition", "ballad", "full track", "whole track", "full tune", "score", "soundtrack"];

/// A brief for a new song even without a "make" word: long, names a style or a key, and asks for
/// a song or describes its sections ("A synthwave anthem in D major: intro of pads, then…").
pub fn is_song_brief(text: &str) -> bool {
    let t = text.to_lowercase();
    let n = t.split_whitespace().count();
    let named = crate::lingo::names_a_style(&t, None) || key_in(&t).is_some() || t.contains(" bpm");
    n >= 12 && named && (SONG_NOUNS.iter().any(|x| t.contains(x)) && section_count(&t) >= 1 || section_count(&t) >= 3 || target_secs(&t).is_some())
}

/// A key named in the words: "in D minor", "key of F#", "Bb major".
pub fn key_in(t: &str) -> Option<(u8, bool)> {
    let w: Vec<&str> = t.split(|c: char| c.is_whitespace() || c == ',' || c == '.').filter(|x| !x.is_empty()).collect();
    for (i, x) in w.iter().enumerate() {
        if (*x == "in" || *x == "of") && i + 1 < w.len() {
            let n = w[i + 1];
            if n.len() <= 3 && n.chars().next().is_some_and(|c| "abcdefg".contains(c.to_ascii_lowercase())) && (n.len() > 1 || w.get(i + 2).is_some_and(|m| m.starts_with("maj") || m.starts_with("min") || *m == "m")) {
                return producer::parse_key(&format!("{} {}", n, w.get(i + 2).copied().unwrap_or("")));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::producer::{parse_request, Style};

    fn brief(text: &str) -> (Spec, Brief) {
        let mut spec = parse_request(text);
        let b = read(text, &mut spec);
        (spec, b)
    }
    fn kinds(spec: &Spec) -> Vec<&str> {
        spec.form.iter().map(|s| s.kind.as_str()).collect()
    }

    #[test]
    fn a_written_structure_is_the_form() {
        let (s, b) = brief("lofi in Bb minor at 76 bpm. Structure: intro, verse, chorus, verse, chorus, bridge, chorus, outro.");
        assert_eq!(kinds(&s), ["intro", "verse", "chorus", "verse", "chorus", "bridge", "chorus", "outro"]);
        assert!(b.report().contains("form as written"), "{}", b.report());
        assert_eq!(s.key_name(), "Bb minor");
    }

    #[test]
    fn a_story_is_read_as_a_form_in_its_order() {
        let text = "Compose a cinematic, uplifting synthwave anthem in D major at 108 bpm, about four minutes long. Open with a slow atmospheric intro of warm pads only, \
            then a verse with a pulsing bass and soft drums, a pre-chorus that builds tension, a soaring chorus with a big lead melody, a quiet breakdown with just piano and strings, \
            a key change up for the final chorus, and an outro that fades out. Instruments: lush strings, a grand piano, a funky slap bassline and big gated drums. Hopeful and nostalgic, ending triumphant.";
        let (s, b) = brief(text);
        assert_eq!(s.style, Style::Synthwave);
        assert_eq!(kinds(&s), ["intro", "verse", "prechorus", "chorus", "breakdown", "chorus", "outro"]);
        // the intro is pads (the chords part) only, the breakdown piano and strings only
        assert_eq!(s.form[0].only, ["chords"]);
        let mut bd = s.form[4].only.clone();
        bd.sort();
        assert_eq!(bd, ["chords", "lead"]);
        // a slow (long) intro
        assert!(s.form[0].bars > s.form[6].bars, "{:?}", s.form);
        // the key change lifts the last chorus and the outro after it
        assert_eq!(s.form.iter().map(|x| x.lift).collect::<Vec<_>>(), [0, 0, 0, 0, 0, 2, 2]);
        assert!(s.form[6].fade);
        // about four minutes at 108: 108 bars, within a bar or four
        let bars: usize = s.form.iter().map(|x| x.bars).sum();
        assert!((104..=112).contains(&bars), "{bars}");
        // the instruments
        assert_eq!(b.sounds.get("chords").map(|x| x.as_str()), Some("sounds:Ac Strings Orch"));
        assert_eq!(b.sounds.get("lead").map(|x| x.as_str()), Some("sounds:Grand Piano"));
        assert_eq!(b.sounds.get("bass").map(|x| x.as_str()), Some("sounds:Electric Bass Raw"));
        assert_eq!(b.sounds.get("drums").map(|x| x.as_str()), Some("drums:LD Core Kit"));
        assert!(b.report().contains("no slap bass"), "{}", b.report());
        // hopeful: brighter, and triumphant (outside a section clause) busier
        assert!(s.dark < 0 && s.energy > 0, "{s:?}");
        assert!(!s.breaks, "a breakdown is not a breakbeat");
    }

    #[test]
    fn length_long_intro_and_a_bridge_fit_the_usual_form() {
        let (s, _) = brief("dreamy pop song in E major with a long intro and a bridge, about 3 minutes");
        assert_eq!(kinds(&s), ["intro", "verse", "chorus", "bridge", "chorus", "outro"]);
        assert_eq!(s.form[0].bars, s.form[5].bars * 2);
        let secs = s.form.iter().map(|x| x.bars).sum::<usize>() as f32 * 240.0 / s.bpm;
        assert!((170.0..=190.0).contains(&secs), "{secs}");
        // dreamy = calmer
        assert!(s.energy < 0);
    }

    #[test]
    fn numerals_and_chord_names_become_the_progression() {
        let (s, b) = brief("jazzy lofi in Bb minor using a ii-V-i progression");
        assert_eq!(s.prog, Some([1, 4, 0, 0]));
        assert!(b.report().contains("V played with the key's own chord quality"), "{}", b.report());
        let (s, _) = brief("pop in C major, I V vi IV");
        assert_eq!(s.prog, Some([0, 4, 5, 3]));
        // "I" alone is a pronoun
        assert_eq!(numerals("I want a song"), None);
        let (s, _) = brief("a house song with the chords Am F C G");
        assert_eq!((s.root, s.minor), (9, true));
        assert_eq!(s.prog, Some([0, 5, 2, 6]));
    }

    #[test]
    fn instruments_go_to_the_right_parts() {
        let (_, b) = brief("lofi with rhodes, upright bass and brushed drums, end on a soft piano outro");
        assert_eq!(b.sounds.get("chords").map(|x| x.as_str()), Some("sounds:E-Piano Classic"));
        assert_eq!(b.sounds.get("bass").map(|x| x.as_str()), Some("sounds:Upright Bass"));
        assert_eq!(b.sounds.get("drums").map(|x| x.as_str()), Some("drums:Dry Session Kit"));
        assert_eq!(b.sounds.get("lead").map(|x| x.as_str()), Some("sounds:Grand Piano"));
        // "no piano" is not a piano
        let (_, b) = brief("house track, no piano, with organ");
        assert_eq!(b.sounds.get("chords").map(|x| x.as_str()), Some("sounds:Organ Plush"));
        assert!(!b.sounds.values().any(|v| v.contains("Piano")));
        // "a flute melody" goes to the lead even though nothing else is there
        let (_, b) = brief("ambient with a flute melody and choir");
        assert_eq!(b.sounds.get("lead").map(|x| x.as_str()), Some("sounds:Synthetic Flute"));
        assert_eq!(b.sounds.get("chords").map(|x| x.as_str()), Some("sounds:Choir Pad Avalon"));
    }

    #[test]
    fn moods_lean_the_spec_and_genres_without_a_style_say_so() {
        let (s, _) = brief("a melancholic song");
        assert!(s.minor && s.dark > 0);
        let (s, _) = brief("a happy uplifting song");
        assert!(!s.minor && s.dark < 0);
        let (s, b) = brief("a rock song");
        assert_eq!(s.style, Style::Darkwave);
        assert!(b.report().contains("no rock style yet"), "{}", b.report());
        assert_eq!(s.bpm, Style::Darkwave.default_bpm());
        // a subgenre brings its tempo and sounds
        let (s, b) = brief("a uk drill song with grimy slides");
        assert_eq!((s.style, s.bpm), (Style::Trap, 142.0));
        assert_eq!(b.sounds.get("bass").map(|x| x.as_str()), Some("sounds:Talking 808 Bass"));
        assert!(b.report().contains("drill (on trap"), "{}", b.report());
        // sound slang
        let (_, b) = brief("dubstep with filthy wobbles and supersaws");
        assert_eq!(b.sounds.get("bass").map(|x| x.as_str()), Some("sounds:Dub Wob Bass"));
        assert_eq!(b.sounds.get("lead").map(|x| x.as_str()), Some("sounds:Superstring Lead"));
        // slang leans it
        let (s, _) = brief("make a song that slaps, punchy and grimy");
        assert!(s.energy > 0 && s.dark > 0, "{s:?}");
        // an asked tempo stays
        let (s, _) = brief("a funk song at 112 bpm");
        assert_eq!(s.bpm, 112.0);
    }

    #[test]
    fn target_lengths() {
        assert_eq!(target_secs("about four minutes long"), Some(240.0));
        assert_eq!(target_secs("a 3-minute song"), Some(180.0));
        assert_eq!(target_secs("make it 3:30"), Some(210.0));
        assert_eq!(target_secs("two and a half minutes"), Some(150.0));
        assert_eq!(target_secs("90 seconds of house"), Some(90.0));
        assert_eq!(target_secs("lofi at 85 bpm"), None);
    }

    #[test]
    fn short_requests_keep_the_usual_song() {
        let (s, b) = brief("make a song");
        assert!(s.form.is_empty());
        assert!(b.sounds.is_empty() && b.unmet.is_empty());
        let (s, _) = brief("make a house song");
        assert!(s.form.is_empty());
    }
}
