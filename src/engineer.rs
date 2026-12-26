//! The engineer: how a producer finishes a track rather than what notes are in it.
//!
//! *The desk*: every part gets a channel strip (Live's Channel EQ, and Utility on the bass and
//! chords) worked out from its job, the style, and who owns the low end: rumble cut where nothing
//! belongs down there, mud taken out of the chords, room left for the tune, the bass in mono, the
//! chords narrower in the verse and wide in the chorus. Engineer's words ("muddy", "boomy", "I
//! can't hear the lead") move the strip.
//!
//! *Touches*: the small things that keep a loop from sounding like one. A take rolls a few (a
//! beat's drop-out at the turn of the phrase, ghost notes, an echo written into the tune's gaps,
//! hats held back) and they're played into every section they suit.

use crate::osc::{Arg, Batch, Daw};
use crate::producer::{self, Note, Part, Session, Spec, Style};
use crate::theory::Rand;

pub const EQ: &str = "Channel EQ";
pub const WIDTH: &str = "Utility";

/// Devices the engineer (or the sidechain) looks after, not an effect with a sound of its own.
pub fn is_desk(dev: &str) -> bool {
    dev == producer::SIDECHAIN || dev.eq_ignore_ascii_case(EQ) || dev.eq_ignore_ascii_case(WIDTH)
}

/// One part's channel: decibels, hertz, and stereo width (1.0 = as it is).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strip {
    /// Channel EQ's fixed 80 Hz low cut
    pub cut: bool,
    pub low: f32,
    pub mid: f32,
    pub mid_hz: f32,
    pub high: f32,
    /// everything under 120 Hz in the middle
    pub mono: bool,
    pub width: f32,
}

impl Strip {
    /// As whole tenths, to tell one setting from another.
    pub fn knobs(&self) -> [i32; 4] {
        [self.low, self.mid, self.high, self.width].map(|x| (x * 10.0).round() as i32)
    }
}

/// Who has the bottom octave: the kick (four on the floor) or the bass (808s, dub, slow styles).
pub fn kick_owns_low(style: Style) -> bool {
    use Style::*;
    matches!(style, House | DarkTechno | Industrial | Ebm | Synthwave | Pop)
}

/// The strip a part starts with.
pub fn plan(style: Style, part: &str) -> Strip {
    use Style::*;
    let flat = Strip { cut: false, low: 0.0, mid: 0.0, mid_hz: 1500.0, high: 0.0, mono: false, width: 1.0 };
    let kick = kick_owns_low(style);
    let mut s = match part {
        // the box out of the kit
        "drums" => Strip { low: if kick { 1.5 } else { -1.0 }, mid: -2.0, mid_hz: 400.0, high: 1.0, ..flat },
        // the break leaves the bottom to the kick
        // all weight: nothing taken off it
        "kick" => Strip { low: 2.0, high: -2.0, mono: true, ..flat },
        "sample" => Strip { cut: true, low: -3.0, mid: -3.0, mid_hz: 350.0, high: 1.0, ..flat },
        "break" => Strip { cut: true, low: -3.0, mid: -2.5, mid_hz: 300.0, high: 1.0, ..flat },
        "bass" => Strip { low: if kick { -1.5 } else { 1.5 }, mid: -2.0, mid_hz: 300.0, mono: true, ..flat },
        "chords" => Strip { cut: true, low: -5.0, mid: -4.0, mid_hz: 300.0, width: 1.15, ..flat },
        // the tune a little forward, where the ear is keenest
        _ => Strip { cut: true, low: -4.0, mid: 1.5, mid_hz: 2500.0, ..flat },
    };
    if part == "sub" {
        return Strip { mono: true, high: -15.0, ..flat };
    }
    match (style, part) {
        // old tape and vinyl have no top
        (Lofi, _) => s.high -= 4.0,
        (WitchHouse | Darkwave, "chords" | "lead" | "drums") => s.high -= 2.0,
        // the growl is the point of these basses
        (Industrial | Ebm | DarkTechno, "bass") => (s.mid, s.mid_hz) = (2.0, 900.0),
        // an 808 needs its harmonics to be heard on a phone
        (Trap | HipHop, "bass") => (s.mid, s.mid_hz) = (1.5, 800.0),
        // a break up front, without its box
        (Jungle, "break") => (s.mid, s.mid_hz) = (-4.0, 220.0),
        // pads are the whole picture: leave their body
        (Ambient, "chords") => (s.low, s.mid, s.width) = (-1.5, -1.0, 1.35),
        (Synthwave, "chords") => s.width = 1.3,
        _ => {}
    }
    s
}

/// The strip with what has been asked for on top.
pub fn strip(sess: &Session, part: &str) -> Strip {
    let mut s = plan(sess.spec.style, part);
    // with a sub under it the bass sound leaves the bottom alone
    if part == "bass" && !sess.deck && producer::sub_under(&sess.spec, sess.sounds.get("bass").map(|x| x.as_str())) {
        s.low = -4.0;
    }
    // a heavy band's bass shakes the floor and growls
    if part == "bass" && crate::heavy::of(&sess.spec).is_some() {
        (s.low, s.mid, s.mid_hz) = (if sess.deck { 6.0 } else { 1.0 }, 4.0, 800.0);
    }
    // and its guitars are all fuzz: the thick part under it is the bass's
    if part == "chords" && crate::heavy::of(&sess.spec).is_some() {
        (s.low, s.mid, s.mid_hz, s.high) = (-6.0, -6.0, 220.0, 4.0);
    }
    if part == "lead" && crate::heavy::of(&sess.spec).is_some() {
        (s.mid, s.mid_hz, s.high) = (3.0, 1200.0, -4.0);
    }
    // a bass sample was mixed by whoever made it
    let own = sess.sounds.get("bass").or(sess.spec.roll.as_ref().and_then(|r| r.sounds.get("bass"))).is_some_and(|x| x.starts_with("mine:"));
    if part == "bass" && own {
        s = Strip { cut: false, low: 0.0, mid: 0.0, high: 0.0, ..s };
    }
    let d = sess.desk.get(part).copied().unwrap_or([0.0; 4]);
    s.low = (s.low + d[0]).clamp(-15.0, 9.0);
    s.mid = (s.mid + d[1]).clamp(-12.0, 9.0);
    s.high = (s.high + d[2]).clamp(-15.0, 9.0);
    s.width = (s.width + d[3]).clamp(0.0, 1.6);
    s
}

/// Asked to have no effects.
fn dry(sess: &Session, part: &str) -> bool {
    sess.nofx.contains(part) || sess.nofx.contains("*")
}

/// The parts that play somewhere in the open sketch or song.
fn parts(sess: &Session) -> Vec<&'static str> {
    let on = producer::sounding(sess);
    ALL.into_iter().filter(|p| on.iter().any(|x| x.2.contains(p)) || sess.muted.contains(*p)).collect()
}

fn wants_width(part: &str) -> bool {
    part == "bass" || part == "chords"
}

/// Gain staging: Live's sounds are up to 30 dB apart, so each comes to its part's level before the
/// fader. How loud a part's sound should be at the source, in dB.
pub fn level(style: Style, part: &str) -> f32 {
    match part {
        // jungle is its break: the bass and the sub stay under it
        "bass" if style == Style::Jungle => -13.0,
        "sub" if style == Style::Jungle => -17.5,
        "drums" | "kick" => -12.0,
        "bass" => -11.0,
        "sub" => -11.0,
        "chords" => -12.0,
        "sample" => -8.0,
        // the break is the drums in jungle, a texture behind them elsewhere
        "break" => match style {
            Style::Jungle => -12.0,
            Style::HipHop | Style::Lofi | Style::Trap => -18.0,
            _ => -20.0,
        },
        _ => -14.0,
    }
}

/// Bring a part to its level with the gain of its Channel EQ (12 dB either way).
pub fn stage(d: &Daw, style: Style, part: &str, track: usize, devs: &[String], db: f32) {
    if let Some(i) = devs.iter().position(|x| x.eq_ignore_ascii_case(EQ)).filter(|_| db > -80.0) {
        let _ = d.send("/live/device/set/parameter/value", &[Arg::Int(track as i32), Arg::Int(i as i32), Arg::Int(6), Arg::Float(gain_knob(level(style, part) - db))]);
    }
}

fn gain_knob(db: f32) -> f32 {
    (0.5 + db / 24.0).clamp(0.0, 1.0)
}

/// Channel EQ's knobs for a strip: (parameter, 0..1).
fn eq_knobs(s: &Strip) -> [(i32, f32); 5] {
    // low and high go ±15 dB, the middle ±12, its frequency 120 Hz to 7.5 kHz (logarithmic)
    let g = |db: f32, most: f32| (0.5 + db / most / 2.0).clamp(0.0, 1.0);
    [(1, s.cut as i32 as f32), (2, g(s.low, 15.0)), (3, g(s.mid, 12.0)), (4, ((s.mid_hz / 120.0).ln() / 62.5f32.ln()).clamp(0.0, 1.0)), (5, g(s.high, 15.0))]
}

/// Utility's width knob (0..2) is the square root of the width it shows: 1.0 = 100%, 2.0 = 400%.
fn width_knob(width: f32) -> f32 {
    width.max(0.0).sqrt()
}

/// Put a part's strip on its track. The knobs are only set on a device just added, or for a part
/// whose strip was asked to change (`Session::remix`), so a knob turned by hand stays turned.
/// Returns true if it added something.
pub fn desk_on(d: &Daw, sess: &Session, part: &str, track: usize, devs: &[String]) -> bool {
    let off = dry(sess, part);
    let at = |devs: &[String], n: &str| devs.iter().position(|x| x.eq_ignore_ascii_case(n));
    let mut wanted = vec![EQ];
    if wants_width(part) {
        wanted.push(WIDTH);
    }
    if off {
        let mut any = false;
        for (i, _) in devs.iter().enumerate().rev().filter(|(_, x)| x.eq_ignore_ascii_case(EQ) || x.eq_ignore_ascii_case(WIDTH)) {
            any |= d.send("/live/track/delete_device", &[Arg::Int(track as i32), Arg::Int(i as i32)]).is_ok();
        }
        return any;
    }
    let mut devs = devs.to_vec();
    let mut new = Vec::new();
    for w in wanted {
        if at(&devs, w).is_none() && producer::load_sound(d, track, "audio_effects", &[w]).is_ok() {
            new.push(w);
        }
    }
    if !new.is_empty() {
        devs = producer::devices(d, track);
    }
    let s = strip(sess, part);
    let mut b = Batch::default();
    let mut set = |dev: usize, k: i32, v: f32| b.tell("/live/device/set/parameter/value", vec![Arg::Int(track as i32), Arg::Int(dev as i32), Arg::Int(k), Arg::Float(v)]);
    let asked = sess.remix.contains(part);
    if let Some(i) = at(&devs, EQ).filter(|_| asked || new.contains(&EQ)) {
        for (k, v) in eq_knobs(&s) {
            set(i, k, v);
        }
    }
    if let Some(i) = at(&devs, WIDTH).filter(|_| asked || new.contains(&WIDTH)) {
        set(i, 4, width_knob(s.width));
        set(i, 6, s.mono as i32 as f32);
    }
    d.run(b);
    !new.is_empty()
}

/// The chords' width follows the song: narrow in the verse so the chorus opens up. The arguments
/// of a `/live/clip/automate`.
pub fn width_move(sess: &Session, part: &str, kind: &str, track: usize, slot: usize, beats: f32, devs: &[String]) -> Option<Vec<Arg>> {
    if part != "chords" {
        return None;
    }
    let k = match kind {
        "verse" => 0.75,
        "prechorus" => 0.85,
        "chorus" | "drop" | "solo" => 1.15,
        "breakdown" | "bridge" => 1.25,
        "intro" | "outro" => 1.0,
        _ => return None,
    };
    let dev = devs.iter().position(|x| x.eq_ignore_ascii_case(WIDTH))?;
    let w = width_knob((strip(sess, part).width * k).min(1.7)) / 2.0;
    Some(vec![Arg::Int(track as i32), Arg::Int(slot as i32), Arg::Int(dev as i32), Arg::Int(4), Arg::Float(0.0), Arg::Float(w), Arg::Float((beats - 0.25).max(0.25)), Arg::Float(w)])
}

/// The mix in words, for "explain the mix".
pub fn explain(sess: &Session) -> String {
    let st = sess.spec.style;
    let mut out = vec![if kick_owns_low(st) { "The kick owns the bottom; the bass is trimmed under it and speaks a little higher.".to_string() } else { "The bass owns the bottom; the kick is trimmed under it and reads by its knock.".to_string() }];
    let db = |x: f32| format!("{x:+.1} dB");
    for p in parts(sess).into_iter().filter(|p| !sess.muted.contains(*p)) {
        if dry(sess, p) {
            out.push(format!("{p}: left dry, no EQ, as you asked"));
            continue;
        }
        let s = strip(sess, p);
        let mut w = Vec::new();
        if s.cut {
            w.push("cut below 80 Hz".to_string());
        }
        if s.low != 0.0 {
            w.push(format!("lows {}", db(s.low)));
        }
        if s.mid != 0.0 {
            w.push(format!("{} at {:.0} Hz", db(s.mid), s.mid_hz));
        }
        if s.high != 0.0 {
            w.push(format!("top {}", db(s.high)));
        }
        if s.mono {
            w.push("mono down low".into());
        }
        if p == "chords" {
            w.push(format!("{:.0}% wide, narrower in the verses", s.width * 100.0));
        }
        out.push(format!("{p}: {}", w.join(", ")));
    }
    let t = touches(&sess.spec);
    if !t.is_empty() {
        out.push(format!("Touches: {}", t.iter().map(|t| t.says).collect::<Vec<_>>().join("; ")));
    }
    out.join("\n")
}

// ---- touches -------------------------------------------------------------------------------

pub struct Touch {
    pub name: &'static str,
    /// one from each family at a time when a take rolls: 0 the turn of the phrase, 1 the groove,
    /// 2 the tune, 3 the arrangement; in club music also 4 the drop, 5 the bass and the gate
    family: u8,
    pub says: &'static str,
    /// words that ask for it
    words: &'static [&'static str],
}

pub const TOUCHES: &[Touch] = &[
    Touch { name: "dropout", family: 0, says: "the kick and bass drop out for a beat at the turn of the phrase", words: &["drop out for a beat", "drums drop out", "drop the drums out", "kick drop out", "dropout", "drop outs", "dropouts"] },
    Touch { name: "stop", family: 0, says: "the band stops dead for a beat and the tune carries on", words: &["stop time", "tape stop", "band stops", "everything stops", "dead stop"] },
    Touch { name: "stutter", family: 0, says: "the chords stutter in 16ths at the turn of the phrase", words: &["stutter", "stutters", "glitch", "glitchy", "chop the chords", "chopped chords"] },
    Touch { name: "roll", family: 0, says: "a hat roll into the second half of the phrase", words: &["hat roll", "hat rolls", "hi hat rolls", "hihat rolls", "drum roll", "drum rolls"] },
    Touch { name: "ghosts", family: 1, says: "ghost notes on the snare", words: &["ghost note", "ghost notes", "ghost snares"] },
    Touch { name: "cross", family: 1, says: "a rim pattern in threes against the four", words: &["polyrhythm", "polyrhythms", "cross rhythm", "cross rhythms", "threes against", "3 against 4"] },
    Touch { name: "lifts", family: 1, says: "an open hat lifting every other bar", words: &["open hat", "open hats"] },
    Touch { name: "echo", family: 2, says: "an echo written into the gaps of the tune", words: &["delay throw", "delay throws", "echo the lead", "echo the melody", "echoes"] },
    Touch { name: "octave", family: 2, says: "the tune doubled an octave up at the peaks", words: &["double the lead", "double the melody", "octave up", "octave double", "layer the lead", "layer the melody"] },
    Touch { name: "third", family: 2, says: "a harmony a third above the tune, late in the peaks", words: &["harmony", "harmonize", "harmonise", "harmonies"] },
    Touch { name: "answer", family: 2, says: "the tune answers itself an octave down", words: &["call and response", "question and answer", "answer itself"] },
    Touch { name: "reveal", family: 3, says: "the hats held back for the first half of the quieter sections", words: &["hold the hats back", "hats come in later", "bring the hats in later"] },
    Touch { name: "late", family: 3, says: "the bass comes in two bars after the verse starts", words: &["bass comes in late", "late bass", "hold the bass back"] },
    Touch { name: "swell", family: 3, says: "the chords swell across every four bars", words: &["swell", "swells", "chords swell"] },
    Touch { name: "strip", family: 4, says: "the drop opens on drums and bass alone; everything else lands two bars later", words: &["strip the drop", "stripped drop", "strip it back in the drop", "drums and bass only", "bare drop"] },
    Touch { name: "fakeout", family: 4, says: "a fake drop: one hit, the band falls away for three beats, then it lands", words: &["fake drop", "fake out", "fakeout", "fake the drop", "false drop"] },
    Touch { name: "halftime", family: 4, says: "the drums fall to half time for two bars in the drop", words: &["half time", "halftime", "half time switch"] },
    Touch { name: "trade", family: 4, says: "bass and chords trade places in the drop: one talks while the other waits", words: &["trade bars", "trade places", "bass and chords trade", "trading bars"] },
    Touch { name: "gate", family: 5, says: "the held chords are gated in 16ths", words: &["gate the chords", "trance gate", "gated chords", "gate the pads", "gated pads", "gate the pad"] },
    Touch { name: "switch", family: 5, says: "the bass line flips its halves round every fourth bar of the drop", words: &["bass switch", "bass switch up", "switch up the bass", "switch up", "flip the bass", "flip the bassline"] },
    Touch { name: "dive", family: 5, says: "the bass jumps up an octave and dives back at the turn of the phrase", words: &["bass dive", "dive bomb", "bass dives", "bass slides down"] },
    Touch { name: "triplet", family: 5, says: "a triplet fill at the turn of the phrase", words: &["triplet fill", "triplet fills", "triplets"] },
];

/// Only a drop or a chorus shows these.
const PEAK_ONLY: &[&str] = &["octave", "third", "strip", "fakeout", "halftime", "trade", "switch"];

/// The touches this take has.
pub fn touches(spec: &Spec) -> Vec<&'static Touch> {
    let Some(r) = &spec.roll else { return Vec::new() };
    TOUCHES.iter().filter(|t| r.touches.iter().any(|n| n == t.name)).collect()
}

/// Which touches suit a style, family by family.
fn pool(style: Style, family: u8) -> &'static [&'static str] {
    use Style::*;
    match (family, style) {
        (0, Ambient) => &[],
        (0, WitchHouse | Darkwave) => &["dropout", "stop"],
        (0, Lofi) => &["dropout", "stop"],
        (0, HipHop | Trap) => &["dropout", "stop", "stutter", "roll"],
        (0, _) => &["dropout", "stutter", "roll", "stop"],
        (1, Ambient) => &[],
        (1, Lofi | HipHop | Jungle) => &["ghosts", "ghosts", "cross"],
        (1, House | DarkTechno) => &["cross", "lifts", "ghosts"],
        (1, _) => &["ghosts", "lifts", "cross"],
        (2, Ambient | WitchHouse) => &["echo"],
        (2, Lofi | HipHop) => &["echo", "answer"],
        // a hook stays bare
        (2, s) if crate::theory::dance(s) => &["answer"],
        (2, _) => &["echo", "octave", "third", "answer"],
        (4 | 5, House | DarkTechno | Ebm | Industrial | Jungle | Trap) => {
            // (trap and dubstep are in half time already)
            if family == 4 && style == Trap { &["strip", "fakeout", "trade"] } else if family == 4 { &["strip", "fakeout", "halftime", "trade"] } else { &["gate", "switch", "dive", "triplet"] }
        }
        (4 | 5, _) => &[],
        (_, Ambient) => &["swell"],
        _ => &["reveal", "late", "swell"],
    }
}

/// Roll a take's touches: up to one from each family, at least two where the style has them.
pub fn roll(spec: &Spec, words: &str) -> Vec<String> {
    let words = plain(words);
    if has(&words, &["no tricks", "played straight", "keep it simple", "no gimmicks"]) {
        return Vec::new();
    }
    let asked: Vec<&Touch> = TOUCHES.iter().filter(|t| has(&words, t.words)).collect();
    // a band keeps the club's tricks for when they're asked for
    if crate::heavy::of(spec).is_some() {
        return asked.iter().map(|a| a.name.to_string()).collect();
    }
    // its own dice, so everything else about the take stays as rolled
    let mut r = Rand(spec.seed ^ 0x656e_6769_6e65);
    loop {
        let mut got: Vec<String> = (0..4).filter_map(|f| Some(pool(spec.style, f)).filter(|p| !p.is_empty() && r.chance(70)).map(|p| r.pick(p).to_string())).collect();
        if got.len() >= 2 {
            got.extend((4..6).filter_map(|f| Some(pool(spec.style, f)).filter(|p| !p.is_empty() && r.chance(65)).map(|p| r.pick(p).to_string())));
            // what the words asked for takes its family's place
            got.retain(|g| !asked.iter().any(|a| TOUCHES.iter().any(|t| t.name == g && t.family == a.family)));
            got.extend(asked.iter().map(|a| a.name.to_string()));
            return got;
        }
    }
}

fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.02
}

/// Cut everything in `from..to`: notes starting there go, longer ones end at it.
fn hush(notes: &mut Vec<Note>, from: f32, to: f32, which: impl Fn(u8) -> bool) {
    notes.retain(|n| !(which(n.pitch) && n.start >= from - 0.02 && n.start < to - 0.02));
    for n in notes.iter_mut().filter(|n| which(n.pitch) && n.start < from && n.start + n.dur > from) {
        n.dur = from - n.start;
    }
}

/// Play a take's touches into a section's parts.
pub fn play(spec: &Spec, kind: &str, parts: &mut [Part]) {
    use producer::{HAT, KICK, OPEN_HAT, RIDE, RIM, SNARE};
    let names: Vec<&str> = touches(spec).iter().map(|t| t.name).collect();
    if names.is_empty() {
        return;
    }
    let beats = spec.bars as f32 * 4.0;
    let peak = ["chorus", "drop", "solo"].contains(&kind);
    let ends = ["intro", "outro"].contains(&kind);
    // the turn of the phrase: the last bar of the first four of every eight
    let turns: Vec<f32> = (0..).map(|i| i as f32 * 32.0 + 16.0).take_while(|t| *t <= beats).collect();
    let mut r = Rand(spec.seed ^ 0x746f_7563_68);
    for name in names {
        for p in parts.iter_mut().filter(|p| !p.notes.is_empty()) {
            let n = &mut p.notes;
            match (name, p.name) {
                ("dropout", "drums") if !ends => turns.iter().for_each(|t| hush(n, t - 1.0, *t, |x| x == KICK)),
                ("dropout", "bass" | "break") if !ends => turns.iter().for_each(|t| hush(n, t - 1.0, *t, |_| true)),
                ("stop", "drums" | "break" | "bass" | "chords") if !ends => turns.iter().for_each(|t| hush(n, t - 1.0, *t, |_| true)),
                ("stutter", "chords") if !ends => {
                    for t in &turns {
                        let from = t - 1.0;
                        let held: Vec<Note> = n.iter().filter(|x| x.start <= from + 0.1 && x.start + x.dur > from + 0.05).copied().collect();
                        if held.is_empty() {
                            continue;
                        }
                        hush(n, from, *t, |_| true);
                        for i in 0..4 {
                            n.extend(held.iter().map(|h| Note { start: from + i as f32 * 0.25, dur: 0.14, vel: (h.vel as f32 * (0.7 + 0.12 * i as f32)).min(127.0) as u8, ..*h }));
                        }
                    }
                }
                ("roll", "drums") if !ends && n.iter().any(|x| x.pitch == HAT) => {
                    for t in &turns {
                        hush(n, t - 1.0, *t, |x| x == HAT || x == OPEN_HAT);
                        n.extend((0..8).map(|i| Note { pitch: HAT, start: t - 1.0 + i as f32 * 0.125, dur: 0.1, vel: 46 + i * 8 }));
                    }
                }
                ("ghosts", "drums") => {
                    let hits: Vec<f32> = n.iter().filter(|x| x.pitch == SNARE && x.vel > 70).map(|x| x.start).collect();
                    for h in hits {
                        for off in [-0.25, 0.75] {
                            let at = h + off + crate::theory::late(spec, h + off);
                            if at > 0.0 && at < beats - 0.1 && r.chance(60) && !n.iter().any(|x| x.pitch == SNARE && (x.start - at).abs() < 0.12) {
                                n.push(Note { pitch: SNARE, start: at, dur: 0.1, vel: 24 + r.below(14) as u8 });
                            }
                        }
                    }
                }
                ("cross", "drums") if !ends => {
                    let mut t = 0.0;
                    while t < beats - 0.1 {
                        // starts over every four bars, so it comes home
                        if !n.iter().any(|x| x.pitch == RIM && same(x.start, t)) {
                            n.push(Note { pitch: RIM, start: t, dur: 0.1, vel: 40 + r.below(12) as u8 });
                        }
                        t += 0.75;
                        if (t % 16.0) < 0.75 - 0.01 {
                            t = (t / 16.0).floor() * 16.0;
                        }
                    }
                }
                ("lifts", "drums") if !ends && n.iter().any(|x| x.pitch == HAT) => {
                    let mut t = 7.5;
                    while t < beats {
                        hush(n, t, t + 0.5, |x| x == HAT || x == OPEN_HAT);
                        n.push(Note { pitch: OPEN_HAT, start: t, dur: 0.45, vel: 84 });
                        t += 8.0;
                    }
                }
                ("echo", "lead") => {
                    n.sort_by(|a, b| a.start.total_cmp(&b.start));
                    let was = n.clone();
                    for (i, x) in was.iter().enumerate() {
                        let next = was[i + 1..].iter().map(|y| y.start).find(|s| *s > x.start + 0.02).unwrap_or(beats);
                        if next - x.start < 1.9 {
                            continue;
                        }
                        n[i].dur = x.dur.min(0.7);
                        for (k, v) in [(1, 0.55), (2, 0.32)] {
                            let at = x.start + 0.75 * k as f32;
                            if at + 0.3 <= next && at + 0.3 <= beats {
                                n.push(Note { start: at, dur: 0.3, vel: ((x.vel as f32 * v) as u8).max(12), ..*x });
                            }
                        }
                    }
                }
                ("octave", "lead") if peak => {
                    let up: Vec<Note> = n.iter().filter(|x| x.pitch <= 96).map(|x| Note { pitch: x.pitch + 12, vel: (x.vel as f32 * 0.7) as u8, ..*x }).collect();
                    n.extend(up);
                }
                ("third", "lead") if peak => {
                    let scale: Vec<u8> = spec.scale().iter().map(|s| (s + spec.root) % 12).collect();
                    let up: Vec<Note> = n
                        .iter()
                        .filter(|x| x.start >= beats / 2.0 && scale.contains(&(x.pitch % 12)))
                        .filter_map(|x| (3..=4).map(|k| x.pitch + k).find(|p| *p < 120 && scale.contains(&(p % 12))).map(|pitch| Note { pitch, vel: (x.vel as f32 * 0.72) as u8, ..*x }))
                        .collect();
                    n.extend(up);
                }
                ("answer", "lead") if !peak => {
                    for x in n.iter_mut().filter(|x| x.start % 16.0 >= 8.0 && x.pitch >= 60) {
                        x.pitch -= 12;
                        x.vel = (x.vel as f32 * 0.85) as u8;
                    }
                }
                ("reveal", "drums") if ["verse", "breakdown", "bridge"].contains(&kind) => n.retain(|x| x.start >= beats / 2.0 || ![HAT, OPEN_HAT, RIDE].contains(&x.pitch)),
                ("late", "bass") if kind == "verse" && beats >= 16.0 => hush(n, 0.0, 8.0, |_| true),
                // (the tune and the sample may carry on over the hole)
                ("fakeout", "drums" | "break" | "bass" | "chords") if peak && beats >= 16.0 => hush(n, 1.0, 4.0, |_| true),
                ("strip", "chords" | "lead" | "sample") if peak && beats >= 32.0 => hush(n, 0.0, 8.0, |_| true),
                ("halftime", "drums") if peak && beats >= 32.0 => {
                    hush(n, 16.0, 24.0, |x| [KICK, SNARE, producer::CLAP].contains(&x));
                    for t in [16.0, 20.0] {
                        n.push(Note { pitch: KICK, start: t, dur: 0.25, vel: 112 });
                        n.push(Note { pitch: KICK, start: t + 1.5, dur: 0.25, vel: 88 });
                        n.push(Note { pitch: SNARE, start: t + 2.0, dur: 0.25, vel: 116 });
                    }
                }
                ("trade", "bass") if peak => (0..).map(|i| i as f32 * 8.0 + 6.0).take_while(|t| *t < beats).for_each(|t| hush(n, t, t + 2.0, |_| true)),
                ("trade", "chords") if peak => (0..).map(|i| i as f32 * 8.0).take_while(|t| *t < beats).for_each(|t| hush(n, t + 2.0, t + 6.0, |_| true)),
                ("gate", "chords") if !ends => {
                    // the verse gets it in its second half, so there's somewhere to go
                    let from = if kind == "verse" { beats / 2.0 } else { 0.0 };
                    let shape = r.pick(&["x.xx.xx.x.xx.x.x", "xx.xx.xx.xx.x.x.", "x.x.xx.xx.x.xxx."]).as_bytes();
                    let mut held: Vec<Note> = n.iter().filter(|x| x.start >= from && x.dur >= 0.9).copied().collect();
                    // stabs have nothing to gate: hold each half bar's chord for it instead
                    if held.len() * 3 < n.iter().filter(|x| x.start >= from).count() {
                        held.clear();
                        let mut t = from;
                        while t < beats {
                            if let Some(first) = n.iter().map(|x| x.start).filter(|s| *s >= t - 0.02 && *s < t + 1.98).min_by(f32::total_cmp) {
                                held.extend(n.iter().filter(|x| x.start - first < 0.12 && x.start >= first).map(|x| Note { start: t, dur: 2.0, ..*x }));
                            }
                            t += 2.0;
                        }
                        n.retain(|x| x.start < from);
                    }
                    n.retain(|x| x.start < from || x.dur < 0.9);
                    for h in held {
                        let (a, b) = ((h.start * 4.0).ceil() as usize, ((h.start + h.dur) * 4.0 + 0.4) as usize);
                        n.extend((a..b).filter(|s| shape[s % 16] == b'x').map(|s| Note { start: s as f32 * 0.25, dur: 0.17, vel: (h.vel as f32 * if s % 4 == 0 { 1.08 } else { 0.86 }).min(127.0) as u8, ..h }));
                    }
                }
                ("switch", "bass") if peak => {
                    for x in n.iter_mut().filter(|x| (x.start / 4.0) as usize % 4 == 3) {
                        let bar = (x.start / 4.0).floor() * 4.0;
                        x.start = bar + (x.start - bar + 2.0) % 4.0;
                        x.dur = x.dur.min(bar + 4.0 - x.start);
                    }
                    n.sort_by(|a, b| a.start.total_cmp(&b.start));
                    // a held note can't run into what now comes after it
                    for i in 0..n.len().saturating_sub(1) {
                        let gap = n[i + 1].start - n[i].start;
                        if gap > 0.02 {
                            n[i].dur = n[i].dur.min(gap + 0.06);
                        }
                    }
                }
                ("dive", "bass") if !ends => {
                    for t in &turns {
                        let Some(last) = n.iter().filter(|x| x.start < t - 0.9).max_by(|a, b| a.start.total_cmp(&b.start)).copied() else { continue };
                        let low = if last.pitch >= 48 { last.pitch - 12 } else { last.pitch };
                        hush(n, t - 1.0, *t, |_| true);
                        n.extend([(12u8, 0.0, 0.3), (12, 0.25, 0.3), (0, 0.5, 0.48)].map(|(up, at, dur)| Note { pitch: low + up, start: t - 1.0 + at, dur, vel: 108 }));
                    }
                }
                ("triplet", "drums") if !ends => {
                    for t in &turns {
                        hush(n, t - 1.0, *t, |x| x != KICK);
                        n.extend((0..6).map(|i| Note { pitch: if i < 3 { SNARE } else { producer::TOM }, start: t - 1.0 + i as f32 / 6.0, dur: 0.12, vel: 74 + i * 8 }));
                    }
                }
                ("swell", "chords") => n.iter_mut().for_each(|x| x.vel = (x.vel as f32 * (0.78 + 0.34 * (x.start % 16.0) / 16.0)).clamp(1.0, 127.0) as u8),
                _ => {}
            }
            // two of the same key at once would cut each other off
            n.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)).then(b.vel.cmp(&a.vel)));
            n.dedup_by(|a, b| a.pitch == b.pitch && same(a.start, b.start));
        }
    }
}

// ---- words ---------------------------------------------------------------------------------

const ALL: [&str; 6] = ["drums", "break", "bass", "chords", "lead", "sample"];

/// What an engineer's word moves: (words, what was heard or asked, moves). A move is a part and
/// its (low, mid, high, width) change.
type Move = (&'static str, [f32; 4]);
const WORDS: &[(&[&str], &str, &[Move])] = &[
    (&["muddy", "mud", "murky", "cloudy", "boxy", "clean up the mix", "clean up the lows", "clean up the low mids"], "mud out of the low mids", &[("chords", [-3.0, -2.5, 0.0, 0.0]), ("lead", [-2.0, 0.0, 0.0, 0.0]), ("break", [-2.0, -1.0, 0.0, 0.0]), ("bass", [0.0, -2.0, 0.0, 0.0])]),
    (&["boomy", "booming", "too much low end", "too much bass", "rumbly", "rumble", "woofy"], "the bottom pulled in", &[("bass", [-3.0, 0.0, 0.0, 0.0]), ("drums", [-1.5, 0.0, 0.0, 0.0])]),
    (&["shrill", "piercing", "sibilant", "hurts my ears", "ear fatigue", "ice pick", "icepick", "hissy", "tizzy", "too much treble", "too much top end"], "the top end softened", &[("drums", [0.0, 0.0, -3.0, 0.0]), ("break", [0.0, 0.0, -3.0, 0.0]), ("lead", [0.0, -2.0, -3.0, 0.0]), ("chords", [0.0, 0.0, -2.0, 0.0])]),
    (&["honky", "nasal", "too much mids", "too middy"], "the middle scooped", &[("chords", [0.0, -2.5, 0.0, 0.0]), ("lead", [0.0, -3.0, 0.0, 0.0])]),
    (&["more air", "airy", "airier", "sparkle", "sparkly", "shimmer", "more top end", "more treble", "more highs", "open up the top"], "more air on top", &[("drums", [0.0, 0.0, 2.0, 0.0]), ("chords", [0.0, 0.0, 2.5, 0.0]), ("lead", [0.0, 0.0, 2.5, 0.0])]),
    (&["more presence", "more present", "can't hear the lead", "can't hear the melody", "can't hear the tune", "lead is buried", "melody is buried", "lead gets lost", "melody gets lost", "lead is lost", "melody is lost"], "room carved for the tune", &[("lead", [0.0, 2.0, 1.0, 0.0]), ("chords", [0.0, -2.0, -1.5, 0.0])]),
    (&["kick and bass are fighting", "bass and kick are fighting", "kick and bass fight", "kick and bass clash", "bass is fighting the kick", "can't hear the kick", "kick is buried", "kick gets lost", "kick is lost", "tighten the low end", "tighten the bottom", "tighter low end"], "", &[]),
    (&["wider", "wide", "more width", "spread out", "more stereo", "bigger stereo", "panoramic"], "wider", &[("chords", [0.0, 0.0, 0.0, 0.25])]),
    (&["narrower", "narrow", "less stereo", "more mono", "too much width"], "narrower", &[("chords", [0.0, 0.0, 0.0, -0.3])]),
];

fn plain(s: &str) -> String {
    let s: String = s.to_lowercase().replace('’', "'").chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect();
    format!(" {} ", s.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn has(t: &str, w: &[&str]) -> bool {
    w.iter().any(|w| t.contains(&format!(" {w} ")))
}

/// One clause of a request, if it's the engineer's: what was done.
fn clause(sess: &mut Session, t: &str) -> Vec<String> {
    let mut did = Vec::new();
    let named = t.split_whitespace().find_map(producer::part_word).filter(|p| ALL.contains(p));
    // "the kick is buried" and friends: pull the bass out from under it and duck it deeper
    if has(t, WORDS[6].0) {
        if sess.pump != producer::PUMP_OFF {
            sess.pump = (sess.pump + 1).min(3);
        }
        let own = kick_owns_low(sess.spec.style);
        for (p, by) in [("bass", if own { -2.0 } else { -1.0 }), ("drums", 1.0)] {
            sess.desk.entry(p.into()).or_insert([0.0; 4])[0] += by;
        }
        return vec!["kick and bass pulled apart: the bass trimmed and ducked deeper under the kick".into()];
    }
    for (words, says, moves) in WORDS {
        if !has(t, words) {
            continue;
        }
        // "less muddy" and "not so boomy" want what "muddy" and "boomy" want; "less wide",
        // "less airy" want the opposite, and so does "too wide"
        let good = ["wider", "narrower", "more air on top", "room carved for the tune"].contains(says);
        let flip = good && has(t, &["less", "too", "not so", "not as"]) && !has(t, &["too narrow"]) || *says == "narrower" && has(t, &["too"]);
        let k = if flip { -1.0 } else { 1.0 } * if has(t, &["a bit", "a little", "slightly", "a touch", "a tad"]) { 0.6 } else if has(t, &["way", "really", "super", "so much", "a lot", "much"]) { 1.5 } else { 1.0 };
        // one part named: that part, with the word's strongest move if it has none of its own
        let list: Vec<Move> = match named.filter(|_| *says != "room carved for the tune") {
            Some(p) if p == "bass" && moves[0].1[3] != 0.0 => {
                return vec!["the bass stays in the middle: wide lows go thin on one speaker and cancel in clubs".into()];
            }
            Some(p) => vec![(p, moves.iter().find(|m| m.0 == p).unwrap_or(&moves[0]).1)],
            None => moves.to_vec(),
        };
        let mut on = Vec::new();
        let on_now = parts(sess);
        let list: Vec<Move> = list.into_iter().filter(|m| on_now.contains(&m.0)).collect();
        if !list.is_empty() && list.iter().all(|m| dry(sess, m.0)) {
            return vec![format!("no EQ on the {} to move: you asked for no effects there", list.iter().map(|m| m.0).collect::<Vec<_>>().join(", "))];
        }
        let list: Vec<Move> = list.into_iter().filter(|m| !dry(sess, m.0)).collect();
        if list.is_empty() {
            continue;
        }
        if *says == "room carved for the tune" && !flip {
            let m = sess.mix.entry("lead".into()).or_insert([0.0; 3]);
            m[0] = (m[0] + 0.04).min(0.3);
        }
        for (p, by) in list {
            let was = strip(sess, p);
            let kept = sess.desk.get(p).copied();
            let e = sess.desk.entry(p.into()).or_insert([0.0; 4]);
            (0..4).for_each(|i| e[i] += by[i] * k);
            if strip(sess, p) != was {
                on.push(p);
            } else if let Some(v) = kept {
                // already at the end of the knob: don't wind up past it
                sess.desk.insert(p.into(), v);
            } else {
                sess.desk.remove(p);
            }
        }
        let says = match (*says, flip) {
            ("wider", true) => "narrower",
            ("narrower", true) => "wider",
            ("more air on top", true) => "less air on top",
            (s, _) => s,
        };
        did.push(if on.is_empty() { format!("{says}: the EQ is as far as it goes already") } else { format!("{says} ({})", on.join(", ")) });
        return did;
    }
    // touches, by name or by the handful
    if sess.spec.roll.is_none() {
        return did;
    }
    let (seed, loop_only) = (sess.spec.seed, sess.song.is_empty());
    let r = sess.spec.roll.as_mut().unwrap();
    if has(t, &["no tricks", "fewer tricks", "less tricks", "lose the tricks", "no ear candy", "less ear candy", "no gimmicks", "too gimmicky", "too many tricks", "less fancy", "too fancy"]) {
        return vec![if r.touches.is_empty() { "there are no tricks in it already".into() } else { r.touches.clear(); "played straight: no tricks".into() }];
    }
    let off = has(t, &["no", "without", "lose", "remove", "drop the", "less", "fewer", "take out", "stop the"]);
    for x in TOUCHES.iter().filter(|x| has(t, x.words)) {
        let on = r.touches.iter().position(|n| n == x.name);
        did.push(match (on, off && x.name != "dropout" && x.name != "stop") {
            (Some(i), true) => {
                r.touches.remove(i);
                format!("taken out: {}", x.says)
            }
            (None, true) => format!("not in it: {}", x.says),
            (Some(_), false) => format!("already in it: {}", x.says),
            (None, false) => {
                r.touches.push(x.name.into());
                // a loop has no drop to play it in yet
                if loop_only && PEAK_ONLY.contains(&x.name) { format!("{} (turn this into a song to hear it)", x.says) } else { x.says.to_string() }
            }
        });
    }
    if did.is_empty() && has(t, &["ear candy", "more creative", "get creative", "be creative", "creative flavor", "creative flavour", "more flavor", "more flavour", "some flavor", "some flavour", "more tricks", "production tricks", "more experimental", "more detail", "more details", "little details", "more movement"]) {
        let style = sess.spec.style;
        let mut dice = Rand(seed ^ (r.touches.len() as u64 + 1).wrapping_mul(0x9e37_79b9));
        for _ in 0..2 {
            let left: Vec<&'static str> = (0..6).flat_map(|f| pool(style, f).iter().copied()).filter(|n| !r.touches.iter().any(|x| x == n))
                // what only a song's sections would show is no use to a loop
                .filter(|n| !(loop_only && (PEAK_ONLY.contains(n) || ["reveal", "late"].contains(n)))).collect();
            if left.is_empty() {
                break;
            }
            let n = dice.pick(&left);
            r.touches.push(n.into());
            did.extend(TOUCHES.iter().find(|x| x.name == n).map(|x| x.says.to_string()));
        }
        if did.is_empty() {
            did.push("it has every trick that suits this style already".into());
        }
    }
    did
}

/// Carry out the engineer's part of a request. Returns what was done and what's left of the
/// request for the others (None: nothing).
pub fn direct(sess: &mut Session, request: &str) -> (Vec<String>, Option<String>) {
    let whole = plain(request);
    // a phrase with an "and" in it, whole ("kick and bass are fighting")
    let one = has(&whole, WORDS[6].0) || TOUCHES.iter().any(|t| t.words.iter().any(|w| w.contains(" and ") && has(&whole, &[w])));
    let bits: Vec<&str> = if one { request.split([',', ';']).collect() } else { request.split([',', ';']).flat_map(|c| c.split(" and ")).flat_map(|c| c.split(" but ")).collect() };
    let mut did = Vec::new();
    let mut rest = Vec::new();
    for b in bits {
        let d = clause(sess, &plain(b));
        if d.is_empty() {
            if !b.trim().is_empty() {
                rest.push(b.trim());
            }
        }
        did.extend(d);
    }
    if did.is_empty() {
        return (did, Some(request.to_string()));
    }
    // "it's great but muddy": what's left has to say something of its own
    rest.retain(|b| b.split_whitespace().count() > 1 || producer::part_word(b).is_none());
    (did, (!rest.is_empty()).then(|| rest.join(" and ")))
}

/// Is any of this the engineer's to do?
pub fn is_mine(request: &str, sess: &Session) -> bool {
    !direct(&mut sess.clone(), request).0.is_empty()
}

#[cfg(test)]
#[path = "engineer_tests.rs"]
mod tests;
