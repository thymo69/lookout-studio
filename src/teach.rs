//! Questions about the song that's open, answered from the song itself: "why does this chord
//! work", "what is the bass doing", "why does the chorus lift", "what scale is this". No model:
//! the composer knows what it wrote. Every answer ends with one thing to try, in words Lookout
//! understands.

use crate::producer::{chord_pcs_from_name, kind_word, section_spec, sketch, song_plan, Session, Spec};
use crate::theory::{harmony, Mode};

/// Is this a question about the open song (not music in general)?
pub fn asks(l: &str) -> bool {
    let l = l.trim();
    if term(l).is_some() {
        return true;
    }
    let n = l.split_whitespace().count();
    let words: Vec<&str> = l.split(|c: char| !c.is_alphanumeric() && c != '\'').collect();
    let has = |w: &[&str]| words.iter().any(|x| w.contains(x));
    let question = ["why ", "how come ", "explain", "teach me", "what makes ", "what's happening", "whats happening", "what is happening", "tell me about ", "walk me through ", "break down ", "what is the ", "what's the ", "whats the ", "what are the ", "what scale", "what mode", "what chords", "what key", "how does the ", "how is the "].iter().any(|w| l.starts_with(w));
    let about = has(&["chord", "chords", "progression", "harmony", "bass", "bassline", "melody", "lead", "drums", "beat", "groove", "rhythm", "scale", "mode", "key", "structure", "form", "intro", "verse", "chorus", "drop", "bridge", "breakdown", "outro", "song", "track", "sounds", "instruments", "arrangement"]);
    let here = has(&["this", "the", "it", "my", "these", "here", "our"]);
    if question && has(&["mix", "eq", "mixing", "tricks", "touches"]) && here && !has(&["make", "usually", "generally", "sound"]) {
        return true;
    }
    // "make" and friends ask for a change, "mix" for a check
    question && about && here && n <= 14 && !has(&["make", "mix", "usually", "generally", "most", "should"])
}

struct Chord {
    label: String,
    semis: u8,
    third: u8,
    fifth: u8,
    pcs: Vec<u8>,
    name: String,
    /// its notes, spelled as the chord spells them
    notes: Vec<String>,
}

fn note(pc: u8, s: &Spec) -> String {
    crate::harmony::spelled(pc % 12, s)
}

/// The progression as it goes round: a numeral and the notes of each chord.
fn chords(s: &Spec) -> Vec<Chord> {
    let named = |pcs: Vec<u8>, label: Option<String>| {
        let semis = (pcs[0] + 12 - s.root) % 12;
        let has = |i: u8| pcs.contains(&((pcs[0] + i) % 12));
        let third = if has(4) { 4 } else if has(3) { 3 } else { 0 };
        let fifth = if has(7) { 7 } else if has(6) { 6 } else { 0 };
        let label = label.unwrap_or_else(|| {
            let (flat, d) = [("", "I"), ("b", "II"), ("", "II"), ("b", "III"), ("", "III"), ("", "IV"), ("b", "V"), ("", "V"), ("b", "VI"), ("", "VI"), ("b", "VII"), ("", "VII")][semis as usize];
            format!("{flat}{}{}", if third == 3 { d.to_lowercase() } else { d.to_string() }, if fifth == 6 { "°" } else { "" })
        });
        let (mut name, notes) = crate::harmony::spell_chord(&label, &pcs, s);
        if s.heard.is_some() {
            // your chords keep the names you gave them
            name = crate::producer::spell(&crate::producer::chord_name(&pcs), s.flat_key());
        }
        Chord { label, semis, third, fifth, name, notes, pcs }
    };
    let rolled = s.roll.as_ref().filter(|r| !r.prog.is_empty() && s.prog.is_none() && s.heard.is_none());
    let v: Vec<Chord> = match (rolled, harmony(s)) {
        (Some(r), Some(_)) => {
            use crate::harmony::{level, notes, numerals};
            numerals(r).into_iter().map(|n| named(notes(&n, s.root, r.mode, level(r), s.style.fifths()), Some(n))).collect()
        }
        _ => sketch(s).chords.iter().filter_map(|n| chord_pcs_from_name(n)).filter(|p| !p.is_empty()).map(|p| named(p, None)).collect(),
    };
    let mut out: Vec<Chord> = Vec::new();
    for c in v {
        if out.last().is_none_or(|p| p.pcs != c.pcs) {
            out.push(c);
        }
    }
    out.truncate(8);
    out
}

/// What a chord does in its key.
fn job(c: &Chord, next: Option<&Chord>, s: &Spec) -> String {
    let n = |i: u8| note(s.root + i, s);
    let home = n(0);
    let falls = next.is_some_and(|x| (c.semis + 5) % 12 == x.semis);
    let to = next.map(|x| x.name.as_str()).unwrap_or("the next chord");
    if c.label.contains("sus") {
        return if c.label.contains("sus4") { format!("suspended: its {} sits where the third belongs and wants to sink into it, so it waits", c.notes[1]) } else { format!("suspended: {} instead of a third leaves it open, neither major nor minor", c.notes[1]) };
    }
    if c.label.starts_with("bII7") {
        return format!("a tritone sub: it stands in for the chord that would pull to {to}, shares the two notes that do the pulling, and slides in from a semitone above");
    }
    if c.label.starts_with("V/") {
        return format!("a visitor from outside the key: it acts as the pulling chord of {to}, its {} leading in by a semitone, so that one arrives like a small home", c.notes.get(1).cloned().unwrap_or_default());
    }
    if c.third == 0 {
        return "a bare fifth: neither happy nor sad, just weight".into();
    }
    match (c.semis, c.third, s.minor) {
        (0, 3, true) | (0, 4, false) => "home: every other chord is heard as a distance from it".into(),
        (7, 4, _) => format!("the chord that pulls: its {} sits a semitone under {home} and wants to go up to it", n(11)),
        (7, 3, _) => format!("a soft fifth chord: with {} instead of {} it leans home without insisting", n(10), n(11)),
        (5, 4, false) => format!("one step out: it shares {home} with home, so it feels open, not tense"),
        (5, 4, true) => format!("major where a sad key would have minor: its {} is the bright note that makes this mode dorian", n(9)),
        (5, 3, false) => format!("borrowed from {home} minor: its {} drops a semitone to {}, the classic bittersweet move", n(8), n(7)),
        (5, 3, true) => "the gentle way out of a minor home: darker, not tenser".into(),
        (9, 3, false) => format!("the sad twin of home: it shares {home} and {} with it, so the mood turns while the notes barely move", n(4)),
        (2, 3, _) if falls => "sets up the next chord: its root falls a fifth, the strongest step there is".into(),
        (2, 3, true) => format!("only in dorian: its {} is brighter than plain minor allows", n(9)),
        (2, 3, false) => "a softer cousin of the fourth chord, one note different".into(),
        (_, 4, _) if falls && ![0, 3, 5, 8, 10].contains(&c.semis) => format!("a visitor from outside the key: it acts as the pulling chord of {}, so that one arrives like a small home", next.map(|x| x.name.as_str()).unwrap_or("the next")),
        (2, 4, _) => format!("major on the second step: its {} is the raised fourth, lydian's floating note", n(6)),
        (4, 3, false) => format!("between home and its fifth: it shares two notes with home but leaves {home} out, so it hovers"),
        (8, 4, true) => format!("shares {home} and {} with home but swaps the floor for {}: wide and a little heroic", n(3), n(8)),
        (8, 4, false) => format!("borrowed from {home} minor: a sudden wide door"),
        (10, 4, _) => format!("a whole step under home: it walks back up to {home} instead of being pulled there"),
        (3, 4, _) => "the bright relative: the same notes as the minor key, heard from its sunny side".into(),
        (1, 4, _) => format!("a semitone above home: it presses down on {home}, the darkest step there is"),
        (8, 3, _) | (4, 4, _) | (6, _, _) => "from outside the key on purpose: only a note or two moves, and by the smallest step, so it feels like a change of light".into(),
        _ if c.fifth == 6 => "unstable: its narrowed fifth can't rest, so it has to move on".into(),
        _ => "a colour chord: it's here for how it moves, not for where it leads".into(),
    }
}

/// How one chord becomes the next: what stays and what slides.
fn step(a: &Chord, b: &Chord) -> String {
    let stay: Vec<String> = b.pcs.iter().zip(&b.notes).filter(|p| a.pcs.contains(p.0)).map(|p| p.1.clone()).collect();
    let slide: Vec<String> = a.pcs.iter().zip(&a.notes).filter(|p| !b.pcs.contains(p.0)).filter_map(|(p, from)| b.pcs.iter().zip(&b.notes).find(|q| [1, 11].contains(&((q.0 + 12 - p) % 12)) && !a.pcs.contains(q.0)).map(|q| format!("{from} slides to {}", q.1))).collect();
    let mut v = Vec::new();
    if !stay.is_empty() {
        v.push(format!("{} stay{}", stay.join(" and "), if stay.len() == 1 { "s" } else { "" }));
    }
    v.extend(slide);
    if v.is_empty() { "every note moves, so it lands like a jump".into() } else { v.join(", ") }
}

fn mode_says(m: Mode, s: &Spec) -> String {
    let n = |i: u8| note(s.root + i, s);
    match m {
        Mode::Ionian => format!("plain major: {} right under the root makes endings sound finished", n(11)),
        Mode::Mixolydian => format!("major with a lowered seventh ({} instead of {}): bright but earthy, it never sounds too neat", n(10), n(11)),
        Mode::Lydian => format!("major with a raised fourth ({}): bright and floating, it avoids settling", n(6)),
        Mode::Aeolian => format!("natural minor: {} and {} pull downwards", n(3), n(8)),
        Mode::Dorian => format!("minor with a bright sixth ({} instead of {}): sad but moving", n(9), n(8)),
        Mode::Phrygian => format!("minor with {} a semitone above the root: tense and dark", n(1)),
        Mode::HarmonicMinor => format!("minor with a raised seventh ({}): that wide gap below it is the dramatic, old-world sound", n(11)),
        Mode::MelodicMinor => format!("minor below, major above ({} and {}): it can climb home smoothly, the jazz minor", n(9), n(11)),
        Mode::PhrygianDominant => format!("a major third over a flat second ({} and {}): the wide step between them is the flamenco and desert sound", n(4), n(1)),
    }
}

/// Theory words and what they mean: (names, meaning, an example as numerals, something to try). The example
/// is played out in the open song's key. "m:" and "M:" give one for minor and one for major.
type Term = (&'static [&'static str], &'static str, &'static str, &'static str);
#[rustfmt::skip]
const TERMS: &[Term] = &[
    (&["secondary dominant", "applied dominant", "applied chord"], "A chord from outside the key that acts as the pulling chord of some chord other than home. For a moment that chord feels like a small home.", "M:I V7/vi vi|m:i V7/iv iv", "add a secondary dominant"),
    (&["tritone sub", "tritone substitution"], "The pulling chord swapped for the dominant seventh a tritone away. Both hold the same two restless notes, so it still pulls, but the bass slides down a semitone.", "M:ii7 bII7 Imaj7|m:ii° bII7 i7", "add a tritone sub"),
    (&["borrowed chord", "modal interchange", "modal mixture", "parallel minor", "parallel key"], "A chord taken from the major or minor key on the same home note. Home stays put and the light changes.", "M:I IV iv I|m:i IV i", "add a borrowed chord"),
    (&["ii-v-i", "ii v i", "two five one", "2 5 1", "2-5-1"], "Away, pull, home: each root falls a fifth into the next. It's the backbone of jazz.", "M:ii7 V7 Imaj7|m:ii° V7 i7", "add a turnaround"),
    (&["sus chord", "suspended chord", "suspension"], "A chord with its third held back, a fourth or a second in its place. It sounds like a held breath until the third arrives.", "V7sus4 V7", "add a sus chord"),
    (&["plagal cadence", "plagal"], "Ending by sinking from the fourth chord to home, the amen at the end of a hymn. Softer than the fifth's pull.", "M:IV I|m:iv i", "plagal cadence"),
    (&["deceptive cadence", "deceptive"], "The pull home that lands on another chord instead. The ear expected home, so the song has to go on.", "M:V7 vi|m:V7 bVI", "deceptive cadence"),
    (&["backdoor cadence", "backdoor"], "Coming home from a whole step below, with chords borrowed from the flat side: no leading note, just a warm rise.", "M:iv bVII7 I|m:bVI bVII i", "backdoor cadence"),
    (&["cadence"], "The way a phrase ends, like punctuation: the fifth chord to home is a full stop, stopping on the fifth is a comma, landing elsewhere is a raised eyebrow.", "M:V7 I|m:V7 i", "plagal cadence"),
    (&["inversion", "slash chord"], "A chord with a note other than its root at the bottom. Written with a slash, it lets the bass move by step under chords that jump.", "", "use slash chords"),
    (&["voice leading"], "Moving each note of a chord to the nearest note of the next. The fewer and smaller the moves, the smoother it sounds. Lookout picks its voicings that way, the top note most carefully of all.", "", "use slash chords"),
    (&["ninth chord", "9th chord", "extension", "extended chord", "eleventh", "thirteenth"], "Thirds stacked past the seventh: ninth, eleventh, thirteenth. They add colour without changing what the chord does.", "M:Imaj9 ii9 V13|m:i9 V7b9", "richer chords"),
    (&["seventh chord", "7th chord"], "A triad with one more third on top. A major seventh glows, a minor one softens, and on the fifth chord it adds the note that pulls home.", "M:Imaj7 vi7 V7|m:i7 V7", "richer chords"),
    (&["triad"], "Three notes: a root, a third that says major or minor, and a fifth that steadies it.", "M:I vi IV|m:i iv bVI", "simpler chords"),
    (&["key change", "modulation", "modulate"], "Moving home to another note. It works best when the bar before plays the new key's own fifth chord, so you hear the door open.", "", "add a key change"),
    (&["tension and release", "tension"], "Some chords sit still and some want to move. The fifth chord holds the note a semitone under home and the ear waits for it. Music is mostly making that wait longer or shorter.", "M:V7sus4 V7 I|m:V7sus4 V7 i", "add a sus chord"),
    (&["circle of fifths"], "The twelve keys in a ring, each a fifth from the next. Neighbours share all their notes but one, and chords that fall round the ring always sound like they're going somewhere.", "M:vi ii V I|m:i iv bVII bIII", "add a turnaround"),
    (&["relative minor", "relative major", "relative key"], "Two keys with the same notes and a different home.", "M:I vi|m:i bIII", "make it brighter"),
    (&["leading note", "leading tone"], "The note a semitone under home. It has only one place to go, and that's most of what makes the fifth chord pull.", "M:V7 I|m:V7 i", "add a sus chord"),
    (&["appoggiatura", "leaning note"], "A note beside the one you want, on the beat, that then gives way to it. It's the ache in most slow melodies.", "", "more expressive melody"),
    (&["passing note", "passing tone", "passing chord"], "Something on the way between two places that belong. It's allowed to clash because it doesn't stay.", "", "add a secondary dominant"),
    (&["tresillo"], "Three hits across two beats' worth of eighths, 3 + 3 + 2. It leans against the beat, and half the world's dance music is built on it.", "", "busier"),
    (&["syncopation"], "Hits where the beat isn't. The body fills in the missing beat, and that's what makes it move.", "", "busier"),
    (&["sample flip", "flipping a sample", "flip a sample", "sample chopping", "chopping a sample"], "Cutting a recording into slices and playing them as something new: another order, another pitch, another rhythm. The ear knows the voice but not the tune.", "", "flip a vocal sample"),
    (&["reese", "reese bass"], "A low held note made of saws slightly out of tune with each other, so it churns by itself. Jungle and garage live on it.", "", "make it a long reese bass"),
    (&["trance gate", "gate"], "A held sound switched on and off in rhythm. The chord stays, the rhythm is cut out of it.", "", "gate the chords"),
    (&["fake drop"], "The build ends, one hit lands, then nothing for a moment. The real drop hits harder because the first one didn't come.", "", "add a fake drop"),
    (&["half time", "halftime"], "The snare moves to the third beat, so the drums feel half as fast while everything else keeps running.", "", "half time switch"),
    (&["2 step", "two step", "2-step"], "A garage beat with kicks left out, so the bass and hats have to carry you over the hole.", "", "a skippy bass line"),
    (&["rolling bass", "rolling bassline"], "Bass in 16ths that leaves room for every kick. The two never touch, so both can be loud.", "", "a rolling bass line"),
    (&["polyrhythm"], "Two ways of counting at once, like threes over fours. They drift apart and meet again, and the meeting is the reward.", "", "add a polyrhythm"),
    (&["chord progression"], "Chords in an order that leaves home, builds a pull, and comes back or refuses to.", "M:I IV V I|m:i iv V i", "new chords"),
    (&["dorian"], "Minor with a raised sixth: sad but moving. Its fourth chord is major.", "i IV", "make it dorian"),
    (&["mixolydian"], "Major with a lowered seventh: bright and earthy. Its home from home is the chord a whole step below.", "I bVII IV", "make it mixolydian"),
    (&["phrygian dominant"], "Phrygian with a major third: the flamenco and desert scale.", "I bII", "make it phrygian dominant"),
    (&["melodic minor", "jazz minor"], "Minor with the sixth and seventh of major, so a tune can climb home by step.", "i IV V", "make it melodic minor"),
    (&["harmonic minor"], "Minor with a raised seventh, so its fifth chord pulls as hard as a major key's.", "i iv V i", "make it harmonic minor"),
    (&["phrygian"], "Minor with a second step only a semitone up: tense and dark.", "i bII", "make it phrygian"),
    (&["lydian"], "Major with a raised fourth: bright and weightless.", "I II", "make it lydian"),
];

/// The theory word a question is about ("what is a tritone sub"), if it's asking what one is.
fn term(l: &str) -> Option<&'static Term> {
    let l = l.trim().trim_end_matches(['?', '!', '.']);
    let ask = ["what is a ", "what is an ", "what is ", "what's a ", "what's an ", "what's ", "whats a ", "whats ", "what are ", "what does ", "explain what ", "explain ", "teach me about ", "teach me ", "tell me about ", "define ", "how does a ", "how does ", "how do "];
    let rest = ask.iter().find_map(|a| l.strip_prefix(a))?;
    // "the", "this" and "my" are about the song, unless the word is one that has only one
    if rest.split_whitespace().count() > 6 || rest.split(' ').any(|w| ["this", "my", "here", "our"].contains(&w)) || rest.starts_with("the ") && !rest.starts_with("the circle") {
        return None;
    }
    let t = format!(" {} ", rest.replace(['?', ','], " "));
    TERMS.iter().find(|x| x.0.iter().any(|w| t.contains(&format!(" {w} ")) || t.contains(&format!(" {w}s "))))
}

pub fn is_term(l: &str) -> bool {
    term(l).is_some()
}

/// The same with no song open: in C major.
pub fn in_c(q: &str) -> String {
    let s = Spec { root: 0, minor: false, roll: None, ..crate::producer::parse_request("a pop sketch in C major") };
    term(&q.to_lowercase()).map(|t| lesson(t, &s).replace("On your song's home note, C", "In C")).unwrap_or_default()
}

fn lesson(t: &Term, s: &Spec) -> String {
    let mut out = vec![t.1.to_string()];
    let eg = t.2.split('|').find_map(|x| x.strip_prefix(if s.minor { "m:" } else { "M:" }).or((!x.contains(':')).then_some(x))).unwrap_or("");
    if !eg.is_empty() {
        let mode = if s.minor { Mode::Aeolian } else { Mode::Ionian };
        let ch: Vec<(String, Vec<String>)> = eg.split(' ').map(|n| crate::harmony::spell_chord(n, &crate::harmony::notes(n, s.root, mode, 0, false), s)).collect();
        out.push(format!("On your song's home note, {}: {}.", crate::harmony::tonic(s), ch.iter().map(|c| format!("{} ({})", c.0, c.1.join(" "))).collect::<Vec<_>>().join(" → ")));
    }
    if let Some(r) = &s.roll {
        if let Some(m) = crate::harmony::MOVES.iter().find(|m| r.moves.iter().any(|x| x == m.name) && m.says.contains(t.0[0])) {
            out.push(format!("This song has {}. Try: \"explain the chords\" to see where.", m.says.split(':').next().unwrap_or(m.says)));
            return out.join("\n");
        }
    }
    out.push(format!("Try: \"{}\", and listen for what changes.", t.3));
    out.join("\n")
}

/// Things to try, each something Lookout can do.
#[cfg(test)]
const TRY: &[&str] = &["make it dorian", "make it brighter", "swap the chords for a pad", "busier", "sparser", "swap the lead for bells", "add a bridge", "another take", "richer chords", "simpler chords", "add a secondary dominant"];

/// The section a question names, or the one at `at` beats into the song, else the whole.
fn section_of(q: &str, sess: &Session, at: Option<f32>) -> Option<(String, Spec, Option<usize>)> {
    let plan = song_plan(&sess.spec);
    if sess.song.is_empty() {
        return None;
    }
    let lifted = |i: usize| {
        let (mut s, _) = section_spec(&sess.spec, kind_word(&plan[i].kind));
        s.root = (s.root + plan[i].lift) % 12;
        s.bars = plan[i].bars.max(1);
        s
    };
    if let Some(i) = plan.iter().position(|x| q.contains(x.kind.as_str())) {
        return Some((plan[i].kind.clone(), lifted(i), None));
    }
    let at = at?;
    let mut t = 0.0;
    for (i, sec) in plan.iter().enumerate() {
        let len = sec.bars as f32 * 4.0;
        if at < t + len {
            return Some((sec.kind.clone(), lifted(i), Some(((at - t) / 4.0) as usize)));
        }
        t += len;
    }
    None
}

/// Answer a question about the song. `at` = where it is playing, in beats, if it is.
pub fn answer(q: &str, sess: &Session, at: Option<f32>) -> String {
    let l = q.to_lowercase();
    if let Some(t) = term(&l) {
        return lesson(t, &sess.spec);
    }
    let words: Vec<&str> = l.split(|c: char| !c.is_alphanumeric()).collect();
    let has = |w: &[&str]| words.iter().any(|x| w.contains(x));
    if has(&["mix", "eq", "mixing", "tricks", "touches"]) {
        return crate::engineer::explain(sess);
    }
    let now = has(&["this", "that", "here"]);
    let sec = section_of(&l, sess, at.filter(|_| now));
    let s = sec.as_ref().map(|x| x.1.clone()).unwrap_or_else(|| sess.spec.clone());
    let place = sec.as_ref().map(|x| format!("the {}", x.0)).unwrap_or_else(|| "this".into());
    let roll = s.roll.as_ref();
    let c = chords(&s);
    let mut out = Vec::new();
    let tip;
    if has(&["structure", "form", "arrangement"]) || sec.is_some() && !has(&["chord", "chords", "progression", "harmony", "bass", "bassline", "melody", "lead", "drums", "beat", "groove", "rhythm", "scale", "mode", "key"]) {
        let plan = song_plan(&sess.spec);
        if let Some((kind, sp, _)) = &sec {
            let v = section_spec(&sess.spec, "verse").0;
            let (a, b) = (chords(&v), chords(sp));
            let names = |c: &[Chord]| c.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(" ");
            out.push(match kind.as_str() {
                "chorus" | "drop" => "It lifts because everything arrives at once: every part plays, the melody sits higher, and the drums get busier.".to_string(),
                "breakdown" => "It drops the drums and bass. You only miss the low end once it's gone, and that makes its return hit harder.".into(),
                "prechorus" => "It holds back: no melody and chords that don't come home, so the next section feels like the answer.".into(),
                "bridge" => "It changes the subject: new chords and fewer parts, so the last chorus sounds fresh again.".into(),
                "intro" => "It gives you the chords before the bass, so when the low end enters you feel it.".into(),
                "outro" => "It takes the melody away and ends on home, so the song closes instead of stopping.".into(),
                "solo" => "The melody takes over while the band pushes a little harder underneath.".into(),
                _ => "It's the ground everything else is measured against: the main chords, no melody yet.".into(),
            });
            if names(&a) != names(&b) && kind != "verse" {
                out.push(format!("Its chords are {}; the verse has {}.", names(&b), names(&a)));
            }
        } else {
            out.push(format!("The shape: {}.", plan.iter().map(|x| format!("{} {}", x.kind, x.bars)).collect::<Vec<_>>().join(" → ")));
            out.push("Lengths are in bars. Each quiet section is there to make the loud one after it feel bigger.".into());
        }
        tip = "add a bridge";
    } else if has(&["bass", "bassline"]) {
        let kind = roll.map(|r| r.bass).unwrap_or(0);
        out.push(match kind {
            1 => format!("The bass stays on {} while the chords move over it. Each chord rubs against that one note differently, which is where the tension comes from.", note(s.root, &s)),
            2 => "It walks: a note on every beat, stepping through the chord and arriving next to the following root. That's what makes it swing forward.".to_string(),
            3 => "It plays with the kick, hit for hit, so the two sound like one big instrument.".into(),
            4 => "It plays a tresillo, 3 + 3 + 2: the hits land across the beat, which is why it makes you move.".into(),
            k if crate::bass::why(k).is_some() => format!("It's {}. {}", crate::bass::name(k), crate::bass::why(k).unwrap()),
            _ => format!("It plays the {} way: mostly the root of each chord, so your ear always knows where the harmony is.", s.style.name()),
        });
        let turned: Vec<String> = harmony(&s).unwrap_or_default().iter().filter(|b| b.bass != b.first[0]).map(|b| format!("{}{}/{}", note(b.first[0], &s), crate::harmony::suffix(&b.first), note(b.bass, &s))).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        if !turned.is_empty() {
            out.push(format!("It doesn't always take the root: in {} it plays the third, so the line moves by step.", turned.join(" and ")));
        } else if let ([a, b, ..], true) = (&c[..], kind != 1) {
            out.push(format!("Listen for the root moving from {} to {} as {} becomes {}.", note(a.pcs[0], &s), note(b.pcs[0], &s), a.name, b.name));
        }
        tip = "sparser";
    } else if has(&["melody", "lead"]) {
        match roll {
            Some(r) => {
                out.push(format!("It's built from one small idea of {} notes. The first bar states it, then it {}.", r.motif.len(), ["comes back as it was, so you remember it", "answers itself a step lower", "answers itself a step higher, which builds", "answers itself upside down"][r.answer as usize % 4]));
                out.push("On the strong beats it lands on notes of the chord; the notes in between are what give it movement.".into());
                if r.lean {
                    out.push("It also leans: on some long notes it touches the one above first and then gives way. That small ache is called an appoggiatura.".into());
                }
                if r.treat == 3 {
                    out.push("In this section the same idea is raised, so it feels like a peak.".into());
                }
            }
            None => out.push("It leans on notes of the chord on the strong beats and passes between them on the weak ones.".into()),
        }
        tip = "swap the lead for bells";
    } else if has(&["drums", "beat", "groove", "rhythm"]) {
        let sw = roll.map(|r| r.swing).unwrap_or(0.0);
        out.push(format!("{} BPM {}.", s.bpm.round(), if s.style == crate::producer::Style::House || s.style == crate::producer::Style::DarkTechno { "with the kick on every beat: steady floor, and the interest is in the hats and off-beats" } else { "with the backbeat on two and four: the kick asks, the snare answers" }));
        if sw > 0.02 {
            out.push(format!("Every second eighth comes about {:.0}% of a beat late. That lateness is the swing.", sw * 100.0));
        } else {
            out.push("The grid is straight, so any push you feel comes from the quiet notes between the hits.".into());
        }
        if roll.is_some_and(|r| r.wabi) {
            out.push("It also drifts and drops notes on purpose: that's the wabi-sabi.".into());
        }
        tip = "busier";
    } else if has(&["sounds", "instruments"]) {
        let sounds = roll.map(|r| r.sounds.clone()).unwrap_or_default();
        let on = |p: &str| sess.sounds.get(p).or(sounds.get(p)).map(|x| x.split_once(':').map(|y| y.1).unwrap_or(x).to_string());
        for (p, why) in [("bass", "holds the floor"), ("chords", "fills the middle"), ("lead", "says the tune, so it has to cut through")] {
            if let Some(n) = on(p) {
                let sound = sess.sounds.get(p).or(sounds.get(p)).map(|x| x.as_str()).unwrap_or("");
                let kind = if sound.starts_with("mine:") { "one of your samples" } else { "an instrument" };
                let because = crate::dig::why(&s, p, sound).filter(|_| !sess.sounds.contains_key(p)).map(|w| format!(" It's {kind} because: {w}.")).unwrap_or_default();
                out.push(crate::dig::clean(&format!("{n} on the {p}: it {why}.{because}")));
            }
        }
        if out.is_empty() {
            out.push("I only know about the sounds I picked myself, and there are none in this one.".into());
        }
        tip = "swap the chords for a pad";
    } else if has(&["scale", "mode", "key"]) {
        let m = roll.map(|r| r.mode).filter(|m| m.minor() == s.minor).unwrap_or(if s.minor { Mode::Aeolian } else { Mode::Ionian });
        out.push(format!("{} {}: {}.", note(s.root, &s), m.name(), s.scale().iter().map(|i| note(s.root + i, &s)).collect::<Vec<_>>().join(" ")));
        out.push(format!("It's {}.", mode_says(m, &s)));
        tip = if m == Mode::Dorian { "make it brighter" } else { "make it dorian" };
    } else {
        // the chords: the one playing now, or the whole round
        let bar_now = sec.as_ref().and_then(|x| x.2).or(at.filter(|_| now && sess.song.is_empty()).map(|t| (t / 4.0) as usize % s.bars.max(1)));
        let one = bar_now.filter(|_| has(&["chord"])).and_then(|b| {
            let pcs = harmony(&s).and_then(|h| h.get(b).map(|x| x.first.clone()))?;
            c.iter().position(|x| x.pcs[0] == pcs[0] && x.pcs == pcs)
        });
        if c.is_empty() {
            return "I can't read this one's chords, so I'd only be guessing.".into();
        }
        let next = |i: usize| c.get((i + 1) % c.len()).filter(|_| c.len() > 1);
        if let Some(i) = one {
            let x = &c[i];
            out.push(format!("Right now it's {} ({} in {}), in {place}: {}.", x.name, x.label, s.key_name(), job(x, next(i), &s)));
            let prev = &c[(i + c.len() - 1) % c.len()];
            if c.len() > 1 {
                out.push(format!("Coming from {}: {}.", prev.name, step(prev, x)));
            }
        } else {
            out.push(format!("{} goes {} in {}:", if place == "this" { "The progression".into() } else { let mut p = place.clone(); p[..1].make_ascii_uppercase(); p }, c.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(" → "), s.key_name()));
            for (i, x) in c.iter().enumerate() {
                if c[..i].iter().all(|y| y.pcs != x.pcs) {
                    out.push(format!("  {} ({}): {}", x.name, x.label, job(x, next(i), &s)));
                }
            }
            if c.len() > 1 {
                let (a, b) = (&c[0], &c[1]);
                out.push(format!("Listen to {} becoming {}: {}.", a.name, b.name, step(a, b)));
            }
        }
        if let Some(r) = roll.filter(|r| r.cadence > 0 && s.bars >= 4) {
            let how = if r.cadence == 2 { "It ends on the pull and leaves the door open, so the next section answers it.".to_string() } else { format!("It ends with {}.", crate::harmony::CLOSES[if r.wabi { 6 } else { r.close as usize % crate::harmony::CLOSES.len() }].0) };
            out.push(how);
        }
        tip = if s.style.fifths() || roll.is_none() { if roll.is_some_and(|r| r.mode == Mode::Dorian) { "make it brighter" } else { "make it dorian" } } else { match roll.map(crate::harmony::level) {
            Some(0) => "richer chords",
            Some(3) => "simpler chords",
            _ => "add a secondary dominant",
        } };
    }
    out.push(format!("Try: \"{tip}\", and listen for what changes."));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::producer::{parse_request, revise, Style};
    use crate::theory::Rand;
    use std::collections::BTreeMap;

    fn song(prog: &str, mode: Mode, root: u8) -> Session {
        let mut s = parse_request("a pop song in C major");
        s.root = root;
        crate::theory::roll_music(&mut s, "", String::new(), None, &BTreeMap::new(), &[], &mut Rand(4));
        s.minor = mode.minor();
        let r = s.roll.as_mut().unwrap();
        (r.mode, r.prog, r.pace, r.sevenths, r.wabi, r.genre) = (mode, prog.into(), 0, false, false, String::new());
        (r.moves, r.color, r.slash, r.lean) = (Vec::new(), 0, false, false);
        let mut sess = Session::new(s, 0);
        sess.song = song_plan(&sess.spec).iter().enumerate().map(|(i, x)| (i, x.bars as f32 * 4.0)).collect();
        sess
    }

    #[test]
    fn the_theory_is_right() {
        let a = answer("why do the chords work", &song("I V vi IV", Mode::Ionian, 0), None);
        assert!(a.contains("C → G → Am → F") && a.contains("its B sits a semitone under C"), "{a}");
        assert!(a.contains("it shares C and E with it"), "{a}");
        assert!(a.contains("G stays") && a.contains("C slides to B"), "{a}");
        // borrowed, secondary dominant, dorian fourth, phrygian second
        let a = answer("explain the chords", &song("I V/vi vi iv", Mode::Ionian, 0), None);
        assert!(a.contains("the pulling chord of Am") && a.contains("borrowed from C minor: its G# drops a semitone to G") || a.contains("its Ab drops"), "{a}");
        let a = answer("explain the chords", &song("i IV i bII", Mode::Dorian, 9), None);
        assert!(a.contains("its F# is the bright note") && a.contains("a semitone above home: it presses down on A"), "{a}");
        let a = answer("what scale is this", &song("i IV i IV", Mode::Dorian, 9), None);
        assert!(a.contains("A dorian: A B C D E F# G"), "{a}");
    }

    #[test]
    fn it_knows_where_the_song_is() {
        let s = song("I V vi IV", Mode::Ionian, 0);
        let plan = song_plan(&s.spec);
        let verse = plan.iter().take_while(|x| x.kind != "verse").map(|x| x.bars).sum::<usize>() as f32 * 4.0;
        let a = answer("why does this chord work", &s, Some(verse + 5.0));
        assert!(a.starts_with("Right now it's G (V in C major), in the verse") && a.contains("Coming from C"), "{a}");
        assert!(answer("why does the chorus feel bigger", &s, None).contains("everything arrives at once"));
        assert!(answer("explain the structure", &s, None).contains("→"));
    }

    #[test]
    fn every_answer_ends_with_something_lookout_can_do() {
        for t in TRY {
            let mut s = song("I V vi IV", Mode::Ionian, 0);
            assert!(!revise(&mut s, t).is_empty(), "{t}");
            if *t == "make it dorian" {
                assert!(revise(&mut s.clone(), "what is dorian").is_empty());
                assert_eq!(revise(&mut s.clone(), "make it dorian"), ["it's dorian already"]);
                assert!(s.spec.minor && s.spec.roll.as_ref().unwrap().mode == Mode::Dorian);
            }
        }
        for st in Style::ALL {
            let mut sess = Session::new(crate::producer::parse_as("8 bars", st, None), 0);
            for q in ["why do the chords work", "what is the bass doing", "explain the melody", "explain the drums", "what scale is this", "what are the instruments", "explain the structure"] {
                let a = answer(q, &sess, None);
                assert!(TRY.iter().any(|t| a.contains(&format!("Try: \"{t}\""))), "{q}: {a}");
            }
            sess.spec.heard = Some(vec!["Am".into(), "F".into()]);
            assert!(answer("explain the chords", &sess, None).contains("Am → F"));
        }
    }

    #[test]
    fn theory_words_are_answered_in_the_songs_key() {
        let s = song("I V vi IV", Mode::Ionian, 0);
        for (q, want) in [("what is a secondary dominant?", "C (C E G) → E7 (E G# B D) → Am (A C E)"), ("what's a tritone sub", "Dm7 (D F A C) → Db7 (Db F Ab Cb)"), ("explain plagal cadences", "F (F A C) → C"), ("what is phrygian dominant", "flamenco")] {
            assert!(asks(q), "{q}");
            assert!(answer(q, &s, None).contains(want), "{q}: {}", answer(q, &s, None));
        }
        // every lesson ends in something Lookout does, and no example is broken
        for t in TERMS {
            for (p, m) in [("I V vi IV", Mode::Ionian), ("i iv bVI v", Mode::Aeolian)] {
                let mut x = song(p, m, 7);
                x.spec.form.iter_mut().for_each(|s| s.lift = 0);
                assert!(!revise(&mut x, t.3).is_empty(), "{} in {}", t.3, m.name());
                let a = lesson(t, &x.spec);
                assert!(t.2.is_empty() || a.contains("home note, G"), "{a}");
            }
            for n in t.2.split(['|', ' ']).map(|n| n.trim_start_matches("m:").trim_start_matches("M:")).filter(|n| !n.is_empty()) {
                assert!(crate::harmony::read(n).is_some(), "{n}");
            }
        }
        for q in ["what is the bass doing", "explain the chords", "what is the tension in this song", "add a tritone sub", "explain my cadence"] {
            assert!(term(q).is_none(), "{q}");
        }
    }

    #[test]
    fn only_questions_about_this_song() {
        for q in ["why does this chord work", "explain the chords", "what's the bass doing in the verse", "why does the chorus lift", "what scale is this song in", "teach me about this song"] {
            assert!(asks(q), "{q}");
        }
        for q in ["why is the sky blue", "make the chorus darker", "what key is a song in usually when it is sad", "how does the mix sound", "who painted the mona lisa", "explain quantum physics to me"] {
            assert!(!asks(q), "{q}");
        }
    }
}
