//! Your taste, learned from what you pick: "give me two versions" and choose one, or "I love
//! this", "I hate the bass". Each choice nudges weights on what the two takes differ in (the
//! instruments and their character, mode, tempo, groove…), and those weights lean the next
//! takes. One plain file (`taste.json` beside the memory), yours to read, edit or "reset my
//! taste".
//!
//! Before it learns from a choice it guesses it, and keeps score, so "what's my taste" can say
//! honestly whether it knows you yet (half right is no better than a coin).

use crate::palette::{Family, Traits};
use crate::producer::{Session, Spec};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Taste {
    /// feature → liking (0 = no opinion)
    pub weights: BTreeMap<String, f32>,
    pub choices: u32,
    /// choices guessed beforehand, and how many of those were right
    #[serde(default)]
    pub guessed: u32,
    #[serde(default)]
    pub right: u32,
}

pub type Features = BTreeMap<String, f32>;

/// How fast one choice moves a weight.
const STEP: f32 = 0.45;

pub fn path() -> std::path::PathBuf {
    crate::memory::path().with_file_name("taste.json")
}

pub fn load() -> Taste {
    std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn sound_features(part: &str, name: &str, f: Family, t: Traits, out: &mut Features) {
    let mut on = |k: String, v: f32| {
        out.insert(k, v);
    };
    on(format!("{part}: {name}"), 1.0);
    on(format!("{part}: {}", format!("{f:?}").to_lowercase()), 0.7);
    if t.light != 0 {
        on(format!("{part}: {}", if t.light > 0 { "bright" } else { "dark" }), 0.5);
    }
    if t.force != 0 {
        on(format!("{part}: {}", if t.force > 0 { "hard" } else { "soft" }), 0.5);
    }
    for (yes, w) in [(t.real, "played"), (t.retro, "vintage"), (t.worn, "worn")] {
        if yes {
            on(format!("{part}: {w}"), 0.5);
        }
    }
}

/// What a take is, in the terms taste is learned in. `only` = just this part's sound.
pub fn features(spec: &Spec, asked: &BTreeMap<String, String>, only: Option<&str>) -> Features {
    let mut out = Features::new();
    let ears = crate::ears::known();
    for part in ["drums", "bass", "chords", "lead"] {
        if only.is_some_and(|o| o != part) || part == "lead" && !spec.lead && only.is_none() {
            continue;
        }
        let Some(s) = asked.get(part).or(spec.roll.as_ref().and_then(|r| r.sounds.get(part))) else { continue };
        let n = s.split_once(':').map(|x| x.1).unwrap_or(s);
        match crate::palette::family(n) {
            Some(f) => {
                let named = crate::palette::traits(n, f);
                sound_features(part, n, f, ears.judge(part, n, f, named).unwrap_or(named), &mut out)
            }
            None => {
                out.insert(format!("{part}: {n}"), 1.0);
            }
        }
    }
    if only.is_some() {
        return out;
    }
    let mut on = |k: String, v: f32| {
        out.insert(k, v);
    };
    on(format!("style: {}", spec.style.name()), 0.6);
    on(format!("tempo: {}", if spec.bpm < 90.0 { "slow" } else if spec.bpm < 125.0 { "medium" } else { "fast" }), 0.4);
    if spec.dark != 0 {
        on(format!("mood: {}", if spec.dark > 0 { "darker" } else { "brighter" }), 0.5);
    }
    if spec.energy != 0 {
        on(format!("pace: {}", if spec.energy > 0 { "busier" } else { "sparser" }), 0.5);
    }
    if let Some(r) = &spec.roll {
        on(format!("mode: {}", r.mode.name()), 0.7);
        if !r.genre.is_empty() {
            on(format!("genre: {}", r.genre), 0.6);
        }
        for (yes, w) in [(r.sevenths, "chords: sevenths"), (r.voicing == 1, "chords: open voicings"), (r.wabi, "feel: wabi-sabi"), (r.swing > 0.04, "feel: swung")] {
            if yes {
                on(w.into(), 0.5);
            }
        }
        on(format!("bass line: {}", ["the style's own", "pedal", "walking", "with the kick", "tresillo"].get(r.bass as usize).copied().unwrap_or_else(|| crate::bass::name(r.bass))), 0.5);
    }
    out
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

impl Taste {
    pub fn score(&self, f: &Features) -> f32 {
        f.iter().map(|(k, v)| self.weights.get(k).copied().unwrap_or(0.0) * v).sum()
    }
    /// How much you lean to a sound on a part, small enough that it still has to fit the music.
    pub fn sound(&self, part: &str, name: &str, f: Family, t: Traits) -> f32 {
        if self.weights.is_empty() {
            return 0.0;
        }
        let mut fs = Features::new();
        sound_features(part, name, f, t, &mut fs);
        (self.score(&fs) * 1.5).clamp(-3.0, 3.0)
    }
    fn nudge(&mut self, f: &Features, by: f32) {
        for (k, v) in f {
            let w = self.weights.entry(k.clone()).or_default();
            *w = (*w + by * v).clamp(-3.0, 3.0);
        }
        self.weights.retain(|_, w| w.abs() > 0.02);
    }
    /// You picked one take over another.
    pub fn prefer(&mut self, won: &Features, lost: &Features) {
        let mut diff = won.clone();
        for (k, v) in lost {
            *diff.entry(k.clone()).or_default() -= v;
        }
        diff.retain(|_, v| v.abs() > 1e-6);
        if diff.is_empty() {
            return;
        }
        let s = self.score(&diff);
        // guess first, then look (a tie is no guess)
        if s.abs() > 1e-4 {
            self.guessed += 1;
            self.right += (s > 0.0) as u32;
        }
        self.nudge(&diff, STEP * (1.0 - sigmoid(s)));
        self.choices += 1;
    }
    /// A thumb up or down on a take, or on one part of it.
    pub fn thumb(&mut self, f: &Features, up: bool) {
        let s = sigmoid(self.score(f));
        self.nudge(f, STEP * (if up { 1.0 } else { 0.0 } - s));
        self.choices += 1;
    }
    pub fn save(&self) -> anyhow::Result<()> {
        if let Some(d) = path().parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(path(), serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
    /// In words, strongest first.
    pub fn describe(&self) -> String {
        if self.choices == 0 {
            return "I don't know your taste yet: say \"give me two versions\" and pick one, or tell me \"I love this\" or \"I hate the bass\"".into();
        }
        let mut w: Vec<(&String, f32)> = self.weights.iter().map(|(k, v)| (k, *v)).filter(|x| x.1.abs() > 0.1).collect();
        w.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        let list = |up: bool| w.iter().filter(|x| (x.1 > 0.0) == up).take(8).map(|x| x.0.as_str()).collect::<Vec<_>>().join(", ");
        let mut out = vec![format!("from {} choice{}:", self.choices, if self.choices == 1 { "" } else { "s" })];
        for (up, word) in [(true, "you like"), (false, "you avoid")] {
            let l = list(up);
            if !l.is_empty() {
                out.push(format!("  {word}: {l}"));
            }
        }
        if self.guessed >= 5 {
            out.push(format!("  I guessed your pick right {} of {} times{}", self.right, self.guessed, if self.right * 10 >= self.guessed * 7 { "" } else { " (not reliable yet)" }));
        }
        out.join("\n")
    }
}

// ---- two versions, side by side

/// Two takes waiting for a choice.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Versions {
    pub takes: [Session; 2],
    pub showing: usize,
    /// the same music on two bands (else two different pieces)
    pub same_music: bool,
}

fn versions_path() -> std::path::PathBuf {
    crate::memory::path().with_file_name("versions.json")
}

impl Versions {
    pub fn load() -> Option<Versions> {
        serde_json::from_str(&std::fs::read_to_string(versions_path()).ok()?).ok()
    }
    pub fn save(&self) -> anyhow::Result<()> {
        if let Some(d) = versions_path().parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(versions_path(), serde_json::to_string(self)?)?;
        Ok(())
    }
    pub fn clear() {
        let _ = std::fs::remove_file(versions_path());
    }
    /// Learn from the choice.
    pub fn chose(&self, i: usize, t: &mut Taste) {
        let f = |s: &Session| features(&s.spec, &s.sounds, None);
        t.prefer(&f(&self.takes[i]), &f(&self.takes[1 - i]));
    }
    /// A take in a line: its instruments, and what it is if the music differs.
    pub fn line(&self, i: usize) -> String {
        let s = &self.takes[i];
        let on = |p: &str| s.sounds.get(p).or(s.spec.roll.as_ref().and_then(|r| r.sounds.get(p))).map(|x| x.split_once(':').map(|y| y.1).unwrap_or(x).to_string());
        let band = ["bass", "chords", "lead"].iter().filter(|p| **p != "lead" || s.spec.lead || !s.song.is_empty()).filter_map(|p| on(p)).collect::<Vec<_>>().join(", ");
        let what = if self.same_music { String::new() } else { format!("{} in {} at {:.0} BPM: ", s.spec.roll.as_ref().map(|r| r.genre.as_str()).filter(|g| !g.is_empty()).unwrap_or(s.spec.style.name()), s.spec.key_name(), s.spec.bpm) };
        format!("{}: {what}{band}", ["A", "B"][i])
    }
}

/// Which of the two these words mean, and whether they choose it or only ask to hear it.
/// "b", "play a", "the other one" listen; "pick b", "I prefer A", "keep this one" choose.
pub fn versions_words(l: &str, showing: usize) -> Option<(usize, bool)> {
    let w: Vec<&str> = l.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect();
    if w.is_empty() || w.len() > 7 {
        return None;
    }
    let has = |x: &[&str]| w.iter().any(|y| x.contains(y));
    let choose = has(&["pick", "choose", "keep", "prefer", "better", "best", "wins", "love", "like", "take", "want"]);
    let hear = has(&["play", "hear", "show", "switch", "listen", "go", "back"]);
    // "a" is mostly an article: it only counts at the end, or as "a is better", "a wins"
    let a = w.last() == Some(&"a") || w.first() == Some(&"a") && has(&["better", "best", "wins"]);
    let which = if has(&["b", "second"]) {
        1
    } else if a || has(&["first"]) {
        0
    } else if has(&["other"]) || l.trim() == "next" {
        1 - showing
    } else if choose && has(&["this"]) && (has(&["one", "version"]) || w.len() <= 3) {
        showing
    } else {
        return None;
    };
    (w.len() == 1 || choose || hear || has(&["one", "version"]) && w.len() <= 4).then_some((which, choose))
}

/// "I love this", "thumbs down", "I hate the bass": up or down, and which part (None = all of it).
pub fn thumb_words(l: &str) -> Option<(bool, Option<&'static str>)> {
    let t = l.trim().trim_end_matches(['!', '.']).replace("don't", "dont");
    let t = t.strip_prefix("i ").unwrap_or(&t);
    let t = ["really ", "absolutely ", "just ", "actually "].iter().fold(t, |t, w| t.strip_prefix(w).unwrap_or(t));
    if t.split_whitespace().count() > 6 || t.contains(" but ") {
        return None;
    }
    if ["👍", "thumbs up"].contains(&t) || ["this is great", "this is amazing", "this is perfect", "this slaps", "sounds great", "sounds amazing", "this is good"].contains(&t) {
        return Some((true, None));
    }
    if ["👎", "thumbs down"].contains(&t) || ["this sucks", "this is bad", "this is boring", "this is awful", "sounds bad", "sounds awful"].contains(&t) {
        return Some((false, None));
    }
    let (up, rest) = [("love ", true), ("like ", true), ("dig ", true), ("hate ", false), ("dont like ", false), ("dislike ", false), ("cant stand ", false)].iter().find_map(|(w, u)| t.strip_prefix(w).map(|r| (*u, r)))?;
    let rest = rest.trim();
    let whole = ["it", "this", "that", "this one", "this song", "this beat", "this track", "this take", "the song", "the beat", "the track"];
    if whole.contains(&rest) {
        return Some((up, None));
    }
    let part = rest.strip_prefix("the ").or(rest.strip_prefix("this ")).or(rest.strip_prefix("that "))?;
    let part = part.trim_end_matches(" sound").trim_end_matches(" part");
    crate::producer::part_word(part).filter(|p| *p != "break").map(|p| (up, Some(p)))
}

/// The best of a few takes by your taste. One time in four it doesn't look, so it keeps finding
/// things you haven't met.
pub fn best<T>(taste: &Taste, r: &mut crate::theory::Rand, mut roll: impl FnMut() -> T, f: impl Fn(&T) -> Features) -> T {
    let first = roll();
    if taste.choices < 3 || r.chance(25) {
        return first;
    }
    let mut top = (taste.score(&f(&first)), first);
    for _ in 0..3 {
        let t = roll();
        let s = taste.score(&f(&t));
        if s > top.0 {
            top = (s, t);
        }
    }
    top.1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::producer::Style;
    use crate::theory::Rand;

    fn roll(r: &mut Rand) -> Spec {
        let st = *Style::ALL.get(r.below(Style::ALL.len())).unwrap();
        let mut s = crate::producer::parse_as("8 bars", st, None);
        s.lead = true;
        crate::theory::roll_music(&mut s, "", String::new(), None, &BTreeMap::new(), &[], r);
        s
    }

    /// A listener who likes real instruments and minor modes with color, and hates hard leads.
    fn likes(s: &Spec) -> f32 {
        let f = features(s, &BTreeMap::new(), None);
        let has = |k: &str| f.contains_key(k) as u8 as f32;
        2.0 * has("chords: played") + 2.0 * has("bass: played") + 1.5 * has("mode: dorian") - 2.0 * has("lead: hard") - has("tempo: fast")
    }

    #[test]
    fn twenty_choices_teach_it() {
        let none = BTreeMap::new();
        // a few listeners' worth of runs, so one lucky run doesn't decide
        let (mut trained, mut plain, mut guess) = (0.0, 0.0, 0.0);
        for run in 0..6u64 {
            let mut r = Rand(run * 77 + 5);
            let mut t = Taste::default();
            for _ in 0..20 {
                let (a, b) = (roll(&mut r), roll(&mut r));
                let (fa, fb) = (features(&a, &none, None), features(&b, &none, None));
                if likes(&a) >= likes(&b) { t.prefer(&fa, &fb) } else { t.prefer(&fb, &fa) }
            }
            // then: does it pick what the listener would, between pairs it hasn't seen?
            let (mut ok, mut n) = (0, 0);
            for _ in 0..60 {
                let (a, b) = (roll(&mut r), roll(&mut r));
                if (likes(&a) - likes(&b)).abs() < 0.5 {
                    continue;
                }
                n += 1;
                ok += ((t.score(&features(&a, &none, None)) > t.score(&features(&b, &none, None))) == (likes(&a) > likes(&b))) as u32;
            }
            guess += ok as f32 / n as f32 / 6.0;
            for _ in 0..20 {
                let mut r2 = Rand(r.next());
                trained += likes(&best(&t, &mut r, || roll(&mut r2), |s| features(s, &none, None)));
                plain += likes(&roll(&mut r));
            }
        }
        assert!(guess > 0.62, "guessed {guess}");
        assert!(trained > plain + 20.0, "trained {trained}, plain {plain}");
    }

    #[test]
    fn a_thumb_on_one_part_only_moves_that_part() {
        let s = roll(&mut Rand(3));
        let mut t = Taste::default();
        t.thumb(&features(&s, &BTreeMap::new(), Some("bass")), false);
        assert!(!t.weights.is_empty() && t.weights.iter().all(|(k, w)| k.starts_with("bass") && *w < 0.0), "{:?}", t.weights);
        assert!(t.describe().contains("you avoid: bass"));
    }

    #[test]
    fn the_words_are_read() {
        assert_eq!(thumb_words("i love this!"), Some((true, None)));
        assert_eq!(thumb_words("i really don't like the bass"), Some((false, Some("bass"))));
        assert_eq!(thumb_words("hate that lead sound"), Some((false, Some("lead"))));
        for q in ["i like my snares late", "i like this but make it darker", "make something like this", "less bass", "love song in c major"] {
            assert_eq!(thumb_words(q), None, "{q}");
        }
        assert_eq!(versions_words("b", 0), Some((1, false)));
        assert_eq!(versions_words("play a", 1), Some((0, false)));
        assert_eq!(versions_words("the other one", 0), Some((1, false)));
        assert_eq!(versions_words("i prefer b", 0), Some((1, true)));
        assert_eq!(versions_words("a is better", 1), Some((0, true)));
        assert_eq!(versions_words("keep this one", 1), Some((1, true)));
        for q in ["make a beat", "make it darker", "a song", "play the song", "add a lead"] {
            assert_eq!(versions_words(q, 0), None, "{q}");
        }
    }
}
