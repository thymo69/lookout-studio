//! Bass lines for club music. Each is written over two bars, because that's where the groove of
//! this music lives: a bar that says something and a bar that answers or leaves a hole. They're
//! played from the chord of the moment, bent to its scale, and every fourth bar turns around.
//!
//! In a pattern each character is a 16th: `1` the root, `8` the octave, `5` the fifth, `3` the
//! third, `s` the scale step above the root, `u` the one below it, `-` holds the note, `~` holds
//! it into the next (a slide, on a sound that glides), `.` rests.

use crate::producer::Session;
use crate::theory::Rand;

pub struct Line {
    pub name: &'static str,
    /// why it works, for "explain the bass"
    pub why: &'static str,
    words: &'static [&'static str],
    /// two bars each; none = made up on the spot (`line`)
    bars: &'static [&'static str],
}

/// The first of these is kind 5 (`theory::bass_line` has the ones before it).
pub const FIRST: u8 = 5;
pub const SEQUENCE: u8 = 5;
pub const GALLOP: u8 = 6;
pub const OFFBEAT: u8 = 7;
pub const ROLLING: u8 = 8;
pub const SKIPPY: u8 = 9;
pub const WARP: u8 = 10;
pub const DONK: u8 = 11;
pub const REESE: u8 = 12;
pub const WOBBLE: u8 = 13;
pub const ACID: u8 = 14;
pub const SLIDE: u8 = 15;
pub const ANSWER: u8 = 16;
pub const LOG: u8 = 17;
pub const EUCLID: u8 = 18;
pub const STAB: u8 = 19;
pub const RUMBLE: u8 = 20;

const OLD: [&str; 5] = ["the style's own bass line", "a pedal bass", "a walking bass", "bass locked to the kick", "a tresillo bass"];

pub const LINES: &[Line] = &[
    Line { name: "a sequenced 16th bass", why: "It's a machine sequence: 16ths that never stop, with the octave jumping out at uneven places. The notes hardly change, so the accents become the tune.", words: &["sequenced", "sequencer", "ebm", "16th", "sixteenth", "driving", "body music"], bars: &["1181118111811181118111811181115s", "1.118.111.118.181.118.111.1181u1", "11181118111811181118111811u111s1", "1.81.181.81.18111.81.181.8118.5."] },
    Line { name: "a galloping bass", why: "Three 16ths after every kick and nothing on it. The kick fills the hole, so together they gallop.", words: &["galloping", "gallop", "psy", "triplet feel"], bars: &[".111.111.111.111.111.111.111.118", ".111.111.111.1s1.111.111.118.1u1", ".11..111.11..111.11..111.11.8118"] },
    Line { name: "an offbeat bass", why: "It only plays between the kicks. Kick, bass, kick, bass: neither ever covers the other, and the push comes from the gap.", words: &["offbeat", "off beat", "between the kicks"], bars: &["..1-..1-..1-..1-..1-..1-..1-..8-", "..1-..1-..1-..11..1-..1-..1-.u1-", "..11..11..11..18..11..11..11..5-"] },
    Line { name: "a rolling bass", why: "It rolls in 16ths and leaves each kick its own space. The octave lands in a different place each time round, so it seems to turn.", words: &["rolling", "roller", "rolls"], bars: &[".118.118.118.115.118.118.181.118", ".181.181.181.181.181.181.115.818", ".11..118.11..118.11..118.1s..185"] },
    Line { name: "a skippy two-step bass", why: "It dances round a kick that skips beats: short notes just before and after where you expect them, and a hole where the obvious one would be.", words: &["skippy", "2 step", "two step", "garage", "bouncy", "shuffling", "shuffled"], bars: &["1-..1.8...1..5..1-...18...u.1-..", "..1-..1..8.1......1-..s.1-..8.1.", "1..1..8...1-..1.....1-8...u-1...", "1-....1.8..1..........11.8..5-u-"] },
    Line { name: "a warping bass", why: "Long notes bend into the next one, then a short jab answers. The slide is the hook.", words: &["warp", "warping", "warped", "bending", "speed garage", "sliding"], bars: &["1~~8~~..1.1~8-....1~~5~..1-...8.", "1~~~u~~.1-..8.1.1~~~8~~.....5.8.", "..1~8-1...1~s-1...1~8-1.8-..u-1."] },
    Line { name: "a bouncing donk bass", why: "Hard, short notes on the offbeats with quick jumps in between. It bounces off the kick like a ball.", words: &["donk", "donky", "organ bass", "bounce", "bouncing", "bassline house"], bars: &["..1...1..81...1...1.1.8...5.8.1.", "..1..81...1..18...1..81...5..s1.", "..1.1.8...1.1.5...1.1.8...u.1.8."] },
    Line { name: "a long reese", why: "One low note held for a long time while the sound itself churns. The movement is inside the note, so the drums can do all the running.", words: &["reese", "held", "long notes", "sustained", "drone"], bars: &["1--------------~s~~~1-------u---", "1-----------u~~~1-------------8.", "1-------..1-----5-----s~1-------"] },
    Line { name: "a wobbling bass", why: "One note, cut into halves, thirds and quarters of a beat. The speed of the wobble is the melody.", words: &["wobble", "wobbles", "wobbly", "wobbling", "wub", "wubs", "wubby", "brostep"], bars: &[] },
    Line { name: "an acid line", why: "A 16th pattern that repeats exactly, with odd octave jumps and slides. You hear the same loop, and the filter makes it a story.", words: &["acid", "303", "squelchy", "squelch"], bars: &[] },
    Line { name: "a sliding 808", why: "Few notes, long tails. It lands with the kick, then slides up an octave where a singer would breathe.", words: &["808 slide", "808 slides", "sliding 808", "sliding 808s", "gliding", "glides", "drill"], bars: &["1-----.1~~8-....1--...1~s~1-....", "1----...1-.8~1-.1-----..u~~1-...", "1--..1~~8---....1-....1-5~~8-..."] },
    Line { name: "a bass that asks and answers", why: "A busy bar, then mostly silence with a short reply. The hole hits as hard as the notes.", words: &["call and response", "question and answer", "answering", "asks", "talking", "neuro"], bars: &["1.1-..8.s-1.........1.1.8.s.5.1.", "11.1-.8-..u-1-..............s18-", "1-.s1..81-..5-..1-.s1.......8811"] },
    Line { name: "a log drum bass", why: "It comes in late, off the beat, and knocks like a drum. It's the bass and the percussion in one.", words: &["log drum", "logdrum", "knocking", "amapiano"], bars: &["......1-..1.1-....1..1-...8.1-..", "...1..1-....8.1-......1-1..5..1-"] },
    Line { name: "a turning bass", why: "Its hits are spread as evenly as they'll go round an odd count, so it keeps crossing the kick and only meets it now and then.", words: &["polyrhythmic", "off kilter", "odd", "hypnotic", "turning"], bars: &[] },
    Line { name: "a stabbing bass", why: "Short syncopated stabs with room round them. The rests make the groove.", words: &["stabby", "stabbing", "stabs", "syncopated", "tech house"], bars: &["1..1....8..1..1.1..1..8...1..u1.", "1..1..1...8.1...1..1..1...5.u.1.", "..11..8...1..1....11..8..s1.5.8."] },
    Line { name: "a rumbling bass", why: "Low 16ths behind the kick, more felt than heard: the tail of the kick turned into a rhythm.", words: &["rumble", "rumbling", "rumbly"], bars: &[".111.111.111.111.111.111.111.1s1", ".1-1.1-1.1-1.1-1.1-1.1-1.1u1.1-1"] },
];

/// What a bass line is called.
pub fn name(kind: u8) -> &'static str {
    OLD.get(kind as usize).copied().or_else(|| get(kind).map(|l| l.name)).unwrap_or(OLD[0])
}

pub fn why(kind: u8) -> Option<&'static str> {
    get(kind).map(|l| l.why)
}

fn get(kind: u8) -> Option<&'static Line> {
    LINES.get(kind.checked_sub(FIRST)? as usize)
}

/// The harmony one bar of bass plays over.
pub struct Under {
    pub root: u8,
    /// from beat 3
    pub second: Option<u8>,
    /// the line sits on one note while the chords move over it: no semitone neighbours, and it
    /// only turns at the end of eight bars
    pub still: bool,
    /// the scale each half bends to, as pitch classes
    pub scales: [Vec<u8>; 2],
}

/// A pattern the take makes up itself: the same every time it's asked, so it can repeat.
fn made(kind: u8, r: &mut Rand) -> String {
    let mut s = String::new();
    if kind == EUCLID {
        let (hits, turn) = (r.pick(&[5usize, 7, 9, 11]), r.below(16));
        for i in 0..32 {
            let k = (i + turn) % 16;
            s.push(if (k * hits) % 16 >= hits { '.' } else { r.pick(&['1', '1', '1', '1', '8', '5', 'u']) });
        }
        return s;
    }
    // acid: one bar, looped, its end turned in the second
    let bar: Vec<char> = (0..16).map(|i| if i == 0 { '1' } else { r.pick(&['1', '1', '1', '8', '8', '~', '.', '.', 's', '3', '5', 'u']) }).collect();
    s.extend(&bar);
    s.extend(&bar[..13]);
    s.extend([r.pick(&['8', 's', '.']), r.pick(&['1', '~', '5']), r.pick(&['u', '8', 's'])]);
    s
}

/// One bar of a club bass line as (pitch, beat, length, velocity), or None for the older kinds.
pub fn line(kind: u8, seed: u64, bar: usize, bars: usize, u: &Under) -> Option<Vec<(u8, f32, f32, u8)>> {
    let l = get(kind)?;
    let half = |t: f32| usize::from(t >= 2.0);
    let root = |t: f32| if t >= 2.0 { u.second.unwrap_or(u.root) } else { u.root };
    // the first of these distances above the root that its scale has
    let step = |t: f32, near: &[i32]| {
        let (r, s) = (root(t) as i32, &u.scales[half(t)]);
        near.iter().map(|d| r + d).find(|p| s.contains(&(p.rem_euclid(12) as u8))).unwrap_or(r)
    };
    let at = |c: char, t: f32| match c {
        // (root, fifth, third in a row is a chord spelled out: a jingle)
        '5' | '3' | 's' | 'u' if u.still && t == 0.0 => root(t) as i32,
        's' | '3' if u.still => step(t, &[-2, -1, -3]),
        '8' => root(t) as i32 + 12,
        '5' => step(t, &[7, 6, 8]),
        '3' => step(t, &[3, 4, 2]),
        's' => step(t, &[1, 2, 3]),
        'u' => step(t, &[-2, -1, -3]),
        _ => root(t) as i32,
    } as u8;
    // rolled from the take, not the bar: the line has to come back
    let mut r = Rand(seed ^ 0x6c6f_775f_656e_64 ^ (kind as u64) << 40);
    if kind == WOBBLE {
        // how many to the beat, half a bar at a time; the fourth bar hangs, then spins up
        let speeds: Vec<u32> = (0..8).map(|_| r.pick(&[1u32, 2, 2, 3, 3, 4, 6])).collect();
        let mut out = Vec::new();
        for h in 0..2 {
            let t0 = h as f32 * 2.0;
            let n = if bar % 4 == 3 { [0, 6][h] } else { speeds[(bar % 2) * 2 + h] };
            if n == 0 {
                out.push((at('1', t0), t0, 1.5, 112));
                continue;
            }
            let c = if h == 1 && bar % 2 == 1 { r.pick(&['s', '8', 'u']) } else { '1' };
            for k in 0..n * 2 {
                let t = t0 + k as f32 / n as f32;
                out.push((at(c, t), t, 0.85 / n as f32, if k % n == 0 { 112 } else { 92 }));
            }
        }
        return Some(out);
    }
    // the take's own accents: a few of the plain roots move, the rhythm stays. The same few every
    // time, so it's a riff of its own and not the pattern off the shelf
    let own: Vec<(usize, u8)> = (0..r.below(4)).map(|_| (r.below(32), r.pick(if u.still { b"8881118" } else { b"885u5s3" }))).collect();
    let made_up = if l.bars.is_empty() { made(kind, &mut r) } else { String::new() };
    let p: &[u8] = if l.bars.is_empty() { made_up.as_bytes() } else { r.pick(l.bars).as_bytes() };
    let mut steps = p[(bar % 2) * 16..(bar % 2) * 16 + 16].to_vec();
    for (at, c) in own {
        // (a downbeat stays on the root, and so does a note that's held)
        if at / 16 == bar % 2 && at % 8 != 0 && steps[at % 16] == b'1' && !matches!(steps.get(at % 16 + 1), Some(b'-' | b'~')) {
            steps[at % 16] = c;
        }
    }
    // every fourth bar the end of the line turns: its last beat says something else
    if bar % if u.still { 8 } else { 4 } == if u.still { 7 } else { 3 } && bar + 1 < bars {
        let clear = matches!(kind, GALLOP | OFFBEAT | ROLLING | RUMBLE);
        let turn: [&[u8]; 4] = if clear { [b".8.5", b".185", b"..81", b".u18"] } else { [b"8.5.", b"1.8s", b"..81", b"u.18"] };
        steps[12..].copy_from_slice(turn[(r.below(4) + bar / 4) % 4]);
    }
    let mut out: Vec<(u8, f32, f32, u8)> = Vec::new();
    let mut i = 0;
    while i < 16 {
        let c = steps[i] as char;
        let t = i as f32 * 0.25;
        let start = i;
        i += 1;
        if matches!(c, '.' | '-' | '~') {
            // a hold with nothing to hold starts the note again
            if c == '.' || start > 0 {
                continue;
            }
        }
        let mut slides = false;
        while i < 16 && matches!(steps[i], b'-' | b'~') {
            slides = steps[i] == b'~';
            i += 1;
        }
        // where the chord changes under a held note, the new root takes over
        let (mut len, mut rest) = ((i - start) as f32 * 0.25, 0.0);
        if t < 2.0 && t + len > 2.0 && u.second.is_some_and(|s| s != u.root) {
            (len, rest) = (2.0 - t, t + len - 2.0);
        }
        let short = if len <= 0.25 { 0.8 } else { 0.94 };
        let hit = if slides || c == '8' { 110 } else if start % 4 == 0 { 102 } else { 92 };
        out.push((at(c, t), t, if slides && rest == 0.0 && i < 16 && steps[i] != b'.' { len + 0.06 } else { len * short }, hit));
        if rest > 0.0 {
            out.push((at('1', 2.0), 2.0, rest * 0.94, 100));
        }
    }
    Some(out)
}

fn norm(t: &str) -> String {
    let t: String = t.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect();
    format!(" {} ", t.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The bass line some words ask for: "a rolling bassline", "make the bass wobble", "808 slides".
pub fn asked(text: &str) -> Option<u8> {
    let t = norm(text);
    let has = |w: &str| t.contains(&format!(" {w} "));
    // a sound swapped for another is a sound, and so is "no wobble"
    if ["swap", "replace", "sound", "preset", "no", "without", "less"].iter().any(|w| has(w)) {
        return None;
    }
    let low = ["bass", "bassline", "basslines", "baseline", "sub", "low end"].iter().any(|w| has(w));
    LINES.iter().enumerate().flat_map(|(i, l)| l.words.iter().map(move |w| (i, *w))).filter(|(_, w)| has(w) && (w.contains("808 ") || w.contains(" 808") || beside(&t, w, low))).max_by_key(|x| x.1.len()).map(|x| x.0 as u8 + FIRST)
}

/// The word is about the bass: right by it ("rolling bassline", "bass that wobbles").
fn beside(t: &str, w: &str, low: bool) -> bool {
    if !low {
        return ["acid line", "303 line", "log drum", "logdrum"].iter().any(|x| t.contains(&format!(" {x} ")) && x.starts_with(w.split(' ').next().unwrap()));
    }
    // "uk garage with a deep bass" names a genre: only the few words round the bass count
    let words: Vec<&str> = t.split_whitespace().collect();
    let first = w.split(' ').next().unwrap();
    let n = w.split(' ').count();
    words.iter().enumerate().filter(|x| ["bass", "bassline", "basslines", "baseline", "sub", "end"].contains(x.1)).any(|(b, _)| {
        words.iter().enumerate().any(|(i, x)| *x == first && words[i..].iter().take(n).copied().collect::<Vec<_>>().join(" ") == w && if i < b { b - (i + n) <= 1 } else { i - b <= 3 })
    })
}

/// "A rolling bassline", "a different bass line": what changed, and what's left of the line.
pub fn direct(sess: &mut Session, request: &str) -> (Vec<String>, Option<String>) {
    crate::flip::by_clause(sess, request, |sess, c| {
        let t = norm(c);
        let line = [" bassline ", " bass line ", " baseline "].iter().any(|w| t.contains(w));
        let fresh = line && [" different ", " another ", " new ", " other ", " change "].iter().any(|w| t.contains(w)) && ![" sound ", " to ", " for "].iter().any(|w| t.contains(w));
        let want = asked(c);
        if want.is_none() && !fresh {
            return Vec::new();
        }
        // "make a house track with a rolling bass" is a new song, not a change
        let Some(r) = sess.spec.roll.as_mut() else { return Vec::new() };
        let kind = want.unwrap_or_else(|| {
            let pool = suits(sess.spec.style, crate::genres::craft(&r.genre).map(|c| c.bass));
            let left: Vec<u8> = pool.iter().copied().filter(|k| *k != r.bass && *k != 0).collect();
            let mut dice = Rand(sess.spec.seed ^ r.bass as u64 * 7919);
            if left.is_empty() { SEQUENCE } else { dice.pick(&left) }
        });
        if kind == r.bass {
            return vec![format!("it's {} already", name(kind))];
        }
        r.bass = kind;
        vec![format!("bass: {}", name(kind))]
    })
}

/// The bass lines a style plays when no genre says otherwise.
pub fn suits(style: crate::producer::Style, craft: Option<&'static [u8]>) -> &'static [u8] {
    use crate::producer::Style::*;
    if let Some(c) = craft {
        return c;
    }
    match style {
        Ambient => &[0, 0, 1],
        Ebm => &[0, SEQUENCE, SEQUENCE, SEQUENCE, EUCLID, GALLOP, ACID],
        Industrial => &[0, SEQUENCE, SEQUENCE, EUCLID, STAB, 3],
        DarkTechno => &[0, RUMBLE, RUMBLE, ROLLING, EUCLID, ACID, STAB],
        House => &[0, 2, 3, 4, OFFBEAT, STAB, DONK, ROLLING, SKIPPY],
        Jungle => &[0, REESE, REESE, ANSWER, WARP, SLIDE],
        Trap => &[0, 0, 3, SLIDE, SLIDE],
        WitchHouse => &[0, 0, 3, 4, REESE],
        Synthwave => &[0, SEQUENCE, OFFBEAT, ROLLING, 3],
        _ => &[0, 1, 2, 3, 4],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_still_bass_opens_every_bar_on_its_note() {
        for kind in FIRST..FIRST + LINES.len() as u8 {
            for (seed, bar) in (0..20u64).flat_map(|s| (0..8).map(move |b| (s, b))) {
                let u = Under { still: true, ..under() };
                let l = line(kind, seed, bar, 8, &u).unwrap();
                assert!(l.iter().filter(|n| n.1 == 0.0).all(|n| n.0 % 12 == u.root % 12), "{} {seed} {bar}", name(kind));
            }
        }
    }

    fn under() -> Under {
        let c_minor: Vec<u8> = vec![0, 2, 3, 5, 7, 8, 10];
        Under { root: 36, second: None, still: false, scales: [c_minor.clone(), c_minor] }
    }

    #[test]
    fn every_line_is_two_bars_and_stays_in_its_scale() {
        assert_eq!(LINES.len() as u8 + FIRST - 1, RUMBLE);
        for (i, l) in LINES.iter().enumerate() {
            assert!(l.bars.iter().all(|b| b.len() == 32 && b.chars().all(|c| "1853su-~.".contains(c)) && !b.starts_with(['-', '~'])), "{}", l.name);
            for seed in 0..40 {
                for bar in 0..8 {
                    let v = line(i as u8 + FIRST, seed, bar, 8, &under()).unwrap();
                    assert!(v.iter().all(|n| under().scales[0].contains(&(n.0 % 12)) && (30..=52).contains(&n.0) && n.1 < 4.0 && n.2 > 0.05 && n.1 + n.2 <= 4.07), "{} {v:?}", l.name);
                    assert!(v.windows(2).all(|w| w[0].1 < w[1].1), "{}", l.name);
                }
                let phrase = |a: usize| (a..a + 2).map(|b| line(i as u8 + FIRST, seed, b, 8, &under()).unwrap()).collect::<Vec<_>>();
                assert_eq!(phrase(0), phrase(4), "{} comes back", l.name);
                assert!(phrase(0).iter().any(|b| !b.is_empty()));
            }
        }
        assert!(line(3, 1, 0, 8, &under()).is_none());
    }

    #[test]
    fn the_kick_keeps_its_space() {
        for k in [GALLOP, OFFBEAT, ROLLING, RUMBLE] {
            for seed in 0..12 {
                let v = line(k, seed, 0, 8, &under()).unwrap();
                assert!(v.iter().all(|n| n.1.fract() > 0.1), "{} {v:?}", name(k));
            }
        }
    }

    #[test]
    fn a_held_note_follows_the_chord() {
        let mut u = under();
        u.second = Some(41);
        for seed in 0..12 {
            let v = line(REESE, seed, 0, 8, &u).unwrap();
            assert!(v.iter().any(|n| n.0 == 41 && n.1 >= 2.0), "{v:?}");
        }
    }

    #[test]
    fn words_pick_a_line() {
        for (w, k) in [
            ("a rolling bassline", Some(ROLLING)),
            ("make the bass wobble", Some(WOBBLE)),
            ("offbeat bass", Some(OFFBEAT)),
            ("808 slides", Some(SLIDE)),
            ("an acid line", Some(ACID)),
            ("a skippy bass line please", Some(SKIPPY)),
            ("bass that asks", Some(ANSWER)),
            ("swap the bass for a reese", None),
            ("uk garage with warm chords and a deep bass", None),
            ("a rolling hi hat", None),
            ("make it acid", None),
        ] {
            assert_eq!(asked(w), k, "{w}");
        }
    }
}
