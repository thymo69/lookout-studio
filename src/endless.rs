//! Endless: Lookout as a producer who never leaves the desk. It keeps a queue of song ideas,
//! writes the next one into Live on a silent second deck while this one plays, and mixes from one
//! to the other without a gap: faders, the bass handed over, and the tempo walked across.
//!
//! Live Lite holds eight tracks, so a deck is four parts: "Lookout drums", "bass", "chords" and
//! "lead", and the same again with a 2. Both decks use the same few scenes, clip by clip.
//!
//! Two threads: the writer keeps the queue full and the next deck ready; the conductor keeps
//! time, launches clips and moves the faders. The conductor never waits for the writer: if the
//! next song isn't ready, this one goes round again.

use crate::lingo::Genre;
use crate::osc::{Arg, Batch, Daw};
use crate::producer::{self, Clip, Lay, Section, Session, Spec, Style};
use crate::theory::{self, Rand};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const PARTS: [&str; 4] = ["drums", "bass", "chords", "lead"];
/// How many ideas wait in the queue.
const AHEAD: usize = 5;
/// The most sections a song in the mix has: the scenes both decks share.
const SECTIONS: usize = 7;
/// How long (seconds) before a launch Live is left alone.
const LOAD_ROOM: f32 = 4.5;

/// A song idea in the queue.
#[derive(Clone)]
pub struct Cue {
    pub id: u32,
    /// goes up with every change, so a deck built from an older one is built again
    rev: u32,
    pub sess: Session,
    pub genre: String,
    /// the words it was made from (for "another take")
    words: String,
    /// why it's here, or what you asked of it
    pub why: String,
}

impl Cue {
    pub fn title(&self) -> String {
        if let Some((w, rest)) = self.genre.split_once(' ').or(Some((self.genre.as_str(), ""))).filter(|x| ["uk", "ebm", "edm", "idm", "dnb", "r&b"].contains(&x.0)) {
            return format!("{} {rest}", w.to_uppercase()).trim_end().to_string();
        }
        let mut c = self.genre.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    }
    pub fn beats(&self) -> f32 {
        self.sess.spec.form.iter().map(|s| s.bars as f32 * 4.0).sum()
    }
    /// How long it plays before the next one has taken over.
    pub fn secs(&self) -> f32 {
        (self.beats() - blend_bars(self.sess.spec.bpm) as f32 * 4.0) * 60.0 / self.sess.spec.bpm
    }
}

/// How long the mix between two songs takes: about half a minute, in whole phrases.
fn blend_bars(bpm: f32) -> usize {
    if bpm >= 110.0 { 16 } else { 8 }
}

// ---------- ideas ----------

/// Styles that sit well side by side in a set.
fn family(s: Style) -> u8 {
    match s {
        Style::House | Style::DarkTechno | Style::Ebm | Style::Industrial => 0,
        Style::Trap | Style::HipHop | Style::Lofi | Style::WitchHouse => 1,
        Style::Jungle => 2,
        _ => 3,
    }
}

/// A key's place on the circle of fifths, minor keys at their relative major.
fn hour(root: u8, minor: bool) -> i32 {
    ((root as i32 + if minor { 3 } else { 0 }) * 7).rem_euclid(12)
}

/// Whether two keys can sound together through a mix: the same notes, or all but one.
pub fn keys_mix(a: (u8, bool), b: (u8, bool)) -> bool {
    let by = (hour(a.0, a.1) - hour(b.0, b.1)).rem_euclid(12);
    by == 0 || (by == 1 || by == 11) && a.1 == b.1
}

/// Whether the tempo can walk from one to the other, or has to change on the bar line.
fn tempo_walks(a: f32, b: f32) -> bool {
    (0.86..1.17).contains(&(b / a))
}

fn genres() -> impl Iterator<Item = &'static Genre> {
    crate::lingo::GENRES.iter().chain(crate::genres::MORE).chain(crate::genres::PLAIN)
}

fn key_words(root: u8, minor: bool) -> String {
    format!("{} {}", producer::NAMES[root as usize % 12], if minor { "minor" } else { "major" })
}

/// Give a song the shape a mix needs: an intro and outro as long as the blend, and a few whole
/// sections between them, all in one key.
fn shape(spec: &mut Spec) {
    let blend = blend_bars(spec.bpm);
    let whole = |bars: usize| bars.div_ceil(4).clamp(1, 4) * 4;
    let mut mid: Vec<Section> = producer::song_plan(spec).into_iter().filter(|s| s.kind != "intro" && s.kind != "outro").map(|s| Section { bars: whole(s.bars), lift: 0, fade: false, ..s }).collect();
    mid.truncate(SECTIONS - 2);
    if !mid.iter().any(|s| s.kind == "chorus" || s.kind == "drop") {
        mid.truncate(SECTIONS - 3);
        mid.push(Section { kind: peak(spec.style).into(), bars: 16, ..Default::default() });
    }
    let edge = |kind: &str| Section { kind: kind.into(), bars: blend, ..Default::default() };
    spec.form = std::iter::once(edge("intro")).chain(mid).chain(std::iter::once(edge("outro"))).collect();
    // four tracks a deck: no break or sample of their own
    spec.breaks = false;
    spec.fade = false;
    if let Some(r) = spec.roll.as_mut() {
        r.sounds.remove(crate::flip::PART);
        r.sounds.remove("break");
    }
}

fn peak(s: Style) -> &'static str {
    if theory::club(s) || matches!(s, Style::Jungle | Style::Trap | Style::House | Style::DarkTechno) { "drop" } else { "chorus" }
}

/// Write an idea down from words.
fn cue(id: u32, words: &str, why: String, near: &[&Cue]) -> Cue {
    let mut recent = theory::recent();
    recent.extend(near.iter().map(|c| theory::fingerprint(&c.sess.spec)));
    let (mut spec, sounds) = crate::studio::idea(words, &recent);
    shape(&mut spec);
    let genre = crate::lingo::genre(words).map(|g| g.names[0].to_string()).or(spec.roll.as_ref().map(|r| r.genre.clone()).filter(|g| !g.is_empty())).unwrap_or(if words.to_lowercase().contains("drum and bass") { "drum and bass".into() } else { spec.style.name().to_string() });
    let mut sess = Session::new(spec, 0);
    sess.sounds = sounds;
    sess.sounds.remove(crate::flip::PART);
    sess.deck = true;
    Cue { id, rev: 0, sess, genre, words: words.into(), why }
}

/// The energy a set wants at its nth song: it climbs, breathes, and climbs higher.
fn arc(n: usize) -> i8 {
    [0, 1, 1, 2, 0, 1, 2, -1][n % 8]
}

/// The key to go to from here: the same notes, or a fifth either way. A genre with a mode of its
/// own (`mode`) gets the key with the same notes in it.
fn next_key(from: &Spec, mode: Option<bool>, r: &mut Rand) -> (u8, bool) {
    let (root, minor) = (from.root, from.minor);
    if mode.is_some_and(|m| m != minor) {
        return (if minor { (root + 3) % 12 } else { (root + 9) % 12 }, !minor);
    }
    match r.below(4) {
        0 => ((root + 7) % 12, minor),
        1 => ((root + 5) % 12, minor),
        2 if mode.is_none() => (if minor { (root + 3) % 12 } else { (root + 9) % 12 }, !minor),
        _ => (root, minor),
    }
}

/// What should come after `last`: the genre, tempo and key as words, and why. `far`: somewhere
/// else on purpose.
fn next_words(last: &Cue, heard: &[String], n: usize, far: bool, r: &mut Rand) -> (String, String) {
    let from = &last.sess.spec;
    let mut pool: Vec<(&Genre, usize)> = Vec::new();
    for g in genres().filter(|g| !g.names[0].eq_ignore_ascii_case(&last.genre) && !heard.iter().rev().take(6).any(|h| h == g.names[0])) {
        let walks = (0.93..1.075).contains(&(g.bpm / from.bpm));
        let kin = family(g.base) == family(from.style);
        let weight = match (far, walks, kin) {
            (true, _, false) => if tempo_walks(from.bpm, g.bpm) { 4 } else { 1 },
            (false, true, true) => 6,
            (false, true, false) => 2,
            _ => 0,
        };
        if weight > 0 {
            pool.push((g, weight));
        }
    }
    let mut at = r.below(pool.iter().map(|p| p.1).sum::<usize>().max(1));
    let pick = pool.iter().find(|p| {
        let hit = at < p.1;
        at = at.saturating_sub(p.1);
        hit
    });
    let (name, own, minor) = pick.map(|p| (p.0.names[0], p.0.bpm, p.0.minor)).unwrap_or((from.style.name(), from.bpm, None));
    // the tempo leans towards the last song's, a little up while the set climbs
    let climb = arc(n) - arc(n + 7);
    let bpm = if tempo_walks(from.bpm, own) { (from.bpm * 0.6 + own * 0.4 + climb as f32 * 1.0).round() } else { own };
    let (root, is_minor) = next_key(from, minor, r);
    let why = if far {
        "a change of scene".to_string()
    } else {
        let key = if hour(root, is_minor) == hour(from.root, from.minor) { "same notes" } else { "a fifth away" };
        format!("{}, {key}", match climb { c if c > 0 => "lifts it", 0 => "keeps it rolling", _ => "lets it breathe" })
    };
    (format!("a {name} song in {} at {bpm:.0} bpm", key_words(root, is_minor)), why)
}

/// A button on a line of the queue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tweak {
    MoreEnergy,
    LessEnergy,
    Switch,
    Darker,
    Brighter,
    Longer,
    Shorter,
    Again,
}

impl Tweak {
    pub const ALL: [(Tweak, &'static str); 8] = [
        (Tweak::MoreEnergy, "more energy"),
        (Tweak::LessEnergy, "less energy"),
        (Tweak::Switch, "switch the vibe"),
        (Tweak::Darker, "darker"),
        (Tweak::Brighter, "brighter"),
        (Tweak::Longer, "longer"),
        (Tweak::Shorter, "shorter"),
        (Tweak::Again, "another take"),
    ];
    pub fn parse(w: &str) -> Option<Tweak> {
        let w = w.trim().to_lowercase();
        Tweak::ALL.iter().find(|t| t.1 == w).map(|t| t.0)
    }
}

/// Change an idea with a button. `before` is the song it follows.
fn tweaked(c: &Cue, before: Option<&Cue>, t: Tweak, heard: &[String]) -> Cue {
    let mut c = c.clone();
    let mut r = Rand(theory::fresh());
    let s = &mut c.sess.spec;
    let push = |s: &mut Spec, by: i8| {
        s.energy = (s.energy + by).clamp(-2, 2);
        s.bpm = (s.bpm * (1.0 + 0.025 * by as f32)).round();
        for x in s.form.iter_mut().filter(|x| x.kind != "intro" && x.kind != "outro") {
            x.push = (x.push + by).clamp(-1, 2);
        }
        // the blend is counted in bars, and how many depends on the tempo
        let edge = blend_bars(s.bpm);
        for x in s.form.iter_mut().filter(|x| x.kind == "intro" || x.kind == "outro") {
            x.bars = edge;
        }
    };
    match t {
        Tweak::MoreEnergy => push(s, 1),
        Tweak::LessEnergy => push(s, -1),
        Tweak::Darker => s.dark = (s.dark + 1).min(2),
        Tweak::Brighter => s.dark = (s.dark - 1).max(-2),
        Tweak::Longer => {
            let at = s.form.len() - 1;
            if at + 1 < SECTIONS {
                let kind = if s.form[at - 1].kind == "verse" { peak(s.style) } else { "verse" };
                s.form.insert(at, Section { kind: kind.into(), bars: 16, ..Default::default() });
            } else if let Some(x) = s.form[1..at].iter_mut().min_by_key(|x| x.bars) {
                x.bars = (x.bars + 8).min(32);
            }
        }
        Tweak::Shorter => {
            // the section least missed: never the last peak
            let keep = s.form.iter().rposition(|x| x.kind == "drop" || x.kind == "chorus");
            if let Some(i) = (1..s.form.len() - 1).rev().find(|i| Some(*i) != keep).filter(|_| s.form.len() > 4) {
                s.form.remove(i);
            } else if let Some(x) = s.form.iter_mut().filter(|x| x.kind != "intro" && x.kind != "outro").max_by_key(|x| x.bars) {
                x.bars = (x.bars - 4).max(8);
            }
        }
        Tweak::Switch | Tweak::Again => {
            let (words, _) = match t {
                Tweak::Switch => next_words(before.unwrap_or(&c), &[heard, std::slice::from_ref(&c.genre)].concat(), r.below(8), true, &mut r),
                _ => (c.words.clone(), String::new()),
            };
            let near = c.clone();
            c = Cue { rev: c.rev, ..cue(c.id, &words, String::new(), &[&near]) };
        }
    }
    c.rev += 1;
    c.why = Tweak::ALL.iter().find(|x| x.0 == t).map(|x| x.1.to_string()).unwrap_or_default();
    c
}

/// Change an idea with words: a new song if they name one, else a change to this one. None if
/// the words mean nothing to the producer.
fn reworded(c: &Cue, before: Option<&Cue>, words: &str) -> Option<Cue> {
    let l = words.to_lowercase();
    let names = crate::lingo::genre(words).is_some() || Style::parse(&l).is_some() || crate::brief::is_song_brief(words) || crate::shape::picture(words).is_some();
    let mut out = c.clone();
    if !names {
        if let Some(t) = Tweak::parse(&l) {
            return Some(tweaked(c, before, t, &[]));
        }
        let form = c.sess.spec.form.clone();
        let did = producer::revise(&mut out.sess, words);
        if !did.is_empty() {
            if out.sess.spec.form != form || out.sess.spec.bpm != c.sess.spec.bpm {
                shape(&mut out.sess.spec);
            }
            out.why = did.join(", ");
            out.rev += 1;
            return Some(out);
        }
        if !crate::lingo::names_a_style(words, producer::bpm_bars_in(words).0) {
            return None;
        }
    }
    Some(Cue { rev: c.rev + 1, ..asked_for(c.id, words, before, &[c]) })
}

/// An idea from your words, in a key that mixes with the song before it unless you named one.
fn asked_for(id: u32, words: &str, before: Option<&Cue>, near: &[&Cue]) -> Cue {
    let mut full = words.trim().to_string();
    if !full.to_lowercase().split_whitespace().any(|w| ["song", "track", "tune", "piece", "beat"].contains(&w)) {
        full = format!("{full} song");
    }
    if let Some(b) = before.filter(|_| producer::key_named(words).is_none()) {
        let key = next_key(&b.sess.spec, crate::lingo::genre(words).and_then(|g| g.minor), &mut Rand(theory::fresh()));
        full = format!("{full} in {}", key_words(key.0, key.1));
    }
    cue(id, &full, format!("you asked: {}", words.trim()), near)
}

// ---------- the desk ----------

/// A section of a song on a deck: its scene, length, and which parts have a clip there.
#[derive(Debug, Clone, PartialEq)]
struct Step {
    slot: usize,
    beats: f32,
    kind: String,
    clips: Vec<bool>,
}

/// A song written into Live, ready to play or playing.
#[derive(Clone)]
struct Deck {
    cue: Cue,
    side: usize,
    /// (track, its level in the mix) for each of `PARTS` Live had room for
    tracks: Vec<Option<(usize, f32)>>,
    steps: Vec<Step>,
    /// the song time (beats) it started at, and the step launched last
    start: f32,
    step: usize,
    done: bool,
}

impl Deck {
    /// Where a step begins, in beats from the song's start.
    fn edge(&self, i: usize) -> f32 {
        self.steps[..i.min(self.steps.len())].iter().map(|s| s.beats).sum()
    }
    fn beats(&self) -> f32 {
        self.edge(self.steps.len())
    }
    fn outro(&self) -> usize {
        self.steps.len() - 1
    }
}

enum Next {
    Idle,
    Writing,
    Ready(Box<Deck>),
}

struct Mix {
    /// the outgoing song leaves, the incoming one is `now` already
    out: Deck,
    from: f32,
    beats: f32,
    bpm: (f32, f32),
    clash: bool,
    walks: bool,
}

struct Desk {
    run: u64,
    ids: u32,
    queue: Vec<Cue>,
    now: Option<Deck>,
    next: Next,
    mix: Option<Mix>,
    /// beats into the set, as of an instant, at a tempo
    beat: f32,
    seen: Instant,
    bpm: f32,
    heard: Vec<String>,
    note: String,
    skip: bool,
    ending: bool,
    slots: Vec<usize>,
}

impl Desk {
    fn at(&self) -> f32 {
        self.beat + self.seen.elapsed().as_secs_f32() * self.bpm / 60.0
    }
    fn set_clock(&mut self, beat: f32, bpm: f32) {
        (self.beat, self.bpm, self.seen) = (beat, bpm, Instant::now());
    }
    /// The song a line of the queue follows.
    fn before(&self, i: usize) -> Option<&Cue> {
        if i > 0 { self.queue.get(i - 1) } else { self.now.as_ref().map(|d| &d.cue) }
    }
    fn new_id(&mut self) -> u32 {
        self.ids += 1;
        self.ids
    }
    /// The next song again if its line has changed since it was written.
    fn check_next(&mut self) {
        if let Next::Ready(d) = &self.next {
            if self.queue.first().is_none_or(|c| (c.id, c.rev) != (d.cue.id, d.cue.rev)) {
                self.next = Next::Idle;
            }
        }
    }
}

static DESK: Mutex<Option<Desk>> = Mutex::new(None);
static RUN: AtomicU64 = AtomicU64::new(0);
/// Whether the window is wanted (it can be closed while the music goes on).
pub static WINDOW: AtomicBool = AtomicBool::new(false);

fn desk<T>(run: u64, f: impl FnOnce(&mut Desk) -> T) -> Option<T> {
    DESK.lock().unwrap().as_mut().filter(|d| d.run == run).map(f)
}

fn with<T>(f: impl FnOnce(&mut Desk) -> T) -> Option<T> {
    DESK.lock().unwrap().as_mut().map(f)
}

pub fn on() -> bool {
    DESK.lock().unwrap().is_some()
}

/// Start the endless mix, from words if there are any.
pub fn start(words: &str) -> String {
    WINDOW.store(true, Ordering::Relaxed);
    if on() {
        return if words.trim().is_empty() { "endless is on: here's the queue".into() } else { add(words) };
    }
    producer::stop_song();
    crate::skyplay::halt();
    crate::ears::stop();
    let run = RUN.fetch_add(1, Ordering::Relaxed) + 1;
    let mut d = Desk { run, ids: 0, queue: Vec::new(), now: None, next: Next::Idle, mix: None, beat: 0.0, seen: Instant::now(), bpm: 120.0, heard: Vec::new(), note: "writing the first song".into(), skip: false, ending: false, slots: Vec::new() };
    if !words.trim().is_empty() {
        let id = d.new_id();
        d.queue.push(asked_for(id, words, None, &[]));
    }
    *DESK.lock().unwrap() = Some(d);
    std::thread::spawn(move || writer(run));
    std::thread::spawn(move || conductor(run));
    "endless: the first song is being written, and the queue is open".into()
}

/// Leave it at once. The music stops; the songs on the decks stay in Live.
pub fn stop() -> bool {
    let was = DESK.lock().unwrap().take();
    WINDOW.store(false, Ordering::Relaxed);
    if was.is_some() {
        if let Ok(d) = Daw::connect_in(0) {
            let _ = d.send("/live/song/stop_all_clips", &[]);
            let _ = d.send("/live/song/stop_playing", &[]);
        }
    }
    was.is_some()
}

/// Let this song be the last (or change your mind).
pub fn last_song(on: bool) -> String {
    with(|d| {
        d.ending = on;
        d.note = if on { "this is the last song".into() } else { String::new() };
        d.note.clone()
    })
    .unwrap_or_else(|| "endless isn't on".into())
}

/// Mix into the next song at the end of this phrase.
pub fn skip() -> String {
    with(|d| {
        d.skip = true;
        d.ending = false;
        d.note = if matches!(d.next, Next::Ready(_)) { "mixing at the end of this phrase".into() } else { "mixing as soon as the next one is written".into() };
        d.note.clone()
    })
    .unwrap_or_else(|| "endless isn't on".into())
}

/// Keep this song going: another round of its peak before it leaves.
pub fn hold() -> String {
    with(|d| {
        if d.mix.is_some() || d.now.as_ref().is_none_or(|n| n.step >= n.outro()) {
            return "it's already on its way out".to_string();
        }
        if let Some(n) = d.now.as_mut() {
            again(n);
        }
        d.note = "keeping this one going a little longer".into();
        d.note.clone()
    })
    .unwrap_or_else(|| "endless isn't on".into())
}

/// Another round of the song's biggest section (or the one playing) before its outro.
fn again(n: &mut Deck) {
    let at = n.outro();
    let from = (0..at).rev().find(|i| n.steps[*i].kind == "drop" || n.steps[*i].kind == "chorus").unwrap_or(at - 1);
    let s = n.steps[from].clone();
    n.steps.insert(at, s);
}

/// Put a song idea in the queue, after the ones you've already asked for.
pub fn add(words: &str) -> String {
    let Some((id, at, before, near)) = with(|d| {
        let at = d.queue.iter().rposition(|c| c.why.starts_with("you asked")).map(|i| i + 1).unwrap_or(0);
        (d.new_id(), at, d.before(at).cloned(), d.queue.clone())
    }) else {
        return "endless isn't on".into();
    };
    let c = asked_for(id, words, before.as_ref(), &near.iter().collect::<Vec<_>>());
    let said = format!("queued: {}, {}, {:.0} BPM", c.title(), c.sess.spec.key_name(), c.sess.spec.bpm);
    with(|d| {
        let at = at.min(d.queue.len());
        d.queue.insert(at, c);
        // the furthest idea nobody asked for makes room
        if d.queue.len() > AHEAD {
            if let Some(i) = d.queue.iter().rposition(|c| !c.why.starts_with("you asked")) {
                d.queue.remove(i);
            }
        }
        d.check_next();
        d.note = said.clone();
    });
    said
}

/// Swap a line for a changed one, if it is still in the queue as it was.
fn replace(c: Cue) -> bool {
    with(|d| {
        let Some(q) = d.queue.iter_mut().find(|q| q.id == c.id && q.rev < c.rev) else { return false };
        *q = c;
        d.check_next();
        true
    })
    .unwrap_or(false)
}

fn line(id: u32) -> Option<(Cue, Option<Cue>, Vec<String>)> {
    with(|d| d.queue.iter().position(|c| c.id == id).map(|i| (d.queue[i].clone(), d.before(i).cloned(), d.heard.clone()))).flatten()
}

/// The id of a line by its place (1 = the next song).
pub fn id_at(place: usize) -> Option<u32> {
    with(|d| d.queue.get(place.saturating_sub(1)).map(|c| c.id)).flatten()
}

pub fn tweak(id: u32, t: Tweak) -> String {
    let Some((c, before, heard)) = line(id) else { return "that one isn't in the queue any more".into() };
    let c = tweaked(&c, before.as_ref(), t, &heard);
    let said = format!("{}: {}, {}, {:.0} BPM", c.why, c.title(), c.sess.spec.key_name(), c.sess.spec.bpm);
    if replace(c) { said } else { "it's already playing".into() }
}

/// Change a line with words.
pub fn say(id: u32, words: &str) -> String {
    let Some((c, before, _)) = line(id) else { return "that one isn't in the queue any more".into() };
    let said = match reworded(&c, before.as_ref(), words) {
        Some(c) => {
            let said = format!("{}: {}", c.title(), c.why);
            if replace(c) { said } else { "it's already playing".into() }
        }
        None => format!("I don't know how to do \"{}\" to a song", words.trim()),
    };
    with(|d| d.note = said.clone());
    said
}

pub fn remove(id: u32) {
    with(|d| {
        d.queue.retain(|c| c.id != id);
        d.check_next();
    });
}

/// Bring a line to the front.
pub fn first(id: u32) {
    with(|d| {
        if let Some(i) = d.queue.iter().position(|c| c.id == id) {
            let c = d.queue.remove(i);
            d.queue.insert(0, c);
            d.check_next();
        }
    });
}

// ---------- the writer ----------

fn track_name(part: &str, side: usize) -> String {
    format!("Lookout {part}{}", if side == 1 { producer::DECK_B } else { "" })
}

fn writer(run: u64) {
    let mut failed = 0u64;
    let mut wait = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(150));
        // an idea to add?
        let Some(short) = desk(run, |d| (!d.ending && d.queue.len() < AHEAD).then(|| (d.new_id(), d.queue.last().cloned().or(d.now.as_ref().map(|n| n.cue.clone())), d.heard.iter().cloned().chain(d.queue.iter().map(|c| c.genre.clone())).collect::<Vec<_>>(), d.queue.clone()))) else { return };
        if let Some((id, last, heard, near)) = short {
            let mut r = Rand(theory::fresh());
            let n = heard.len();
            let c = match &last {
                Some(l) => {
                    let (words, why) = next_words(l, &heard, n, false, &mut r);
                    let mut c = cue(id, &words, why, &near.iter().collect::<Vec<_>>());
                    c.sess.spec.energy = arc(n);
                    c
                }
                None => {
                    // the first song, with nothing asked: something to dance to
                    let all: Vec<&Genre> = genres().filter(|g| theory::club(g.base) && g.energy >= 0).collect();
                    cue(id, &format!("a {} song", r.pick(&all).names[0]), "opens the set".into(), &[])
                }
            };
            desk(run, |d| if d.queue.len() < AHEAD { d.queue.push(c) });
            continue;
        }
        // the next song onto the deck that isn't playing
        let job = desk(run, |d| {
            d.check_next();
            let c = d.queue.first().filter(|_| d.mix.is_none() && !d.ending && matches!(d.next, Next::Idle) && Instant::now() >= wait)?.clone();
            d.next = Next::Writing;
            Some((c, d.now.as_ref().map(|n| 1 - n.side).unwrap_or(0), d.slots.clone()))
        });
        let Some(job) = job else { return };
        let Some((c, side, slots)) = job else { continue };
        let (what, id, rev) = (c.title(), c.id, c.rev);
        let built = write_deck(run, c, side, slots);
        let alive = desk(run, |d| {
            d.next = match built {
                Ok(deck) => {
                    failed = 0;
                    d.note = String::new();
                    Next::Ready(Box::new(deck))
                }
                Err(e) => {
                    failed += 1;
                    wait = Instant::now() + Duration::from_secs((3 * failed).min(20));
                    d.note = format!("couldn't write {what} into Live: {e}");
                    Next::Idle
                }
            };
            d.check_next();
        });
        if alive.is_none() {
            return;
        }
        // twice in a row: another take of it, in case it's the song
        if failed > 0 && failed % 2 == 0 {
            if let Some((c, before, heard)) = line(id).filter(|l| l.0.rev == rev) {
                replace(Cue { why: c.why.clone(), ..tweaked(&c, before.as_ref(), Tweak::Again, &heard) });
            }
        }
    }
}

/// Seconds until the conductor next has something to launch.
fn to_launch(d: &Desk) -> f32 {
    d.now.as_ref().filter(|n| !n.done).map(|n| (n.start + n.edge(n.step + 1) - 2.0 - d.at()) * 60.0 / d.bpm).unwrap_or(f32::MAX)
}

/// Live answers nobody while it loads an instrument, so a clip launched just then comes in late:
/// wait for a stretch with no launch in it. (Every section is longer than that.)
fn wait_for_room(run: u64) {
    while desk(run, |d| (0.0..LOAD_ROOM).contains(&to_launch(d).max(0.0))).unwrap_or(false) {
        std::thread::sleep(Duration::from_millis(60));
    }
}

/// Write a song onto one side of the desk, silently. A connection a section, so the conductor
/// can look at Live's clock in between.
fn write_deck(run: u64, mut c: Cue, side: usize, mut slots: Vec<usize>) -> anyhow::Result<Deck> {
    let order = [("drums", 0), ("chords", 0), ("bass", 0), ("drums", 1), ("chords", 1), ("bass", 1), ("lead", 0), ("lead", 1)];
    if slots.is_empty() {
        // the first song: the scenes both decks share, and all the tracks at once
        let was = Session::load().unwrap_or_else(|| c.sess.clone());
        slots = producer::song_slots(&was, SECTIONS)?;
        let d = Daw::connect()?;
        let _ = d.send("/live/song/stop_playing", &[]);
        let _ = d.send("/live/song/stop_all_clips", &[]);
        producer::claim_tracks(&d, &order.map(|(p, s)| track_name(p, s)))?;
        producer::set_aside(&slots);
        let names = producer::track_names(&d)?;
        let ours: Vec<(usize, usize)> = names.iter().enumerate().filter(|(_, n)| n.starts_with("Lookout ") && *n != "Lookout jam").flat_map(|(t, _)| slots.iter().map(move |s| (t, *s))).collect();
        producer::delete_clips(&d, &ours);
        for s in &slots {
            let _ = d.send("/live/scene/set/name", &[Arg::Int(*s as i32), Arg::Str("1 endless · both decks · 16 bars".into())]);
        }
        let gone = producer::take_removed();
        desk(run, |x| {
            x.slots = slots.clone();
            if !gone.is_empty() {
                x.note = format!("made room: removed {}", gone.join(", "));
            }
        });
    }
    // every sound by name, so a deck never keeps the last song's
    let spec = c.sess.spec.clone();
    for part in PARTS {
        if !c.sess.sounds.contains_key(part) {
            let (cat, names) = producer::sounds(spec.style, part);
            let own = spec.roll.as_ref().and_then(|r| r.sounds.get(part).cloned()).or(names.first().map(|n| format!("{cat}:{n}")));
            if let Some(s) = own {
                c.sess.sounds.insert(part.into(), s);
            }
        }
    }
    let mut report = Vec::new();
    let mut tracks = Vec::new();
    let mut devs = Vec::new();
    for part in PARTS {
        wait_for_room(run);
        let d = Daw::connect()?;
        let Some(t) = producer::find_track(&d, &track_name(part, side))? else {
            tracks.push(None);
            devs.push(Vec::new());
            continue;
        };
        let on = producer::dress(&d, &c.sess, &spec, part, t, producer::devices(&d, t), true, &mut report);
        tracks.push(Some((t, producer::set_mix(&d, &c.sess, &spec, part, t).0)));
        devs.push(on);
    }
    if tracks.iter().flatten().count() < 2 {
        anyhow::bail!("Live has no room for a second deck: endless needs up to eight tracks, so free some up");
    }
    let plan = spec.form.clone();
    let mut steps = Vec::new();
    for (i, sec) in plan.iter().enumerate() {
        let slot = slots[i];
        let tmp = producer::section_session(&c.sess, &plan, i, slot);
        let kind = producer::kind_word(&sec.kind);
        let sk = producer::finished(&tmp);
        let beats = sec.bars as f32 * 4.0;
        let mut lays = Vec::new();
        let mut empty = Vec::new();
        for (n, part) in PARTS.into_iter().enumerate() {
            let Some((track, _)) = tracks[n] else { continue };
            match sk.parts.iter().find(|p| p.name == part && !p.notes.is_empty()) {
                Some(p) => lays.push(Lay { part, kind, seed: spec.seed, devs: devs[n].clone(), clip: Clip { track, slot, beats, name: format!("{} {kind} {part}", c.genre), notes: p.notes.clone() } }),
                None => empty.push((track, slot)),
            }
        }
        let clips = PARTS.iter().map(|p| lays.iter().any(|l| l.part == *p)).collect();
        wait_for_room(run);
        let d = Daw::connect()?;
        producer::delete_clips(&d, &empty);
        producer::lay(&d, &lays)?;
        steps.push(Step { slot, beats, kind: kind.into(), clips });
        drop(d);
        if RUN.load(Ordering::Relaxed) != run || !on() {
            anyhow::bail!("endless was left");
        }
    }
    Ok(Deck { cue: c, side, tracks, steps, start: 0.0, step: 0, done: false })
}

// ---------- the conductor ----------

fn ease(from: f32, to: f32, x: f32) -> f32 {
    let f = ((x - from) / (to - from)).clamp(0.0, 1.0);
    f * f * (3.0 - 2.0 * f)
}

/// A part's fader through the mix, `x` from 0 to 1: the drums cross first in and last out, only
/// one tune at a time, and the bass leaves before the new song brings its own. Songs whose keys
/// rub never have both sets of chords up; when the tempo can't walk, the songs change over at
/// the middle.
pub fn fader(part: &str, coming: bool, clash: bool, walks: bool, x: f32) -> f32 {
    if !walks {
        // (the drums carry it to the bar line, and the new song starts on it)
        return match (part, coming) {
            (_, true) => if x < 0.5 { 0.0 } else { ease(0.5, 0.62, x).max(0.35) },
            ("drums", _) => if x < 0.5 { 1.0 } else { 0.0 },
            _ => 1.0 - ease(0.2, 0.48, x),
        };
    }
    match (part, coming) {
        ("drums", true) => ease(0.0, 0.45, x),
        ("drums", false) => 1.0 - ease(0.55, 1.0, x),
        ("chords", true) => if clash { ease(0.5, 0.85, x) } else { ease(0.2, 0.75, x) },
        ("chords", false) => if clash { 1.0 - ease(0.1, 0.5, x) } else { 1.0 - ease(0.4, 0.92, x) },
        ("bass", true) => ease(0.85, 0.97, x),
        ("bass", false) => 1.0 - ease(0.7, 0.9, x),
        (_, true) => ease(0.6, 0.95, x),
        _ => 1.0 - ease(0.0, 0.35, x),
    }
}

fn launch(d: &Daw, deck: &Deck, i: usize) {
    let s = &deck.steps[i];
    for (n, t) in deck.tracks.iter().enumerate() {
        let Some((t, _)) = t else { continue };
        // (both wait for the bar line)
        let _ = if s.clips[n] { d.send("/live/clip/fire", &[Arg::Int(*t as i32), Arg::Int(s.slot as i32)]) } else { d.send("/live/track/stop_all_clips", &[Arg::Int(*t as i32)]) };
    }
}

fn hush(d: &Daw, deck: &Deck) {
    for (t, _) in deck.tracks.iter().flatten() {
        let _ = d.send("/live/track/stop_all_clips", &[Arg::Int(*t as i32)]);
    }
}

fn faders(d: &Daw, deck: &Deck, at: impl Fn(&str) -> f32) {
    for (n, t) in deck.tracks.iter().enumerate() {
        if let Some((t, vol)) = t {
            let _ = d.send("/live/track/set/volume", &[Arg::Int(*t as i32), Arg::Float(vol * at(PARTS[n]))]);
        }
    }
}

/// What the conductor should do about a deck at a song time: launch this step (two beats early,
/// so the bar line catches it), or let it end.
#[derive(Debug, PartialEq)]
enum Move {
    Wait,
    Step(usize),
    End,
}

fn next_move(deck: &Deck, at: f32) -> Move {
    if deck.done || at < deck.start + deck.edge(deck.step + 1) - 2.0 {
        Move::Wait
    } else if deck.step + 1 < deck.steps.len() {
        Move::Step(deck.step + 1)
    } else {
        Move::End
    }
}

/// Cut the song short: this section ends at the next four-bar line, and the outro follows.
fn cut(deck: &mut Deck, at: f32) {
    let (i, out) = (deck.step, deck.outro());
    if i >= out {
        return;
    }
    let into = at - deck.start - deck.edge(i);
    deck.steps[i].beats = (((into + 2.5) / 16.0).ceil() * 16.0).clamp(16.0, deck.steps[i].beats.max(16.0));
    deck.steps.drain(i + 1..out);
}

fn conductor(run: u64) {
    let mut looked = Instant::now();
    let mut quiet = 0;
    let mut moved = Instant::now();
    let mut told = 0.0f32;
    loop {
        std::thread::sleep(Duration::from_millis(40));
        // the first song: from the top
        let first = desk(run, |d| {
            if d.now.is_some() {
                return None;
            }
            match std::mem::replace(&mut d.next, Next::Idle) {
                Next::Ready(deck) => {
                    // (playing from this moment: the writer picks the other deck by it)
                    d.queue.retain(|c| c.id != deck.cue.id);
                    d.heard.push(deck.cue.genre.clone());
                    d.set_clock(0.0, deck.cue.sess.spec.bpm);
                    d.now = Some((*deck).clone());
                    Some(deck)
                }
                other => {
                    d.next = other;
                    None
                }
            }
        });
        let Some(first) = first else { return };
        if let Some(deck) = first {
            let Ok(live) = Daw::connect_in(0) else { return };
            let s = deck.cue.sess.spec.clone();
            let _ = live.send("/live/song/stop_all_clips", &[]);
            let _ = live.send("/live/song/stop_playing", &[]);
            std::thread::sleep(Duration::from_millis(300));
            let _ = live.send("/live/song/set/tempo", &[Arg::Float(s.bpm)]);
            let _ = live.send("/live/song/set/current_song_time", &[Arg::Float(0.0)]);
            key_to(&live, &s);
            // the last song may have left the timeline playing over the scenes
            let _ = live.send("/live/app/show", &[Arg::Str("Session".into())]);
            faders(&live, &deck, |_| 1.0);
            launch(&live, &deck, 0);
            theory::remember(&theory::fingerprint(&s));
            desk(run, |d| d.set_clock(0.0, s.bpm));
            (looked, quiet) = (Instant::now(), 0);
            continue;
        }
        if desk(run, |d| d.now.is_none()).unwrap_or(true) {
            continue;
        }
        // Live's own clock, when nobody else is asking; the count goes on without it
        if looked.elapsed() > Duration::from_millis(1500) {
            looked = Instant::now();
            if let Some(l) = Daw::connect_in(1).ok().filter(|l| l.hears()) {
                let mut b = Batch::default();
                b.ask("/live/song/get/is_playing", vec![]);
                b.ask("/live/song/get/tempo", vec![]);
                b.ask("/live/song/get/current_song_time", vec![]);
                let r: Vec<f32> = l.run(b).into_iter().filter_map(|r| r.ok().and_then(|v| v.first().and_then(|a| a.as_f32()))).collect();
                if let [playing, bpm, beat] = r[..] {
                    if playing > 0.0 {
                        quiet = 0;
                        desk(run, |d| d.set_clock(beat, bpm));
                    } else {
                        quiet += 1;
                    }
                }
            }
        }
        if quiet >= 2 {
            // you stopped Live: the party is yours to end
            leave(run);
            return;
        }
        // decide with the desk locked, tell Live after
        type Told = Vec<Box<dyn FnOnce(&Daw) + Send>>;
        let mut tell: Told = Vec::new();
        let over = desk(run, |d| {
            let at = d.at();
            let ready = matches!(d.next, Next::Ready(_));
            if d.skip && ready && d.mix.is_none() {
                d.skip = false;
                if let Some(n) = d.now.as_mut() {
                    cut(n, at);
                }
            }
            // the outgoing song, while it is still there
            if let Some(m) = d.mix.as_mut() {
                if next_move(&m.out, at) == Move::End {
                    m.out.done = true;
                    let out = m.out.clone();
                    tell.push(Box::new(move |l| hush(l, &out)));
                }
            }
            let ending = d.ending;
            let mut begin = false;
            if let Some(n) = d.now.as_mut() {
                match next_move(n, at) {
                    Move::Wait => {}
                    Move::Step(i) if i == n.outro() && !ending && !ready => {
                        // nobody to hand over to yet: go round once more
                        again(n);
                        d.note = "going round again while the next one is written".into();
                    }
                    Move::Step(i) => {
                        n.step = i;
                        begin = i == n.outro() && !ending;
                        let deck = n.clone();
                        tell.push(Box::new(move |l| launch(l, &deck, i)));
                    }
                    Move::End => {
                        n.done = true;
                        let deck = n.clone();
                        tell.push(Box::new(move |l| hush(l, &deck)));
                    }
                }
            }
            if begin {
                if let Next::Ready(mut deck) = std::mem::replace(&mut d.next, Next::Idle) {
                    if let Some(out) = d.now.take() {
                        let from = out.start + out.edge(out.outro());
                        let (a, b) = (out.cue.sess.spec.clone(), deck.cue.sess.spec.clone());
                        deck.start = from;
                        d.queue.retain(|c| c.id != deck.cue.id);
                        d.heard.push(deck.cue.genre.clone());
                        d.note = String::new();
                        let m = Mix { from, beats: out.steps[out.outro()].beats.min(deck.steps[0].beats), bpm: (d.bpm, b.bpm), clash: !keys_mix((a.root, a.minor), (b.root, b.minor)), walks: tempo_walks(d.bpm, b.bpm), out };
                        let (clash, walks) = (m.clash, m.walks);
                        let new = (*deck).clone();
                        tell.push(Box::new(move |l| {
                            faders(l, &new, |p| fader(p, true, clash, walks, 0.0));
                            launch(l, &new, 0);
                            theory::remember(&theory::fingerprint(&new.cue.sess.spec));
                        }));
                        d.mix = Some(m);
                        d.now = Some(*deck);
                    }
                }
            }
            // the mix: faders and tempo
            if moved.elapsed() > Duration::from_millis(120) {
                moved = Instant::now();
                if let (Some(m), Some(n)) = (&d.mix, &d.now) {
                    let x = ((at - m.from) / m.beats).clamp(0.0, 1.0);
                    let (clash, walks) = (m.clash, m.walks);
                    let (out, new) = (m.out.clone(), n.clone());
                    let done = x >= 1.0;
                    tell.push(Box::new(move |l| {
                        faders(l, &out, |p| fader(p, false, clash, walks, x));
                        faders(l, &new, |p| fader(p, true, clash, walks, x));
                        if done {
                            hush(l, &out);
                            key_to(l, &new.cue.sess.spec);
                        }
                    }));
                    let bpm = if walks { m.bpm.0 + (m.bpm.1 - m.bpm.0) * x } else if x < 0.5 { m.bpm.0 } else { m.bpm.1 };
                    if (bpm - told).abs() > 0.02 {
                        told = bpm;
                        d.set_clock(at, bpm);
                        tell.push(Box::new(move |l| {
                            let _ = l.send("/live/song/set/tempo", &[Arg::Float(bpm)]);
                        }));
                    }
                    if done {
                        d.mix = None;
                    }
                }
            }
            d.now.as_ref().is_some_and(|n| n.done && at > n.start + n.beats() + 4.0)
        });
        if !tell.is_empty() {
            if let Ok(l) = Daw::connect_in(0) {
                tell.into_iter().for_each(|f| f(&l));
            }
        }
        match over {
            None => return,
            Some(true) => {
                if let Ok(l) = Daw::connect_in(0) {
                    let _ = l.send("/live/song/stop_playing", &[]);
                }
                leave(run);
                return;
            }
            Some(false) => {}
        }
    }
}

fn key_to(d: &Daw, s: &Spec) {
    let _ = d.send("/live/song/set/root_note", &[Arg::Int(s.root as i32)]);
    let _ = d.send("/live/song/set/scale_name", &[Arg::Str(if s.minor { "Minor".into() } else { "Major".into() })]);
}

/// The set is over: put the desk away.
fn leave(run: u64) {
    let mut g = DESK.lock().unwrap();
    if g.as_ref().is_some_and(|d| d.run == run) {
        *g = None;
        WINDOW.store(false, Ordering::Relaxed);
    }
}

// ---------- what the window shows ----------

/// A line of the queue, as the window shows it.
#[derive(Clone)]
pub struct Row {
    pub id: u32,
    pub title: String,
    pub detail: String,
    pub why: String,
    pub energy: i8,
    pub secs: f32,
    /// seconds until it comes in (None: not while this song is the last, or before the first)
    pub starts: Option<f32>,
    /// written into Live and waiting
    pub ready: bool,
    pub writing: bool,
}

#[derive(Clone, Default)]
pub struct View {
    pub title: String,
    pub detail: String,
    /// seconds left before the next song comes in
    pub left: f32,
    /// (section, where it starts, 0..1) and how far along the song is
    pub sections: Vec<(String, f32)>,
    pub at: f32,
    /// the song on its way out, and how far the mix has come
    pub mixing: Option<(String, f32)>,
    pub rows: Vec<Row>,
    pub total: f32,
    pub note: String,
    pub ending: bool,
}

pub fn view() -> Option<View> {
    with(|d| {
        let mut v = View { note: d.note.clone(), ending: d.ending, ..Default::default() };
        let detail = |s: &Spec| format!("{}  ·  {:.0} BPM", s.key_name(), s.bpm);
        if let Some(n) = &d.now {
            let s = &n.cue.sess.spec;
            let (pos, all) = ((d.at() - n.start).max(0.0), n.beats());
            v.title = n.cue.title();
            v.detail = detail(s);
            v.at = (pos / all).min(1.0);
            v.left = ((n.edge(if d.ending { n.steps.len() } else { n.outro() }) - pos) * 60.0 / d.bpm).max(0.0);
            v.sections = n.steps.iter().enumerate().map(|(i, x)| (x.kind.clone(), n.edge(i) / all)).collect();
        }
        v.mixing = d.mix.as_ref().map(|m| (m.out.cue.title(), ((d.at() - m.from) / m.beats).clamp(0.0, 1.0)));
        let mut starts = v.left;
        for (i, c) in d.queue.iter().enumerate() {
            v.rows.push(Row { id: c.id, title: c.title(), detail: detail(&c.sess.spec), why: c.why.clone(), energy: c.sess.spec.energy, secs: c.secs(), starts: (!d.ending && d.now.is_some()).then_some(starts), ready: i == 0 && matches!(d.next, Next::Ready(_)), writing: i == 0 && matches!(d.next, Next::Writing) });
            if !d.ending {
                starts += c.secs();
            }
        }
        v.total = starts;
        v
    })
}

/// "3:05"
pub fn clock(secs: f32) -> String {
    let s = secs.max(0.0).round() as u32;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// The desk in words, for the chat and the MCP tool.
pub fn report() -> String {
    let Some(v) = view() else { return "endless isn't on".into() };
    let mut out = vec![if v.title.is_empty() { "writing the first song".into() } else { format!("playing {} ({}), {} {}", v.title, v.detail, clock(v.left), if v.ending { "left, and it's the last" } else { "to the next" }) }];
    if let Some((from, x)) = &v.mixing {
        out.push(format!("mixing out of {from}: {:.0}%", x * 100.0));
    }
    for (i, r) in v.rows.iter().enumerate() {
        out.push(format!("  {}. {} · {} · {} long{}{}: {}", i + 1, r.title, r.detail, clock(r.secs), r.starts.map(|s| format!(", in {}", clock(s))).unwrap_or_default(), if r.ready { ", ready" } else if r.writing { ", being written" } else { "" }, r.why));
    }
    out.push(format!("{} of music ahead{}{}", clock(v.total), if v.note.is_empty() { "" } else { " · " }, v.note));
    out.join("\n")
}

// ---------- words ----------

/// What a line says about the endless mix, if anything.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    Start(String),
    Leave,
    Last,
    Skip,
    Hold,
    Show,
}

pub fn words(q: &str, on: bool) -> Option<Ask> {
    let l = q.trim().trim_end_matches(['.', '!']).to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| l.contains(x));
    let starts = |w: &[&str]| w.iter().any(|x| l.starts_with(x));
    if has(&["endless"]) {
        if starts(&["leave", "exit", "stop", "end ", "close", "quit"]) {
            return Some(Ask::Leave);
        }
        // "enter endless with some uk garage"
        let rest = l.split_once("endless").map(|x| x.1.trim_start_matches(" mode").trim_start_matches(" producer").trim_start_matches(" mode").trim()).unwrap_or("");
        let seed = ["with ", "from ", "starting with ", "starting from ", "of "].iter().find_map(|p| rest.strip_prefix(p)).map(str::trim);
        if starts(&["enter", "start", "go ", "open", "begin", "play", "endless"]) && (seed.is_some() || rest.is_empty()) {
            return Some(Ask::Start(seed.unwrap_or("").into()));
        }
    }
    if ["keep the party going", "start the party", "never stop playing"].contains(&l.as_str()) && !on {
        return Some(Ask::Start(String::new()));
    }
    if !on {
        return None;
    }
    match l.as_str() {
        "skip" | "next" | "next song" | "next one" | "skip this" | "mix now" | "mix it in" | "play the next one" => Some(Ask::Skip),
        "keep this going" | "keep this one going" | "keep it going" | "hold this" | "longer" => Some(Ask::Hold),
        "last song" | "last one" | "end the party" | "wrap it up" | "let it end" => Some(Ask::Last),
        "queue" | "show the queue" | "what's next" | "whats next" => Some(Ask::Show),
        _ => None,
    }
}

pub fn run(a: Ask) -> String {
    match a {
        Ask::Start(w) => start(&w),
        Ask::Leave => if stop() { "left endless".into() } else { "endless isn't on".into() },
        Ask::Last => last_song(true),
        Ask::Skip => skip(),
        Ask::Hold => hold(),
        Ask::Show => {
            WINDOW.store(true, Ordering::Relaxed);
            report()
        }
    }
}

#[cfg(test)]
#[path = "endless_tests.rs"]
mod tests;
