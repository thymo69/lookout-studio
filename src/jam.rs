//! Jam: Lookout plays along. It hears your tempo (onsets in three bands -> autocorrelation ->
//! a phase-locked beat clock) and plays a bass line that follows your chords, on MIDI channel 3.
//!
//! Timing lives on the audio side, never on the language model: the model may pick a style,
//! but every note is placed by the beat clock.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// MIDI channel for the bass (0-based: 2 = channel 3; live notes use 1, chords use 2).
pub const BASS_CHANNEL: u8 = 2;
/// Analysis hop in samples (~11 ms at 44.1-48 kHz).
const HOP: usize = 512;
/// Seconds of onset history used for tempo.
const HISTORY_S: f32 = 6.0;
const MIN_BPM: f32 = 60.0;
const MAX_BPM: f32 = 190.0;

pub static JAM_ON: AtomicBool = AtomicBool::new(false);
/// Output offset in ms: notes go out this much before the predicted beat, to cover the
/// input latency (we hear the beat late) plus the synth's output latency.
pub static OFFSET_MS: AtomicU32 = AtomicU32::new(35);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    /// root, root, fifth, octave
    #[default]
    Pulse,
    /// root on 1 and 3, held
    Half,
    /// root, fifth, octave, approach to the next root a semitone below
    Walk,
}

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Style::Pulse => "pulse",
            Style::Half => "half",
            Style::Walk => "walk",
        }
    }
    pub fn from_name(s: &str) -> Option<Style> {
        match s.trim().to_lowercase().as_str() {
            "pulse" => Some(Style::Pulse),
            "half" => Some(Style::Half),
            "walk" | "walking" => Some(Style::Walk),
            _ => None,
        }
    }
    /// (semitones above the root, beats to hold) for beat `b` of the bar (0..4).
    fn step(self, b: usize) -> Option<(i8, f32)> {
        match self {
            Style::Pulse => Some([(0, 0.8), (0, 0.8), (7, 0.8), (12, 0.6)][b % 4]),
            Style::Half => [(Some((0, 1.8))), None, Some((7, 1.8)), None][b % 4],
            Style::Walk => Some([(0, 0.9), (7, 0.9), (12, 0.9), (-1, 0.9)][b % 4]),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct JamView {
    pub on: bool,
    pub bpm: f32,
    /// 0..1, how sure the tempo is
    pub confidence: f32,
    pub playing: bool,
    /// beat of the bar, 0..3
    pub beat: usize,
    pub root: Option<String>,
    pub style: Style,
    pub last_beat: Option<Instant>,
}

pub fn view() -> &'static Mutex<JamView> {
    static V: OnceLock<Mutex<JamView>> = OnceLock::new();
    V.get_or_init(|| Mutex::new(JamView::default()))
}

pub fn set_on(on: bool) {
    JAM_ON.store(on, Ordering::Relaxed);
    view().lock().unwrap().on = on;
}

pub fn set_style(s: Style) {
    view().lock().unwrap().style = s;
}

/// Handle a typed "/jam ..." line: "/jam" toggles, "/jam on|off", "/jam walk|pulse|half",
/// "/jam offset 40". Returns what to show.
pub fn command(args: &str) -> String {
    let a = args.trim().to_lowercase();
    if a.is_empty() {
        set_on(!JAM_ON.load(Ordering::Relaxed));
    } else if a == "on" || a == "off" {
        set_on(a == "on");
    } else if let Some(ms) = a.strip_prefix("offset").and_then(|x| x.trim().parse::<u32>().ok()) {
        OFFSET_MS.store(ms.min(300), Ordering::Relaxed);
    } else if let Some(s) = Style::from_name(&a) {
        set_style(s);
        set_on(true);
    } else {
        return "jam: on | off | pulse | half | walk | offset <ms>".into();
    }
    status()
}

/// One line about the jam, for captions and tools.
pub fn status() -> String {
    let v = view().lock().unwrap().clone();
    if !JAM_ON.load(Ordering::Relaxed) {
        return "jam off".into();
    }
    let tempo = if v.bpm > 0.0 { format!("{:.0} bpm", v.bpm) } else { "listening for the beat".into() };
    format!("jam on · {} · {} · offset {} ms{}", v.style.name(), tempo, OFFSET_MS.load(Ordering::Relaxed), if v.playing { " · playing" } else { "" })
}

// ---------------------------------------------------------------- onsets

/// One-pole low-pass.
#[derive(Default, Clone, Copy)]
struct Lp {
    y: f32,
    a: f32,
}
impl Lp {
    fn new(hz: f32, sr: f32) -> Self {
        Lp { y: 0.0, a: 1.0 - (-2.0 * std::f32::consts::PI * hz / sr).exp() }
    }
    fn run(&mut self, x: f32) -> f32 {
        self.y += self.a * (x - self.y);
        self.y
    }
}

/// Turns audio into an onset-strength envelope, one value per hop, in three bands.
pub struct Onsets {
    sr: f32,
    lo: [Lp; 2],
    mid: [Lp; 2],
    acc: [f32; 3],
    n: usize,
    prev: [f32; 3],
}

/// One hop's onset strength: low band (bass, kick) and the rest (your playing above the bass).
#[derive(Debug, Clone, Copy, Default)]
pub struct Flux {
    pub low: f32,
    pub upper: f32,
}

impl Flux {
    pub fn all(self) -> f32 {
        self.low + self.upper
    }
}

impl Onsets {
    pub fn new(sr: f32) -> Self {
        Onsets { sr, lo: [Lp::new(180.0, sr); 2], mid: [Lp::new(2000.0, sr); 2], acc: [0.0; 3], n: 0, prev: [0.0; 3] }
    }
    pub fn rate(&self) -> f32 {
        self.sr / HOP as f32
    }
    /// Push samples; calls `out` once per finished hop.
    pub fn push(&mut self, mono: &[f32], mut out: impl FnMut(Flux)) {
        for &x in mono {
            let l0 = self.lo[0].run(x);
            let l = self.lo[1].run(l0);
            let m0 = self.mid[0].run(x);
            let m2 = self.mid[1].run(m0);
            let bands = [l, m2 - l, x - m2];
            for (a, b) in self.acc.iter_mut().zip(bands) {
                *a += b * b;
            }
            self.n += 1;
            if self.n == HOP {
                // log energy rise per band, half-wave rectified
                let mut f = [0.0f32; 3];
                for i in 0..3 {
                    let e = (self.acc[i] / HOP as f32 + 1e-9).ln();
                    f[i] = (e - self.prev[i]).max(0.0);
                    self.prev[i] = e;
                    self.acc[i] = 0.0;
                }
                self.n = 0;
                out(Flux { low: f[0], upper: f[1] + f[2] });
            }
        }
    }
}

// ---------------------------------------------------------------- tempo

/// Tempo and phase from an onset envelope sampled at `rate` per second.
/// Returns (bpm, confidence 0..1, frames since the most recent beat).
pub fn tempo(env: &[f32], rate: f32) -> Option<(f32, f32, f32)> {
    let n = env.len();
    if n < (rate * 3.0) as usize {
        return None;
    }
    let mean = env.iter().sum::<f32>() / n as f32;
    let x: Vec<f32> = env.iter().map(|v| v - mean).collect();
    let energy: f32 = x.iter().map(|v| v * v).sum::<f32>() + 1e-9;
    let lag_min = (rate * 60.0 / MAX_BPM).floor() as usize;
    let lag_max = ((rate * 60.0 / MIN_BPM).ceil() as usize).min(n / 2);
    if lag_max <= lag_min + 2 {
        return None;
    }
    let ac = |lag: usize| -> f32 { (0..n - lag).map(|i| x[i] * x[i + lag]).sum::<f32>() / energy };
    let acs: Vec<f32> = (0..=lag_max + 1).map(|l| if l >= lag_min.saturating_sub(1) { ac(l) } else { 0.0 }).collect();
    // prefer tempos people actually play (log-gaussian around 115 BPM), and reward a lag whose
    // double also correlates (the real beat, not an off-beat accident)
    let mut best = (0usize, f32::MIN);
    for lag in lag_min..=lag_max {
        let bpm = rate * 60.0 / lag as f32;
        let prior = (-0.5 * ((bpm / 115.0).log2() / 0.85).powi(2)).exp();
        let double = if 2 * lag <= lag_max + 1 { acs.get(2 * lag).copied().unwrap_or(0.0).max(0.0) } else { 0.0 };
        let score = (acs[lag] + 0.5 * double) * (0.35 + 0.65 * prior);
        if score > best.1 {
            best = (lag, score);
        }
    }
    let lag = best.0;
    if acs[lag] <= 0.05 {
        return None;
    }
    // sub-frame peak
    let (a, b, c) = (acs[lag - 1], acs[lag], acs[lag + 1]);
    let d = a - 2.0 * b + c;
    let shift = if d.abs() > 1e-6 { (0.5 * (a - c) / d).clamp(-0.5, 0.5) } else { 0.0 };
    let period = lag as f32 + shift;
    let bpm = rate * 60.0 / period;
    let confidence = (acs[lag] * 1.6).clamp(0.0, 1.0);
    let (phase, _) = best_phase(env, period);
    // metre check: if every other beat is clearly stronger, those are the real beats and the
    // others were off-beats (hi-hats on the eighths and the like): halve the tempo
    let half_bpm = rate * 60.0 / (2.0 * period);
    if half_bpm >= MIN_BPM {
        let (p2, on) = best_phase(env, 2.0 * period);
        let off = phase_score(env, 2.0 * period, (p2 + period) % (2.0 * period));
        if on > 1.45 * off.max(1e-6) {
            return Some((half_bpm, confidence, p2));
        }
    }
    Some((bpm, confidence, phase))
}

/// How well beats every `period` frames, the newest `back` frames ago, line up with the onsets
/// (newer beats count more).
fn phase_score(env: &[f32], period: f32, back: f32) -> f32 {
    let n = env.len();
    let mut s = 0.0;
    let mut k = 0;
    loop {
        let i = n as f32 - 1.0 - (back + k as f32 * period);
        if i < 0.0 {
            break;
        }
        let i = i.round() as usize;
        // small window: an onset a frame early or late still counts
        let v = env[i] + 0.5 * (env.get(i + 1).copied().unwrap_or(0.0) + if i > 0 { env[i - 1] } else { 0.0 });
        s += v * 0.85f32.powi(k);
        k += 1;
    }
    s
}

/// The best phase (frames back from now) for a beat every `period` frames, and its score.
fn best_phase(env: &[f32], period: f32) -> (f32, f32) {
    let steps = (period.ceil() as usize).max(1);
    let mut best = (0.0f32, f32::MIN);
    for p in 0..steps {
        let sc = phase_score(env, period, p as f32);
        if sc > best.1 {
            best = (p as f32, sc);
        }
    }
    best
}

// ---------------------------------------------------------------- the clock and the player

struct Clock {
    /// time of a beat (any beat) and the period
    anchor: Option<Instant>,
    period: f32,
    /// last time something other than our bass was heard
    heard: Instant,
}

fn clock() -> &'static Mutex<Clock> {
    static C: OnceLock<Mutex<Clock>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Clock { anchor: None, period: 0.5, heard: Instant::now() }))
}

struct Ear {
    onsets: Onsets,
    env: VecDeque<f32>,
    upper: VecDeque<f32>,
    since: usize,
}

fn ear() -> &'static Mutex<Option<Ear>> {
    static E: OnceLock<Mutex<Option<Ear>>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(None))
}

/// Feed mono samples from the live lane (any rate). Cheap: a few filters per sample, and a tempo
/// estimate twice a second.
pub fn feed(mono: &[f32], sr: f32) {
    let mut g = ear().lock().unwrap();
    let e = g.get_or_insert_with(|| Ear { onsets: Onsets::new(sr), env: VecDeque::new(), upper: VecDeque::new(), since: 0 });
    let rate = e.onsets.rate();
    let keep = (rate * HISTORY_S) as usize;
    let mut fluxes = Vec::new();
    e.onsets.push(mono, |f| fluxes.push(f));
    for f in fluxes {
        e.env.push_back(f.all());
        e.upper.push_back(f.upper);
        if e.env.len() > keep {
            e.env.pop_front();
            e.upper.pop_front();
        }
        e.since += 1;
    }
    // someone (not just our bass) is playing: a clear rise above the bass band
    let recent = e.upper.iter().rev().take((rate * 0.5) as usize).cloned().fold(0.0f32, f32::max);
    if recent > 0.6 {
        clock().lock().unwrap().heard = Instant::now();
    }
    if e.since < (rate * 0.5) as usize {
        return;
    }
    e.since = 0;
    let env: Vec<f32> = e.env.iter().copied().collect();
    let Some((bpm, conf, back)) = tempo(&env, rate) else { return };
    let now = Instant::now();
    let period = 60.0 / bpm;
    // the beat we just saw, in wall time (we hear it a hop late)
    let seen = now - Duration::from_secs_f32(((back + 0.5) / rate).max(0.0));
    let mut c = clock().lock().unwrap();
    match c.anchor {
        Some(a) if (c.period - period).abs() / c.period < 0.08 => {
            // same tempo: nudge phase and period toward what we heard (a gentle phase lock)
            let since = seen.saturating_duration_since(a).as_secs_f32() - a.saturating_duration_since(seen).as_secs_f32();
            let k = (since / c.period).round();
            let err = since - k * c.period;
            let anchor_secs = err * 0.3;
            c.anchor = Some(if anchor_secs >= 0.0 { a + Duration::from_secs_f32(anchor_secs) } else { a - Duration::from_secs_f32(-anchor_secs) });
            c.period += (period - c.period) * 0.25;
        }
        _ if conf > 0.25 => {
            c.anchor = Some(seen);
            c.period = period;
        }
        _ => {}
    }
    let mut v = view().lock().unwrap();
    v.bpm = 60.0 / c.period;
    v.confidence = conf;
}

/// Root pitch class of a chord name like "C#m7" or "Am/G" (the slash bass is ignored).
pub fn root_of(chord: &str) -> Option<u8> {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let c = chord.trim();
    let two: String = c.chars().take(2).collect();
    if let Some(i) = NAMES.iter().position(|n| *n == two) {
        return Some(i as u8);
    }
    let one: String = c.chars().take(1).collect();
    let i = NAMES.iter().position(|n| *n == one)? as u8;
    // flats: "Bb" etc.
    if c[one.len()..].starts_with('b') && !c[one.len()..].starts_with("b5") {
        return Some((i + 11) % 12);
    }
    Some(i)
}

/// What the player has learned about the song's form: where bars start (chord changes vote for
/// it) and which chord each bar had, so a repeating progression can be played on time, before the
/// chord model (which hears a change about a beat late) has caught up.
#[derive(Default)]
pub struct Form {
    votes: [f32; 4],
    phase: i64,
    bars: std::collections::BTreeMap<i64, String>,
}

impl Form {
    /// A chord change began on grid beat `k`.
    pub fn change(&mut self, k: i64) {
        self.votes.iter_mut().for_each(|v| *v *= 0.85);
        self.votes[k.rem_euclid(4) as usize] += 1.0;
        let best = (0..4).max_by(|a, b| self.votes[*a].total_cmp(&self.votes[*b])).unwrap_or(0) as i64;
        if best != self.phase {
            // the bar lines moved: what we remembered per bar no longer lines up
            self.phase = best;
            self.bars.clear();
        }
    }
    pub fn beat_in_bar(&self, k: i64) -> usize {
        (k - self.phase).rem_euclid(4) as usize
    }
    pub fn bar_of(&self, k: i64) -> i64 {
        (k - self.phase).div_euclid(4)
    }
    /// The chord heard in bar `bar`, kept as a plain triad ("Am/C", "Am7" -> "Am") so the same
    /// chord heard with a different voicing or reverb tail still counts as the same bar.
    pub fn remember(&mut self, bar: i64, chord: &str) {
        self.bars.insert(bar, triad(chord));
        while self.bars.len() > 32 {
            let first = *self.bars.keys().next().unwrap();
            self.bars.remove(&first);
        }
    }
    /// The loop that ends with bar `last` (8, 4, 2 or 1 bars, heard twice in a row), in order;
    /// otherwise the last few bars heard, with `false`.
    pub fn heard_loop(&self, last: i64) -> Option<(Vec<String>, bool)> {
        for l in [8i64, 4, 2, 1] {
            let same = (0..l).all(|i| match (self.bars.get(&(last - i)), self.bars.get(&(last - i - l))) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            });
            if same {
                return Some(((0..l).rev().filter_map(|i| self.bars.get(&(last - i)).cloned()).collect(), true));
            }
        }
        let recent: Vec<String> = (0..4).rev().filter_map(|i| self.bars.get(&(last - i)).cloned()).collect();
        if recent.is_empty() { None } else { Some((recent, false)) }
    }
    /// If the last bars repeat (a loop of 8, 4, 2 or 1 bars, longest first), the chord bar `bar`
    /// should have.
    pub fn predict(&self, bar: i64) -> Option<String> {
        for l in [8i64, 4, 2, 1] {
            let same = (1..=l).all(|i| match (self.bars.get(&(bar - i)), self.bars.get(&(bar - i - l))) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            });
            if same {
                return self.bars.get(&(bar - l)).cloned();
            }
        }
        None
    }
}

/// Start the player: a thread that waits for each beat and plays the bass on MIDI channel 3.
pub fn start() {
    std::thread::spawn(|| {
        let mut sounding: Option<(u8, Instant)> = None;
        let mut beat_no: i64 = -1;
        let mut form = Form::default();
        let mut heard_chord: Option<String> = None;
        // the bar in which the last chord change was noticed
        let mut change_bar = i64::MIN;
        loop {
            std::thread::sleep(Duration::from_millis(2));
            let now = Instant::now();
            // a note's time is up
            if let Some((n, until)) = sounding {
                if now >= until {
                    send(&[0x80 | BASS_CHANNEL, n, 0]);
                    sounding = None;
                }
            }
            let on = JAM_ON.load(Ordering::Relaxed);
            let (anchor, period, heard) = {
                let c = clock().lock().unwrap();
                (c.anchor, c.period, c.heard)
            };
            let quiet = now.saturating_duration_since(heard).as_secs_f32() > period * 8.0;
            // the form is tracked whenever music is heard; notes only go out when the jam is on
            if !on {
                if let Some((n, _)) = sounding.take() {
                    send(&[0x80 | BASS_CHANNEL, n, 0]);
                }
            }
            let Some(anchor) = anchor.filter(|_| !quiet) else {
                if let Some((n, _)) = sounding.take() {
                    send(&[0x80 | BASS_CHANNEL, n, 0]);
                }
                let mut v = view().lock().unwrap();
                v.playing = false;
                beat_no = -1;
                continue;
            };
            // a chord change: note when it was noticed, on the grid. The model hears changes a little
            // late, so it began on the beat at or before now.
            let chord_now = crate::chords::view().lock().unwrap().chord.clone();
            if chord_now.is_some() && chord_now != heard_chord {
                heard_chord = chord_now.clone();
                let raw = now.saturating_duration_since(anchor).as_secs_f32() - anchor.saturating_duration_since(now).as_secs_f32();
                let kc = ((raw - 0.03) / period).floor() as i64;
                form.change(kc);
                change_bar = form.bar_of(kc);
            }
            // which beat is next, played early by the offset
            let offset = OFFSET_MS.load(Ordering::Relaxed) as f32 / 1000.0;
            let t = now.saturating_duration_since(anchor).as_secs_f32() - anchor.saturating_duration_since(now).as_secs_f32() + offset;
            let k = (t / period).floor() as i64;
            if k <= beat_no {
                continue;
            }
            let fresh = beat_no < 0;
            beat_no = k;
            if fresh {
                continue; // start cleanly on the next beat, not in the middle of one
            }
            let beat_in_bar = form.beat_in_bar(k);
            let bar = form.bar_of(k);
            let heard = heard_chord.clone();
            // remember each bar's chord once it has settled
            if beat_in_bar == 3 {
                if let Some(h) = &heard {
                    form.remember(bar, h);
                    if let Some((chords, looped)) = form.heard_loop(bar) {
                        *heard_song().lock().unwrap() = Some(Heard { bpm: 60.0 / period, chords, looped, at: now });
                    }
                }
            }
            // on the one, and until the model has heard this bar's change, trust the song's form
            let predicted = form.predict(bar);
            let chord = if predicted.is_some() && change_bar < bar { predicted } else { heard.clone() };
            let key_root = crate::live::view().lock().unwrap().key.as_deref().and_then(root_of);
            let root = chord.as_deref().and_then(root_of).or(key_root);
            let style = view().lock().unwrap().style;
            {
                let mut v = view().lock().unwrap();
                v.playing = on && root.is_some();
                v.beat = beat_in_bar;
                v.root = chord.clone();
                v.last_beat = Some(now);
            }
            if !on {
                continue;
            }
            let (Some(root), Some((step, hold))) = (root, style.step(beat_in_bar)) else { continue };
            // bass register: root between E1 (28) and D#2 (39)
            let base = 28 + (root as i32 + 12 - 4) % 12;
            let note = (base + step as i32).clamp(24, 60) as u8;
            if let Some((n, _)) = sounding.take() {
                send(&[0x80 | BASS_CHANNEL, n, 0]);
            }
            let vel = if beat_in_bar == 0 { 104 } else { 88 };
            send(&[0x90 | BASS_CHANNEL, note, vel]);
            {
                let mut p = played().lock().unwrap();
                p.push_back(Played { at: now, note, beat: beat_in_bar, chord: chord.clone() });
                if p.len() > 256 {
                    p.pop_front();
                }
            }
            sounding = Some((note, now + Duration::from_secs_f32(period * hold)));
        }
    });
}

/// A chord name reduced to root + major/minor: "Am7/G" -> "Am", "Fmaj7" -> "F", "Bdim" -> "Bdim".
pub fn triad(chord: &str) -> String {
    let c = chord.split('/').next().unwrap_or(chord).trim();
    let root_len = c.char_indices().nth(1).map(|(i, ch)| if ch == '#' || ch == 'b' { i + 1 } else { i }).unwrap_or(c.len());
    let (root, q) = c.split_at(root_len.min(c.len()));
    let q = if q.starts_with("dim") || q.starts_with("m7b5") { "dim" } else if q.starts_with('m') && !q.starts_with("maj") { "m" } else { "" };
    format!("{root}{q}")
}

/// What the jam has heard of the song: tempo and the chord loop, one chord per bar.
#[derive(Debug, Clone)]
pub struct Heard {
    pub bpm: f32,
    pub chords: Vec<String>,
    /// true when those bars were heard twice in a row (a real loop)
    pub looped: bool,
    pub at: Instant,
}

pub fn heard_song() -> &'static Mutex<Option<Heard>> {
    static H: OnceLock<Mutex<Option<Heard>>> = OnceLock::new();
    H.get_or_init(|| Mutex::new(None))
}

/// One bass note: when, which, the beat of the bar it thought it was, and the chord it heard.
#[derive(Debug, Clone)]
pub struct Played {
    pub at: Instant,
    pub note: u8,
    pub beat: usize,
    pub chord: Option<String>,
}

/// Every bass note played, newest last; kept short. For checks and the self-test.
pub fn played() -> &'static Mutex<VecDeque<Played>> {
    static P: OnceLock<Mutex<VecDeque<Played>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// End-to-end check in real time: a groove (C Am F G at 100 BPM, comping on every beat, hi-hats on
/// the eighths) goes through the real ears, the real chord model and the real player; every bass
/// note is scored against the true beats and chords.
pub fn self_test() -> String {
    let sr = 48000.0f32;
    let bpm = 100.0f32;
    let period = 60.0 / bpm;
    let bars = 20;
    let prog: [(&str, u8, [u8; 3]); 4] = [("C", 0, [60, 64, 67]), ("Am", 9, [57, 60, 64]), ("F", 5, [53, 57, 60]), ("G", 7, [55, 59, 62])];
    let hz = |m: u8| 440.0 * 2f32.powf((m as f32 - 69.0) / 12.0);
    let n = (bars as f32 * 4.0 * period * sr) as usize;
    let mut audio = vec![0.0f32; n];
    let add_tone = |audio: &mut Vec<f32>, at: usize, f: f32, amp: f32, dur: f32, decay: f32| {
        for i in 0..(dur * sr) as usize {
            if at + i >= audio.len() {
                break;
            }
            let t = i as f32 / sr;
            let env = (-t * decay).exp() * (t * 400.0).min(1.0);
            let mut v = 0.0;
            for h in 1..=6 {
                v += (2.0 * std::f32::consts::PI * f * h as f32 * t).sin() / h as f32;
            }
            audio[at + i] += amp * env * v;
        }
    };
    for b in 0..bars * 4 {
        let at = (b as f32 * period * sr) as usize;
        let (_, root, tones) = prog[(b / 4) % 4];
        for m in tones {
            add_tone(&mut audio, at, hz(m), if b % 4 == 0 { 0.10 } else { 0.07 }, period * 0.95, 3.0);
        }
        if b % 4 == 0 {
            add_tone(&mut audio, at, hz(36 + root), 0.12, period * 3.8, 0.8);
        }
        // hi-hats on the eighths
        for half in 0..2 {
            let hat = at + (half as f32 * period * 0.5 * sr) as usize;
            for i in 0..(0.03 * sr) as usize {
                if hat + i < audio.len() {
                    let t = i as f32 / sr;
                    let noise = ((i as u32).wrapping_mul(2654435761) >> 16) as f32 / 32768.0 - 1.0;
                    audio[hat + i] += 0.05 * (-t * 120.0).exp() * noise;
                }
            }
        }
    }
    let peak = audio.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    audio.iter_mut().for_each(|v| *v *= 0.8 / peak);

    // fresh state, then play it in real time, 10 ms at a time
    *ear().lock().unwrap() = None;
    *clock().lock().unwrap() = Clock { anchor: None, period: 0.5, heard: Instant::now() };
    played().lock().unwrap().clear();
    let was_on = JAM_ON.load(Ordering::Relaxed);
    let was_offset = OFFSET_MS.load(Ordering::Relaxed);
    set_on(true);
    set_style(Style::Pulse);
    // nothing between the "audio" and us here but the 10 ms chunks
    OFFSET_MS.store(5, Ordering::Relaxed);
    crate::chords::start(Duration::from_millis(150));
    start();
    let chunk = 480;
    let t0 = Instant::now();
    for (i, c) in audio.chunks(chunk).enumerate() {
        let due = t0 + Duration::from_secs_f32((i + 1) as f32 * chunk as f32 / sr);
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        crate::chords::feed(c, sr);
        feed(c, sr);
    }
    std::thread::sleep(Duration::from_millis(100));
    let notes: Vec<Played> = played().lock().unwrap().iter().cloned().collect();
    let mut trace = String::new();
    set_on(was_on);
    OFFSET_MS.store(was_offset, Ordering::Relaxed);

    // score: skip the first 4 bars (listening in), then every beat should get one right note
    let settle = 16;
    let mut errs = Vec::new();
    let mut right = 0;
    let mut root_right = 0;
    let mut on_one = 0;
    let mut scored = 0;
    let mut late_right = 0;
    for p in &notes {
        let (at, note) = (&p.at, &p.note);
        let t = at.saturating_duration_since(t0).as_secs_f32();
        let k = (t / period).round() as i64;
        if k < settle || k >= (bars * 4) as i64 {
            continue;
        }
        scored += 1;
        trace.push_str(&format!("    bar {} beat {}: thought beat {}, heard {:?}, played {}\n", k / 4 + 1, k % 4 + 1, p.beat + 1, p.chord, crate::live::note_name(*note)));
        errs.push((t - k as f32 * period) * 1000.0);
        let (_, root, _) = prog[(k as usize / 4) % 4];
        let beat = k as usize % 4;
        let want = (root as i32 + Style::Pulse.step(beat).map(|s| s.0 as i32).unwrap_or(0)).rem_euclid(12);
        if (*note as i32) % 12 == want {
            right += 1;
        }
        if (*note as i32 - root as i32).rem_euclid(12) % 12 == 0 || (*note as i32 - root as i32).rem_euclid(12) == 7 {
            root_right += 1;
        }
        if beat == 0 && (*note as i32) % 12 == root as i32 {
            on_one += 1;
        }
        if k >= (bars * 4) as i64 - 32 && (*note as i32) % 12 == want {
            late_right += 1;
        }
    }
    let beats = (bars * 4) as usize - settle as usize;
    if errs.is_empty() {
        return format!("jam self-test: no bass notes after the first 4 bars (tempo heard: {:.1} BPM)\n", view().lock().unwrap().bpm);
    }
    let mean = errs.iter().sum::<f32>() / errs.len() as f32;
    let sd = (errs.iter().map(|e| (e - mean).powi(2)).sum::<f32>() / errs.len() as f32).sqrt();
    let worst = errs.iter().fold(0.0f32, |m, e| m.max(e.abs()));
    format!(
        "jam self-test (C Am F G x5, {bpm} BPM, real time, real chord model)\n  tempo heard: {:.1} BPM\n  beats played: {scored}/{beats}\n  timing vs the true beat: mean {mean:+.1} ms, spread {sd:.1} ms, worst {worst:.1} ms\n  right note for the pattern: {right}/{scored}\n  chord tone (root or fifth): {root_right}/{scored}\n  root on beat one: {on_one}/{}\n  last 8 bars (song learned): right note {late_right}/32\n{}",
        view().lock().unwrap().bpm,
        beats / 4,
        if std::env::var_os("LOOKOUT_JAM_TRACE").is_some() { trace } else { String::new() }
    )
}

fn send(msg: &[u8]) {
    if let Some(c) = crate::live::MIDI.lock().unwrap().as_mut() {
        let _ = c.send(msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic groove: a plucked tone on every beat (louder on 1), at `bpm`.
    fn groove(bpm: f32, secs: f32, sr: f32) -> Vec<f32> {
        let n = (secs * sr) as usize;
        let period = 60.0 / bpm;
        let mut out = vec![0.0f32; n];
        let mut b = 0;
        loop {
            let start = (b as f32 * period * sr) as usize;
            if start >= n {
                break;
            }
            let amp = if b % 4 == 0 { 0.8 } else { 0.5 };
            for i in 0..(0.25 * sr) as usize {
                if start + i >= n {
                    break;
                }
                let t = i as f32 / sr;
                out[start + i] += amp * (-t * 18.0).exp() * ((2.0 * std::f32::consts::PI * 440.0 * t).sin() + 0.5 * (2.0 * std::f32::consts::PI * 110.0 * t).sin());
            }
            b += 1;
        }
        out
    }

    fn estimate(bpm: f32) -> (f32, f32) {
        let sr = 48000.0;
        let audio = groove(bpm, 8.0, sr);
        let mut o = Onsets::new(sr);
        let mut env = Vec::new();
        o.push(&audio, |f| env.push(f.all()));
        let keep = (o.rate() * HISTORY_S) as usize;
        let env = &env[env.len().saturating_sub(keep)..];
        let (b, c, _) = tempo(env, o.rate()).expect("a tempo");
        (b, c)
    }

    #[test]
    fn hears_common_tempos() {
        for bpm in [80.0, 96.0, 120.0, 140.0, 172.0] {
            let (b, c) = estimate(bpm);
            assert!((b - bpm).abs() < bpm * 0.03, "{bpm} BPM heard as {b:.1} (conf {c:.2})");
        }
    }

    /// The groove plus quieter hi-hat ticks on every eighth note.
    fn groove_with_eighths(bpm: f32, secs: f32, sr: f32) -> Vec<f32> {
        let mut out = groove(bpm, secs, sr);
        let half = 30.0 / bpm;
        let mut k = 0;
        loop {
            let start = ((k as f32 + 0.5) * 2.0 * half * sr) as usize;
            if start >= out.len() {
                break;
            }
            for i in 0..(0.04 * sr) as usize {
                if start + i >= out.len() {
                    break;
                }
                let t = i as f32 / sr;
                // noisy tick: a fast decaying high partial
                out[start + i] += 0.25 * (-t * 90.0).exp() * (2.0 * std::f32::consts::PI * 7000.0 * t).sin();
            }
            k += 1;
        }
        out
    }

    #[test]
    fn eighth_note_hats_do_not_double_the_tempo() {
        let sr = 48000.0;
        for bpm in [85.0, 100.0, 120.0] {
            let audio = groove_with_eighths(bpm, 8.0, sr);
            let mut o = Onsets::new(sr);
            let mut env = Vec::new();
            o.push(&audio, |f| env.push(f.all()));
            let keep = (o.rate() * HISTORY_S) as usize;
            let (b, _, _) = tempo(&env[env.len() - keep..], o.rate()).unwrap();
            assert!((b - bpm).abs() < bpm * 0.03, "{bpm} BPM with eighth hats heard as {b:.1}");
        }
    }

    #[test]
    fn phase_points_at_the_last_beat() {
        let sr = 48000.0;
        let bpm = 120.0;
        // stop the audio a known time after a beat
        let after = 0.2;
        let audio = groove(bpm, 6.0 + after, sr);
        let mut o = Onsets::new(sr);
        let mut env = Vec::new();
        o.push(&audio, |f| env.push(f.all()));
        let (_, _, back) = tempo(&env, o.rate()).unwrap();
        let back_s = back / o.rate();
        assert!((back_s - after).abs() < 0.04, "last beat {back_s:.3}s back, expected {after}");
    }

    #[test]
    fn silence_has_no_tempo() {
        let env = vec![0.0f32; 600];
        assert!(tempo(&env, 93.75).is_none());
    }

    #[test]
    fn form_learns_bar_lines_and_predicts_a_loop() {
        let mut f = Form::default();
        let prog = ["C", "Am", "F", "G"];
        // changes noticed on beats 5, 9, 13... (bars start at beat 1 mod 4)
        for bar in 0..10i64 {
            let k = 1 + bar * 4;
            f.change(k);
            assert_eq!(f.beat_in_bar(k), 0);
            f.remember(f.bar_of(k), prog[bar as usize % 4]);
        }
        let next = f.bar_of(1 + 10 * 4);
        assert_eq!(f.predict(next).as_deref(), Some(prog[10 % 4]));
    }

    #[test]
    fn triads() {
        assert_eq!(triad("Am/C"), "Am");
        assert_eq!(triad("Fmaj7"), "F");
        assert_eq!(triad("C#m7"), "C#m");
        assert_eq!(triad("Bbmaj7"), "Bb");
        assert_eq!(triad("Bm7b5"), "Bdim");
        assert_eq!(triad("G"), "G");
    }

    #[test]
    fn form_reports_the_heard_loop() {
        let mut f = Form::default();
        for (bar, c) in ["C", "Am", "F", "G", "C", "Am", "F", "G"].iter().enumerate() {
            f.remember(bar as i64, c);
        }
        assert_eq!(f.heard_loop(7), Some((vec!["C".into(), "Am".into(), "F".into(), "G".into()], true)));
        let mut g = Form::default();
        g.remember(0, "C");
        g.remember(1, "F");
        assert_eq!(g.heard_loop(1), Some((vec!["C".into(), "F".into()], false)));
    }

    #[test]
    fn form_does_not_guess_without_a_loop() {
        let mut f = Form::default();
        for (i, c) in ["C", "D", "E", "F"].iter().enumerate() {
            f.change(i as i64 * 4);
            f.remember(i as i64, c);
        }
        assert_eq!(f.predict(4), None);
    }

    #[test]
    fn chord_roots() {
        assert_eq!(root_of("C"), Some(0));
        assert_eq!(root_of("C#m7"), Some(1));
        assert_eq!(root_of("Am/G"), Some(9));
        assert_eq!(root_of("Bb"), Some(10));
        assert_eq!(root_of("Bm7b5"), Some(11));
        assert_eq!(root_of("F#dim"), Some(6));
        assert_eq!(root_of("x"), None);
    }

    #[test]
    fn styles() {
        assert_eq!(Style::from_name("walking"), Some(Style::Walk));
        assert_eq!(Style::Half.step(1), None);
        assert_eq!(Style::Pulse.step(3), Some((12, 0.6)));
    }
}
