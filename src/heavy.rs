//! Heavy music: thrash, grindcore, mathcore, djent, death, black, doom, hardcore and their kin.
//! It isn't written as chords over a groove but the other way round: a riff first, with the bass
//! doubling it and the kick locked to it, over one of a handful of drum feels. What sets the
//! styles apart is which riffs meet which feels, how low the guitar is, the notes the riff steps
//! to, and what the breakdown does (it's the heaviest part of the song, not the quiet one).
//! Riff types follow Hudson, "Transcending Time (Feels)", Music Theory Online 27.1.

use crate::producer::{Note, Part, Spec, HAT, KICK, OPEN_HAT, RIDE, SNARE};
use crate::theory::Rand;

const CRASH: u8 = 49;
/// The guitar's lowest string: Live's sampled one has nothing under it.
const LOW: u8 = 40;
/// From the smaller tom to the floor.
const TOMS: [u8; 4] = [47, 45, 43, 41];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Riff {
    /// a muted low string that never stops, with chords biting out of it
    Pedal,
    /// the same at a gallop: a long and two shorts
    Gallop,
    /// chromatic power chords, strummed as fast as they go
    Buzz,
    /// one line or chord picked in 16ths, changing slowly
    Tremolo,
    /// open power chords in 8ths on the song's chords
    Straight,
    /// low muted hits with holes in between
    Chug,
    /// a chord left to ring
    Long,
    /// syncopated, with the weight off the beat
    Swagger,
    /// a figure of an odd number of 16ths, going round under a beat in four
    Odd,
    /// bars cut in uneven groups, each answered by a clash
    Angular,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feel {
    /// kick and snare trading 8ths
    Skank,
    /// double kick in 16ths
    Double,
    /// kick and snare trading 16ths
    Blast,
    /// the snare on 8ths over a solid double kick
    Bomb,
    DBeat,
    /// snare on three, kick with the guitar
    Half,
    Slow,
    /// a backbeat with the kick on the riff
    Rock,
    /// every drum on the riff's own accents
    Locked,
}

type Plays = &'static [(Riff, Feel)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Solo {
    Shred,
    Tune,
    Skronk,
}

pub struct Band {
    pub name: &'static str,
    /// where a riff goes from its root, in semitones
    steps: &'static [u8],
    pub verse: Plays,
    pub chorus: Plays,
    pub bridge: Plays,
    pub breakdown: Plays,
    pub solo: Solo,
    /// a lead line over the chorus too
    pub tune: bool,
    /// how long a song is, in seconds
    pub secs: (f32, f32),
    /// a big space round the guitars, instead of dry and close
    room: bool,
    guitar: &'static [&'static str],
}

const MUTED: &str = "sounds:Guitar Electric Muted";
const CLEAN: &str = "sounds:Guitar Electric Clean";

use Feel::*;
use Riff::*;
#[rustfmt::skip]
const BANDS: &[Band] = &[
    Band { name: "metal", steps: &[3, 5, 7, 8, 10], verse: &[(Gallop, Rock), (Pedal, Rock)], chorus: &[(Straight, Rock), (Straight, Double)], bridge: &[(Gallop, Double), (Long, Slow)], breakdown: &[(Chug, Half)], solo: Solo::Shred, tune: true, secs: (170.0, 290.0), room: false, guitar: &[MUTED] },
    Band { name: "thrash metal", steps: &[1, 3, 5, 6, 7, 8], verse: &[(Pedal, Skank), (Gallop, Skank), (Pedal, Double)], chorus: &[(Straight, Skank), (Straight, Double), (Buzz, Skank)], bridge: &[(Gallop, Double), (Swagger, Rock)], breakdown: &[(Chug, Half), (Pedal, Half)], solo: Solo::Shred, tune: false, secs: (150.0, 280.0), room: false, guitar: &[MUTED] },
    Band { name: "grindcore", steps: &[1, 2, 3, 5, 6, 8], verse: &[(Buzz, Blast), (Tremolo, Blast)], chorus: &[(Buzz, Skank), (Buzz, Bomb)], bridge: &[(Buzz, DBeat), (Tremolo, Bomb)], breakdown: &[(Chug, Half), (Swagger, Half)], solo: Solo::Skronk, tune: false, secs: (25.0, 95.0), room: false, guitar: &[MUTED, CLEAN] },
    Band { name: "mathcore", steps: &[1, 6, 8, 11, 13], verse: &[(Angular, Locked)], chorus: &[(Buzz, Blast), (Swagger, Rock), (Odd, Rock)], bridge: &[(Odd, Half), (Angular, Locked)], breakdown: &[(Chug, Half), (Odd, Half)], solo: Solo::Skronk, tune: false, secs: (90.0, 200.0), room: false, guitar: &[CLEAN, MUTED] },
    Band { name: "djent", steps: &[1, 3, 6, 8, 12], verse: &[(Odd, Half)], chorus: &[(Long, Rock), (Straight, Half)], bridge: &[(Swagger, Half), (Odd, Rock)], breakdown: &[(Chug, Half), (Chug, Slow)], solo: Solo::Tune, tune: true, secs: (170.0, 300.0), room: false, guitar: &[MUTED] },
    Band { name: "death metal", steps: &[1, 3, 4, 6, 8, 11], verse: &[(Tremolo, Blast), (Pedal, Double), (Tremolo, Double)], chorus: &[(Buzz, Bomb), (Swagger, Double)], bridge: &[(Swagger, Half), (Tremolo, Bomb)], breakdown: &[(Chug, Half), (Long, Slow)], solo: Solo::Shred, tune: false, secs: (150.0, 270.0), room: false, guitar: &[MUTED] },
    Band { name: "black metal", steps: &[1, 3, 5, 7, 8], verse: &[(Tremolo, Blast)], chorus: &[(Tremolo, Bomb), (Tremolo, Double)], bridge: &[(Long, Slow), (Straight, Half)], breakdown: &[(Long, Slow), (Straight, Slow)], solo: Solo::Tune, tune: true, secs: (200.0, 380.0), room: true, guitar: &[CLEAN] },
    Band { name: "doom metal", steps: &[1, 3, 5, 6], verse: &[(Long, Slow)], chorus: &[(Swagger, Slow), (Straight, Slow)], bridge: &[(Swagger, Rock), (Straight, Rock)], breakdown: &[(Chug, Slow), (Long, Half)], solo: Solo::Tune, tune: false, secs: (230.0, 460.0), room: true, guitar: &[CLEAN] },
    Band { name: "sludge metal", steps: &[1, 3, 5, 6, 10], verse: &[(Swagger, Slow), (Swagger, Rock)], chorus: &[(Long, Slow), (Straight, Slow)], bridge: &[(Straight, Skank), (Long, Half)], breakdown: &[(Chug, Half), (Long, Slow)], solo: Solo::Skronk, tune: false, secs: (190.0, 360.0), room: false, guitar: &[CLEAN, MUTED] },
    Band { name: "metalcore", steps: &[1, 3, 5, 7, 8], verse: &[(Pedal, Rock), (Pedal, Skank), (Swagger, Rock)], chorus: &[(Straight, Half), (Straight, Rock)], bridge: &[(Tremolo, Double), (Swagger, Half)], breakdown: &[(Chug, Half)], solo: Solo::Tune, tune: true, secs: (150.0, 250.0), room: false, guitar: &[MUTED] },
    Band { name: "powerviolence", steps: &[1, 2, 3, 5, 6], verse: &[(Buzz, Blast), (Buzz, Skank)], chorus: &[(Straight, Skank), (Straight, Blast)], bridge: &[(Long, Slow), (Chug, Half)], breakdown: &[(Swagger, Slow), (Chug, Half)], solo: Solo::Skronk, tune: false, secs: (20.0, 80.0), room: false, guitar: &[CLEAN, MUTED] },
    Band { name: "crust punk", steps: &[1, 3, 5, 7, 8], verse: &[(Straight, DBeat), (Buzz, DBeat)], chorus: &[(Tremolo, DBeat), (Straight, Skank)], bridge: &[(Long, Slow), (Swagger, Half)], breakdown: &[(Chug, Half), (Straight, Half)], solo: Solo::Shred, tune: false, secs: (80.0, 180.0), room: false, guitar: &[CLEAN, MUTED] },
    Band { name: "hardcore punk", steps: &[1, 3, 5, 6, 7], verse: &[(Buzz, Skank), (Straight, Skank)], chorus: &[(Swagger, Rock), (Straight, Rock)], bridge: &[(Swagger, Half), (Gallop, Skank)], breakdown: &[(Chug, Half)], solo: Solo::Skronk, tune: false, secs: (60.0, 150.0), room: false, guitar: &[CLEAN, MUTED] },
    Band { name: "noise rock", steps: &[1, 3, 6, 10, 11], verse: &[(Swagger, Rock), (Angular, Rock)], chorus: &[(Straight, Rock), (Buzz, Rock)], bridge: &[(Odd, Rock), (Long, Slow)], breakdown: &[(Long, Slow), (Swagger, Half)], solo: Solo::Skronk, tune: true, secs: (130.0, 240.0), room: true, guitar: &[CLEAN] },
    Band { name: "groove metal", steps: &[1, 3, 5, 6, 10], verse: &[(Swagger, Rock), (Chug, Rock)], chorus: &[(Straight, Rock), (Swagger, Double)], bridge: &[(Odd, Half), (Pedal, Skank)], breakdown: &[(Chug, Half)], solo: Solo::Shred, tune: false, secs: (170.0, 280.0), room: false, guitar: &[MUTED] },
];

pub fn band(genre: &str) -> Option<&'static Band> {
    BANDS.iter().find(|b| b.name == genre)
}

/// Keys a guitar in standard tuning can put on its low strings.
pub const KEYS: [u8; 6] = [4, 4, 5, 6, 7, 9];

/// The band playing this take, if it's a heavy one.
pub fn of(spec: &Spec) -> Option<&'static Band> {
    band(&spec.roll.as_ref()?.genre)
}

/// What it plays on. There's one electric guitar in Live Lite, clean or muted, and the drive
/// after it does the rest; a synth in its place would be another music.
pub fn gear(genre: &str, part: &str) -> Option<&'static [&'static str]> {
    let b = band(genre)?;
    Some(match part {
        "chords" => b.guitar,
        "drums" => &["drums:Dry Session Kit", "drums:Dry Session Kit", "drums:Dry Session Kit", "drums:Crisp Kit"],
        // deep and snarling at once (measured: weight under 120 Hz and as much again over 250)
        "bass" => &["sounds:Saturated Bass", "sounds:Saturated Bass", "sounds:Complex Grunge Bass", "sounds:Drive Bass"],
        // over the kit's own kick, which keeps the click
        "kick" => &["drums:Kick 808 Huge", "drums:Kick 808 Long", "drums:Kick 808 Deep"],
        _ => &["sounds:Guitar Electric Clean"],
    })
}

const AMP: &str = "Basic Heavy Guitar Amp";
/// Every effect a heavy band puts on that other styles don't, to know them for its own.
pub const FX: [&str; 4] = [AMP, "Basic Lead Guitar Amp", "808 Shaper", "Heavy Tube"];

/// The effects: fuzz from a tube driven into a cranked amp (an amp on the bass takes its growl away).
pub fn fx(spec: &Spec, part: &str) -> Option<&'static [&'static str]> {
    let b = of(spec)?;
    match part {
        "chords" => Some(if b.room { &["Heavy Tube", AMP, "Dark Hall"] } else { &["Heavy Tube", AMP] }),
        "lead" => Some(&["Basic Lead Guitar Amp", "Dub Echo"]),
        _ => None,
    }
}

/// Turn the amp up: gain all the way, and its own saturation with it.
pub fn dial(d: &crate::osc::Daw, track: usize, devs: &[String]) {
    use crate::osc::Arg;
    if let Some(i) = devs.iter().position(|x| x == AMP) {
        for (knob, v) in [(1, 127.0), (7, 110.0)] {
            let _ = d.send("/live/device/set/parameter/value", &[Arg::Int(track as i32), Arg::Int(i as i32), Arg::Int(knob), Arg::Float(v)]);
        }
    }
}

/// How loud a part comes out of all that, in dB, as heard in Live. A driven amp is as loud whatever
/// goes in, so the clean sound's own level says nothing.
pub fn loudness(spec: &Spec, part: &str) -> Option<f32> {
    of(spec)?;
    Some(match part {
        "chords" => -14.5,
        "lead" => -18.0,
        // a plain sine, brought up: the kick has it ducking most of the time
        "sub" if spec.bpm < 120.0 => -14.0,
        "sub" => -16.5,
        // the deepest one is mostly under what the shaper bites on
        "kick" if spec.roll.as_ref().and_then(|r| r.sounds.get("kick")).is_some_and(|x| x.contains("Deep")) => -22.5,
        "kick" => -16.0,
        _ => return None,
    })
}

/// The riff and drum feel of the section a spec is for.
pub fn plan(spec: &Spec) -> Option<(Riff, Feel)> {
    let b = of(spec)?;
    let pool = [b.verse, b.chorus, b.bridge, b.breakdown][turn(spec)];
    let (riff, feel) = Rand(spec.seed ^ 0x7269_6666).pick(pool);
    // told to calm down, it stops blasting
    let feel = if spec.energy < 0 && matches!(feel, Blast | Bomb) { Skank } else { feel };
    Some((riff, feel))
}

/// Which of the band's four kinds of section this is: verse, chorus, bridge, breakdown.
fn turn(spec: &Spec) -> usize {
    match spec.roll.as_ref().map(|r| r.scene.as_str()).unwrap_or("") {
        "chorus" | "drop" | "outro" => 1,
        "bridge" | "solo" => 2,
        "breakdown" => 3,
        _ => 0,
    }
}

const FOUR: &[usize] = &[16, 16, 16, 16];
/// Four bars' worth of 16ths cut into bars of other lengths. They come out even, so Live's grid
/// and the song's sections stay where they are while the band changes time signature.
const METRES: &[&[usize]] = &[
    &[14, 14, 14, 22],
    &[20, 12, 20, 12],
    &[14, 18, 14, 18],
    &[16, 14, 16, 18],
    &[12, 12, 12, 28],
    &[20, 20, 24],
    &[10, 10, 10, 10, 24],
    &[14, 14, 20, 16],
    &[16, 16, 14, 18],
    &[22, 10, 22, 10],
    &[18, 18, 28],
];

/// The bars of a phrase in this section. Every return of the section has the same ones.
fn metres(spec: &Spec) -> &'static [usize] {
    let (Some(b), Some((kind, _))) = (of(spec), plan(spec)) else { return FOUR };
    // that riff is odd by itself: it needs a steady four to go round against
    if kind == Odd {
        return FOUR;
    }
    let part = turn(spec);
    let often = match b.name {
        "mathcore" | "djent" | "noise rock" | "powerviolence" => 90,
        "doom metal" | "crust punk" | "hardcore punk" | "metal" => 50,
        _ => 70,
    } + if part >= 2 { 10 } else { 0 };
    let mut r = Rand(spec.seed ^ 0x6d65_7472 ^ ((part as u64) << 40));
    if r.chance(often) { r.pick(METRES) } else { FOUR }
}

/// "7/8 7/8 7/8 11/8", or nothing for plain four.
fn metre_words(m: &[usize]) -> Option<String> {
    (m != FOUR).then(|| m.iter().map(|n| if n % 4 == 0 { format!("{}/4", n / 4) } else { format!("{}/8", n / 2) }).collect::<Vec<_>>().join(" "))
}

/// Every bar of a section: where it starts and how long it is, in 16ths, and if it ends a phrase.
fn bars(spec: &Spec, metre: &[usize]) -> Vec<(usize, usize, bool)> {
    let total = spec.bars * 16;
    let mut v = Vec::new();
    let mut at = 0;
    for (i, n) in metre.iter().enumerate().cycle() {
        if at >= total {
            break;
        }
        v.push((at, (*n).min(total - at), i + 1 == metre.len()));
        at += n;
    }
    v
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hand {
    Mute,
    /// a muted power chord
    Chunk,
    Open,
    /// the whole chord, third and all
    Full,
    One,
    /// two notes that rub
    Clash(u8),
}

/// One stroke of a riff: 16ths from the start of the phrase, length, and semitones up.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Hit {
    at: usize,
    len: usize,
    up: u8,
    hand: Hand,
}

const PHRASE: usize = 64;

/// Four bars' worth of riff: the same bar again and again with its tail turned, cut or stretched to
/// each bar's length, and a last one that answers.
fn riff(b: &Band, kind: Riff, dark: bool, metre: &[usize], r: &mut Rand) -> Vec<Hit> {
    // told to go darker, it keeps to the notes that scrape
    let grim: Vec<u8> = b.steps.iter().copied().filter(|s| [1, 3, 6, 8, 13].contains(s)).collect();
    let steps: &[u8] = if dark { &grim } else { b.steps };
    let h = |at: usize, len: usize, up: u8, hand: Hand| Hit { at, len, up, hand };
    let ons = |s: &str| s.bytes().enumerate().filter(|x| x.1 == b'x').map(|x| x.0).collect::<Vec<usize>>();
    // up to the next stroke, or a little less
    let tied = |v: &[usize], end: usize, i: usize| v.get(i + 1).copied().unwrap_or(end) - v[i];
    let mut out: Vec<Hit> = Vec::new();
    match kind {
        Odd => {
            // a figure of an odd length, cut off where the four bars end
            let n = r.pick(&[7usize, 9, 11, 13, 15, 17, 19, 23]);
            let mut cell = vec![0usize];
            while cell[cell.len() - 1] + 1 < n {
                let gap = r.pick(&[1usize, 2, 2, 3, 3]);
                cell.push(cell[cell.len() - 1] + gap);
            }
            cell.retain(|x| *x < n);
            let high = 1 + r.below(cell.len() - 1);
            let up = r.pick(steps);
            for start in (0..PHRASE).step_by(n) {
                for (i, s) in cell.iter().enumerate().filter(|x| start + x.1 < PHRASE) {
                    let len = tied(&cell, n, i).min(PHRASE - start - s);
                    out.push(if i == high { h(start + s, len, up, Hand::One) } else { h(start + s, len.min(2), 0, Hand::Chunk) });
                }
            }
            return out;
        }
        Angular => {
            // two bars in uneven groups, played twice, the second time with another ending
            let mut dice = Rand(r.next());
            let mut groups = |total: usize| {
                let mut g: Vec<usize> = Vec::new();
                while g.iter().sum::<usize>() < total {
                    let left = total - g.iter().sum::<usize>();
                    let fits: Vec<usize> = [3usize, 5, 5, 7, 7, 4, 6].into_iter().filter(|x| *x == left || *x + 3 <= left).collect();
                    g.push(if fits.is_empty() { left } else { dice.pick(&fits) });
                }
                g
            };
            let mut bars: Vec<Vec<(usize, u8, u8)>> = Vec::new();
            for (i, n) in metre.iter().enumerate() {
                // the third bar is the first again, when it is as long
                let again = i == 2 && metre.len() > 3 && metre[0] == *n;
                let bar = if again { bars[0].clone() } else { groups(*n).into_iter().map(|n| (n, r.pick(steps), r.pick(&[1u8, 6, 11, 13]))).collect() };
                bars.push(bar);
            }
            let mut at = 0;
            for &(n, up, rub) in bars.iter().flatten() {
                for k in 0..n.saturating_sub(2) {
                    out.push(h(at + k, 1, if k % 3 == 2 { up } else { 0 }, if k % 3 == 2 { Hand::One } else { Hand::Mute }));
                }
                out.push(h(at + n.saturating_sub(2), n.min(2), up, Hand::Clash(rub)));
                at += n;
            }
            return out;
        }
        _ => {}
    }
    // the riff's own way round its notes: a few of them, always in the same order
    let path: Vec<u8> = (0..4).map(|_| r.pick(steps)).collect();
    let bar = |turn: bool, r: &mut Rand| -> Vec<Hit> {
        let up = |i: usize| path[(i + turn as usize) % path.len()];
        match kind {
            Pedal | Gallop => {
                let mask = if kind == Gallop { "x.xxx.xxx.xxx.xx" } else { r.pick(&["xxxxxxxxxxxxxxxx", "x.xxxxxxx.xxxxxx", "xxx.xxx.xxx.xxxx"]) };
                let bites: &[usize] = if turn { r.pick(&[&[6, 8, 10, 12, 14][..], &[4, 8, 12, 14], &[8, 10, 12, 14]]) } else { r.pick(&[&[6, 14][..], &[4, 10, 14], &[6, 12, 14], &[3, 6, 14], &[12, 14]]) };
                let mut v: Vec<Hit> = ons(mask).into_iter().filter(|s| !bites.iter().any(|b| (*b..b + 2).contains(s))).map(|s| h(s, 1, 0, Hand::Mute)).collect();
                v.extend(bites.iter().enumerate().map(|(i, s)| h(*s, 2, up(i), Hand::Open)));
                v
            }
            Buzz => {
                let moves: &[usize] = if turn { &[0, 4, 8, 12] } else { r.pick(&[&[0, 8][..], &[0, 6, 12], &[0, 8, 12], &[0, 12, 14], &[0, 4, 8]]) };
                (0..16).map(|s| {
                    let i = moves.iter().filter(|m| **m <= s).count() - 1;
                    h(s, 1, if i == 0 { 0 } else { up(i) }, Hand::Open)
                }).collect()
            }
            Tremolo if b.room => {
                // whole chords, the top of them moving
                (0..16).map(|s| h(s, 1, 0, Hand::Full)).collect()
            }
            Tremolo => {
                let every = r.pick(&[4usize, 8]);
                (0..16).map(|s| h(s, 1, if s < every { 0 } else { up(s / every) }, Hand::One)).collect()
            }
            Straight => {
                let v = ons(if turn { "x.x.x.x.x.x.x.x." } else { r.pick(&["x.x.x.x.x.x.x.x.", "x.....x...x.....", "x.....x.x.x.x.x.", "x.x.x...x.x.x..."]) });
                (0..v.len()).map(|i| h(v[i], tied(&v, 16, i), if turn && v[i] >= 12 { up(i) } else { 0 }, Hand::Open)).collect()
            }
            Chug => {
                let v = ons(r.pick(&["x..x..x.....x.x.", "x.xx....x..x....", "x..x..x..x..x...", "xx.x..x...xx....", "x.....x.x..x....", "x..xx...x.x..x..", "x...x..x..x....."]));
                let mut out: Vec<Hit> = (0..v.len()).map(|i| h(v[i], tied(&v, 16, i).min(3), 0, Hand::Chunk)).collect();
                if turn {
                    out.retain(|x| x.at < 12);
                    out.push(h(12, 4, 12, Hand::Clash(r.pick(&[1, 6]))));
                }
                out
            }
            Long => {
                let v: &[usize] = if turn { &[0, 8, 12] } else { r.pick(&[&[0][..], &[0, 12], &[0, 10], &[0, 6]]) };
                (0..v.len()).map(|i| h(v[i], tied(v, 16, i), if i == 0 { 0 } else { up(i) }, Hand::Open)).collect()
            }
            _ => {
                let v = ons(r.pick(&["x..x..x.x.x..x..", "x..x...x..x.x...", "x.x..x..x..x..x.", "x..x.x..x.x..x..", "xx.x..x.x..x..x."]));
                (0..v.len()).map(|i| {
                    let off = v[i] % 4 != 0;
                    let last = v[i] >= if turn { 6 } else { 12 };
                    h(v[i], tied(&v, 16, i), if last || off && i % 3 == 2 { up(i) } else { 0 }, if off || last { Hand::Open } else { Hand::Chunk })
                }).collect()
            }
        }
    };
    let (a, z) = (bar(false, r), bar(true, r));
    // the second time round its tail moves
    let mut tail = a.clone();
    let k = path[2];
    if r.chance(60) && matches!(kind, Pedal | Gallop | Buzz | Swagger | Tremolo) && !b.room {
        tail.iter_mut().filter(|x| x.at >= 12 && x.up > 0).for_each(|x| x.up = k);
    }
    let mut at = 0;
    for (i, n) in metre.iter().copied().enumerate() {
        let end = i + 1 == metre.len();
        let bar = if end { &z } else if i % 2 == 1 { &tail } else { &a };
        for s in 0..n {
            // a short bar stops early, a long one starts over; the last keeps its ending
            let from = if end && n != 16 && s + 4 >= n { 16 + s - n } else { s % 16 };
            out.extend(bar.iter().filter(|x| x.at == from).map(|x| Hit { at: at + s, len: x.len.min(n - s), ..*x }));
        }
        at += n;
    }
    out.sort_by_key(|x| x.at);
    for i in 1..out.len() {
        let gap = out[i].at - out[i - 1].at;
        out[i - 1].len = out[i - 1].len.min(gap);
    }
    out
}

/// A bar's chord: its root and third, and the root from beat three if it moves.
#[derive(Debug, Clone, Copy)]
pub struct Under {
    pub root: u8,
    pub third: u8,
    pub second: Option<(u8, u8)>,
}

/// The whole band for a section, or None when the take isn't heavy music.
pub fn play(spec: &Spec, chords: &[Under]) -> Option<Vec<Part>> {
    let b = of(spec)?;
    let (kind, feel) = plan(spec)?;
    let mut r = Rand(spec.seed ^ 0x6865_6176_79);
    let metre = metres(spec);
    let line = riff(b, kind, spec.dark >= 2, metre, &mut r);
    let low = LOW + if spec.dark < 0 { 5 } else { 0 };
    let above = |pc: u8, floor: u8| floor + (pc % 12 + 12 - floor % 12) % 12;
    let (mut guitar, mut bass) = (Vec::new(), Vec::new());
    let mut touch = Rand(spec.seed ^ 0x746f_7563);
    let mut vel = |v: i32, w: usize| (v + touch.below(w * 2 + 1) as i32 - w as i32).clamp(1, 127) as u8;
    let total = spec.bars * 16;
    for (from, n, _) in bars(spec, metre) {
        for x in line.iter().filter(|x| (from % PHRASE..from % PHRASE + n).contains(&x.at)) {
            let (at, s) = (from - from % PHRASE + x.at, x.at - from % PHRASE);
            // in four the chords move where the song has them; a bar of its own length keeps one
            let on = if metre == FOUR { at } else { from };
            let Some(under) = chords.get(on / 16) else { continue };
            let (pc, third) = under.second.filter(|_| on % 16 >= 8).unwrap_or((under.root, under.third));
            let (bar, end) = (at / 16, total as f32 * 0.25);
            let root = above(pc, low);
            let start = at as f32 * 0.25;
            let held = (x.len as f32 * 0.25).min(end - start).max(0.1);
            let p = root + x.up;
            let (notes, dur, v): (Vec<u8>, f32, i32) = match x.hand {
                Hand::Mute => (vec![p], 0.14, if s % 4 == 0 { 96 } else { 84 }),
                Hand::Chunk => (vec![p, p + 7], held.min(0.4) * 0.7, 112),
                Hand::Open => (vec![p, p + 7, p + 12], held * 0.94, 108),
                Hand::Full => {
                    // the melody on top: root, third, fifth and back, two beats each
                    let top = [12, 12 + third, 19, 12 + third][(bar % 2 * 2 + at % 16 / 8) % 4];
                    (vec![p, p + 7, p + top], held * 0.94, if s % 4 == 0 { 104 } else { 90 })
                }
                Hand::One => (vec![p], held * 0.9, if s % 4 == 0 { 106 } else { 96 }),
                Hand::Clash(by) => (vec![p, p + by], held * 0.96, 114),
            };
            let v = vel(v, 4);
            guitar.extend(notes.iter().map(|n| Note { pitch: *n, start, dur, vel: v }));
            // the bass is the same riff an octave down, without the chords
            let mut lowest = if matches!(x.hand, Hand::Clash(_)) { root } else { p };
            lowest = if lowest >= 40 { lowest - 12 } else { lowest };
            if kind != Tremolo || s % 2 == 0 {
                bass.push(Note { pitch: lowest, start, dur: if kind == Tremolo { 0.42 } else { dur }, vel: vel(100, 4) });
            }
        }
    }
    let (drums, boom) = kit(spec, b, kind, feel, metre, &line, &mut r);
    let mut parts = vec![Part { name: "drums", notes: drums }, Part { name: "kick", notes: boom }, Part { name: "bass", notes: bass }, Part { name: "chords", notes: guitar }];
    if spec.lead {
        parts.push(Part { name: "lead", notes: solo(spec, b, chords) });
    }
    Some(parts)
}

/// The note that plays the 808 at the song's root, between 41 and 78 Hz like the sub. Each sample
/// has a pitch of its own (measured in Live: D1, G1 and A1), and note 60 plays it as it is.
fn tuned(spec: &Spec) -> u8 {
    let name = spec.roll.as_ref().and_then(|r| r.sounds.get("kick")).map(|x| x.as_str()).unwrap_or("");
    let own = if name.contains("Deep") { 26 } else if name.contains("Long") { 33 } else { 31 };
    60 + 28 + (spec.root + 24 - 28) % 12 - own
}

/// The drums, and the 808 under them. The kick comes in threes: a main hit that booms, then two
/// ghosts, short and quiet, wherever there is room for them.
fn kit(spec: &Spec, b: &Band, kind: Riff, feel: Feel, metre: &[usize], line: &[Hit], r: &mut Rand) -> (Vec<Note>, Vec<Note>) {
    let mut out = Vec::new();
    let mut booms: Vec<(usize, bool)> = Vec::new();
    let loud = matches!(turn(spec), 1 | 3);
    let kicks: &[usize] = r.pick(&[&[0usize, 4, 8, 12][..], &[0, 4, 7, 8, 12], &[0, 3, 4, 8, 12, 15]]);
    // which kicks of a bar roll on into ghosts: the first always
    let rolls: Vec<bool> = (0..32).map(|s| s == 0 || r.chance(45)).collect();
    let mut touch = Rand(spec.seed ^ 0x6b69_74);
    let mut hit = |at: usize, p: u8, v: i32| {
        let v = (v + touch.below(9) as i32 - 4).clamp(1, 127) as u8;
        out.push(Note { pitch: p, start: at as f32 * 0.25, dur: 0.2, vel: v });
    };
    // what keeps time: hats closed in the verse, the ride or a crash when it opens up
    let cymbal = match feel {
        Half | Slow | Bomb | Locked => CRASH,
        _ if loud => RIDE,
        DBeat => OPEN_HAT,
        Blast => RIDE,
        _ => HAT,
    };
    let total = spec.bars * 16;
    for (from, n, phrase_ends) in bars(spec, metre) {
        let riff: Vec<(usize, Hit)> = line.iter().filter(|x| (from % PHRASE..from % PHRASE + n).contains(&x.at)).map(|x| (x.at - from % PHRASE, *x)).collect();
        // the fill: two beats as a section ends, one as a phrase does
        let last = from + n == total;
        let fill = match (last, phrase_ends) {
            (true, _) => n.saturating_sub(8),
            (_, true) if !matches!(feel, Blast | Bomb | Half | Slow | Locked) => n - n.min(4),
            _ => n,
        };
        let every = |f: &dyn Fn(usize) -> bool| (0..n).filter(|s| f(s % 16)).collect::<Vec<usize>>();
        // on three, and again near the end of a long bar
        let on_three = || {
            let mut v = vec![if n < 12 { n / 4 * 2 } else { 8 }];
            if n >= 20 {
                v.push(n - 4);
            }
            v
        };
        let (kick, snare): (Vec<usize>, Vec<usize>) = match feel {
            Skank => (every(&|s| kicks.contains(&s)), every(&|s| s % 4 == 2)),
            Double => (every(&|_| true), every(&|s| s % 8 == 4)),
            Blast => (every(&|s| s % 2 == 0), every(&|s| s % 2 == 1)),
            Bomb => (every(&|_| true), every(&|s| s % 2 == 0)),
            DBeat => (every(&|s| [0, 6, 10].contains(&s)), every(&|s| s % 8 == 4)),
            Slow => (every(&|s| [0, 10].contains(&s)), on_three()),
            Half | Rock => {
                let snare = if feel == Half { on_three() } else { every(&|s| s % 8 == 4) };
                // the kick is the low string: every stroke that isn't a step up. A riff with no
                // holes in it gets the beats it leans on
                let all: Vec<usize> = riff.iter().filter(|x| x.1.up == 0 && !snare.contains(&x.0)).map(|x| x.0).collect();
                let busy = all.len() * 16 > 9 * n;
                (all.into_iter().filter(|s| !busy || s % 4 == 0 || s % 8 == 6 || s % 8 == 7).collect(), snare)
            }
            Locked => (
                riff.iter().filter(|x| x.1.hand == Hand::Mute).map(|x| x.0).filter(|s| s % 2 == 0 || kind != Angular).collect(),
                riff.iter().filter(|x| matches!(x.1.hand, Hand::Clash(_))).map(|x| x.0).collect(),
            ),
        };
        let steady = steady_roll(feel);
        let mut played: Vec<(usize, bool)> = kick.iter().enumerate().filter(|x| *x.1 < fill).map(|(i, s)| (*s, steady && i % 3 != 0)).collect();
        if !steady {
            for s in kick.iter().filter(|s| rolls[**s % 32]) {
                if [s + 1, s + 2].iter().all(|g| *g < fill && !kick.contains(g) && !snare.contains(g)) {
                    played.extend([(s + 1, true), (s + 2, true)]);
                }
            }
        }
        for &(s, ghost) in &played {
            // (the click of it: the weight is the 808's)
            hit(from + s, KICK, if !ghost { 98 } else if steady { 70 } else { 54 });
        }
        booms.extend(played.iter().map(|x| (from + x.0, x.1)));
        for s in snare.into_iter().filter(|s| *s < fill) {
            hit(from + s, SNARE, if feel == Blast { 100 } else { 116 });
        }
        let every = match feel {
            Half | Slow | Bomb | Locked => 4,
            Double if b.name != "thrash metal" => 4,
            _ if spec.energy < 0 => 4,
            _ => 2,
        };
        for s in (0..fill).step_by(every) {
            hit(from + s, cymbal, if s % 4 == 0 { 92 } else { 76 });
        }
        // a crash says where one is: each phrase, and each bar when they aren't in four
        if cymbal != CRASH && (from % PHRASE == 0 || metre != FOUR) && fill > 0 {
            hit(from, CRASH, if from % PHRASE == 0 { 108 } else { 90 });
        }
        for s in fill..n {
            // down the kit in fours, the snare first; the longer one lands on the kick between
            let k = (s - fill) / 2;
            let p = if s < fill + 2 { SNARE } else { TOMS[(k - 1).min(3)] };
            hit(from + s, p, 96 + 2 * (s - fill) as i32);
            if last && s % 2 == 0 {
                hit(from + s, KICK, 96);
                booms.push((from + s, s % 4 != 0));
            }
        }
    }
    booms.sort();
    booms.dedup_by_key(|x| x.0);
    // the boom rings until the next kick, at most a beat or so: longer when it's slow
    let long = if matches!(feel, Half | Slow) { 6.0 } else { 2.5 };
    let pitch = tuned(spec);
    let boom = booms.iter().enumerate().map(|(i, &(at, ghost))| {
        let gap = booms.get(i + 1).map(|x| x.0).unwrap_or(total).saturating_sub(at).max(1) as f32;
        let len = if ghost { 0.7 } else { gap.min(long) * 0.95 };
        Note { pitch, start: at as f32 * 0.25, dur: len * 0.25, vel: if !ghost { 122 } else if steady_roll(feel) { 74 } else { 60 } }
    }).collect();
    (out, boom)
}

fn steady_roll(feel: Feel) -> bool {
    matches!(feel, Double | Bomb | Blast)
}

/// The lead: runs of the scale, a slow tune in thirds, or a mess of clashing leaps.
fn solo(spec: &Spec, b: &Band, chords: &[Under]) -> Vec<Note> {
    let scene = spec.roll.as_ref().map(|r| r.scene.as_str()).unwrap_or("");
    let scale = spec.scale();
    let home = 52 + (spec.root + 12 - 52 % 12) % 12;
    let deg = |d: i32| home + (12 * d.div_euclid(7)) as u8 + scale[d.rem_euclid(7) as usize];
    let mut r = Rand(spec.seed ^ 0x736f_6c6f);
    let from: Vec<i32> = (0..4).map(|_| r.below(5) as i32).collect();
    let three = r.chance(50);
    let cells: Vec<Vec<(usize, u8)>> = (0..2).map(|_| {
        let mut at = r.below(3);
        let mut v = Vec::new();
        while at < 14 {
            v.push((at, home + r.pick(&[0u8, 1, 6, 7, 11, 13, 18])));
            at += r.pick(&[1usize, 1, 2, 3, 5]);
        }
        v
    }).collect();
    let kind = if b.solo == Solo::Shred && scene != "solo" { Solo::Tune } else { b.solo };
    let mut out = Vec::new();
    for (bar, under) in chords.iter().enumerate().take(spec.bars) {
        let t0 = bar as f32 * 4.0;
        let mut n = |s: usize, len: f32, pitch: u8, vel: u8| out.push(Note { pitch, start: t0 + s as f32 * 0.25, dur: len, vel });
        // the step of the scale nearest the chord's root
        let chord = (0..7i32).min_by_key(|d| { let x = (scale[*d as usize] + spec.root + 12 - under.root % 12) % 12; x.min(12 - x) }).unwrap_or(0);
        match kind {
            Solo::Shred => {
                let start = from[(bar / 4) % 4];
                match bar % 4 {
                    3 => {
                        // it lands, and holds
                        n(0, 0.45, deg(chord + 9), 104);
                        n(2, 0.45, deg(chord + 8), 100);
                        n(4, 2.9, deg(chord + 7), 112);
                    }
                    q => for s in 0..16i32 {
                        let group = if three { 3 } else { 4 };
                        let step = s / group + s % group;
                        let d = if q == 1 { start + 10 - step } else { start + step + q as i32 };
                        n(s as usize, 0.22, deg(d), if s % 4 == 0 { 108 } else { 94 });
                    },
                }
            }
            Solo::Tune => {
                let up = [4i32, 2, 7, 4][(bar + from[0] as usize) % 4];
                let v: &[(usize, f32, i32)] = if bar % 2 == 0 { &[(0, 1.4, 0), (6, 1.4, 1), (12, 0.9, -1)] } else { &[(0, 2.4, 0), (10, 1.4, -1)] };
                for &(s, len, by) in v {
                    n(s, len, deg((chord + up + by).max(0)), 100);
                    if matches!(scene, "chorus" | "drop" | "solo") {
                        n(s, len, deg(chord + up + by + 2), 88);
                    }
                }
            }
            Solo::Skronk => cells[bar % 2].iter().for_each(|(s, p)| n(*s, 0.2, *p, 104)),
        }
    }
    out
}

/// The last bar before the next section. Into a breakdown the band hits once and stops dead;
/// anywhere else the drums tumble in and the riff plays on.
pub fn transition(spec: &Spec, next: &str) -> Option<(usize, Vec<Part>)> {
    of(spec)?;
    let mut drums = Vec::new();
    let mut hit = |s: usize, p: u8, vel: u8| drums.push(Note { pitch: p, start: s as f32 * 0.25, dur: 0.2, vel });
    if next == "breakdown" {
        for p in [KICK, CRASH] {
            hit(0, p, 118);
        }
        let low = LOW + (spec.root + 12 - LOW % 12) % 12;
        let ring = |p: u8| Note { pitch: p, start: 0.0, dur: 1.4, vel: 114 };
        let bass = if low >= 40 { low - 12 } else { low };
        // the 808 drops through the hole that leaves
        let boom = Note { pitch: tuned(spec), start: 0.0, dur: 3.2, vel: 124 };
        let parts = [("drums", drums), ("kick", vec![boom]), ("bass", vec![ring(bass)]), ("chords", vec![ring(low), ring(low + 7), ring(low + 12)]), ("lead", Vec::new())];
        return Some((1, parts.into_iter().map(|(name, notes)| Part { name, notes }).collect()));
    }
    for s in 0..16usize {
        let p = if s < 6 { SNARE } else { TOMS[(s - 6) / 3] };
        if s < 4 || s % 4 != 3 {
            hit(s, p, 92 + 2 * s as u8);
        }
        if s % 4 == 0 {
            hit(s, KICK, 108);
        }
    }
    let boom = (0..4).map(|i| Note { pitch: tuned(spec), start: i as f32, dur: 0.45, vel: 112 }).collect();
    Some((1, vec![Part { name: "drums", notes: drums }, Part { name: "kick", notes: boom }]))
}

/// The band in words, for the report.
pub fn says(spec: &Spec) -> Option<String> {
    let (b, _) = (of(spec)?, plan(spec)?);
    let part = |kind: &str| {
        let s = if kind == "verse" { spec.clone() } else { crate::producer::section_spec(spec, kind).0 };
        plan(&s).map(|(r, f)| format!("{} over {}{}", riff_words(r, b.room), feel_words(f), metre_words(metres(&s)).map(|m| format!(" in {m}")).unwrap_or_default())).unwrap_or_default()
    };
    Some(if spec.form.is_empty() { part("verse") } else {
        ["verse", "chorus", "breakdown"].iter().filter(|k| spec.form.iter().any(|s| s.kind == **k)).map(|k| format!("{k}: {}", part(k))).collect::<Vec<_>>().join("; ")
    })
}

fn riff_words(r: Riff, room: bool) -> &'static str {
    match r {
        Pedal => "a palm-muted pedal riff",
        Gallop => "a galloping riff",
        Buzz => "buzzing chromatic chords",
        Tremolo if room => "tremolo-picked chords",
        Tremolo => "a tremolo-picked line",
        Straight => "open power chords",
        Chug => "low chugs with holes in them",
        Long => "chords left to ring",
        Swagger => "a syncopated riff",
        Odd => "a riff in an odd count going round against the four",
        Angular => "a riff in uneven groups",
    }
}

fn feel_words(f: Feel) -> &'static str {
    match f {
        Skank => "a thrash beat",
        Double => "double kick",
        Blast => "a blast beat",
        Bomb => "a bomb blast",
        DBeat => "a D-beat",
        Half => "a half-time stomp",
        Slow => "a slow, heavy beat",
        Rock => "a straight beat with the kick on the riff",
        Locked => "drums that follow every accent",
    }
}

#[cfg(test)]
#[path = "heavy_tests.rs"]
mod tests;
