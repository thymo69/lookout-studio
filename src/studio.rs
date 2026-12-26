//! One place that turns what the artist types into what Lookout does. Ableton first: plain words
//! reach the producer, the recreation, the mix check and the jam; slash commands stay as
//! shortcuts; only what none of these understand goes to the chat model.

use crate::memory;
use crate::producer::{self, Session, Style};
use crate::recreate::{self, Source};
use crate::theory;

#[derive(Debug, Clone, PartialEq)]
pub enum Intent {
    /// a new beat or song in Live
    Sketch(String),
    /// change the last one: "darker", "swap the piano for a pad"
    Change(String),
    /// lay the last one out as a whole song: on the Arrangement timeline, or as Session View
    /// scenes when asked for ("…in session view")
    Arrange { session: bool },
    /// make a whole song from scratch (on the timeline unless the words say session)
    Song(String),
    /// play the sky as an opus, or stop it
    Sky(bool),
    /// the endless mix: start, skip, leave…
    Endless(crate::endless::Ask),
    /// play the Session View song through again
    PlaySong,
    /// listen to the mix; fix = move the faders
    Check { fix: bool, parts: bool },
    /// listen to a track and rebuild it in Live
    /// where to listen, the style, and the loop length asked for (bars)
    Recreate(Source, Option<Style>, Option<usize>),
    /// build around the loop you've been playing
    FromLoop(String),
    /// the play-along bass: "on", "off", a style
    Jam(String),
    /// stop Live and anything Lookout is doing
    Stop,
    /// the artist's own samples: scan the folder, look something up, or say what there is
    Samples(String),
    /// play every sound once and measure it (how many at most)
    LearnSounds(usize),
    /// two takes to choose between: of a request, or of the last one on other instruments
    Versions(String),
    /// the song as it was before the last change
    Undo,
    /// hear version A (0) or B (1), or choose it
    Version { which: usize, choose: bool },
    /// "I love this", "I hate the bass"
    Thumb { up: bool, part: Option<&'static str> },
    /// what your taste looks like, or start it over
    Taste { reset: bool },
    /// a question about the open song
    Teach(String),
    /// listen to a song for how it works (a file, or what's playing)
    Study(Option<String>),
    /// memory: remember this, forget that, what do you remember (about …)
    Remember(String),
    Forget(String),
    Recall(String),
    /// the model Lookout thinks with: list, load, unload
    Model(crate::brain::Ask),
    /// audio devices, and why nothing is heard
    Audio(crate::audio::Ask),
    /// find, connect or pair a Bluetooth speaker
    Bluetooth(crate::bluetooth::Ask),
    /// show the note for a while
    Tuner,
    Help,
    /// screen tasks, only on request: "/do open calculator"
    Do(String),
    Voice(String),
    /// watch the screen: on, off, or toggle
    Watch(Option<bool>),
    /// send notes and chords to MIDI: on, off, or toggle
    Midi(Option<bool>),
    /// anything else goes to the chat model
    Chat(String),
}

pub const HELP: &str = "say it in plain words:\n\
  make a beat · a uk drill beat that slaps · produce a dark techno track at 130 bpm\n\
  something for a rainy night drive · music for a heist · surprise me\n\
  make it darker · swap the piano for a pad · more reverb on the chords\n\
  the middle drags · make the ending huge · too busy · let it breathe · a slow burn\n\
  more · undo\n\
  remember I like late snares · what have you learned · forget the cowbell\n\
  play the sky (an opus from tonight's sky) · enter endless (a mix that never stops)\n\
  make a song (whole song as Session View scenes) · turn it into a song · play the song\n\
  put it on the timeline · check the mix · mix it like an engineer · explain the mix\n\
  it's muddy · too boomy · I can't hear the lead · make it wider · more air\n\
  more creative flavor · add ghost notes · double the lead · stutter the chords\n\
  scan my samples · what samples do I have · use my samples · use my breaks · another kit\n\
  flip a vocal sample · flip it again · reverse the sample · another sample · no sample\n\
  a rolling bass line · make the bass wobble · another bass line · gate the chords · add a fake drop\n\
  give me two versions · pick B · I love this · I hate the bass · what's my taste\n\
  richer chords · add a tritone sub · reharmonize it · add a key change · plagal cadence\n\
  change the chords to Am F C E7 · use ii V I · make the melody ache · use slash chords\n\
  what is a secondary dominant · why does this chord work · explain the bass · what scale is this\n\
  study C:\\music\\song.mp3 · make a song like the reference · learn the sounds\n\
  listen to this track and rebuild it · remake C:\\music\\song.mp3 as jungle\n\
  build on what I'm playing · jam with me · stop jamming · what note is this · stop\n\
  no sound · what audio devices do I have · find bluetooth devices · connect to the speaker · pair with the …\n\
  what models do I have · load the qwen model · unload the model · use claude";

fn on_off(rest: &str) -> Option<bool> {
    match rest.trim() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// What a line means. `has_session` says a sketch exists to change, arrange or check.
pub fn route(q: &str, has_session: bool) -> Intent {
    let q = q.trim();
    let l = q.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| l.contains(x));
    if let Some(on) = crate::skyplay::asked(q) {
        return Intent::Sky(on);
    }
    if let Some(a) = crate::brain::words(q) {
        return Intent::Model(a);
    }
    if let Some(a) = crate::audio::words(q) {
        return Intent::Audio(a);
    }
    if let Some(a) = crate::bluetooth::words(q) {
        return Intent::Bluetooth(a);
    }
    if let Some(a) = crate::endless::words(q, crate::endless::on()) {
        return Intent::Endless(a);
    }
    // "flip a vocal sample" with nothing open starts something from one
    if !has_session && ["flip ", "chop ", "sample "].iter().any(|w| l.starts_with(w)) && crate::flip::wants(q) {
        return Intent::Sketch(q.to_string());
    }
    // the shortcuts
    if let Some(r) = l.strip_prefix('/') {
        let (cmd, rest) = r.split_once(' ').unwrap_or((r, ""));
        let orig_rest = q[1 + cmd.len()..].trim().to_string();
        return match cmd {
            "sketch" | "produce" | "beat" => Intent::Sketch(orig_rest),
            "change" => Intent::Change(orig_rest),
            "make" if rest.starts_with("it") => Intent::Change(format!("make {orig_rest}")),
            "arrange" | "timeline" => Intent::Arrange { session: false },
            "song" if (rest.is_empty() || rest == "session") && has_session => Intent::Arrange { session: rest == "session" },
            "song" => Intent::Song(orig_rest.to_string()),
            "check" => Intent::Check { fix: !(rest.contains("only") || rest.contains("report")), parts: !rest.contains("quick") },
            "recreate" => {
                let bars = recreate::loop_bars_in(&orig_rest);
                let words: Vec<&str> = orig_rest.split_whitespace().filter(|w| !w.to_lowercase().starts_with("bar") && (bars.is_none() || w.parse::<usize>().ok() != bars)).collect();
                let style = words.last().and_then(|w| Style::parse(w));
                let what = if style.is_some() { words[..words.len() - 1].join(" ") } else { words.join(" ") };
                let src = match what.trim_end_matches('s').parse::<f32>() {
                    Ok(secs) => Source::Playing(secs),
                    Err(_) if !what.is_empty() => Source::File(what.trim_matches('"').to_string()),
                    Err(_) => Source::Playing(recreate::default_secs()),
                };
                Intent::Recreate(src, style, bars)
            }
            "listen" | "loop" => Intent::FromLoop(rest.to_string()),
            "jam" => Intent::Jam(rest.to_string()),
            "stop" => Intent::Stop,
            "versions" | "ab" => Intent::Versions(orig_rest),
            "taste" => Intent::Taste { reset: rest == "reset" },
            "why" | "teach" | "explain" => Intent::Teach(orig_rest),
            "study" => Intent::Study(Some(orig_rest.trim_matches('"').to_string()).filter(|r| r.contains('.'))),
            "samples" | "crate" => Intent::Samples(orig_rest),
            "sounds" => Intent::LearnSounds(rest.parse().unwrap_or(usize::MAX)),
            "remember" => Intent::Remember(orig_rest),
            "forget" => Intent::Forget(orig_rest),
            "memory" | "recall" | "learned" => Intent::Recall(orig_rest),
            "tuner" => Intent::Tuner,
            "help" | "?" => Intent::Help,
            "do" => Intent::Do(orig_rest),
            "voice" => Intent::Voice(rest.to_string()),
            "watch" | "screen" => Intent::Watch(on_off(rest)),
            "midi" => Intent::Midi(on_off(rest)),
            _ => Intent::Help,
        };
    }
    // plain words, most specific first
    if l == "stop" || l == "stop it" || l == "stop playing" || l == "stop everything" {
        return Intent::Stop;
    }
    if l == "help" || has(&["what can you do", "what can i say", "how do i use"]) {
        return Intent::Help;
    }
    // two versions waiting: "b", "pick a", "the other one"
    if let Some(v) = crate::taste::Versions::load() {
        if let Some((which, choose)) = crate::taste::versions_words(&l, v.showing) {
            return Intent::Version { which, choose };
        }
    }
    if has(&["two versions", "2 versions", "two takes", "a and b version", "a/b"]) {
        return Intent::Versions(q.to_string());
    }
    if has(&["my taste"]) && l.split_whitespace().count() <= 8 {
        return Intent::Taste { reset: has(&["reset", "forget", "clear", "start over"]) };
    }
    if has(&["learn the sounds", "learn my sounds", "learn your sounds", "measure the sounds", "listen to the sounds", "listen to every sound", "learn all the sounds"]) {
        let n = l.split(|c: char| !c.is_ascii_digit()).find_map(|w| w.parse().ok()).unwrap_or(usize::MAX);
        return Intent::LearnSounds(n);
    }
    if has(&["scan my samples", "scan the samples", "scan my sample", "learn my samples", "index my samples", "rescan"]) {
        return Intent::Samples("scan".into());
    }
    if has(&["what samples do i have", "what samples have i", "show my samples", "list my samples", "how many samples"]) {
        return Intent::Samples(String::new());
    }
    if let Some(what) = ["find a sample of ", "find samples of ", "search my samples for ", "find me a sample of ", "look for a sample of "].iter().find_map(|p| l.strip_prefix(p)) {
        return Intent::Samples(what.to_string());
    }
    if let Some(what) = crate::reference::asked(q) {
        return Intent::Study(what);
    }
    // "what is a tritone sub": answered in the open song's key, or in C
    if crate::teach::is_term(&l) {
        return Intent::Teach(q.to_string());
    }
    if has_session {
        if let Some((up, part)) = crate::taste::thumb_words(&l) {
            return Intent::Thumb { up, part };
        }
        if crate::teach::asks(&l) {
            return Intent::Teach(q.to_string());
        }
    }
    // the open song: back a step, the same again, or a loose direction ("the middle drags"),
    // unless the words are plainly about a new one
    if has_session {
        if crate::shape::asks_back(&l) {
            return Intent::Undo;
        }
        if crate::shape::asks_again(&l) {
            if let Some(w) = crate::shape::last_words() {
                return Intent::Change(w);
            }
        }
        let trimmed = ["a bit", "a little", "a lot", "a touch", "a notch", "a tad"].iter().fold(format!(" {l} "), |t, w| t.replace(w, ""));
        let another_one = producer::wants_sketch(q) && [" a ", " an ", " new ", " another ", " some ", " me "].iter().any(|w| trimmed.contains(w)) && !["make the ", "make this ", "make that ", "give the "].iter().any(|w| l.starts_with(w));
        let elsewhere = l.starts_with("remember") || l.starts_with("forget") || has(&["jam", "timeline", "arrangement", "into a song", "make it a song", "the mix", "my mix", "listen", "play the", "play my", "what i'm playing", "my loop"]);
        // the engineer's words ("the mix is muddy", "add ghost notes")
        let question = q.ends_with('?') || ["how ", "what ", "why ", "is ", "does ", "remember", "forget"].iter().any(|w| l.starts_with(w));
        // "flip a guitar loop and make it darker" is about the open song, not a new loop
        let flips = ["flip ", "chop ", "sample ", "reverse "].iter().any(|w| l.starts_with(w));
        if (!another_one || flips) && !question && !crate::brief::is_song_brief(q) && Session::load().is_some_and(|s| crate::harmony::is_mine(q, &s) || crate::engineer::is_mine(q, &s) || !crate::flip::direct(&mut s.clone(), q).0.is_empty() || !crate::bass::direct(&mut s.clone(), q).0.is_empty()) {
            return Intent::Change(q.to_string());
        }
        if !another_one && !elsewhere && !crate::brief::is_song_brief(q) && crate::shape::wants_new(q, true).is_none() {
            if let Some(mut s) = Session::load() {
                if !crate::shape::direct(&mut s, q, true).is_empty() {
                    return Intent::Change(q.to_string());
                }
            }
        }
    }
    // memory
    if has(&["what do you remember", "what have you learned", "what have you learnt", "what did you learn", "what do you know about me"]) {
        let about = ["about ", "regarding "].iter().find_map(|w| l.split_once(w).map(|x| x.1.trim().trim_end_matches('?').to_string())).unwrap_or_default();
        return Intent::Recall(about);
    }
    for p in ["remember that ", "remember: ", "remember "] {
        if let Some(rest) = l.strip_prefix(p) {
            return Intent::Remember(q[q.len() - rest.len()..].trim().to_string());
        }
    }
    for p in ["forget about ", "forget that ", "forget "] {
        if let Some(rest) = l.strip_prefix(p) {
            return Intent::Forget(rest.trim().to_string());
        }
    }
    if crate::overlay::is_tuner_ask(&l) {
        return Intent::Tuner;
    }
    // "make the song darker": a change to the one there is, not a new song
    let about_it = has(&["the song", "the track", "the beat", "the tune", "whole song", "my song", "this song", "this track", "this beat"]) && !has(&[" a song", " a track", " a beat", "new", "another", "listen", "recreate", "remake", "rebuild", "like the", "like this"]);
    if has_session && about_it && Session::load().is_some_and(|mut s| !producer::revise(&mut s, q).is_empty()) {
        return Intent::Change(q.to_string());
    }
    if let Some((src, style)) = recreate::intent(q) {
        return Intent::Recreate(src, style, recreate::loop_bars_in(q));
    }
    if has(&["jam with me", "play along", "jam along"]) || l == "jam" || l == "jam on" {
        return Intent::Jam("on".into());
    }
    if has(&["stop jamming", "stop the jam", "jam off"]) {
        return Intent::Jam("off".into());
    }
    // "a synthwave song: i VI III VII", without a verb
    let song = ["song", "track", "tune"].iter().any(|w| l.split(|c: char| !c.is_alphanumeric()).any(|x| x == *w));
    if (l.starts_with("a ") || l.starts_with("an ")) && song && !l.ends_with('?') && (crate::lingo::genre(&l).is_some() || Style::parse(&l).is_some()) {
        return Intent::Song(q.to_string());
    }
    // one word: a beat, or a song
    let bare = l.trim_matches(|c: char| !c.is_alphanumeric());
    if ["beat", "a beat", "new beat", "another beat", "beat please", "a new beat"].contains(&bare) {
        return Intent::Sketch(q.to_string());
    }
    if ["song", "a song", "new song", "another song", "song please", "a new song"].contains(&bare) {
        return Intent::Song(q.to_string());
    }
    if has(&["what i'm playing", "what im playing", "what i am playing", "my loop", "this loop", "what i played"]) && has(&["build", "make", "produce", "turn", "write"]) {
        return Intent::FromLoop(l.clone());
    }
    // a whole brief for a new song ("Compose a synthwave anthem in D major: an intro of pads,
    // then…") is a new song, never a change to the last one, even when it says "arrangement"
    if crate::brief::is_song_brief(q) || producer::wants_sketch(q) && (crate::brief::section_count(q) >= 3 || crate::brief::target_secs(q).is_some()) {
        return Intent::Song(q.to_string());
    }
    if has_session && has(&["check the mix", "check my mix", "check mix", "mix check", "how does the mix", "how's the mix", "hows the mix", "listen to the mix"]) {
        return Intent::Check { fix: false, parts: true };
    }
    if has_session && has(&["fix the mix", "fix my mix", "balance the mix", "do a mix", "do the mix", "mix this", "mix the song", "mix the track", "make it sound professional", "polish the mix", "like a real engineer", "like an engineer"]) || has_session && ["mix it", "mix it down", "mixdown"].contains(&l.trim_end_matches(['.', '!'])) {
        return Intent::Check { fix: true, parts: true };
    }
    if has_session && has(&["timeline", "arrangement view", "arrangement", "arranger"]) && has(&["song", "lay", "put", "arrange", "move", "it"]) {
        return Intent::Arrange { session: false };
    }
    if has_session && has(&["into a song", "into a full song", "arrange", "lay it out", "song structure", "make it a song"]) {
        return Intent::Arrange { session: has(&["session"]) };
    }
    if has_session && has(&["play the song", "play the whole song", "play it through", "play the full song", "play my song"]) {
        return Intent::PlaySong;
    }
    // "make a song", "write a full song", "make a dark techno song": the whole song, not a loop
    if producer::wants_sketch(q) && has(crate::brief::SONG_NOUNS) && !has(&["beat", "loop", "groove", "sketch"]) {
        return Intent::Song(q.to_string());
    }
    if producer::wants_sketch(q) {
        return Intent::Sketch(q.to_string());
    }
    // no noun, but plainly music: "something for a rainy night drive", "surprise me"
    if let Some(song) = crate::shape::wants_new(q, has_session) {
        return if song { Intent::Song(q.to_string()) } else { Intent::Sketch(q.to_string()) };
    }
    // a change the producer understands: only if it does, so questions still reach the chat
    if has_session {
        if let Some(mut sess) = Session::load() {
            if !producer::revise(&mut sess, q).is_empty() {
                return Intent::Change(q.to_string());
            }
        }
    }
    Intent::Chat(q.to_string())
}

/// Do a studio intent, telling `say` how it goes; returns the last word. Blocking: run it on
/// its own thread. Intents that belong to the overlay (chat, screen, voice, tuner) return None.
/// " · from what I've learned: a shade darker, Grand Piano on the chords" (or nothing).
fn learned_note(leaned: &[String]) -> String {
    if leaned.is_empty() {
        String::new()
    } else {
        format!(" · from what I've learned: {}", leaned.join(", "))
    }
}

/// One take of a request, ready to build.
pub(crate) struct Take {
    pub(crate) spec: producer::Spec,
    sounds: std::collections::BTreeMap<String, String>,
    brief: crate::brief::Brief,
    leaned: Vec<String>,
    sky: String,
    print: theory::Fingerprint,
}

/// Compose a take: what the words say, then fresh randomness (and the sky) for everything they
/// leave open, rolled again while it's too much like a recent take.
pub(crate) fn compose(req: &str, song: bool, sky_now: &crate::sky::Sky, recent: &[theory::Fingerprint]) -> Take {
    // of a few takes, the one nearest your taste
    let taste = crate::taste::load();
    crate::taste::best(&taste, &mut theory::Rand(theory::fresh()), || take(req, song, sky_now, recent), |t| crate::taste::features(&t.spec, &t.sounds, None))
}

fn take(req: &str, song: bool, sky_now: &crate::sky::Sky, recent: &[theory::Fingerprint]) -> Take {
    // a song you had it study, if the words mean one
    let like = crate::reference::named_in(req, &crate::reference::all());
    let low = req.to_lowercase();
    let bpm = producer::bpm_bars_in(req).0;
    // a picture ("a rainy night drive") narrows the genres when the words name none
    let picture = crate::shape::picture(req);
    let styled = crate::lingo::names_a_style(req, bpm);
    let given = theory::Given {
        bpm: bpm.is_some(),
        key: producer::key_named(req).is_some(),
        mode: producer::key_named(req).is_some() || low.contains("major") || low.contains("minor") || theory::mode_in(&low).is_some() || crate::lingo::genre(&low).is_some_and(|g| g.minor.is_some()),
    };
    let used = theory::played(recent);
    let (mut take, print) = theory::unlike(recent, || {
        let mut r = theory::Rand(theory::fresh());
        // nothing in the words names a style: any of them
        let (mut spec, gn) = if styled {
            (producer::parse_request(req), crate::lingo::genre(req))
        } else if let Some(k) = &like {
            (producer::parse_as(req, k.style, None), None)
        } else if let Some(g) = picture.as_ref().map(|p| r.pick(&p.genres)) {
            let gn = crate::lingo::genre(g);
            (producer::parse_as(req, gn.map(|g| g.base).or(Style::parse(g)).unwrap_or(Style::Ambient), gn), gn)
        } else {
            let (st, gn) = crate::lingo::pick_any(r.next(), r.next());
            (producer::parse_as(req, st, gn), gn)
        };
        let gn = gn.map(|g| g.names[0]);
        spec.seed ^= r.next();
        let form = theory::roll_frame(&mut spec, given, song, gn, &mut r);
        let kinds = |s: &producer::Spec| s.form.iter().map(|x| x.kind.clone()).collect::<Vec<_>>();
        let rolled = kinds(&spec);
        let mut brief = crate::brief::read(req, &mut spec);
        if let Some(k) = &like {
            let own_form = kinds(&spec) != rolled;
            k.lean(&mut spec, given, song, own_form);
            // the words named no style, so the study's stands, not the sky's
            brief.heard.retain(|h| !h.contains("the sky picked"));
            brief.heard.insert(0, format!("in the manner of {}", k.describe().replace("\n  ", "; ")));
        }
        if let Some(p) = &picture {
            let own = !styled && like.is_none();
            let named = gn.unwrap_or(spec.style.name());
            let line = p.lean(&mut spec, given, Some(named).filter(|_| own));
            if own {
                brief.heard.retain(|h| !h.contains("the sky picked"));
            }
            brief.heard.insert(0, format!("{line}, {} at {:.0} BPM", spec.key_name(), spec.bpm));
        }
        brief.heard.extend(crate::shape::lean_words(req, &mut spec, given, song));
        // a form written in the words isn't the one rolled: don't call it that
        let form = if kinds(&spec) == rolled { form } else { String::new() };
        if !song {
            spec.form.clear(); // a beat is one loop: the form only matters for a song
        }
        let sky = producer::sky_spin(&mut spec, sky_now);
        let mut sounds = Default::default();
        let leaned = memory::lean(&mut spec, &mut sounds, req);
        // the words win over habits
        sounds.extend(brief.sounds.clone());
        theory::roll_music(&mut spec, req, form, gn, &sounds, &used, &mut r);
        // "my stabs" is a sound of theirs, not the one the word stands for
        if let Some(r) = &spec.roll {
            sounds.retain(|p, _| !r.sounds.get(p).is_some_and(|s| s.starts_with("mine:")));
        }
        crate::flip::settle(&mut spec, req);
        if let Some(k) = &like {
            k.feel(&mut spec);
        }
        let print = theory::fingerprint(&spec);
        (Take { spec, sounds, brief, leaned, sky, print: print.clone() }, print)
    });
    take.print = print;
    take
}

/// A song idea for the endless mix: what to play and on which sounds (nothing said or learned).
pub fn idea(req: &str, recent: &[theory::Fingerprint]) -> (producer::Spec, std::collections::BTreeMap<String, String>) {
    let t = compose(req, true, &crate::sky::now(), recent);
    (t.spec, t.sounds)
}

/// A fresh beat's spec for callers without a session to talk through (the `daw_sketch` tool).
pub fn fresh_spec(req: &str) -> producer::Spec {
    let t = compose(req, false, &crate::sky::now(), &theory::recent());
    theory::remember(&t.print);
    t.spec
}

pub fn run(i: Intent, say: &dyn Fn(String)) -> Option<String> {
    let no_sketch = || "no sketch yet: ask for a beat first (\"make a beat\")".to_string();
    // while the endless mix has the desk, new songs join its queue and changes go to the next one;
    // whatever else would write into Live waits until it's over
    if crate::endless::on() {
        match &i {
            Intent::Sketch(req) | Intent::Song(req) => return Some(crate::endless::add(req)),
            Intent::Change(req) => {
                return Some(match crate::endless::id_at(1) {
                    Some(id) => format!("the next one: {}", crate::endless::say(id, req)),
                    None => "the queue is still filling: try again in a moment".into(),
                })
            }
            Intent::Arrange { .. } | Intent::PlaySong | Intent::Check { .. } | Intent::Recreate(..) | Intent::FromLoop(_) | Intent::LearnSounds(_) | Intent::Versions(_) | Intent::Version { .. } | Intent::Undo => {
                return Some("the endless mix has the desk: \"leave endless\" first".into());
            }
            _ => {}
        }
    }
    // a song or beat of its own ends the opus's hold on the chronograph
    if matches!(i, Intent::Sketch(_) | Intent::Song(_) | Intent::Arrange { .. } | Intent::PlaySong | Intent::Recreate(..)) {
        crate::skyplay::halt();
    }
    let r = match i {
        Intent::Sky(on) => if on { crate::skyplay::play(say) } else { crate::skyplay::stop() },
        Intent::Model(a) => crate::brain::run(a, say),
        Intent::Audio(a) => crate::audio::run(a, say),
        Intent::Bluetooth(a) => crate::bluetooth::run(a, say),
        Intent::Endless(a) => return Some(crate::endless::run(a)),
        Intent::Sketch(req) => {
            let Take { spec, sounds, brief, leaned, sky, print } = compose(&req, false, &crate::sky::now(), &theory::recent());
            say(format!("sketching: {} ({sky}){}", if req.is_empty() { "something new" } else { &req }, learned_note(&leaned)));
            for line in [brief.report(), theory::describe(&spec)] {
                if !line.is_empty() {
                    say(line);
                }
            }
            theory::remember(&print);
            let was = Session::load();
            producer::stop_song();
            let mut sess = Session::new(spec, 0);
            sess.sounds = sounds;
            memory::note_made("beat", &sess.spec, &req);
            producer::build(&sess, true, true).map(|r| {
                crate::shape::before(was, "");
                sess.save();
                crate::ears::follow(&sess, crate::tray::tell);
                r
            })
        }
        Intent::Undo => {
            let Some(now) = Session::load() else { return Some(no_sketch()) };
            let Some((mut was, words)) = crate::shape::back() else { return Some("nothing to go back to".into()) };
            say(if words.is_empty() { "back to the one before".into() } else { format!("back to before \"{words}\"") });
            // a sound asked for since goes back to the one there was
            for (p, _) in now.sounds.iter() {
                if let Some(s) = was.spec.roll.as_ref().and_then(|r| r.sounds.get(p)).cloned() {
                    was.sounds.entry(p.clone()).or_insert(s);
                }
            }
            let r = if was.song.is_empty() || now.song.is_empty() {
                producer::stop_song();
                if was.song.is_empty() { producer::build(&was, true, true) } else { let on = was.timeline; producer::session_song(&mut was, true, on) }
            } else {
                producer::apply_change(&now, &mut was, true)
            };
            match r {
                Ok(r) => {
                    was.save();
                    Ok(r)
                }
                // it didn't happen, so it can be asked for again
                Err(e) => {
                    crate::shape::before(Some(was), &words);
                    Err(e)
                }
            }
        }
        Intent::Change(req) => {
            let Some(mut sess) = Session::load() else { return Some(no_sketch()) };
            let before = sess.clone();
            let did = producer::revise(&mut sess, &req);
            if did.is_empty() {
                return Some("try: darker, busier, swap the piano for a pad, louder drums, more reverb, make a chorus".into());
            }
            // a lesson for next time (applied once you've done the same thing about twice)
            memory::learn_change(&before, &sess, &req);
            learn_swaps(&before, &sess);
            say(format!("changing: {}", did.join(", ")));
            producer::apply_change(&before, &mut sess, true).map(|r| {
                crate::shape::before(Some(before.clone()), &req);
                sess.save();
                crate::ears::follow(&sess, crate::tray::tell);
                format!("{}\n{r}", did.join(", "))
            })
        }
        Intent::Arrange { session } => {
            let Some(mut sess) = Session::load() else { return Some(no_sketch()) };
            say(if session { "making it a song: each section as its own scene in Session View, in order" } else { "making it a song, laid out on the Arrangement timeline" }.into());
            let was = sess.clone();
            producer::session_song(&mut sess, true, !session).map(|r| {
                crate::shape::before(Some(was), "");
                sess.save();
                r
            })
        }
        Intent::Song(req) => {
            let Take { spec, sounds, brief, leaned, sky, print } = compose(&req, true, &crate::sky::now(), &theory::recent());
            say(format!("writing a song: {} ({sky}){}", if req.is_empty() { "something new" } else { &req }, learned_note(&leaned)));
            for line in [brief.report(), theory::describe(&spec)] {
                if !line.is_empty() {
                    say(line);
                }
            }
            theory::remember(&print);
            let mut sess = Session::new(spec, 0);
            sess.sounds = sounds;
            memory::note_made("song", &sess.spec, &req);
            // the sections go below what's in the set already; the sketch itself is the verse
            if let Ok(d) = crate::osc::Daw::connect() {
                sess.slot = d.query("/live/song/get/num_scenes", &[]).ok().and_then(|v| v.first().and_then(|a| a.as_i32())).unwrap_or(0).max(0) as usize;
            }
            let timeline = !req.to_lowercase().contains("session");
            let was = Session::load();
            producer::session_song(&mut sess, true, timeline).map(|r| {
                crate::shape::before(was, "");
                sess.save();
                crate::ears::follow(&sess, crate::tray::tell);
                r
            })
        }
        Intent::PlaySong => {
            let Some(sess) = Session::load() else { return Some(no_sketch()) };
            if sess.song.is_empty() {
                return Some("there's no song laid out yet: say \"turn it into a song\" first".into());
            }
            producer::play_song(sess.song.clone());
            Ok(format!("playing the song through: {} scenes", sess.song.len()))
        }
        Intent::Check { fix, parts } => {
            let Some(mut sess) = Session::load() else { return Some(no_sketch()) };
            say("listening to the mix…".into());
            let device = crate::audio::live_out();
            crate::mixcheck::check(&mut sess, &device, 0.0, fix, 2, parts)
        }
        Intent::Recreate(src, style, bars) => recreate::run_loop(src, style, bars, say),
        Intent::FromLoop(req) => {
            let Some(h) = crate::jam::heard_song().lock().unwrap().clone() else {
                return Some("nothing heard yet: play your loop twice through, then ask again".into());
            };
            if !h.looped && !req.contains("now") {
                return Some(format!("still learning the loop ({}): keep playing, or say \"now\"", h.chords.join(" ")));
            }
            say(format!("heard {} at {:.0} BPM, building", h.chords.join(" "), h.bpm));
            let key = crate::live::view().lock().unwrap().key.clone();
            let spec = producer::spec_from_heard(&h.chords, h.bpm, key.as_deref(), Style::parse(&req), None, req.contains("lead") || req.contains("melod"));
            let sess = Session::new(spec, 0);
            producer::build(&sess, true, true).map(|r| {
                sess.save();
                r
            })
        }
        Intent::Jam(a) => return Some(crate::jam::command(&a)),
        Intent::Samples(what) => match what.trim() {
            "scan" => crate::samples::scan(say),
            what => Ok(crate::samples::look_up(what)),
        },
        Intent::LearnSounds(n) => crate::ears::audition(n, say),
        Intent::Versions(req) => versions(&req, say),
        Intent::Version { which, choose } => version(which, choose),
        Intent::Thumb { up, part } => {
            let Some(sess) = Session::load() else { return Some(no_sketch()) };
            let mut t = crate::taste::load();
            t.thumb(&crate::taste::features(&sess.spec, &sess.sounds, part), up);
            t.save().map(|_| {
                let what = part.map(|p| format!("the {p}")).unwrap_or("this".into());
                let next = part.filter(|_| !up).and_then(|p| theory::another_sound(&sess.spec, p).map(|s| format!(". Another one: \"swap the {p} for {}\"", s.split_once(':').map(|x| x.1).unwrap_or(&s).to_lowercase()))).unwrap_or_default();
                format!("noted: you {} {what}{next}", if up { "like" } else { "don't like" })
            })
        }
        Intent::Taste { reset } => {
            if reset {
                crate::taste::Taste::default().save().map(|_| "your taste starts over".to_string())
            } else {
                Ok(crate::taste::load().describe())
            }
        }
        Intent::Teach(q) if Session::load().is_none() => Ok(crate::teach::in_c(&q)),
        Intent::Teach(q) => {
            let Some(sess) = Session::load() else { return Some(no_sketch()) };
            // "this chord" is the one playing, if it's playing
            let at = crate::osc::Daw::connect().ok().and_then(|d| {
                let on = d.query("/live/song/get/is_playing", &[]).ok()?.first()?.as_i32()? != 0;
                d.query("/live/song/get/current_song_time", &[]).ok()?.first()?.as_f32().filter(|_| on)
            });
            Ok(crate::teach::answer(&q, &sess, at))
        }
        Intent::Study(what) => study(what, say),
        Intent::Remember(what) => {
            if what.trim().is_empty() {
                return Some("remember what? e.g. \"remember I like my snares a little late\"".into());
            }
            Ok(match memory::add("note", &what, 8, None, serde_json::Value::Null) {
                Ok(m) => format!("I'll remember: {} [{}]", m.text, m.id),
                Err(e) => format!("couldn't write the memory file: {e}"),
            })
        }
        Intent::Forget(what) => Ok(match memory::forget(&what) {
            Ok(0) => format!("nothing in memory matches \"{what}\""),
            Ok(n) => format!("forgot {n} memor{} about \"{what}\"", if n == 1 { "y" } else { "ies" }),
            Err(e) => format!("couldn't change the memory file: {e}"),
        }),
        Intent::Recall(about) => Ok(if about.trim().is_empty() {
            memory::summary()
        } else {
            let r = memory::recall(&about, 8);
            if r.is_empty() {
                format!("nothing remembered about \"{about}\"")
            } else {
                r.iter().map(|(s, m)| format!("  [{}] {} ({}, {:.2})", m.id, m.text, m.kind, s)).collect::<Vec<_>>().join("\n")
            }
        }),
        Intent::Stop => {
            crate::ears::stop();
            crate::jam::set_on(false);
            producer::stop_song();
            crate::endless::stop();
            crate::skyplay::halt();
            if let Ok(d) = crate::osc::Daw::connect() {
                let _ = d.send("/live/song/stop_playing", &[]);
                let _ = d.send("/live/song/stop_all_clips", &[]);
            }
            return Some("stopped".into());
        }
        Intent::Help => return Some(HELP.into()),
        Intent::Midi(on) => {
            use std::sync::atomic::Ordering;
            let v = on.unwrap_or(!crate::live::MIDI_SEND.load(Ordering::Relaxed));
            crate::live::MIDI_SEND.store(v, Ordering::Relaxed);
            return Some(format!("MIDI out {}", if v { "on" } else { "off" }));
        }
        Intent::Tuner | Intent::Do(_) | Intent::Voice(_) | Intent::Watch(_) | Intent::Chat(_) => return None,
    };
    Some(r.unwrap_or_else(|e| e.to_string()))
}

/// A sound swapped for another is a choice between the two.
fn learn_swaps(before: &Session, after: &Session) {
    let mut t = crate::taste::load();
    let mut any = false;
    for part in ["drums", "bass", "chords", "lead"] {
        if after.sounds.get(part).is_some_and(|s| before.sounds.get(part) != Some(s)) {
            t.prefer(&crate::taste::features(&after.spec, &after.sounds, Some(part)), &crate::taste::features(&before.spec, &before.sounds, Some(part)));
            any = true;
        }
    }
    if any {
        let _ = t.save();
    }
}

/// Two takes to choose between. With a new request ("two versions of a house beat"), two
/// different beats; else the open one on two different bands.
fn versions(req: &str, say: &dyn Fn(String)) -> anyhow::Result<String> {
    use crate::taste::Versions;
    let low = req.to_lowercase();
    let new = low.contains("beat") || crate::lingo::names_a_style(req, producer::bpm_bars_in(req).0);
    let this = [" this", " it", " the song", " the beat"].iter().any(|w| low.contains(w));
    let v = match Session::load().filter(|s| s.spec.roll.is_some() && (this || !new)) {
        Some(a) => {
            let mut b = a.clone();
            theory::other_band(&mut b.spec, &b.sounds.clone(), &mut theory::Rand(theory::fresh()));
            // so the next take knows this band is Lookout's, not one you put there
            theory::remember(&theory::fingerprint(&b.spec));
            let v = Versions { takes: [a, b], showing: 1, same_music: true };
            say("the same music on another band: switching to it".into());
            producer::apply_change(&v.takes[0].clone(), &mut v.takes[1].clone(), true)?;
            v
        }
        None => {
            let sky = crate::sky::now();
            let mut recent = theory::recent();
            let mut make = || {
                let t = compose(req, false, &sky, &recent);
                theory::remember(&t.print);
                recent.push(t.print);
                let mut s = Session::new(t.spec, 0);
                s.sounds = t.sounds;
                s
            };
            let v = Versions { takes: [make(), make()], showing: 0, same_music: false };
            say("writing two beats: A first".into());
            producer::stop_song();
            producer::build(&v.takes[0], true, true)?;
            v
        }
    };
    v.takes[v.showing].save();
    v.save()?;
    Ok(format!("{}\n{}\nplaying {}. Say \"{}\" to hear the other, then \"pick A\" or \"pick B\"", v.line(0), v.line(1), ["A", "B"][v.showing], ["b", "a"][v.showing]))
}

/// Switch to one of the two, or choose it.
fn version(which: usize, choose: bool) -> anyhow::Result<String> {
    use crate::taste::Versions;
    let Some(mut v) = Versions::load() else { anyhow::bail!("there's nothing to choose between: say \"give me two versions\"") };
    // the one showing may have been changed since
    if let Some(s) = Session::load().filter(|s| s.spec.seed == v.takes[v.showing].spec.seed) {
        v.takes[v.showing] = s;
    }
    if v.showing != which {
        let mut to = v.takes[which].clone();
        if v.same_music {
            producer::apply_change(&v.takes[v.showing], &mut to, true)?;
        } else {
            producer::build(&to, true, true)?;
        }
        to.save();
        v.takes[which] = to;
        v.showing = which;
    }
    let name = ["A", "B"][which];
    if !choose {
        v.save()?;
        return Ok(format!("playing {}\nsay \"{}\" for the other, or \"pick {name}\"", v.line(which), ["b", "a"][which]));
    }
    let mut t = crate::taste::load();
    v.chose(which, &mut t);
    t.save()?;
    Versions::clear();
    crate::ears::follow(&v.takes[which], crate::tray::tell);
    Ok(format!("{name} it is. That's {} choice{} I've learned from (\"what's my taste\" shows them)", t.choices, if t.choices == 1 { "" } else { "s" }))
}

/// Listen to a song for how it works and keep that.
fn study(what: Option<String>, say: &dyn Fn(String)) -> anyhow::Result<String> {
    let clip = match &what {
        Some(f) => {
            say(format!("studying {f}"));
            noisenerd::audio::load_file(std::path::Path::new(f))?
        }
        None => {
            let secs = recreate::default_secs();
            say(format!("listening to what's playing for {secs:.0} s"));
            recreate::record(&crate::audio::live_out(), secs)?
        }
    };
    anyhow::ensure!(clip.samples.iter().any(|v| v.abs() > 1e-3), "heard only silence: is the song playing through the default output?");
    let mut s = crate::reference::study(&clip, what.is_some())?;
    if what.is_none() {
        s.name = "what was playing".into();
    }
    crate::reference::keep(&s)?;
    Ok(format!("{}{}\nSay \"make a song like {}\": it borrows the feel, never the tune", s.describe(), if s.form.is_empty() { "\n  (only part of it was heard, so not its shape: study the file for that)" } else { "" }, if what.is_none() { "the reference".into() } else { s.name.to_lowercase() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_words_find_the_studio() {
        let r = |q: &str| route(q, true);
        assert!(matches!(r("make a lofi hiphop beat in ableton"), Intent::Sketch(_)));
        assert!(matches!(r("listen to this track and make a jam in ableton"), Intent::Recreate(Source::Playing(_), None, None)));
        assert!(matches!(r("remake C:\\music\\a.mp3 as jungle"), Intent::Recreate(Source::File(_), Some(Style::Jungle), None)));
        assert_eq!(r("check the mix"), Intent::Check { fix: false, parts: true });
        assert_eq!(r("fix the mix"), Intent::Check { fix: true, parts: true });
        assert_eq!(r("turn it into a song"), Intent::Arrange { session: false });
        assert_eq!(r("turn it into a song in session view"), Intent::Arrange { session: true });
        assert!(matches!(r("make a song"), Intent::Song(_)));
        assert_eq!(r("remember that I like late snares"), Intent::Remember("I like late snares".into()));
        assert_eq!(r("forget the cowbell"), Intent::Forget("the cowbell".into()));
        assert_eq!(r("what do you remember about drums?"), Intent::Recall("drums".into()));
        assert_eq!(r("what have you learned"), Intent::Recall(String::new()));
        assert_eq!(r("/remember tape hiss"), Intent::Remember("tape hiss".into()));
        assert_eq!(r("put it on the timeline"), Intent::Arrange { session: false });
        assert_eq!(r("/arrange"), Intent::Arrange { session: false });
        assert!(matches!(r("make a dark techno song at 132 bpm"), Intent::Song(_)));
        assert!(matches!(r("make a lofi beat"), Intent::Sketch(_)));
        assert_eq!(r("jam with me"), Intent::Jam("on".into()));
        assert_eq!(r("stop jamming"), Intent::Jam("off".into()));
        assert_eq!(r("stop"), Intent::Stop);
        assert_eq!(r("what note is this"), Intent::Tuner);
        assert_eq!(r("what can you do"), Intent::Help);
        assert!(matches!(r("build something on what I'm playing"), Intent::FromLoop(_)));
        // one word is enough
        assert!(matches!(r("beat"), Intent::Sketch(_)));
        assert!(matches!(r("song"), Intent::Song(_)));
        assert!(matches!(r("a new song!"), Intent::Song(_)));
        // without a sketch there is nothing to check or arrange
        assert!(matches!(route("check the mix", false), Intent::Chat(_)));
        assert!(matches!(route("who painted the mona lisa", false), Intent::Chat(_)));
    }

    #[test]
    fn a_grand_brief_is_a_new_song_not_a_change() {
        // with a sketch already there, a long brief must not be read as a change to it
        let r = |q: &str| route(q, true);
        let grand = "Compose a grand exhibition piece for a gallery opening: a cinematic, uplifting synthwave anthem in D major at 108 bpm, \
            about four minutes long. Open with a slow atmospheric intro of warm pads only, then a verse, a pre-chorus, a soaring chorus, \
            a quiet breakdown, a key change for the final chorus, and an outro that fades out.";
        assert!(matches!(r(grand), Intent::Song(_)));
        // no "make" word, but clearly a brief
        assert!(matches!(r("A melancholic lofi ballad in Bb minor: intro, verse, chorus, bridge, chorus, outro, with rhodes and upright bass"), Intent::Song(_)));
        assert!(matches!(r("compose a piece in E major"), Intent::Song(_)));
        assert!(matches!(r("write me a house track, about 3 minutes, intro verse drop breakdown drop outro"), Intent::Song(_)));
        // short changes are still changes, beats still beats
        assert!(matches!(r("make it darker"), Intent::Change(_) | Intent::Chat(_)));
        assert!(matches!(r("compose a lofi beat"), Intent::Sketch(_)));
        assert!(!matches!(r("what key is a song in usually when it is sad and slow and has a long intro section"), Intent::Change(_)));
    }

    #[test]
    fn shortcuts_still_work() {
        let r = |q: &str| route(q, false);
        assert_eq!(r("/sketch house in F"), Intent::Sketch("house in F".into()));
        assert_eq!(r("/make it darker"), Intent::Change("make it darker".into()));
        assert_eq!(r("/check only"), Intent::Check { fix: false, parts: true });
        assert_eq!(r("/recreate 60 industrial"), Intent::Recreate(Source::Playing(60.0), Some(Style::Industrial), None));
        assert_eq!(r("/recreate 30s 8 bars"), Intent::Recreate(Source::Playing(30.0), None, Some(8)));
        assert!(matches!(r("listen for a minute and rebuild this as a 4 bar loop"), Intent::Recreate(Source::Playing(s), None, Some(4)) if s == 60.0));
        assert_eq!(r("/do open calculator"), Intent::Do("open calculator".into()));
        assert_eq!(r("/midi off"), Intent::Midi(Some(false)));
        assert_eq!(r("/watch"), Intent::Watch(None));
        assert_eq!(r("/nonsense"), Intent::Help);
    }

    fn twenty(req: &str, song: bool) -> Vec<super::Take> {
        let mut recent = Vec::new();
        (0..20)
            .map(|_| {
                let t = super::compose(req, song, &crate::sky::now(), &recent);
                recent.push(t.print.clone());
                t
            })
            .collect()
    }

    #[test]
    fn twenty_takes_of_a_short_prompt_are_all_different() {
        for (req, song) in [("make a beat", false), ("a lofi song", true), ("house in D minor at 124 bpm", true)] {
            let takes = twenty(req, song);
            for (i, a) in takes.iter().enumerate() {
                for b in &takes[..i] {
                    // different in the chords, tune, form or groove, and in the notes
                    let k = theory::alike(&a.print, &b.print);
                    assert!(k <= 4, "{req}: {k} alike: {:?} / {:?}", a.print, b.print);
                    let notes = |t: &super::Take| producer::sketch(&t.spec).parts.iter().flat_map(|p| p.notes.iter().map(|n| (n.pitch, (n.start * 100.0) as i32)).collect::<Vec<_>>()).collect::<Vec<_>>();
                    assert_ne!(notes(a), notes(b), "{req}");
                }
            }
            let kinds = |f: &dyn Fn(&super::Take) -> String| takes.iter().map(f).collect::<std::collections::BTreeSet<_>>().len();
            assert!(kinds(&|t| t.print.prog.clone()) >= 6, "{req}: progressions");
            assert!(kinds(&|t| t.print.motif.clone()) >= 15, "{req}: motifs");
            assert!(kinds(&|t| t.print.groove.to_string()) >= 2, "{req}: grooves");
            assert!(!song || kinds(&|t| t.print.form.clone()) >= 12, "{req}: forms");
        }
    }

    #[test]
    fn a_song_needs_no_verb() {
        for q in ["a synthwave song: i VI III VII", "a jazz tune in F", "a deep house track"] {
            assert!(matches!(super::route(q, false), super::Intent::Song(_)), "{q}");
        }
        assert!(matches!(super::route("what is a tritone sub?", false), super::Intent::Teach(_)));
    }

    #[test]
    fn the_words_still_win_over_the_roll() {
        for t in twenty("a lofi song in D minor at 82 bpm, dorian", true) {
            assert_eq!((t.spec.style, t.spec.root, t.spec.minor, t.spec.bpm), (Style::Lofi, 2, true, 82.0));
            assert_eq!(t.spec.roll.as_ref().unwrap().mode, theory::Mode::Dorian);
        }
        for t in twenty("write a pop song in C major: ii V I vi, intro, verse, chorus, bridge, chorus, outro", true) {
            assert_eq!(t.spec.roll.as_ref().unwrap().prog, "ii V I vi");
            assert_eq!(t.spec.form.iter().map(|s| s.kind.as_str()).collect::<Vec<_>>(), ["intro", "verse", "chorus", "bridge", "chorus", "outro"]);
        }
        for t in twenty("a 3-minute lofi song", true) {
            let secs = t.spec.form.iter().map(|s| s.bars).sum::<usize>() as f32 * 240.0 / t.spec.bpm;
            assert!((165.0..=195.0).contains(&secs), "{secs}");
        }
    }

    /// The ladder without Live: `cargo test ladder_offline -- --ignored --nocapture` prints three
    /// takes of every rung.
    #[test]
    #[ignore]
    fn ladder_offline() {
        let ladder = [
            ("L1 one word", "beat", false),
            ("L2 one word", "song", true),
            ("L3 bare", "make a song", true),
            ("L4 style", "make a house song", true),
            ("L5 specifics", "make a dark techno song in F minor at 128 bpm", true),
            ("L6 sentence", "write a dreamy pop song in E major at 100 bpm with a catchy lead melody and a long intro", true),
            ("L7 detailed", "Write a melancholic jazzy lofi song in Bb minor at 76 bpm, about 3 minutes, with rhodes, upright bass and brushed drums. Structure: intro, verse, chorus, verse, chorus, bridge, chorus, outro. Use a ii-V-i progression, add vinyl crackle, and end on a soft piano outro.", true),
            ("L8 grand", "Compose a grand exhibition piece for a gallery opening that should leave the audience delighted: a cinematic, uplifting synthwave anthem in D major at 108 bpm, about four minutes long. Open with a slow atmospheric intro of warm pads only, then a verse with a pulsing bass and soft drums, a pre-chorus that builds tension, a soaring chorus with a big lead melody, a quiet breakdown with just piano and strings, a key change up for the final chorus, and an outro that fades out. Instruments: lush strings, a grand piano, a funky slap bassline and big gated drums. The mood is hopeful and nostalgic, ending triumphant.", true),
        ];
        let mut recent = Vec::new();
        for (label, req, song) in ladder {
            println!("## {label}");
            for _ in 0..3 {
                let t = super::compose(req, song, &crate::sky::now(), &recent);
                recent.push(t.print.clone());
                let sounds = &t.spec.roll.as_ref().unwrap().sounds;
                let on = |p: &str| t.sounds.get(p).or(sounds.get(p)).and_then(|x| x.split(':').nth(1)).unwrap_or("").to_string();
                println!("{} | {} | {}\n  {}", t.spec.style.name(), theory::describe(&t.spec), ["drums", "bass", "chords", "lead"].map(on).join(", "), t.brief.report());
                println!("  chords: {}", producer::sketch(&t.spec).chords.join(" "));
            }
        }
    }

    #[test]
    fn instruments_vary_and_fit() {
        let sky = crate::sky::now();
        let mut recent = Vec::new();
        let mut names = std::collections::BTreeSet::new();
        let mut signature = 0;
        for _ in 0..30 {
            let t = super::compose("a uk drill song", true, &sky, &recent);
            let s = &t.spec.roll.as_ref().unwrap().sounds;
            signature += (s["bass"] == "sounds:Talking 808 Bass") as usize;
            assert!(!crate::palette::plays_chords(s["chords"].trim_start_matches("sounds:")), "{s:?}");
            names.extend(s.values().cloned());
            recent.push(t.print);
        }
        // the genre's own bass keeps turning up, and the rest of the band keeps changing
        assert!((5..=29).contains(&signature), "{signature}");
        assert!(names.len() > 40, "{}", names.len());
        // a jazz song gets a played band
        for _ in 0..10 {
            let t = super::compose("make a jazz song", true, &sky, &[]);
            let s = &t.spec.roll.as_ref().unwrap().sounds;
            let real = |p: &str| { let n = s[p].trim_start_matches("sounds:"); crate::palette::family(n).is_some_and(|f| crate::palette::traits(n, f).real) };
            assert!(real("bass") && real("chords"), "{s:?}");
        }
        // words still win, and the take knows what plays it
        let t = super::compose("a house song with rhodes and upright bass", true, &sky, &[]);
        assert_eq!(t.spec.roll.as_ref().unwrap().sounds["bass"], "sounds:Upright Bass");
        assert!(theory::describe(&t.spec).contains("Upright Bass on the bass"));
        // a preset that plays a chord per key gets one key at a time
        let mut s = t.spec.clone();
        s.roll.as_mut().unwrap().sounds.insert("chords".into(), "sounds:Chord Key Stabs".into());
        let sk = producer::sketch(&s);
        let n = &sk.parts.iter().find(|p| p.name == "chords").unwrap().notes;
        assert!(n.windows(2).all(|w| w[0].start != w[1].start));
        // a saved preset or a plugin can be asked for by name
        let mut sess = Session::new(s, 0);
        producer::revise(&mut sess, "use surge xt for the lead");
        assert_eq!(sess.sounds["lead"], "plugins:Surge XT");
        producer::revise(&mut sess, "use my felt piano for the chords");
        assert_eq!(sess.sounds["chords"], "user_library:felt piano");
    }

    #[test]
    fn a_change_after_a_song_edits_the_song() {
        let t = super::compose("a pop song in A minor", true, &crate::sky::now(), &[]);
        let mut before = Session::new(t.spec, 4);
        before.spec.roll.as_mut().unwrap().wabi = false;
        before.spec.dark = 0;
        // synths, so a swap needs no notes moved into a played instrument's range
        before.spec.roll.as_mut().unwrap().sounds = [("chords", "sounds:Warm Analog Pad"), ("lead", "sounds:Sweet Lead"), ("bass", "sounds:Analog Bass"), ("drums", "drums:707 Core Kit")].map(|(p, s)| (p.to_string(), s.to_string())).into();
        before.song = producer::song_plan(&before.spec).iter().enumerate().map(|(i, s)| (i, s.bars as f32 * 4.0)).collect();
        let edit = |q: &str| {
            let mut after = before.clone();
            assert!(!producer::revise(&mut after, q).is_empty(), "{q}");
            producer::song_edits(&before, &after)
        };
        // darker reaches the chords of every section that has them, and leaves the drums alone
        let darker = edit("make it darker").unwrap();
        assert_eq!(darker.len(), before.song.len());
        assert!(darker.iter().filter(|p| p.contains(&"chords")).count() >= before.song.len() - 2, "{darker:?}");
        assert!(darker.iter().all(|p| !p.contains(&"drums")), "{darker:?}");
        // the mix and the sounds need no notes written; tempo neither
        for q in ["louder drums", "swap the chords for a pad", "faster", "more reverb on the chords"] {
            assert!(edit(q).unwrap().iter().all(|p| p.is_empty()), "{q}");
        }
        // another take changes the notes everywhere
        assert!(edit("another take").unwrap().iter().all(|p| !p.is_empty()));
    }

    #[test]
    fn words_about_the_song_change_it() {
        let mut s = Session::new(producer::parse_request("a pop song"), 0);
        s.song = vec![(0, 32.0)];
        s.save();
        for q in ["make the song darker", "make the beat faster", "make this track busier", "make it darker", "make the chorus darker"] {
            assert!(matches!(route(q, true), Intent::Change(_)), "{q}: {:?}", route(q, true));
        }
        assert!(matches!(route("make a darker song", true), Intent::Song(_)));
        assert!(matches!(route("make a new song", true), Intent::Song(_)));
        // a key isn't a length
        assert_eq!(crate::brief::target_secs("a pop song in a minor at 100 bpm"), None);
        assert_eq!(crate::brief::target_secs("a song in a min"), None);
        assert_eq!(crate::brief::target_secs("a minute long"), Some(60.0));
    }

    #[test]
    fn nothing_named_ranges_over_styles_and_genres() {
        let takes = twenty("make a song", true).into_iter().chain(twenty("make a beat", false)).collect::<Vec<_>>();
        let styles: std::collections::BTreeSet<&str> = takes.iter().map(|t| t.spec.style.name()).collect();
        let genres: std::collections::BTreeSet<&str> = takes.iter().map(|t| t.spec.roll.as_ref().unwrap().genre.as_str()).collect();
        assert!(styles.len() >= 7 && genres.len() >= 10, "{styles:?} {genres:?}");
        assert!(takes.iter().filter(|t| t.spec.style == Style::Lofi).count() <= 12);
    }

    #[test]
    fn a_genre_brings_its_own_music() {
        for (req, style, lo, hi) in [("a bossa nova song", Style::Lofi, 118.0, 138.0), ("a gqom beat", Style::DarkTechno, 124.0, 128.0), ("a city pop song", Style::Synthwave, 100.0, 118.0), ("a drill beat", Style::Trap, 138.0, 146.0)] {
            for t in twenty(req, true) {
                let r = t.spec.roll.as_ref().unwrap();
                let c = crate::genres::craft(&r.genre).unwrap();
                assert_eq!(t.spec.style, style, "{req}");
                assert!((lo..=hi).contains(&t.spec.bpm), "{req} at {}", t.spec.bpm);
                assert!(c.modes.contains(&r.mode) && c.bass.contains(&r.bass) && r.groove >= 1, "{req}");
                let sk = producer::sketch(&t.spec);
                assert!(!sk.parts.is_empty());
            }
        }
        // a mood word isn't a genre: this stays synthwave
        assert_eq!(producer::parse_request("a cinematic, uplifting synthwave anthem").style, Style::Synthwave);
    }

    #[test]
    fn wabi_sabi_when_asked_and_now_and_then() {
        let t = super::compose("a wabi sabi piano song", true, &crate::sky::now(), &[]);
        let mut worn = t.spec.clone();
        assert!(worn.roll.as_ref().unwrap().wabi);
        worn.bars = 8;
        worn.lead = true;
        let mut clean = worn.clone();
        clean.roll.as_mut().unwrap().wabi = false;
        let (a, b) = (producer::sketch(&worn), producer::sketch(&clean));
        let count = |s: &producer::Sketch| s.parts.iter().map(|p| p.notes.len()).sum::<usize>();
        assert!(count(&a) < count(&b), "sparser");
        assert!(a.parts.iter().flat_map(|p| &p.notes).all(|n| n.start >= 0.0 && n.start + n.dur <= 32.01 && n.vel > 0));
        // the end is left open: not the home chord
        let (end, _) = producer::section_spec(&worn, "outro");
        assert_ne!(theory::harmony(&end).unwrap().last().unwrap().first[0], worn.root);
        // "make it wabi sabi" and back
        let mut s = Session::new(producer::parse_request("house"), 0);
        assert!(!producer::revise(&mut s, "make it wabi sabi").is_empty() && s.spec.roll.as_ref().unwrap().wabi);
        let some = (0..300).filter(|_| super::compose("a pop song", true, &crate::sky::now(), &[]).spec.roll.unwrap().wabi).count();
        assert!((8..90).contains(&some), "{some} of 300");
    }
}
