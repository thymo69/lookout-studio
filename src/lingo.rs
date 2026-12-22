//! The words producers use for genres, subgenres, their sounds and their slang. A subgenre sits
//! on one of the producer's styles (drill on trap, liquid on jungle, UK garage on house) and
//! brings its own tempo, mood and Live Lite sounds. When nothing names a style, cues in the words
//! (four on the floor, 808s, a tempo) pick one; slang ("slaps", "grimy") is read by `brief`; with no cue at all the sky does: there is no
//! default style.

use crate::producer::Style;

/// A subgenre: what it's called, the style it's built on, its tempo, mode (None = either), how
/// busy and dark it leans, its sounds (part, "category:Live Lite name"), whether it wants a
/// chopped breakbeat, and how it's described in the report.
pub struct Genre {
    pub names: &'static [&'static str],
    pub base: Style,
    pub bpm: f32,
    pub minor: Option<bool>,
    pub energy: i8,
    pub dark: i8,
    pub sounds: &'static [(&'static str, &'static str)],
    pub breaks: bool,
    pub about: &'static str,
}

pub const fn g(names: &'static [&'static str], base: Style, bpm: f32, minor: Option<bool>, energy: i8, dark: i8, sounds: &'static [(&'static str, &'static str)], breaks: bool, about: &'static str) -> Genre {
    Genre { names, base, bpm, minor, energy, dark, sounds, breaks, about }
}

const M: Option<bool> = Some(true);
const MAJ: Option<bool> = Some(false);
const ANY: Option<bool> = None;
use Style::*;

pub const GENRES: &[Genre] = &[
    // hip hop and its children
    g(&["boom bap", "boombap", "golden era", "90s hip hop"], HipHop, 90.0, M, 0, 0, &[("drums", "drums:Boom Bap Kit"), ("chords", "sounds:E-Piano Old School")], false, "dusty kit, chopped keys"),
    g(&["chillhop", "jazzhop", "jazz hop", "study beats", "lofi hip hop", "lo fi hip hop"], Lofi, 85.0, M, -1, 0, &[("chords", "sounds:E-Piano Moody")], false, "jazzy keys, lazy swing"),
    g(&["g funk", "gfunk", "west coast"], HipHop, 94.0, ANY, 0, 0, &[("lead", "sounds:Basic Glide Lead"), ("bass", "sounds:Analog Bass")], false, "a whining glide lead over a round synth bass"),
    g(&["trip hop", "triphop"], HipHop, 85.0, M, -1, 1, &[("chords", "sounds:Darkened Strings"), ("drums", "drums:Boom Bap Kit")], false, "slow, smoky, dark strings"),
    g(&["phonk", "drift phonk", "memphis", "memphis rap"], Trap, 140.0, M, 1, 1, &[("drums", "drums:808 Core Kit"), ("bass", "sounds:Talking 808 Bass"), ("lead", "sounds:Basic Bells")], false, "cowbell-ish bells, distorted sliding 808s"),
    g(&["drill", "uk drill", "ny drill", "chicago drill", "brooklyn drill"], Trap, 142.0, M, 0, 2, &[("bass", "sounds:Talking 808 Bass"), ("chords", "sounds:Darkened Strings"), ("lead", "sounds:Ac Strings Pizz Basic")], false, "sliding 808s, dark strings, pizzicato"),
    g(&["cloud rap", "emo rap", "sad rap", "plugg", "pluggnb"], Trap, 135.0, M, -1, 1, &[("chords", "sounds:Celestial Pad"), ("lead", "sounds:Mellow Bells")], false, "washy pads, soft bells"),
    g(&["rage", "rage beat"], Trap, 150.0, M, 2, 1, &[("lead", "sounds:Superstring Lead"), ("bass", "sounds:Sub 808 Bass")], false, "supersaw lead over loud 808s"),
    g(&["grime"], Trap, 140.0, M, 1, 1, &[("bass", "sounds:Bitbass"), ("lead", "sounds:Basic Retro Lead")], false, "square-wave bass, cold eskimo-style leads"),
    g(&["r&b", "rnb", "neo soul", "neosoul", "soul"], HipHop, 80.0, ANY, -1, 0, &[("chords", "sounds:E-Piano Moody"), ("bass", "sounds:Electric Bass Soft")], false, "silky keys and a soft bass"),
    g(&["funk"], HipHop, 105.0, ANY, 1, -1, &[("bass", "sounds:Electric Bass Raw"), ("chords", "sounds:Chord Key Stabs")], false, "a busy electric bass and stabs"),
    g(&["big beat"], HipHop, 120.0, M, 2, 0, &[], true, "breakbeats, loud and blunt"),
    g(&["reggaeton", "dembow", "perreo"], HipHop, 95.0, M, 1, 0, &[("drums", "drums:Dancehall 80s Kit")], false, "the dembow bounce"),
    g(&["dancehall"], HipHop, 100.0, M, 1, 0, &[("drums", "drums:Dancehall 80s Kit")], false, "dancehall kit"),
    g(&["reggae", "roots"], HipHop, 75.0, MAJ, -1, 0, &[("chords", "sounds:Organ Plush"), ("bass", "sounds:Deep Bass")], false, "organ skank and a deep bass"),
    g(&["baile funk", "funk carioca"], HipHop, 130.0, M, 2, 0, &[("drums", "drums:808 Core Kit")], false, "tamborzão drums"),
    g(&["footwork", "juke"], Trap, 160.0, M, 2, 0, &[("drums", "drums:808 Core Kit")], false, "fast 808 triplets"),
    // house and garage
    g(&["deep house"], House, 122.0, M, -1, 0, &[("chords", "sounds:Chord Key Stabs"), ("bass", "sounds:Deep Bass")], false, "warm stabs and a round bass"),
    g(&["tech house"], House, 126.0, M, 1, 0, &[("drums", "drums:Warehouse Stutter Kit"), ("bass", "sounds:Basic FM House Bass")], false, "rolling percussive groove"),
    g(&["progressive house", "big room", "festival house", "edm", "future house", "electro house"], House, 128.0, ANY, 1, -1, &[("chords", "sounds:Chord Anthem Pad"), ("lead", "sounds:Superstring Lead")], false, "anthem chords, supersaw lead"),
    g(&["lofi house", "lo fi house", "outsider house"], House, 122.0, M, 0, 0, &[("drums", "drums:Lo-Fi Tech Kit"), ("chords", "sounds:Lo-Fi Reso Pad")], false, "dusty drums and a reso pad"),
    g(&["uk garage", "ukg", "2 step", "two step", "speed garage", "garage", "future garage"], House, 132.0, M, 1, 0, &[("drums", "drums:Garage Kit"), ("bass", "sounds:Deep Bass"), ("chords", "sounds:Chord Key Stabs")], false, "skippy garage kit, organ-ish stabs"),
    g(&["acid house"], House, 124.0, M, 1, 1, &[("bass", "sounds:Basic 303 Bass")], false, "a squelchy 303 line"),
    g(&["disco house", "nu disco", "french house", "filter house", "disco"], House, 120.0, MAJ, 0, -1, &[("bass", "sounds:Electric Bass Raw"), ("chords", "sounds:Chord Key Stabs")], false, "a funky bass and filtered stabs"),
    g(&["afro house", "afrobeats", "afrobeat", "afro"], House, 110.0, M, 1, 0, &[("drums", "drums:Percussion Core Kit")], false, "syncopated percussion"),
    g(&["amapiano", "piano house"], House, 113.0, M, 0, 0, &[("bass", "sounds:FM Knock Bass"), ("chords", "sounds:E-Piano Classic")], false, "the log drum (a knocking FM bass) under jazzy keys"),
    g(&["jersey club"], House, 140.0, M, 2, 0, &[("drums", "drums:808 Core Kit")], false, "bed-squeak kick patterns"),
    // techno
    g(&["minimal", "minimal techno", "microhouse"], DarkTechno, 125.0, M, -1, 0, &[], false, "sparse and clicky"),
    g(&["hard techno", "industrial techno", "schranz", "hardgroove", "rave techno"], DarkTechno, 148.0, M, 2, 2, &[("drums", "drums:AG Techno Kit")], false, "pounding kick, distortion"),
    g(&["melodic techno", "afterhours"], DarkTechno, 122.0, M, 0, 0, &[("chords", "sounds:Dark Swell Pad"), ("lead", "sounds:Superstring Lead")], false, "swelling pads, a soaring lead"),
    g(&["acid techno", "acid"], DarkTechno, 135.0, M, 1, 1, &[("bass", "sounds:Basic 303 Bass")], false, "a 303 line screaming over the kick"),
    g(&["detroit techno", "detroit"], DarkTechno, 128.0, M, 0, 0, &[("chords", "sounds:Chord Rave Pad")], false, "soulful pads over machine drums"),
    g(&["dub techno"], DarkTechno, 120.0, M, -1, 1, &[("chords", "sounds:Drubb Stabs")], false, "echoing dub chords"),
    // trance, hard dance
    g(&["trance", "uplifting trance", "progressive trance"], House, 138.0, M, 1, -1, &[("lead", "sounds:Superstring Lead"), ("chords", "sounds:Chord Anthem Pad"), ("bass", "sounds:Basic Saw Bass")], false, "supersaws and rolling bass"),
    g(&["psytrance", "psy trance", "psy", "goa"], House, 145.0, M, 2, 1, &[("bass", "sounds:Basic Saw Bass"), ("lead", "sounds:Rave Signal")], false, "galloping bass, acid squiggles"),
    g(&["hardstyle"], Industrial, 150.0, M, 2, 1, &[], false, "distorted reverse-bass kicks"),
    g(&["gabber", "hardcore"], Industrial, 180.0, M, 2, 2, &[], false, "distorted kicks at full speed"),
    // drum and bass
    g(&["liquid", "liquid dnb", "liquid drum and bass", "liquid funk"], Jungle, 174.0, M, 0, -1, &[("chords", "sounds:Celestial Pad"), ("bass", "sounds:Basic Reese Bass")], false, "lush pads over a soft reese"),
    g(&["neurofunk", "neuro"], Jungle, 174.0, M, 2, 2, &[("bass", "sounds:Complex Neurologist Bass")], false, "a mangled, technical bass"),
    g(&["jump up", "jumpup"], Jungle, 174.0, M, 2, 0, &[("bass", "sounds:Bit Growl Bass")], false, "a bouncing, growling bass"),
    g(&["breakcore"], Jungle, 180.0, M, 2, 1, &[], true, "shredded breaks"),
    // bass music
    g(&["dubstep", "brostep", "wobble", "wub"], Trap, 140.0, M, 1, 2, &[("bass", "sounds:Dub Wob Bass"), ("drums", "drums:Halfstep Kit")], false, "half-time drums, wobble bass"),
    g(&["future bass", "kawaii bass"], Trap, 150.0, MAJ, 1, -1, &[("chords", "sounds:Chord Rave Pad"), ("lead", "sounds:Basic Glide Lead")], false, "big detuned chords"),
    g(&["hyperpop", "digicore"], Pop, 160.0, MAJ, 2, -1, &[("lead", "sounds:Superstring Lead"), ("drums", "drums:808 Core Kit")], false, "loud, bright, everything maxed"),
    // pop and wave
    g(&["dream pop", "bedroom pop", "indie pop"], Pop, 100.0, ANY, -1, -1, &[("chords", "sounds:Slow Drown Pad")], false, "hazy, washed-out chords"),
    g(&["shoegaze"], Darkwave, 110.0, ANY, 0, 0, &[("chords", "sounds:Slow Drown Pad")], false, "a wall of hazy chords"),
    g(&["darksynth", "dark synth"], Synthwave, 118.0, M, 1, 2, &[("bass", "sounds:Basic Saw Bass")], false, "aggressive saw bass"),
    g(&["chillwave"], Synthwave, 90.0, ANY, -1, -1, &[("chords", "sounds:Warm Analog Pad")], false, "warm, washed synths"),
    g(&["vaporwave", "vapor"], Synthwave, 80.0, ANY, -1, 0, &[("chords", "sounds:Vaporesque Pad")], false, "slowed, glossy, nostalgic"),
    g(&["new wave"], Darkwave, 125.0, ANY, 1, 0, &[], false, "wiry synths and a driving bass"),
    // ambient
    g(&["dark ambient", "drone"], Ambient, 60.0, M, -2, 2, &[("chords", "sounds:Inclement Drone Pad")], false, "a drone in the dark"),
    g(&["new age", "meditation", "sleep music", "spa"], Ambient, 60.0, MAJ, -2, -1, &[("chords", "sounds:Celestial Pad")], false, "slow and gentle"),
];

/// Genres with no style and no subgenre here yet: (word, the closest style, its name).
const NEARBY: &[(&str, Style, &str)] = &[
    ("gospel", Pop, "gospel"),
    ("latin", House, "latin"),
    ("soundtrack", Ambient, "film score"),
    ("film score", Ambient, "film score"),
    ("acoustic", Pop, "acoustic"),
    ("indie", Pop, "indie"),
    ("electro", House, "electro"),
    ("ballad", Pop, "ballad"),
    ("blues", HipHop, "blues"),
];

/// Lower case, hyphens as spaces, single spaces, padded: so " uk drill " matches as words.
fn norm(t: &str) -> String {
    let t: String = t.to_lowercase().chars().map(|c| if c == '-' || c == '_' || c == '/' || c == ',' || c == '.' || c == '!' || c == '?' || c == ':' || c == ';' || c == '(' || c == ')' { ' ' } else { c }).collect();
    format!(" {} ", t.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn has_word(n: &str, w: &str) -> bool {
    n.contains(&format!(" {w} "))
}

/// The subgenre the words name, the longest name winning ("uk drill" over "drill", "dub techno"
/// over "techno"); "no dubstep" doesn't count.
pub fn genre(text: &str) -> Option<&'static Genre> {
    let n = norm(text);
    longest(&n, GENRES.iter().chain(crate::genres::MORE)).or_else(|| {
        // "jazz" by itself is a genre; "jazzy lofi" and "house with classical strings" are not
        let styled = Style::parse(&n.replace(" jazz ", " ")).is_some();
        longest(&n, crate::genres::PLAIN.iter()).filter(|_| !styled)
    })
}

fn longest(n: &str, table: impl Iterator<Item = &'static Genre>) -> Option<&'static Genre> {
    let mut best: Option<(&Genre, usize)> = None;
    for gn in table {
        for name in gn.names {
            if let Some(at) = n.find(&format!(" {name} ")) {
                let before = n[..at].trim_end();
                if before.ends_with(" no") || before.ends_with(" not") || before.ends_with(" without") {
                    continue;
                }
                if best.is_none_or(|b| name.len() > b.1) {
                    best = Some((gn, name.len()));
                }
            }
        }
    }
    best.map(|b| b.0)
}

/// Why a style was chosen, for the report.
#[derive(Debug, Clone, PartialEq)]
pub enum Why {
    /// a style named outright ("house", "dark techno")
    Named,
    /// a subgenre (its first name)
    Genre(&'static str),
    /// a genre with no style yet: the closest one
    Nearby(&'static str),
    /// a cue in the words: "four on the floor", "808s", "128 bpm"
    Cue(String),
    /// nothing in the words: the caller picks (from the sky)
    Unnamed,
}

/// The style for these words and why. `bpm` is a tempo named in them, if any.
pub fn choose(text: &str, bpm: Option<f32>) -> (Style, Why, Option<&'static Genre>) {
    let n = norm(text);
    if let Some(gn) = genre(text) {
        // a style named outright as well ("dark techno, minimal") is fine: the subgenre is finer
        return (gn.base, Why::Genre(gn.names[0]), Some(gn));
    }
    if let Some(st) = Style::parse(&text.to_lowercase()) {
        return (st, Why::Named, None);
    }
    if let Some((_, st, name)) = NEARBY.iter().find(|(w, _, _)| has_word(&n, w)) {
        return (*st, Why::Nearby(name), None);
    }
    // sound and feel cues
    const CUES: &[(&[&str], Style, &str)] = &[
        (&["four on the floor", "4 on the floor", "club", "dancefloor", "dance floor", "clubby"], House, "four on the floor"),
        (&["half time", "halftime", "808", "808s", "hi hat rolls", "hat rolls", "trap hats"], Trap, "808s and half-time"),
        (&["breaks", "breakbeat", "amen", "rollers", "rolling bass"], Jungle, "breaks"),
        (&["rhodes", "jazzy", "dusty", "vinyl", "tape", "cozy"], Lofi, "dusty keys"),
        (&["retro", "80s", "neon", "outrun", "arpeggiator"], Synthwave, "80s"),
        (&["aggressive", "angry", "harsh", "brutal", "abrasive", "metallic"], Industrial, "harsh and aggressive"),
        (&["sinister", "evil", "gothic", "haunted", "occult", "witchy"], WitchHouse, "occult"),
        (&["dark", "moody", "melancholic", "melancholy", "sad", "brooding"], Darkwave, "dark and moody"),
        (&["dreamy", "peaceful", "calm", "meditative", "floaty", "ethereal", "atmospheric", "cinematic"], Ambient, "atmospheric"),
        (&["happy", "uplifting", "catchy", "radio", "summery", "feel good", "sunny"], Pop, "bright and catchy"),
        (&["rap", "rapper", "cypher", "hip hop", "hiphop", "freestyle"], HipHop, "rap"),
    ];
    for (words, st, why) in CUES {
        if words.iter().any(|w| has_word(&n, w)) {
            return (*st, Why::Cue(why.to_string()), None);
        }
    }
    if let Some(b) = bpm {
        let st = match b {
            b if b < 80.0 => Ambient,
            b if b < 96.0 => HipHop,
            b if b < 116.0 => Pop,
            b if b < 130.0 => House,
            b if b < 155.0 => Trap,
            _ => Jungle,
        };
        return (st, Why::Cue(format!("{b:.0} BPM")), None);
    }
    // nothing to go on: no default, a seed from the words (callers with fresh randomness re-pick)
    (pick(n.bytes().fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(b as u64))), Why::Unnamed, None)
}

/// Any style named or hinted in these words (a style, subgenre, nearby genre or cue)?
pub fn names_a_style(text: &str, bpm: Option<f32>) -> bool {
    choose(text, bpm).1 != Why::Unnamed
}

/// A style from a seed (the sky's, or the words'), every style equally likely.
pub fn pick(seed: u64) -> Style {
    let h = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29);
    Style::ALL[(h % Style::ALL.len() as u64) as usize]
}

/// A style from a seed, and one of the genres built on it (or the style itself): what a request
/// that names nothing gets.
pub fn pick_any(style_seed: u64, genre_seed: u64) -> (Style, Option<&'static Genre>) {
    let st = pick(style_seed);
    let on: Vec<&Genre> = GENRES.iter().chain(crate::genres::MORE).chain(crate::genres::PLAIN).filter(|g| g.base == st).collect();
    (st, on.get((genre_seed % (on.len() as u64 + 2)) as usize).copied())
}

/// How the choice reads in the report.
pub fn describe(style: Style, why: &Why, gn: Option<&Genre>) -> String {
    match (why, gn) {
        (Why::Genre(name), Some(gn)) => format!("{name} (on {}: {})", style.name(), gn.about),
        (Why::Nearby(name), _) => format!("no {name} style yet: closest is {}", style.name()),
        (Why::Cue(c), _) => format!("{} (from \"{c}\")", style.name()),
        (Why::Unnamed, _) => format!("no style named: the sky picked {}", style.name()),
        _ => style.name().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subgenres_land_on_their_styles() {
        let base = |t: &str| choose(t, None).0;
        assert_eq!(base("make a uk drill beat"), Trap);
        assert_eq!(base("a liquid dnb roller"), Jungle);
        assert_eq!(base("uk garage, 2-step please"), House);
        assert_eq!(base("dub techno at 118"), DarkTechno);
        assert_eq!(base("phonk with cowbells"), Trap);
        assert_eq!(base("an amapiano groove"), House);
        assert_eq!(base("vaporwave"), Synthwave);
        // the longest name wins
        assert_eq!(genre("uk drill").unwrap().names[0], "drill");
        assert_eq!(genre("dub techno").unwrap().names[0], "dub techno");
        assert_eq!(genre("lo-fi house").unwrap().base, House);
        // words inside other words don't count; "no dubstep" doesn't either
        assert!(genre("drilling holes").is_none());
        assert!(genre("something grimy").is_none(), "grimy is slang, not grime");
        assert!(genre("no dubstep please").is_none());
    }

    #[test]
    fn there_is_no_default_style() {
        assert_eq!(choose("make a beat", None).1, Why::Unnamed);
        assert!(!names_a_style("make a song", None));
        // cues and tempo pick one
        assert_eq!(choose("something four on the floor", None).0, House);
        assert_eq!(choose("a beat with hard 808s", None).0, Trap);
        assert_eq!(choose("a beat", Some(172.0)).0, Jungle);
        assert_eq!(choose("a beat", Some(85.0)).0, HipHop);
        assert_eq!(choose("a happy catchy tune", None).0, Pop);
        // a nearby genre says so
        assert_eq!(choose("a latin song", None).1, Why::Nearby("latin"));
        // plain words name a tradition only when no style is named
        assert_eq!(choose("a rock song", None).1, Why::Genre("rock"));
        assert_eq!(choose("make a jazz song", None).1, Why::Genre("jazz"));
        assert_eq!(choose("house with classical strings", None).0, House);
        assert!(genre("house with classical strings").is_none() && genre("jazzy lofi").is_none());
        assert_eq!(genre("math rock").unwrap().names[0], "math rock");
        // every style can come up from the sky
        let picked: std::collections::BTreeSet<&str> = (0..400u64).map(|s| pick(s.wrapping_mul(0x1234_5678_9abc_def1)).name()).collect();
        assert_eq!(picked.len(), Style::ALL.len());
    }
}
