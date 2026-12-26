//! Loose words. People rarely ask for a genre and a tempo: they say "something for a rainy night
//! drive", and then "the middle drags", "make the ending huge", "too busy", "let it breathe", "go
//! back". This reads both: a picture becomes genres to choose from, a mood and a pace; a loose
//! direction becomes a change to the sections it's about. Everything it does is said back in
//! words, and what it doesn't follow it leaves alone.

use crate::producer::{self, Section, Session, Spec};
use crate::theory::{self, Mode, Rand};

/// Lower case, punctuation to spaces, one space around and between words.
fn plain(t: &str) -> String {
    let t = t.to_lowercase().replace("low end", "bass").replace("low-end", "bass").replace("bottom end", "bass").replace('’', "'").replace("isnt", "isn't").replace("dont", "don't").replace("doesnt", "doesn't");
    let s: String = t.chars().map(|c| if c.is_alphanumeric() || c == '\'' || c == '&' { c } else { ' ' }).collect();
    format!(" {} ", s.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn has(t: &str, words: &[&str]) -> bool {
    words.iter().any(|w| t.contains(&format!(" {w} ")))
}

/// A question about something, not a request ("could you make it darker" is a request).
fn question(t: &str) -> bool {
    let first = t.split_whitespace().next().unwrap_or("");
    ["what", "what's", "why", "how", "who", "when", "where", "which", "is", "are", "does", "do", "did", "was", "explain"].contains(&first)
}

// ---------------------------------------------------------------- pictures

/// How the energy runs through a song.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arc {
    /// from almost nothing to the biggest moment near the end
    SlowBurn,
    BigEnd,
    QuietEnd,
    QuietStart,
    /// straight in
    ColdOpen,
    /// the quiet parts quieter, the loud ones louder
    Contrast,
}

impl Arc {
    fn says(self) -> &'static str {
        match self {
            Arc::SlowBurn => "a slow burn, building section by section",
            Arc::BigEnd => "a big finish",
            Arc::QuietEnd => "a quiet ending that fades",
            Arc::QuietStart => "a quiet start",
            Arc::ColdOpen => "straight in, no long intro",
            Arc::Contrast => "more contrast: quiet parts quieter, loud parts louder",
        }
    }
}

const ARCS: &[(Arc, &[&str])] = &[
    (Arc::BigEnd, &["big finish", "big ending", "huge ending", "epic ending", "bigger ending", "bigger finish", "grand finale", "big finale", "out with a bang", "ends with a bang", "end with a bang", "end big", "ends big", "end on a high", "ends on a high", "explode at the end", "explodes at the end", "goes off at the end", "go off at the end"]),
    (Arc::QuietEnd, &["quiet ending", "peaceful ending", "gentle ending", "soft ending", "end quietly", "ends quietly", "end quiet", "end softly", "ends softly", "end gently", "ends gently", "fade away", "fades away", "fade out", "fades out", "drift off", "drifts off", "drift away", "drifts away", "trail off", "trails off"]),
    (Arc::QuietStart, &["start quiet", "starts quiet", "start quietly", "starts quietly", "start quieter", "start soft", "starts soft", "start softly", "start softer", "start gently", "starts gently", "start calm", "starts calm", "open quietly", "opens quietly", "quiet start", "quieter start", "gentle start", "soft start", "ease in", "ease into it", "eases in"]),
    (Arc::ColdOpen, &["get to the point", "gets to the point", "get to the drop", "get to the chorus", "gets to the drop", "jump right in", "jump straight in", "straight in", "straight into it", "right into it", "skip the intro", "no intro", "without an intro", "lose the intro", "cut the intro", "takes too long to start", "takes too long to get going", "takes forever to start", "takes forever to get going", "too long to get going", "start with a bang", "starts with a bang"]),
    (Arc::SlowBurn, &["slow burn", "slow burner", "slow build", "builds slowly", "build slowly", "slowly build", "slowly builds", "build up slowly", "builds up slowly", "build gradually", "builds gradually", "gradually build", "gradually builds", "keeps building", "keep building", "builds and builds", "build and build", "let it build", "make it build", "build it up", "build up more", "build more", "builds up", "build over time", "builds over time", "crescendo", "start small", "starts small"]),
    (Arc::Contrast, &["more contrast", "needs contrast", "more dynamic", "more dynamics", "needs dynamics", "more shape", "needs shape", "sounds the same", "all sounds the same", "all the same", "same the whole way", "same all the way through", "one note", "goes nowhere", "going nowhere", "doesn't go anywhere", "needs to go somewhere", "go somewhere", "goes somewhere", "a journey", "tell a story", "tells a story", "ups and downs", "ebb and flow", "monotonous", "feels flat", "sounds flat", "falls flat", "is flat"]),
];

/// The shapes the words ask for.
fn arcs(t: &str) -> Vec<Arc> {
    let mut v: Vec<Arc> = ARCS.iter().filter(|(_, w)| has(t, w)).map(|x| x.0).collect();
    if has(t, &["then explode", "then explodes", "then goes off", "then gets huge", "then it explodes", "and explodes", "and explode"]) && !v.contains(&Arc::BigEnd) {
        v.push(Arc::BigEnd);
    }
    v
}

/// A picture: what it does to the mood, and genres that suit it (never one: which it is, is
/// rolled each time).
struct Scene {
    words: &'static [&'static str],
    dark: i8,
    energy: i8,
    /// tempo, in percent on top of the genre's own
    pace: i8,
    minor: Option<bool>,
    wabi: bool,
    genres: &'static [&'static str],
}

const fn s(words: &'static [&'static str], dark: i8, energy: i8, pace: i8, minor: Option<bool>, wabi: bool, genres: &'static [&'static str]) -> Scene {
    Scene { words, dark, energy, pace, minor, wabi, genres }
}

const SCENES: &[Scene] = &[
    s(&["rain", "rainy", "raining", "drizzle", "wet streets"], 1, -1, -4, Some(true), false, &["trip hop", "downtempo", "lofi house", "chillhop", "neoclassical", "liquid", "future garage"]),
    s(&["storm", "stormy", "thunder", "hurricane"], 1, 1, 0, Some(true), false, &["neurofunk", "melodic techno", "cinematic score", "darkwave", "industrial techno"]),
    s(&["fog", "foggy", "mist", "misty"], 1, -1, -6, Some(true), false, &["dark ambient", "dub techno", "trip hop", "witch house", "shoegaze"]),
    s(&["3am", "3 am", "4am", "4 am", "2am", "2 am", "late night", "midnight", "after dark", "after midnight", "insomnia", "can't sleep", "sleepless"], 1, -1, -4, Some(true), false, &["future garage", "deep house", "trip hop", "melodic techno", "cloud rap", "dub techno", "nu jazz"]),
    s(&["night", "nights", "nighttime", "moon", "moonlight", "moonlit"], 1, 0, 0, Some(true), false, &["synthwave", "deep house", "trip hop", "downtempo", "melodic techno", "future garage", "modal jazz"]),
    s(&["driving", "drive", "road trip", "highway", "on the road", "car ride", "cruising", "cruise"], 0, 0, 2, None, false, &["synthwave", "krautrock", "italo disco", "deep house", "phonk", "indie rock", "city pop"]),
    s(&["sunrise", "dawn", "early morning", "morning", "waking up", "daybreak"], -1, -1, -3, Some(false), false, &["ambient", "folktronica", "progressive house", "bossa nova", "new age", "chillwave", "neoclassical"]),
    s(&["sunset", "golden hour", "dusk", "evening", "twilight"], 0, -1, -2, None, false, &["chillwave", "deep house", "bossa nova", "city pop", "downtempo", "afro house", "dream pop"]),
    s(&["summer", "beach", "sunshine", "sunny day", "poolside", "pool party", "tropical", "vacation", "holiday"], -1, 0, 2, Some(false), false, &["reggaeton", "disco house", "bossa nova", "soca", "afrobeats", "surf rock", "city pop", "amapiano"]),
    s(&["winter", "snow", "snowy", "snowing", "ice", "icy", "frozen", "cold night"], 0, -1, -4, Some(true), false, &["neoclassical", "ambient", "idm", "dub techno", "folktronica", "coldwave"]),
    s(&["autumn", "fall leaves", "leaves", "october", "november"], 1, -1, -3, Some(true), true, &["folktronica", "chillhop", "indie folk", "modal jazz", "neoclassical", "trip hop"]),
    s(&["spring", "flowers", "garden", "picnic", "butterflies"], -1, 0, 0, Some(false), false, &["indie pop", "bossa nova", "folktronica", "highlife", "future bass"]),
    s(&["ocean", "sea", "underwater", "waves", "deep water", "river", "lake", "swimming"], 0, -1, -4, None, false, &["ambient", "liquid", "deep house", "dub techno", "psychill", "chillwave"]),
    s(&["space", "stars", "galaxy", "cosmic", "astronaut", "planet", "planets", "orbit", "universe", "aliens", "ufo"], 0, -1, 0, None, false, &["ambient", "psybient", "space disco", "krautrock", "idm", "trance", "synthwave"]),
    s(&["forest", "woods", "trees", "mountains", "mountain", "nature", "hiking"], 0, -1, -2, None, true, &["folktronica", "ambient", "folk", "new age", "gamelan", "downtempo"]),
    s(&["desert", "dunes", "cowboy", "western", "dusty road"], 1, 0, -2, Some(true), true, &["dub", "country", "blues", "krautrock", "downtempo", "psytrance"]),
    s(&["city", "streets", "downtown", "subway", "skyline", "urban"], 0, 0, 0, None, false, &["boom bap", "uk garage", "nu jazz", "deep house", "city pop", "trip hop"]),
    s(&["neon", "cyberpunk", "blade runner", "hacker", "hackers", "robot", "robots", "dystopia", "dystopian", "futuristic", "sci fi", "scifi"], 1, 1, 2, Some(true), false, &["darksynth", "electro", "neurofunk", "synthwave", "idm", "ebm", "melodic techno"]),
    s(&["heist", "spy", "spies", "sneaking", "sneaky", "detective", "noir", "mystery", "mysterious", "undercover"], 1, 0, 0, Some(true), false, &["trip hop", "nu jazz", "big beat", "modal jazz", "electro funk", "breakbeat hardcore"]),
    s(&["chase", "car chase", "chased", "running from", "escape", "escaping"], 1, 2, 4, Some(true), false, &["neurofunk", "big beat", "electro", "breakcore", "hard techno", "psytrance"]),
    s(&["villain", "villains", "boss fight", "final boss", "boss battle", "evil", "sinister", "menacing", "demon", "demons"], 2, 1, 0, Some(true), false, &["darksynth", "industrial techno", "phonk", "dubstep", "metal", "drill", "neurofunk"]),
    s(&["haunted", "ghost", "ghosts", "horror", "scary", "creepy", "spooky", "nightmare", "nightmares", "halloween", "vampire", "vampires", "witch", "witches"], 2, 0, -3, Some(true), false, &["witch house", "dark ambient", "darkwave", "dungeon synth", "trip hop", "darksynth"]),
    s(&["grief", "funeral", "loss", "losing someone", "mourning", "goodbye", "farewell", "crying", "cry", "tears"], 1, -2, -6, Some(true), false, &["neoclassical", "ambient", "folk", "slow blues", "trip hop", "gospel"]),
    s(&["breakup", "break up", "heartbreak", "heartbroken", "missing you", "missing someone", "my ex", "lonely", "loneliness", "alone", "sad", "melancholy", "melancholic"], 1, -1, -3, Some(true), false, &["trip hop", "emo rap", "indie folk", "future garage", "r&b", "neoclassical", "shoegaze", "slow blues"]),
    s(&["love", "in love", "romantic", "romance", "date night", "wedding", "slow dance", "sexy", "sensual", "seductive", "candlelight", "candlelit"], 0, -1, -3, None, false, &["r&b", "neo soul", "bossa nova", "deep house", "motown", "city pop"]),
    s(&["party", "club", "dancefloor", "dance floor", "clubbing", "friday night", "saturday night", "house party", "celebration", "celebrate", "birthday"], -1, 1, 2, None, false, &["disco house", "tech house", "uk garage", "baile funk", "reggaeton", "afro house", "jersey club", "electro house", "funk"]),
    s(&["rave", "warehouse", "strobe", "strobes", "peak time", "sweaty"], 1, 2, 3, Some(true), false, &["hard techno", "acid techno", "breakbeat hardcore", "trance", "gabber", "speed garage"]),
    s(&["festival", "main stage", "stadium", "arena", "hands in the air"], -1, 2, 0, None, false, &["big room", "trance", "future bass", "hardstyle", "progressive house"]),
    s(&["gym", "workout", "working out", "training montage", "lifting", "running", "run", "sprint", "cardio"], 0, 2, 3, Some(true), false, &["phonk", "hardstyle", "jungle", "electro house", "big beat", "trap"]),
    s(&["study", "studying", "focus", "homework", "reading", "concentrate", "concentration", "background music"], 0, -1, -2, None, false, &["chillhop", "ambient", "minimal", "neoclassical", "downtempo", "bossa nova"]),
    s(&["sleep", "sleeping", "fall asleep", "nap", "bedtime", "lullaby", "meditation", "meditate", "yoga", "bath", "spa"], 0, -2, -8, None, false, &["new age", "ambient", "neoclassical", "drone", "psychill"]),
    s(&["coffee", "coffee shop", "cafe", "café", "bakery", "brunch", "sunday", "lazy sunday", "cooking", "kitchen"], -1, -1, -2, None, true, &["bossa nova", "chillhop", "swing jazz", "neo soul", "motown", "indie folk"]),
    s(&["church", "cathedral", "monastery", "sacred", "holy", "angels", "angelic", "heaven", "heavenly"], -1, -1, -5, None, false, &["gospel", "ambient", "neoclassical", "new age", "dream pop"]),
    s(&["factory", "machines", "machine", "machinery", "engine", "engines", "steel", "concrete"], 1, 1, 0, Some(true), false, &["industrial techno", "ebm", "detroit techno", "electro", "industrial"]),
    s(&["childhood", "nostalgia", "nostalgic", "memories", "memory", "old photos", "growing up", "remembering", "old days", "vhs", "old film", "vintage"], 0, -1, -4, None, true, &["chillwave", "vaporwave", "lofi hip hop", "dream pop", "folktronica", "motown"]),
    s(&["video game", "arcade", "8 bit", "pixel", "pixels", "level one", "nintendo"], -1, 1, 3, None, false, &["chiptune", "happy hardcore", "hyperpop", "electro", "city pop"]),
    s(&["battle", "war", "army", "marching", "march", "gladiator", "warrior", "warriors", "dragon", "dragons", "knight", "knights", "medieval", "fantasy", "quest"], 1, 1, 0, Some(true), false, &["cinematic score", "dungeon synth", "orchestral", "metal", "hardstyle"]),
    s(&["dream", "dreams", "dreaming", "daydream", "daydreaming", "clouds", "cloud", "floating", "weightless", "flying"], -1, -1, -4, None, false, &["dream pop", "ambient", "shoegaze", "chillwave", "future garage", "psychill"]),
    s(&["movie", "movies", "film", "cinematic", "credits", "end credits", "movie trailer", "trailer", "scene"], 0, 0, 0, None, false, &["cinematic score", "neoclassical", "synthwave", "trip hop", "orchestral"]),
    s(&["train", "trains", "commute", "station"], 0, 0, 0, None, false, &["krautrock", "detroit techno", "minimal", "nu jazz", "synthwave"]),
    s(&["anger", "angry", "rage", "furious", "pissed off", "revenge", "fight", "riot", "smash"], 2, 2, 3, Some(true), false, &["rage beat", "punk", "drill", "industrial", "thrash metal", "hardcore punk", "metalcore", "hard techno", "breakcore"]),
    s(&["mosh", "moshing", "mosh pit", "circle pit", "headbang", "headbanging", "wall of death", "stage dive"], 1, 2, 0, Some(true), false, &["thrash metal", "metalcore", "hardcore punk", "groove metal", "death metal", "grindcore"]),
    s(&["anxiety", "anxious", "nervous", "tense", "paranoia", "paranoid", "suspense", "suspenseful", "unease", "uneasy"], 2, 0, 2, Some(true), false, &["idm", "minimal techno", "dark ambient", "neurofunk", "trip hop"]),
    s(&["hope", "hopeful", "optimistic", "new beginning", "fresh start", "inspiring", "inspirational"], -1, 0, 0, Some(false), false, &["progressive house", "indie pop", "gospel", "future bass", "folktronica", "uplifting trance"]),
    s(&["victory", "winning", "champion", "champions", "triumph", "triumphant", "graduation", "hero", "heroes", "heroic", "epic"], -1, 1, 0, None, false, &["cinematic score", "big room", "gospel", "trance", "orchestral", "electro house"]),
    s(&["happy", "joy", "joyful", "cheerful", "smile", "smiling", "good mood", "feel good", "feelgood", "carefree"], -1, 0, 2, Some(false), false, &["disco house", "motown", "highlife", "indie pop", "ska", "funk", "samba"]),
    s(&["weird", "strange", "odd", "trippy", "psychedelic", "surreal", "experimental", "unusual", "bizarre", "glitchy"], 0, 0, 0, None, false, &["idm", "glitch hop", "psytrance", "krautrock", "hyperpop", "gamelan", "footwork"]),
    s(&["hypnotic", "trance like", "zone out", "zoning out", "lost in it"], 1, 0, 0, Some(true), false, &["minimal techno", "dub techno", "krautrock", "acid techno", "gqom", "gamelan"]),
    s(&["chill", "chilled", "relaxing", "relax", "relaxed", "calm", "calming", "mellow", "peaceful", "laid back", "unwind", "cozy", "cosy"], 0, -1, -4, None, false, &["chillhop", "downtempo", "bossa nova", "deep house", "neo soul", "ambient", "dub"]),
    s(&["hype", "energetic", "high energy", "pumped", "wild", "crazy", "adrenaline"], 0, 2, 3, None, false, &["jersey club", "trap", "electro house", "jungle", "hyperpop", "baile funk", "big beat"]),
    s(&["beautiful", "pretty", "gorgeous", "delicate", "tender", "gentle", "soft"], -1, -1, -3, None, false, &["neoclassical", "dream pop", "bossa nova", "folktronica", "liquid", "ambient"]),
    s(&["dark", "gloomy", "bleak", "grim", "moody", "brooding"], 1, 0, 0, Some(true), false, &["darkwave", "trip hop", "melodic techno", "dark ambient", "drill", "darksynth", "neurofunk"]),
    s(&["groovy", "funky", "groove", "swagger", "strut", "head nod", "head nodding"], 0, 0, 0, None, false, &["funk", "nu disco", "g funk", "neo soul", "boom bap", "tech house", "afro house"]),
];

/// What a picture in the words comes to.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub seen: Vec<&'static str>,
    pub dark: i8,
    pub energy: i8,
    pub pace: f32,
    pub minor: Option<bool>,
    pub wabi: bool,
    /// the genres most of the picture agrees on
    pub genres: Vec<&'static str>,
}

/// The picture the words paint, if any ("a rainy night drive": rain, night and driving together).
pub fn picture(text: &str) -> Option<Picture> {
    // "ghost notes" are drumming, not a haunted house
    let text = &text.to_lowercase().replace("ghost note", "").replace("ghost snare", "");
    let t = plain(text);
    // the longest words first, so "late night" isn't also "night"
    let mut hits: Vec<(usize, usize, &'static str, &'static Scene)> = Vec::new();
    for sc in SCENES {
        if let Some((at, w)) = sc.words.iter().filter_map(|w| t.find(&format!(" {w} ")).map(|at| (at, *w))).max_by_key(|x| x.1.len()) {
            // "not sad", "nothing too dark"
            let before: Vec<&str> = t[..at].split_whitespace().rev().take(2).collect();
            if !before.iter().any(|b| ["not", "no", "without", "less", "too", "isn't", "never"].contains(b)) {
                hits.push((at, at + w.len(), w, sc));
            }
        }
    }
    let all = hits.clone_spans();
    hits.retain(|h| !all.iter().any(|(a, b)| *a <= h.0 && *b >= h.1 && b - a > h.1 - h.0));
    hits.sort_by_key(|h| h.0);
    if hits.is_empty() {
        return None;
    }
    let sum = |f: fn(&Scene) -> i32| hits.iter().map(|h| f(h.3)).sum::<i32>();
    let mut votes: Vec<(&'static str, usize)> = Vec::new();
    for g in hits.iter().flat_map(|h| h.3.genres) {
        match votes.iter_mut().find(|v| v.0 == *g) {
            Some(v) => v.1 += 1,
            None => votes.push((g, 1)),
        }
    }
    let most = votes.iter().map(|v| v.1).max().unwrap_or(1);
    let minor = sum(|s| match s.minor {
        Some(true) => 1,
        Some(false) => -1,
        None => 0,
    });
    Some(Picture {
        seen: hits.iter().map(|h| h.2).collect(),
        dark: sum(|s| s.dark as i32).clamp(-2, 2) as i8,
        energy: sum(|s| s.energy as i32).clamp(-2, 2) as i8,
        pace: 1.0 + sum(|s| s.pace as i32).clamp(-10, 8) as f32 / 100.0,
        minor: if minor == 0 { None } else { Some(minor > 0) },
        wabi: hits.iter().any(|h| h.3.wabi),
        genres: votes.into_iter().filter(|v| v.1 == most).map(|v| v.0).collect(),
    })
}

trait Spans {
    fn clone_spans(&self) -> Vec<(usize, usize)>;
}
impl Spans for Vec<(usize, usize, &'static str, &'static Scene)> {
    fn clone_spans(&self) -> Vec<(usize, usize)> {
        self.iter().map(|h| (h.0, h.1)).collect()
    }
}

/// Slow or fast in so many words: a factor on the tempo.
fn pace_words(t: &str) -> f32 {
    if has(t, &["really slow", "very slow", "super slow"]) {
        0.8
    } else if has(t, &["slow", "slowly paced", "downbeat", "unhurried"]) && !has(t, &["slow burn", "slow build", "slow dance"]) {
        0.88
    } else if has(t, &["really fast", "very fast", "super fast"]) {
        1.18
    } else if has(t, &["fast", "uptempo", "up tempo", "upbeat", "quick"]) {
        1.1
    } else {
        1.0
    }
}

impl Picture {
    /// Lean a new take on the picture. The genre was picked before; what the words say outright
    /// (`given`) stands. Returns the line for the report.
    pub fn lean(&self, spec: &mut Spec, given: theory::Given, genre: Option<&str>) -> String {
        // the brief has already moved a step for a mood word it knows itself
        spec.dark = (spec.dark + self.dark.signum()).clamp(-2, 2);
        spec.energy = (spec.energy + self.energy.signum()).clamp(-2, 2);
        if self.energy.abs() == 2 {
            spec.energy = if self.energy > 0 { spec.energy.max(1) } else { spec.energy.min(-1) };
        }
        if !given.bpm {
            spec.bpm = (spec.bpm * self.pace).round().clamp(50.0, 200.0);
        }
        if let Some(m) = self.minor.filter(|m| !given.mode && (*m || !spec.style.is_dark())) {
            spec.minor = m;
        }
        let g = genre.map(|g| format!(" → {g}, one of {} that suit it", self.genres.len())).unwrap_or_default();
        format!("a picture: {}{g}", self.seen.join(", "))
    }
}

/// The tempo the words lean to ("slow", "upbeat"), and the song's shape, on a new take.
pub fn lean_words(text: &str, spec: &mut Spec, given: theory::Given, song: bool) -> Vec<String> {
    let t = plain(text);
    let mut said = Vec::new();
    let f = pace_words(&t);
    if f != 1.0 && !given.bpm {
        spec.bpm = (spec.bpm * f).round().clamp(50.0, 200.0);
        said.push(format!("{} ({:.0} BPM)", if f < 1.0 { "slower" } else { "faster" }, spec.bpm));
    }
    if song {
        for a in arcs(&t) {
            // (the brief sees to a fade by itself)
            bend(&mut spec.form, a);
            said.push(a.says().into());
        }
    }
    said
}

/// Whether loose words ask for new music, and whether that's a whole song (`true`) or a beat:
/// "something for a rainy night drive", "surprise me", "give me sunset vibes".
pub fn wants_new(q: &str, has_session: bool) -> Option<bool> {
    let t = plain(q);
    let n = t.split_whitespace().count();
    if question(&t) || n > 40 || q.trim_start().starts_with('/') {
        return None;
    }
    let beat = has(&t, &["beat", "loop", "groove", "a beat"]);
    if ["surprise me", "make something", "make anything", "anything", "something", "something new", "make me something", "you pick", "you choose", "you decide", "dealer's choice", "go wild", "inspire me", "i'm bored", "just make something", "make something new", "make whatever", "whatever you want", "play me something", "do your thing", "make some music", "make music", "make me some music"].iter().any(|w| t.trim() == *w) {
        // with a song open, "surprise me" is about that song
        return if has_session && t.trim() == "surprise me" { None } else { Some(!beat) };
    }
    if has(&t, &["eat", "watch", "drink", "buy", "wear", "email", "poem", "story about", "code", "script", "remind", "calendar", "search", "open", "picture of", "image"]) {
        return None;
    }
    let verb = ["make", "give me", "create", "write", "produce", "compose", "play me", "i want", "i need", "i'd like", "let's", "lets", "can you make", "could you make", "can you write", "build", "cook up", "come up with", "how about", "we need", "looking for", "imagine", "in the mood for", "i'm in the mood for", "put on"].iter().any(|w| t.starts_with(&format!(" {w} ")));
    let thing = has(&t, &["something", "some", "anything", "music", "vibe", "vibes", "feeling", "feel", "mood", "feels like", "sounds like", "sound like", "feel like", "soundtrack", "score", "tune", "energy", "tones"]);
    let seen = picture(q).is_some() || crate::lingo::names_a_style(q, None);
    // about the open one: "make it feel like…", "more like…"
    let about = has(&t, &["it", "this", "that", "the song", "the track", "the beat", "the tune", "the chorus", "the verse", "the intro", "the drop", "the outro", "the bridge", "the drums", "the bass", "the chords", "the lead"]) && !has(&t, &["something", "new", "another"]) || has(&t, &["it's", "that's", "missing", "needs", "add"]) && !has(&t, &["new song", "new beat"]) || ["more", "less", "like", "even", "a bit", "a little"].iter().any(|w| t.starts_with(&format!(" {w} ")));
    if has_session && about {
        return None;
    }
    if t.starts_with(" something ") && (seen || has(&t, &["for", "like", "that", "to", "with"])) && n >= 2 {
        return Some(!beat);
    }
    // "music for a heist", "rainy sunday vibes"
    if (verb || t.starts_with(" music for ") || t.starts_with(" soundtrack ") || n <= 6) && thing && seen {
        return Some(!beat);
    }
    if verb && has(&t, &["something"]) {
        return Some(!beat);
    }
    None
}

// ---------------------------------------------------------------- directions

/// Bend a form to a shape. True if anything moved.
fn bend(plan: &mut Vec<Section>, a: Arc) -> bool {
    let was = plan.clone();
    if plan.is_empty() {
        return false;
    }
    let last = plan.len() - 1;
    let peak = |k: &str| matches!(k, "chorus" | "drop" | "solo");
    match a {
        Arc::SlowBurn => {
            // up to the last peak; what comes after winds down as it was
            let top = plan.iter().rposition(|x| peak(&x.kind)).unwrap_or(last).max(1).min(last);
            for (i, x) in plan.iter_mut().enumerate().take(top + 1) {
                x.push = (-2.0 + 4.0 * i as f32 / top.max(1) as f32).round() as i8;
            }
            if plan[0].kind == "intro" && plan[0].only.is_empty() {
                plan[0].only = vec!["chords".into()];
            }
        }
        Arc::BigEnd => {
            for x in plan.iter_mut().filter(|x| peak(&x.kind)) {
                x.push = x.push.min(0);
            }
            let top = plan.iter().rposition(|x| x.kind != "outro").unwrap_or(last);
            for x in plan.iter_mut().skip(top) {
                x.fade = false;
                x.only.clear();
                x.push = 3;
            }
        }
        Arc::QuietEnd => {
            let x = &mut plan[last];
            x.fade = true;
            x.push = -2;
            x.only = vec!["chords".into()];
        }
        Arc::QuietStart => {
            plan[0].push = -2;
            plan[0].only = vec!["chords".into()];
            if last > 1 {
                plan[1].push = (plan[1].push - 1).max(-3);
            }
        }
        Arc::ColdOpen => {
            if plan[0].kind == "intro" {
                if last > 1 {
                    plan.remove(0);
                } else {
                    plan[0].bars = 4;
                }
            } else if plan[0].bars > 4 && !peak(&plan[0].kind) {
                plan[0].bars = (plan[0].bars / 8 * 4).max(4);
            }
            plan[0].push = plan[0].push.max(1);
            plan[0].only.clear();
        }
        Arc::Contrast => {
            for x in plan.iter_mut() {
                x.push = (x.push + match x.kind.as_str() {
                    "chorus" | "drop" | "solo" => 2,
                    "intro" | "verse" | "breakdown" | "outro" => -1,
                    _ => 0,
                }).clamp(-3, 3);
            }
        }
    }
    *plan != was
}

/// The sections a direction is about, and what to call them.
pub(crate) fn sections(t: &str, plan: &[Section]) -> Option<(Vec<usize>, String)> {
    let kinds: &[(&str, &[&str])] = &[
        ("intro", &["intro", "introduction"]),
        ("prechorus", &["prechorus", "pre chorus", "build up", "buildup", "riser"]),
        ("chorus", &["chorus", "choruses", "hook", "refrain"]),
        ("drop", &["drop", "drops"]),
        ("verse", &["verse", "verses"]),
        ("breakdown", &["breakdown", "breakdowns", "break down"]),
        ("bridge", &["bridge", "middle eight", "middle 8"]),
        ("solo", &["solo"]),
        ("outro", &["outro", "coda"]),
    ];
    for (kind, words) in kinds {
        let Some(w) = words.iter().find(|w| {
            // a verb is not a section: "drop the bass", "build up more"
            t.match_indices(&format!(" {w} ")).any(|(i, _)| {
                let after = &t[i + w.len() + 1..];
                let before = t[..i].split_whitespace().next_back().unwrap_or("");
                !(["drop", "build up", "break down"].contains(w) && !["the", "a", "first", "second", "third", "last", "final", "that", "this", "each", "every", "bigger", "huge", "big", "to"].contains(&before)) && !(["solo"].contains(w) && after.starts_with(" the "))
            })
        }) else { continue };
        let mut at: Vec<usize> = (0..plan.len()).filter(|i| plan[*i].kind == *kind).collect();
        let mut name = kind.to_string();
        if at.is_empty() {
            // the peak goes by either name
            let other = match *kind {
                "chorus" => "drop",
                "drop" => "chorus",
                _ => "",
            };
            at = (0..plan.len()).filter(|i| plan[*i].kind == other).collect();
            if !at.is_empty() {
                name = other.into();
            }
        }
        for (n, ord) in [(0, "first"), (1, "second"), (1, "2nd"), (2, "third"), (2, "3rd")] {
            if t.contains(&format!(" {ord} {w} ")) && !at.is_empty() {
                let i = at.get(n).copied();
                return Some((i.into_iter().collect(), format!("the {ord} {name}")));
            }
        }
        if (t.contains(&format!(" last {w} ")) || t.contains(&format!(" final {w} "))) && !at.is_empty() {
            return Some((vec![at[at.len() - 1]], format!("the last {name}")));
        }
        let many = at.len() > 1;
        return Some((at, format!("the {name}{}", if many { if name.ends_with('s') { "es" } else { "s" } } else { "" })));
    }
    let n = plan.len();
    if n < 2 {
        return None;
    }
    let half = n.div_ceil(2);
    if has(t, &["first half"]) {
        return Some(((0..half).collect(), "the first half".into()));
    }
    if has(t, &["second half", "back half", "last half"]) {
        return Some(((half..n).collect(), "the second half".into()));
    }
    if has(t, &["ending", "the end", "end", "ends", "finish", "last part", "last section", "finale"]) {
        let from = plan.iter().rposition(|x| x.kind != "outro").unwrap_or(n - 1);
        return Some(((from..n).collect(), "the ending".into()));
    }
    if has(t, &["middle", "halfway", "midway", "middle part"]) {
        let total: usize = plan.iter().map(|x| x.bars).sum();
        let mut at = 0;
        let mut v = Vec::new();
        for (i, x) in plan.iter().enumerate() {
            let (a, b) = (at as f32 / total as f32, (at + x.bars) as f32 / total as f32);
            at += x.bars;
            // most of it lies between a third and two thirds in
            if (b.min(0.67) - a.max(0.33)).max(0.0) >= (b - a) * 0.5 {
                v.push(i);
            }
        }
        if v.is_empty() {
            v.push(n / 2);
        }
        return Some((v, "the middle".into()));
    }
    if has(t, &["beginning", "the start", "start", "starts", "opening", "first part", "first section", "opens"]) {
        return Some((vec![0], "the start".into()));
    }
    None
}

/// What a describing word is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Q {
    Dark,
    Bright,
    Big,
    Small,
    Fast,
    Slow,
    Long,
    Short,
    Weird,
    Plain,
    Wet,
    Dry,
    Warm,
    Cold,
    Worn,
    Clean,
    Loud,
    Quiet,
}

impl Q {
    fn other(self) -> Q {
        use Q::*;
        match self {
            Dark => Bright,
            Bright => Dark,
            Big => Small,
            Small => Big,
            Fast => Slow,
            Slow => Fast,
            Long => Short,
            Short => Long,
            Weird => Plain,
            Plain => Weird,
            Wet => Dry,
            Dry => Wet,
            Warm => Cold,
            Cold => Warm,
            Worn => Clean,
            Clean => Worn,
            Loud => Quiet,
            Quiet => Loud,
        }
    }
}

const QUALITIES: &[(Q, &[&str])] = &[
    (Q::Dark, &["dark", "moody", "gloomy", "sad", "murky", "grim", "sinister", "creepy", "spooky", "serious", "haunting", "melancholy", "melancholic", "eerie", "ominous", "menacing", "mysterious", "sombre", "somber"]),
    (Q::Bright, &["bright", "happy", "cheerful", "sunny", "uplifting", "hopeful", "cheesy", "joyful", "euphoric", "light", "cheery", "cute", "sweet", "poppy"]),
    (Q::Big, &["big", "huge", "massive", "epic", "intense", "powerful", "hard", "heavy", "full", "energetic", "busy", "crowded", "cluttered", "aggressive", "hype", "exciting", "excited", "wild", "thick", "dense", "dramatic", "strong", "explosive", "punchy", "anthemic", "driving", "groovy", "bouncy", "funky", "chaotic", "hectic", "messy", "alive", "lively", "over the top"]),
    (Q::Small, &["small", "calm", "soft", "chill", "gentle", "mellow", "subtle", "intimate", "sparse", "minimal", "empty", "thin", "weak", "relaxed", "stripped", "stripped back", "delicate", "bare", "simple", "tame", "sleepy", "tired", "lifeless", "dull", "peaceful", "hollow", "timid", "polite"]),
    (Q::Fast, &["fast", "quick", "rushed", "frantic", "hurried", "uptempo", "upbeat"]),
    (Q::Slow, &["slow", "sluggish", "plodding", "unhurried"]),
    (Q::Long, &["long", "lengthy", "drawn out"]),
    (Q::Short, &["short", "brief", "tight on time"]),
    (Q::Weird, &["weird", "strange", "odd", "unusual", "experimental", "unexpected", "surprising", "interesting", "unique", "original", "different", "trippy", "psychedelic", "adventurous"]),
    (Q::Plain, &["plain", "boring", "repetitive", "samey", "generic", "predictable", "bland", "obvious", "normal", "safe", "basic", "conventional", "stale", "same", "same old", "uninspired"]),
    (Q::Wet, &["spacious", "roomy", "distant", "washed out", "wide", "atmospheric", "ethereal", "wet", "far away", "ambient"]),
    (Q::Dry, &["dry", "close", "upfront", "in your face"]),
    (Q::Warm, &["warm", "cozy", "cosy", "round", "smooth", "analog", "organic"]),
    (Q::Cold, &["cold", "icy", "glassy", "harsh", "shrill", "piercing", "tinny", "sharp", "electronic", "synthetic", "digital", "sterile", "clinical", "crisp", "metallic"]),
    (Q::Worn, &["human", "loose", "raw", "imperfect", "natural", "live", "rough", "dusty", "characterful", "lived in", "vintage", "nostalgic", "sloppy"]),
    (Q::Clean, &["clean", "polished", "precise", "robotic", "mechanical", "stiff", "rigid", "perfect", "tight", "quantized"]),
    (Q::Loud, &["loud", "upfront in the mix", "overpowering"]),
    (Q::Quiet, &["quiet", "buried", "hidden", "low in the mix", "inaudible", "hushed"]),
];

/// Words that are only ever a complaint: saying it feels this way asks for the opposite.
const COMPLAINTS: &[&str] = &["empty", "thin", "weak", "cluttered", "crowded", "chaotic", "hectic", "messy", "tame", "lifeless", "dull", "tired", "hollow", "timid", "rushed", "sluggish", "plodding", "cheesy", "boring", "repetitive", "samey", "generic", "predictable", "bland", "obvious", "stale", "same old", "uninspired", "basic", "washed out", "harsh", "shrill", "piercing", "tinny", "sterile", "clinical", "robotic", "mechanical", "stiff", "rigid", "sloppy", "buried", "inaudible", "overpowering", "sleepy", "drawn out", "over the top", "polite"];

/// "dark" as "darker", "heavy" as "heavier", "big" as "bigger".
fn comparative(w: &str) -> String {
    let c: Vec<char> = w.chars().collect();
    let vowel = |c: char| "aeiou".contains(c);
    if w.ends_with('e') {
        format!("{w}r")
    } else if let Some(s) = w.strip_suffix('y') {
        format!("{s}ier")
    } else if w.len() <= 4 && c.len() >= 3 && !vowel(c[c.len() - 1]) && vowel(c[c.len() - 2]) && !vowel(c[c.len() - 3]) && !w.ends_with('w') {
        format!("{w}{}er", c[c.len() - 1])
    } else {
        format!("{w}er")
    }
}

/// How far: 1 "a bit", 2 as said, 3 "way".
fn how_far(t: &str) -> i8 {
    if has(t, &["a bit", "a little", "a touch", "a tad", "slightly", "a hair", "a smidge", "somewhat", "kind of", "kinda", "a notch"]) {
        1
    } else if has(t, &["way", "much", "a lot", "far", "super", "really", "extremely", "massively", "so much", "tons", "completely"]) {
        3
    } else {
        2
    }
}

/// What the words want more of, if they say.
fn wish(t: &str) -> Option<Q> {
    let mut found: Option<(usize, Q)> = None;
    for (q, words) in QUALITIES {
        for w in *words {
            if t.contains(&format!(" {} ", comparative(w))) {
                let far = w.len() + 10;
                let less = has(t, &[&format!("no {}", comparative(w)), &format!("not {}", comparative(w))]);
                if !less && found.is_none_or(|f| far > f.0) {
                    found = Some((far, *q));
                }
                continue;
            }
            let Some(at) = t.find(&format!(" {w} ")) else { continue };
            let before = t[..at].trim_end().to_string() + " ";
            let after = &t[at + w.len() + 1..];
            // the words just before it, without the filler between
            let near: Vec<&str> = before.split_whitespace().rev().filter(|x| !["very", "really", "quite", "so", "a", "bit", "little", "kind", "of", "kinda", "just", "way", "much", "all", "pretty", "that", "far"].contains(x)).take(1).collect();
            let near = near.first().copied().unwrap_or("");
            let tail: String = format!(" {}", before.split_whitespace().rev().take(5).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" ")) + " ";
            let pos = if after.starts_with(" enough ") && has(&tail, &["not", "isn't", "aren't", "doesn't", "don't", "never", "wasn't"]) {
                Some(*q)
            } else if near == "too" || near == "less" || has(&tail, &["not as", "not so", "less", "don't want it", "don't make it", "stop being", "wasn't so", "weren't so", "isn't so"]) {
                Some(q.other())
            } else if COMPLAINTS.contains(w) && ["feel", "feels", "sound", "sounds", "feeling"].contains(&near) && !["make", "want", "should", "need", "needs"].iter().any(|v| has(&tail, &[v])) {
                Some(q.other())
            } else if near == "more" || ["make", "made", "making", "want", "wanted", "needs", "need", "should", "could", "wish", "go", "keep", "get", "turn", "sound", "feel", "be"].iter().any(|v| has(&tail, &[v])) && !has(&tail, &["not"]) {
                // "make the drums sound weak" is a wish too: said outright
                Some(*q)
            } else if COMPLAINTS.contains(w) && (["is", "are", "feels", "feel", "sounds", "sound", "seems", "gets", "it's", "that's", "getting", "becomes", "kinda", "bit", "went"].contains(&near) || before.trim().is_empty()) {
                Some(q.other())
            } else {
                None
            };
            if let Some(p) = pos.filter(|_| found.is_none_or(|f| w.len() > f.0)) {
                found = Some((w.len(), p));
            }
        }
    }
    found.map(|f| f.1)
}

/// The part a direction names, if it names just one ("the beat" is the whole thing).
fn part(t: &str) -> Option<&'static str> {
    let t = t.replace(" kick it ", " ").replace(" a kick ", " ");
    let mut v: Vec<&'static str> = Vec::new();
    for w in t.split_whitespace().filter(|w| !["beat", "solo", "harmony"].contains(w)) {
        if let Some(p) = producer::part_word(w) {
            if !v.contains(&p) {
                v.push(p);
            }
        }
    }
    (v.len() == 1).then(|| v[0])
}

fn parts(t: &str) -> Vec<&'static str> {
    let t = t.replace(" kick it ", " ").replace(" a kick ", " ");
    let mut v: Vec<&'static str> = Vec::new();
    for w in t.split_whitespace().filter(|w| !["beat", "solo"].contains(w)) {
        if let Some(p) = producer::part_word(w).filter(|p| !v.contains(p)) {
            v.push(p);
        }
    }
    v
}

/// Another sound for a part: the darkest or brightest of a few, by how they were heard.
fn another(sess: &mut Session, p: &str, bright: Option<bool>) -> Option<String> {
    let ears = crate::ears::known();
    let name = |s: &str| s.split_once(':').map(|x| x.1).unwrap_or(s).to_string();
    // judged against what is there now
    let mut now = sess.spec.clone();
    if let (Some(r), Some(s)) = (now.roll.as_mut(), sess.sounds.get(p)) {
        r.sounds.insert(p.into(), s.clone());
    }
    let mut found: Vec<String> = (0..if bright.is_some() { 14 } else { 1 }).filter_map(|_| theory::another_sound(&now, p)).collect();
    if let Some(up) = bright {
        let hz = |s: &String| ears.heard.get(&name(s)).map(|x| x.bright);
        if found.iter().any(|s| hz(s).is_some()) {
            found.retain(|s| hz(s).is_some());
            found.sort_by(|a, b| hz(a).partial_cmp(&hz(b)).unwrap_or(std::cmp::Ordering::Equal));
            if up {
                found.reverse();
            }
        }
    }
    let s = found.into_iter().next()?;
    sess.sounds.insert(p.into(), s.clone());
    Some(name(&s))
}

/// Which parts play in a section now.
pub(crate) fn playing(sec: &Section, spec: &Spec) -> Vec<String> {
    if !sec.only.is_empty() {
        return sec.only.clone();
    }
    let kind = producer::kind_word(&sec.kind);
    let (s, out) = producer::section_spec(spec, kind);
    ["drums", "break", "bass", "chords", "lead", "sample"].iter().filter(|p| !out.contains(p) && (**p != "lead" || s.lead) && (**p != "break" || spec.breaks) && (**p != "sample" || crate::flip::sample(spec).is_some())).map(|p| p.to_string()).collect()
}

fn step(v: &mut i8, by: i8) {
    *v = (*v + by).clamp(-3, 3);
}

/// Move one quality on the sections named, or on the whole song.
fn turn(sess: &mut Session, plan: &mut Vec<Section>, at: Option<&(Vec<usize>, String)>, q: Q, far: i8) -> Option<String> {
    let whole = at.is_none();
    let song = !sess.song.is_empty();
    let all: Vec<usize> = (0..plan.len()).collect();
    let on: &[usize] = at.map(|x| x.0.as_slice()).unwrap_or(&all);
    let of = at.map(|x| format!("{} ", x.1)).unwrap_or_default();
    let spec = &mut sess.spec;
    let little = far.min(2) / 2 + far / 3; // 0, 1, 2
    Some(match q {
        Q::Dark | Q::Bright => {
            let by = if q == Q::Dark { 1 } else { -1 } * if far == 3 { 2 } else { 1 };
            if whole {
                let was = spec.dark;
                spec.dark = (was + by).clamp(-2, 2);
                if spec.dark == was {
                    return Some(format!("it's as {} as it goes already", if by > 0 { "dark" } else { "bright" }));
                }
            } else {
                on.iter().for_each(|i| plan[*i].dark = (plan[*i].dark + by).clamp(-3, 3));
            }
            format!("{of}{}{}", if far == 3 { "much " } else { "" }, if by > 0 { "darker" } else { "brighter" })
        }
        Q::Big | Q::Small | Q::Loud | Q::Quiet => {
            let up = matches!(q, Q::Big | Q::Loud);
            if whole {
                let was = spec.energy;
                spec.energy = (was + if up { 1 } else { -1 } * if far == 3 { 2 } else { 1 }).clamp(-2, 2);
                // the patterns are as thin (or busy) as they get: then the playing and who plays
                if spec.energy == was {
                    let old = plan.clone();
                    if song {
                        plan.iter_mut().for_each(|x| step(&mut x.push, if up { 1 } else { -1 }));
                    }
                    if *plan == old {
                        return Some(format!("it's as {} as it goes already", if up { "full" } else { "sparse" }));
                    }
                }
                return Some(if up { "bigger and busier" } else { "sparser, more room" }.into());
            }
            for i in on {
                step(&mut plan[*i].push, if up { far } else { -far });
                if up {
                    plan[*i].only.clear();
                    plan[*i].fade = false;
                }
            }
            format!("{of}{}", if up { "bigger" } else { "quieter and sparser" })
        }
        Q::Fast | Q::Slow => {
            let by = [4.0, 8.0, 16.0][little as usize] * if q == Q::Fast { 1.0 } else { -1.0 };
            if !whole {
                return Some(format!("{of}stays at {:.0} BPM: the song has one tempo (say \"faster\" to move all of it, or \"make {of}bigger\")", spec.bpm));
            }
            spec.bpm = (spec.bpm + by).clamp(40.0, 220.0);
            format!("{:.0} BPM", spec.bpm)
        }
        Q::Long | Q::Short => {
            if whole && !song {
                spec.bars = if q == Q::Long { (spec.bars * 2).min(32) } else { (spec.bars / 2).max(2) };
                spec.form.clear();
                plan.clear();
                return Some(format!("{} bars", spec.bars));
            }
            let was: usize = plan.iter().map(|x| x.bars).sum();
            for i in on {
                let b = plan[*i].bars;
                plan[*i].bars = match (q, far) {
                    (Q::Long, 1) => b + 4,
                    (Q::Long, 2) if whole => (b as f32 * 1.4 / 4.0).round() as usize * 4,
                    (Q::Long, _) => b * 2,
                    (_, 1) => b.saturating_sub(4),
                    (_, 2) if whole => (b as f32 * 0.7 / 4.0).round() as usize * 4,
                    _ => b / 8 * 4,
                }
                .clamp(4, 32);
            }
            let now: usize = plan.iter().map(|x| x.bars).sum();
            if now == was {
                return Some(format!("{}can't get any {} than this", if of.is_empty() { "it ".to_string() } else { of }, if q == Q::Long { "longer" } else { "shorter" }));
            }
            let secs = now as f32 * 240.0 / spec.bpm;
            format!("{of}{} ({was} → {now} bars, the song {}:{:02})", if q == Q::Long { "longer" } else { "shorter" }, secs as u32 / 60, secs as u32 % 60)
        }
        Q::Weird => {
            if !whole {
                on.iter().for_each(|i| plan[*i].turn = plan[*i].turn.wrapping_add(1));
                return Some(format!("{of}rewritten: other chords, the tune turned around"));
            }
            // a mode with more colour, or another one if it has that already
            let now = spec.roll.as_ref().map(|r| r.mode)?;
            let to: &[Mode] = if spec.minor { &[Mode::Phrygian, Mode::HarmonicMinor, Mode::Dorian] } else { &[Mode::Lydian, Mode::Mixolydian] };
            let to: Vec<Mode> = to.iter().copied().filter(|m| *m != now).collect();
            if spec.heard.is_some() {
                return None;
            }
            let m = Rand(theory::fresh()).pick(&to);
            theory::set_mode(spec, m);
            format!("stranger: now in {}", m.name())
        }
        Q::Plain => {
            if !whole {
                on.iter().for_each(|i| {
                    plan[*i].turn = 0;
                    plan[*i].push = 0;
                });
                return Some(format!("{of}back to the plain version"));
            }
            let m = if spec.minor { Mode::Aeolian } else { Mode::Ionian };
            if spec.roll.as_ref()?.mode == m || spec.heard.is_some() {
                spec.energy = (spec.energy - 1).max(-2);
                return Some("simpler".into());
            }
            theory::set_mode(spec, m);
            format!("plainer: now in {}", if spec.minor { "natural minor" } else { "plain major" })
        }
        Q::Wet | Q::Dry => {
            let by = [0.08, 0.15, 0.3][little as usize] * if q == Q::Wet { 1.0 } else { -1.0 };
            for p in ["chords", "lead"] {
                let m = sess.mix.entry(p.into()).or_insert([0.0; 3]);
                m[2] = (m[2] + by).clamp(-1.0, 1.0);
            }
            format!("{} on the chords and lead", if q == Q::Wet { "more room" } else { "closer, less reverb" })
        }
        Q::Warm | Q::Cold => {
            let mut got = Vec::new();
            for p in ["chords", "lead"] {
                if p == "lead" && !sess.spec.lead && !song {
                    continue;
                }
                if let Some(n) = another(sess, p, Some(q == Q::Cold)) {
                    got.push(format!("{p} → {n}"));
                }
            }
            if got.is_empty() {
                return None;
            }
            format!("{}: {}", if q == Q::Warm { "warmer" } else { "colder, clearer" }, got.join(", "))
        }
        Q::Worn | Q::Clean => {
            theory::set_wabi(spec, q == Q::Worn);
            if q == Q::Worn { "looser and more human, worn tape" } else { "tighter and cleaner" }.into()
        }
    })
}

/// A move on one part ("the bass is too loud", "a warmer lead", "the chords are boring").
fn on_part(sess: &mut Session, p: &'static str, q: Q, far: i8) -> Option<String> {
    let amount = [0.04, 0.08, 0.14][(far.clamp(1, 3) - 1) as usize];
    let mix = |sess: &mut Session, k: usize, by: f32| {
        let m = sess.mix.entry(p.into()).or_insert([0.0; 3]);
        m[k] = (m[k] + by).clamp(-1.0, 1.0);
    };
    Some(match q {
        Q::Loud | Q::Big => {
            mix(sess, 0, amount);
            format!("{p} louder")
        }
        Q::Quiet | Q::Small => {
            mix(sess, 0, -amount);
            format!("{p} quieter")
        }
        Q::Wet => {
            mix(sess, 2, amount * 2.0);
            format!("{p} more reverb")
        }
        Q::Dry => {
            mix(sess, 2, -amount * 2.0);
            format!("{p} less reverb")
        }
        Q::Dark | Q::Warm => format!("{p} → {} (darker)", another(sess, p, Some(false))?),
        Q::Bright | Q::Cold => format!("{p} → {} (brighter)", another(sess, p, Some(true))?),
        Q::Weird | Q::Plain | Q::Worn | Q::Clean => format!("{p} → {}", another(sess, p, None)?),
        Q::Fast | Q::Slow | Q::Long | Q::Short => return None,
    })
}

const LESS: &[&str] = &["breathe", "too much going on", "too many things", "all over the place", "let it breathe", "needs to breathe", "breathing room", "room to breathe", "needs space", "needs more space", "more space", "needs air", "strip it back", "strip it down", "stripped down", "stripped back", "strip back", "pull it back", "dial it back", "dial it down", "tone it down", "take it down", "take it down a notch", "bring it down", "simmer down", "back off", "less is more", "calm it down", "calm down", "settle down", "less going on", "less intense"];
const MORE: &[&str] = &["take it up", "take it up a notch", "step it up", "kick it up", "kick it up a notch", "turn it up a notch", "ramp it up", "bring it up", "amp it up", "go off", "goes off", "go harder", "hit harder", "hits harder", "more impact", "more punch", "more oomph", "more power", "more weight", "more life", "more excitement", "more energy", "more intensity", "more going on", "bring it to life", "needs energy", "needs life", "doesn't hit", "isn't hitting", "not hitting", "underwhelming", "anticlimactic", "anti climactic", "let it rip", "let loose", "no energy", "needs a kick", "punch in the face", "slap in the face", "hits like a truck", "hit like a truck", "blow the roof off", "blow me away", "melt faces", "go crazy", "goes crazy", "go wild", "knock me over", "bring the house down", "explode", "explodes", "pop more", "pops more"];
const SHORTER: &[&str] = &["drags", "dragging", "drags on", "goes on too long", "goes on forever", "goes on and on", "takes too long", "takes forever", "gets old", "loses me", "loses steam", "outstays its welcome", "overstays its welcome", "tighten it up", "trim it", "trim", "wrap it up", "never ends"];
const LONGER: &[&str] = &["over too soon", "ends too soon", "over too quickly", "ends too quickly", "ends abruptly", "too abrupt", "cuts off", "more time", "stretch it out", "stretch out", "extend", "draw it out", "let it ride", "let it go on", "let it linger"];
const FRESH: &[&str] = &["a surprise", "surprise", "surprises", "change it up", "switch it up", "switch up", "shake it up", "mix it up", "a twist", "plot twist", "curveball", "left turn", "take it somewhere", "take it somewhere else", "take me somewhere", "take me somewhere else", "go somewhere else", "surprise me", "surprise us", "something unexpected", "do something different", "something different", "do something else", "do something with", "rewrite", "rework", "redo", "isn't working", "not working", "doesn't work", "don't like", "do something interesting", "needs work"];
const MISSING: &[&str] = &["missing something", "something missing", "something's missing", "something is missing", "needs something", "needs something else", "needs a little something", "needs more", "feels incomplete", "incomplete", "unfinished", "not there yet", "spice it up", "make it interesting", "make it pop", "needs spice", "add something", "give it something"];

/// Carry out one clause. `last` is what the clause before was about ("…, make it weirder").
fn clause(sess: &mut Session, plan: &mut Vec<Section>, t: &str, last: &mut Option<(Vec<usize>, String)>) -> Vec<String> {
    let song = !sess.song.is_empty();
    let far = how_far(t);
    let mut did = Vec::new();
    // shapes of the whole thing first: "the end" in "explode at the end" isn't a place to look
    let shapes = arcs(t);
    if !shapes.is_empty() && part(t).is_none() {
        // "the intro is flat" is about the intro
        let place = sections(t, plan);
        if !(shapes == [Arc::Contrast] && place.is_some()) {
            for a in shapes {
                if bend(plan, a) {
                    did.push(a.says().to_string());
                } else {
                    did.push(format!("it already has {}", a.says()));
                }
            }
            return did;
        }
    }
    let mut at = sections(t, plan);
    if at.is_none() && last.is_some() && (has(t, &["it", "that", "there"]) || t.split_whitespace().count() <= 2) {
        at = last.clone();
    }
    if let Some((v, name)) = &at {
        if v.is_empty() {
            // ("add a bridge" is for the section maker)
            if has(t, &["add", "new", "write", "give me", "make a", "put in", "put a"]) {
                return did;
            }
            return vec![format!("no {} in this song (say \"add a {}\" for one)", name.trim_start_matches("the "), name.rsplit(' ').next().map(|w| if w == "chorus" { w } else { w.trim_end_matches('s') }).unwrap_or("bridge"))];
        }
        *last = at.clone();
    }
    // the whole song, by name
    if has(t, &["whole song", "whole thing", "entire song", "everything", "all of it", "overall"]) {
        at = None;
    }
    let named = parts(t);
    // the verb, not the section
    let drops = t.starts_with(" drop ") || has(t, &["just drop", "and drop", "can you drop"]);
    if let Some((v, name)) = &at {
        if named.is_empty() && has(t, &["start with", "open with", "starts with", "opens with", "begin with"]) && plan.len() < 16 {
            // the peak first: a short one, then the song
            let mut x = plan[v[0]].clone();
            x.bars = x.bars.min(8);
            if plan[0].kind == "intro" {
                plan.remove(0);
            }
            plan.insert(0, x);
            *last = None;
            return vec![format!("starts with {name}")];
        }
        // who plays there: "no drums in the intro", "just piano in the bridge", "bring the drums into the verse"
        if !named.is_empty() {
            let list = named.join(" and ");
            let off = has(t, &["no", "without", "remove", "take out", "lose", "mute", "kill", "cut", "hold back", "hold"]) && !has(t, &["no longer"]) || drops;
            let until = has(t, &["until", "till", "before"]);
            if until {
                // "hold the drums back until the drop"
                // (a song that opens on it waits for the next one)
                let Some(to) = v.iter().copied().find(|i| *i > 0 && !v.contains(&(i - 1))) else {
                    return vec![format!("the song starts with {name} already: nothing comes before")];
                };
                for i in 0..to {
                    let keep: Vec<String> = playing(&plan[i], &sess.spec).into_iter().filter(|p| !named.contains(&p.as_str())).collect();
                    plan[i].only = if keep.is_empty() { vec!["chords".into()] } else { keep };
                }
return vec![format!("no {list} until {name}")];
            }
            if has(t, &["only", "just", "nothing but", "solo"]) {
                v.iter().for_each(|i| plan[*i].only = named.iter().map(|p| p.to_string()).collect());
                return vec![format!("{name}: only {list}")];
            }
            if off {
                for i in v {
                    let keep: Vec<String> = playing(&plan[*i], &sess.spec).into_iter().filter(|p| !named.contains(&p.as_str())).collect();
                    if keep.is_empty() {
                        return vec![format!("{name} would be silent without the {list}: left as it is")];
                    }
                    plan[*i].only = keep;
                }
                return vec![format!("{name}: no {list}")];
            }
            if has(t, &["add", "bring", "bring in", "put", "with", "want", "needs", "need", "have"]) && wish(t).is_none() {
                for i in v {
                    let mut now = playing(&plan[*i], &sess.spec);
                    for p in &named {
                        if *p == "break" {
                            sess.spec.breaks = true;
                        }
                        if *p == "sample" && crate::flip::sample(&sess.spec).is_none() {
                            crate::flip::direct(sess, "add a sample");
                        }
                        if !now.iter().any(|x| x == p) {
                            now.push(p.to_string());
                        }
                    }
                    plan[*i].only = now;
                }
                return vec![format!("{name}: {list} in")];
            }
        } else if has(t, &["remove", "cut", "lose", "delete", "get rid of", "take out", "no", "skip", "kill"]) | drops && wish(t).is_none() && !has(t, &["cut off"]) {
            // the section itself goes
            if plan.len() - v.len() < 2 {
                return vec!["a song needs at least two sections: left as it is".into()];
            }
            let gone = v.clone();
            let mut k = 0;
            plan.retain(|_| {
                k += 1;
                !gone.contains(&(k - 1))
            });
            *last = None;
            return vec![format!("{name} gone")];
        }
        if has(t, &["twice", "repeat", "again", "double"]) && plan.len() < 16 {
            let i = v[v.len() - 1];
            let mut x = plan[i].clone();
            x.turn = x.turn.wrapping_add(1);
            plan.insert(i + 1, x);
            *last = None;
            return vec![format!("{name} once more, a little different")];
        }
    }
    // tension before the big moments
    if has(t, &["more tension", "build tension", "more suspense", "more anticipation", "transition", "transitions", "needs tension", "bigger build", "longer build"]) {
        if !song {
            return did;
        }
        let peaks: Vec<usize> = (1..plan.len()).filter(|i| matches!(plan[*i].kind.as_str(), "chorus" | "drop")).collect();
        let Some(i) = peaks.last().copied() else { return did };
        if plan[i - 1].kind == "prechorus" {
            plan[i - 1].bars = (plan[i - 1].bars + 4).min(16);
            plan[i - 1].dark = (plan[i - 1].dark + 1).min(3);
        } else if plan.len() < 16 {
            plan.insert(i, Section { kind: "prechorus".into(), bars: 8, lift: plan[i - 1].lift, dark: 1, ..Default::default() });
        }
        return vec![format!("a longer build before the last {}", plan[plan.len().min(i + 2) - 1].kind)];
    }
    if has(t, &["goosebumps", "chills", "the feels", "more emotional", "more emotion", "more feeling", "more soul", "more heart", "in the feels", "make me cry", "more soulful", "more human feeling"]) {
        sess.spec.lead = true;
        if sess.spec.heard.is_none() && !sess.spec.minor && sess.spec.roll.is_some() {
            theory::set_mode(&mut sess.spec, Mode::Aeolian);
        }
        sess.spec.energy = (sess.spec.energy - 1).max(-2);
        let m = sess.mix.entry("lead".into()).or_insert([0.0; 3]);
        m[2] = (m[2] + 0.12).min(1.0);
        return vec![format!("more feeling: the tune to the front, more room around it, {}", sess.spec.key_name())];
    }
    // "bring the drums in later", "the bass should come in earlier"
    if at.is_none() && song && !named.is_empty() && has(t, &["later", "earlier", "sooner"]) {
        let is_in = |x: &Section, spec: &Spec| playing(x, spec).iter().any(|p| named.contains(&p.as_str()));
        let list = named.join(" and ");
        let Some(i) = (0..plan.len()).find(|i| is_in(&plan[*i], &sess.spec)) else { return did };
        if has(t, &["later"]) {
            let keep: Vec<String> = playing(&plan[i], &sess.spec).into_iter().filter(|p| !named.contains(&p.as_str())).collect();
            plan[i].only = if keep.is_empty() { vec![if named.contains(&"chords") { "lead" } else { "chords" }.into()] } else { keep };
            return vec![format!("{list} sit out the {}", plan[i].kind)];
        }
        if i == 0 {
            return vec![format!("{list} are in from the start already")];
        }
        let mut now = playing(&plan[i - 1], &sess.spec);
        now.extend(named.iter().map(|p| p.to_string()));
        plan[i - 1].only = now;
        return vec![format!("{list} in from the {}", plan[i - 1].kind)];
    }
    // a part's own trouble
    if let Some(p) = part(t).filter(|_| at.is_none()) {
        if has(t, &["can't hear", "cant hear", "can barely hear", "lost in the mix", "gets lost", "bring out", "bring up", "push up"]) {
            did.extend(on_part(sess, p, Q::Loud, 2));
            return did;
        }
        if has(t, &["annoying", "annoys me", "isn't working", "not working", "doesn't work", "doesn't fit", "not feeling", "over the", "sick of", "tired of", "wrong", "different", "another", "new", "something else", "ugly", "sucks"]) && !has(t, &["louder", "quieter"]) {
            if let Some(n) = another(sess, p, None) {
                return vec![format!("{p} → {n}")];
            }
        }
        // "more bass", "less drums", "the lead is a bit much"
        let next_to = |w: &str| t.split_whitespace().collect::<Vec<_>>().windows(2).any(|x| x[0] == w && producer::part_word(x[1]) == Some(p));
        let q = if next_to("more") {
            Some(Q::Loud)
        } else if next_to("less") || t.ends_with(" much ") {
            Some(Q::Quiet)
        } else {
            wish(t)
        };
        if let Some(q) = q {
            did.extend(on_part(sess, p, q, far.min(if t.ends_with(" much ") { 2 } else { 3 })));
        }
        return did;
    }
    if !named.is_empty() && at.is_none() {
        return did; // several parts at once: the plain changes know those
    }
    let place = at.as_ref();
    // stock phrases
    let q = if has(t, SHORTER) {
        Some(Q::Short)
    } else if has(t, LONGER) {
        if at.is_none() && has(t, &["over too soon", "ends too soon", "over too quickly", "ends too quickly", "ends abruptly", "too abrupt", "cuts off"]) && !plan.is_empty() && song {
            let i = plan.len() - 1;
            plan[i].bars = (plan[i].bars * 2).clamp(8, 32);
            plan[i].fade = true;
            return vec![format!("a longer ending: {} bars, fading", plan[i].bars)];
        }
        Some(Q::Long)
    } else if has(t, LESS) {
        Some(Q::Small)
    } else if has(t, MORE) {
        Some(Q::Big)
    } else if has(t, &["more vibe", "more vibes", "more character", "more flavor", "more flavour", "more personality", "more texture"]) {
        Some(Q::Worn)
    } else {
        wish(t)
    };
    if place.is_some() || q.is_none() {
        // "the middle is boring", "do something different in the bridge"
        if has(t, FRESH) && (place.is_some() || song && !has(t, &["don't like", "rewrite", "redo", "rework"])) {
            let spot = place.cloned().unwrap_or_else(|| {
                // two thirds in, where a song wants a turn
                let i = (plan.len() * 2 / 3).min(plan.len().saturating_sub(2));
                (vec![i], format!("the {}", plan[i].kind))
            });
            spot.0.iter().for_each(|i| plan[*i].turn = plan[*i].turn.wrapping_add(1));
            if place.is_none() && !sess.spec.style.is_dark() && spot.0[0] > 0 {
                // and it doesn't come back down
                plan.iter_mut().skip(spot.0[0]).for_each(|x| x.lift = (x.lift + 2) % 12);
                return vec![format!("a turn at {}: other chords, up a step from there", spot.1)];
            }
            return vec![format!("{} rewritten: other chords, the tune turned around", spot.1)];
        }
    }
    if q.is_none() && has(t, MISSING) {
        return missing(sess, plan, place);
    }
    let Some(q) = q else { return did };
    // boring as a whole: a song wants contrast, a loop wants something on top
    if q == Q::Weird && at.is_none() && COMPLAINTS.iter().any(|w| has(t, &[w])) {
        if song {
            bend(plan, Arc::Contrast);
            let mut seen: Vec<String> = Vec::new();
            for x in plan.iter_mut() {
                if seen.contains(&x.kind) {
                    x.turn = x.turn.wrapping_add(1);
                }
                seen.push(x.kind.clone());
            }
            return vec!["less samey: repeated sections each get their own turn, quiet parts quieter, loud parts louder".into()];
        }
        return missing(sess, plan, None);
    }
    // a song that doesn't hit: its big moments
    let peaks: Vec<usize> = (0..plan.len()).filter(|i| matches!(plan[*i].kind.as_str(), "chorus" | "drop")).collect();
    if q == Q::Big && at.is_none() && song && !peaks.is_empty() && has(t, &["doesn't hit", "isn't hitting", "not hitting", "underwhelming", "anticlimactic", "anti climactic", "more impact", "more punch", "hit harder", "hits harder"]) {
        let kind = plan[peaks[0]].kind.clone();
        did.extend(turn(sess, plan, Some(&(peaks, format!("the {kind}s"))), Q::Big, far));
        return did;
    }
    did.extend(turn(sess, plan, place, q, far));
    did
}

/// "It's missing something": the first thing that really is missing.
fn missing(sess: &mut Session, plan: &mut [Section], at: Option<&(Vec<usize>, String)>) -> Vec<String> {
    if let Some((v, name)) = at {
        let mut added = Vec::new();
        for i in v {
            let mut now = playing(&plan[*i], &sess.spec);
            if let Some(p) = ["bass", "chords", "drums", "lead"].iter().find(|p| !now.iter().any(|n| n == *p)) {
                now.push(p.to_string());
                plan[*i].only = now;
                if !added.contains(p) {
                    added.push(p);
                }
            } else {
                step(&mut plan[*i].push, 1);
            }
        }
        return vec![if added.is_empty() { format!("{name} fuller") } else { format!("{name}: added {}", added.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" and ")) }];
    }
    if let Some(p) = sess.muted.pop_first() {
        return vec![format!("the {p} back in")];
    }
    if !sess.spec.lead && sess.song.is_empty() {
        sess.spec.lead = true;
        return vec!["a melody on top".into()];
    }
    if sess.spec.energy < 1 {
        sess.spec.energy += 1;
        return vec!["more movement: extra hats and pickups".into()];
    }
    if !sess.spec.breaks {
        sess.spec.breaks = true;
        return vec!["a chopped break under the drums".into()];
    }
    match another(sess, "lead", None) {
        Some(n) => vec![format!("another voice for the tune: {n}")],
        None => Vec::new(),
    }
}

/// "More like a rainy night", "make it feel like a sunrise": the open song leans to a picture.
fn toward(sess: &mut Session, t: &str) -> Vec<String> {
    let like = has(t, &["like", "vibe", "vibes", "feel", "feeling", "mood", "belongs in", "fit for", "for a", "for the"]);
    if !like || t.split_whitespace().count() > 14 {
        return Vec::new();
    }
    let Some(p) = picture(t) else { return Vec::new() };
    let spec = &mut sess.spec;
    let mut what = Vec::new();
    if p.dark != 0 {
        spec.dark = (spec.dark + p.dark.signum()).clamp(-2, 2);
        what.push(if p.dark > 0 { "darker" } else { "brighter" }.to_string());
    }
    if p.energy != 0 {
        spec.energy = (spec.energy + p.energy.signum()).clamp(-2, 2);
        what.push(if p.energy > 0 { "busier" } else { "sparser" }.to_string());
    }
    let bpm = (spec.bpm * p.pace).round();
    if bpm != spec.bpm {
        spec.bpm = bpm.clamp(40.0, 220.0);
        what.push(format!("{:.0} BPM", spec.bpm));
    }
    if let Some(m) = p.minor.filter(|m| *m != spec.minor && spec.heard.is_none() && spec.roll.is_some()) {
        theory::set_mode(spec, if m { Mode::Aeolian } else { Mode::Ionian });
        what.push(spec.key_name());
    }
    if p.wabi {
        theory::set_wabi(spec, true);
        what.push("worn and loose".into());
    }
    for part in ["chords", "lead"] {
        if let Some(n) = another(sess, part, Some(p.dark <= 0).filter(|_| p.dark != 0)) {
            what.push(format!("{part} → {n}"));
        }
    }
    vec![format!("toward {}: {}", p.seen.join(", "), what.join(", "))]
}

/// Carry a loose direction out on the open song. Returns what it did, in words; empty = not a
/// direction it follows. `first`: only what the plain changes ("darker", "louder drums") would
/// get wrong or miss: places in the song, complaints, shapes, "too much".
pub fn direct(sess: &mut Session, request: &str, first: bool) -> Vec<String> {
    let t = plain(request);
    if question(&t) || t.split_whitespace().count() > 30 || has(&t, &["remind", "email", "my computer", "my phone", "my screen", "window", "browser"]) {
        return Vec::new();
    }
    // "add a bridge", "make a chorus" make a section; "swap the…" and pump talk have their own words
    let t2 = [" a bit ", " a little ", " a touch ", " a tad ", " a notch ", " a lot "].iter().fold(t.clone(), |t, w| t.replace(w, " "));
    if t2.starts_with(" swap ") || t2.starts_with(" replace ") || has(&t, &["pump", "sidechain", "side chain", "effects", "fx"]) {
        return Vec::new();
    }
    let was = sess.clone();
    let mut plan = producer::song_plan(&sess.spec);
    let before = plan.clone();
    let mut last = None;
    let mut did = Vec::new();
    let mut any = false;
    for c in t_clauses(request) {
        // a plain change stays with the plain words unless it's about a place or a complaint
        let c2 = [" a bit ", " a little ", " a lot "].iter().fold(c.clone(), |t, w| t.replace(w, " "));
        let sec = sections(&c, &plan);
        if sec.is_some() && ["add a", "add an", "make a", "make an", "write a", "write an", "give me a", "give it a", "new"].iter().any(|w| c2.contains(&format!(" {w} "))) && !has(&c, &["make a bigger"]) && arcs(&c).is_empty()
            // ("add a sample to the verse" is about the verse there is)
            && (parts(&c).is_empty() || !has(&c, &["to the", "in the", "into the"])) {
            any = true;
            did.extend(producer::revise_one(sess, &c));
            continue;
        }
        let loose = sec.is_some() || last.is_some() && (has(&c, &["it", "that"]) || c.split_whitespace().count() <= 2) || !arcs(&c).is_empty() || has(&c, &["too", "enough", "not so", "not as", "way", "much", "slightly"]) || has(&c, &["more vibe", "more character", "more texture", "more flavor", "more personality"]) || part(&c).is_some() && has(&c, &["more bass", "more drums", "less bass", "less drums", "more lead", "less lead", "more chords", "less chords", "more piano", "less piano"]) || [LESS, MORE, SHORTER, LONGER, FRESH, MISSING].iter().any(|l| has(&c, l)) || COMPLAINTS.iter().any(|w| has(&c, &[w]));
        any |= loose || !first;
        let mut d = Vec::new();
        if loose || !first {
            d = toward(sess, &c);
            if d.is_empty() {
                d = clause(sess, &mut plan, &c, &mut last);
            }
        }
        if d.is_empty() && first {
            d = producer::revise_one(sess, &c);
            if let Some((_, name)) = sec.filter(|x| !x.0.is_empty() && !d.is_empty() && !d.iter().any(|w| w.starts_with("new "))) {
                d.push(format!("(everywhere, not only {name}: that isn't set section by section)"));
            }
        }
        did.extend(d);
    }
    if did.is_empty() || !any {
        *sess = was;
        return Vec::new();
    }
    if plan != before && !plan.is_empty() {
        sess.spec.form = plan;
        if sess.song.is_empty() {
            did.push("you'll hear that once it's a song: say \"turn it into a song\"".into());
        }
    }
    did
}

/// The clauses of a request, each in plain words.
fn t_clauses(request: &str) -> Vec<String> {
    request.to_lowercase().replace('’', "'").split([',', ';', '.', '!']).flat_map(|c| c.split(" and then ").map(String::from).collect::<Vec<_>>()).flat_map(|c| c.split(" but ").map(String::from).collect::<Vec<_>>()).flat_map(|c| {
        // "drums and bass" stays together, "darker and slower" comes apart
        let bits: Vec<String> = c.split(" and ").map(String::from).collect();
        let keep = bits.windows(2).any(|w| {
            let a = w[0].split_whitespace().next_back().is_some_and(|x| producer::part_word(x).is_some());
            let b = w[1].split_whitespace().next().is_some_and(|x| producer::part_word(x).is_some()) || w[1].split_whitespace().nth(1).is_some_and(|x| producer::part_word(x).is_some()) && w[1].trim_start().starts_with("the ");
            a && b
        }) || !arcs(&plain(&c)).is_empty() || ["on and on", "builds and builds", "ups and downs", "ebb and flow"].iter().any(|w| c.contains(w));
        if keep {
            return vec![c];
        }
        // "too loud and busy": too busy as well
        let mut too = false;
        bits.into_iter().map(|b| {
            let carried = too && b.split_whitespace().count() <= 2 && !plain(&b).contains(" too ");
            too = plain(&b).contains(" too ") || carried;
            if carried { format!("too {b}") } else { b }
        }).collect()
    }).map(|c| plain(&c)).filter(|c| !c.trim().is_empty()).collect()
}

// ---------------------------------------------------------------- going back

/// The songs before this one, newest last, with the words that changed them.
#[derive(serde::Serialize, serde::Deserialize)]
struct Step {
    was: Session,
    words: String,
}

fn steps_path() -> std::path::PathBuf {
    Session::path().with_file_name("producer_steps.json")
}

fn steps() -> Vec<Step> {
    std::fs::read_to_string(steps_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn keep_steps(s: &[Step]) {
    let _ = std::fs::write(steps_path(), serde_json::to_string(s).unwrap_or_default());
}

/// Remember a song before it changes, so "go back" can.
pub fn before(was: Option<Session>, words: &str) {
    if let Some(was) = was {
        let mut s = steps();
        s.push(Step { was, words: words.into() });
        let extra = s.len().saturating_sub(20);
        s.drain(..extra);
        keep_steps(&s);
    }
}

/// Take the last step off: the song as it was, and the words that had changed it.
pub fn back() -> Option<(Session, String)> {
    let mut s = steps();
    let x = s.pop()?;
    keep_steps(&s);
    Some((x.was, x.words))
}

/// The last thing asked for, to do again.
pub fn last_words() -> Option<String> {
    steps().pop().map(|s| s.words).filter(|w| !w.is_empty())
}

/// "undo", "go back", "it was better before", "too far".
pub fn asks_back(q: &str) -> bool {
    let t = plain(q);
    let t = t.trim().trim_start_matches("no ").trim_start_matches("nah ").trim_start_matches("actually ").trim_start_matches("ok ");
    ["undo", "undo that", "undo it", "undo this", "go back", "go back one", "back", "revert", "revert that", "revert it", "put it back", "put it back how it was", "change it back", "take it back", "take that back", "scratch that", "never mind", "nevermind", "nah", "that was better", "that was better before", "it was better before", "it was better", "was better before", "better before", "i liked it before", "i liked it better before", "i preferred it before", "i liked the old one", "i liked the last one better", "i liked that better before", "too far", "that's too far", "that's too much", "too much", "not like that", "not that", "go back to how it was", "back to how it was", "the way it was"].contains(&t)
}

/// "more", "even more", "keep going", "further": the last direction again.
pub fn asks_again(q: &str) -> bool {
    let t = plain(q);
    ["more", "even more", "more of that", "more like that", "keep going", "further", "go further", "push it further", "push it", "a bit more", "a little more", "do that again", "not enough", "still not enough", "yes more", "yeah more", "same again"].contains(&t.trim())
}

#[cfg(test)]
#[path = "shape_tests.rs"]
mod tests;
