//! Automation: the knobs move, so a part breathes instead of sitting still. Each track's devices
//! are read for knobs with a role (by name: a filter or tone is *bright*, a reverb, delay or
//! dry/wet is *space*, a drive or saturator is *grit*, an LFO or chorus depth is *motion*), and
//! each role gets a curve for the section it's in, written as automation inside the clip (so it
//! goes with the clip onto the arrangement). Curves move around the knob's own setting, never
//! far: the preset's sound stays, it just lives.

use crate::osc::{Arg, Batch, Daw};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Bright,
    Space,
    Grit,
    Motion,
}

/// What a knob does, from its name (None: leave it alone).
pub fn role_of(name: &str) -> Option<Role> {
    let l = name.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| l.contains(x));
    if has(&["device on", "macro ", "chain selector", "sample rate", "volume", "output", "release", "attack", "decay", "reso", "pitch", "transpose", "detune", "jitter", "bit depth", "size"]) && !has(&["reverb decay", "room decay"]) {
        return None;
    }
    if has(&["cutoff", "tone", "low pass", "lowpass", "post-filter", "filter freq", "frequency", "bright", "color", "colour"]) {
        Some(Role::Bright)
    } else if has(&["space", "reverb", "dry/wet", "room", "delay", "echo", "feed back", "feedback", "tape slap", "hall"]) {
        Some(Role::Space)
    } else if has(&["drive", "saturat", "lo fi", "lofi", "distort", "dirt", "grit", "crush", "gain"]) {
        Some(Role::Grit)
    } else if has(&["lfo amount", "mod depth", "chorus", "doppel", "volume lfo", "wobble", "flutter"]) {
        Some(Role::Motion)
    } else {
        None
    }
}

/// A knob to move: device, parameter, where it sits now (0..1 of its range), its role.
#[derive(Debug, Clone)]
pub struct Knob {
    pub device: usize,
    pub param: usize,
    pub name: String,
    pub at: f32,
    pub role: Role,
}

/// The knobs worth moving on each of these tracks (index, its devices): at most one per role (the
/// first found, instrument first).
pub fn knobs(d: &Daw, tracks: &[(usize, Vec<String>)]) -> Vec<Vec<Knob>> {
    // a song asks for the same track once a section: the answer keeps for a minute while the
    // devices stay the same (reading it again would also catch knobs mid-automation)
    type Seen = std::collections::HashMap<usize, (std::time::Instant, Vec<String>, Vec<Knob>)>;
    static SEEN: std::sync::Mutex<Option<Seen>> = std::sync::Mutex::new(None);
    let mut seen = SEEN.lock().unwrap();
    let seen = seen.get_or_insert_with(Default::default);
    seen.retain(|_, x| x.0.elapsed().as_secs() < 60);
    let new: Vec<&(usize, Vec<String>)> = tracks.iter().filter(|(t, devs)| seen.get(t).is_none_or(|x| x.1 != *devs)).collect();
    let mut b = Batch::default();
    for (t, devs) in &new {
        for dev in sounding(devs) {
            for what in ["name", "value", "min", "max"] {
                b.ask(&format!("/live/device/get/parameters/{what}"), vec![Arg::Int(*t as i32), Arg::Int(dev as i32)]);
            }
        }
    }
    let mut replies = if new.is_empty() { Vec::new() } else { d.run(b) }.into_iter();
    for (t, devs) in new {
        let mut out: Vec<Knob> = Vec::new();
        let mut whole = true;
        for dev in sounding(devs) {
            let [pn, pv, lo, hi] = [(); 4].map(|_| replies.next().and_then(|r| r.ok()).unwrap_or_default());
            whole &= [&pn, &pv, &lo, &hi].iter().all(|v| !v.is_empty());
            for (i, n) in pn.iter().skip(2).enumerate() {
                let Some(name) = n.as_str() else { continue };
                let Some(role) = role_of(name) else { continue };
                if out.iter().any(|k| k.role == role) {
                    continue;
                }
                let f = |v: &Vec<Arg>| v.get(i + 2).and_then(|a| a.as_f32());
                let (Some(v), Some(l), Some(h)) = (f(&pv), f(&lo), f(&hi)) else { continue };
                if h <= l {
                    continue;
                }
                out.push(Knob { device: dev, param: i, name: name.to_string(), at: ((v - l) / (h - l)).clamp(0.0, 1.0), role });
            }
        }
        // (an answer with holes in it is used now but asked again next time)
        let when = if whole { Some(std::time::Instant::now()) } else { std::time::Instant::now().checked_sub(std::time::Duration::from_secs(60)) };
        if let Some(when) = when {
            seen.insert(*t, (when, devs.clone(), out));
        }
    }
    tracks.iter().map(|(t, _)| seen.get(t).map(|x| x.2.clone()).unwrap_or_default()).collect()
}

/// The devices with a sound of their own: an EQ or a sidechain moving by itself would undo the mix.
fn sounding(devs: &[String]) -> impl Iterator<Item = usize> + '_ {
    (0..devs.len()).filter(|i| !crate::engineer::is_desk(&devs[*i]))
}

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let s = x.clamp(0.0, 1.0);
    a + (b - a) * s * s * (3.0 - 2.0 * s)
}

/// The curve for a knob over a clip `beats` long in a section `kind` ("intro", "verse",
/// "chorus"/"drop", "breakdown", "outro", or "loop" for a sketch on its own), as (beat, value)
/// steps a sixteenth apart where it moves, around the knob's own setting `at`. `seed` varies
/// the details from take to take.
pub fn curve(role: Role, kind: &str, part: &str, beats: f32, at: f32, seed: u64) -> Vec<(f32, f32)> {
    let peak = kind == "chorus" || kind == "drop" || kind == "solo";
    let phase = (seed % 997) as f32 / 997.0 * std::f32::consts::TAU;
    let bars = (beats / 4.0).max(1.0);
    // how far it may move: a share of the room between the setting and the end of the range
    let up = |k: f32| (at + (1.0 - at) * k).min(1.0);
    let down = |k: f32| (at * (1.0 - k)).max(0.0);
    let v = |x: f32| -> Option<f32> {
        // x: 0..1 through the clip
        let bar = x * bars;
        let last = |n: f32| ((bar - (bars - n)) / n).clamp(0.0, 1.0); // 0..1 over the last n bars
        Some(match (role, kind) {
            // the intro opens up; the outro closes down
            (Role::Bright, "intro") => ramp(down(0.65), at, x),
            (Role::Bright, "outro") => ramp(at, down(0.7), x),
            // the breakdown sits dark, then rises over its last four bars into the drop
            (Role::Bright, "breakdown") => ramp(down(0.5), up(0.35), last(4.0_f32.min(bars))),
            // the pre-chorus winds up: the filter opens all the way through it
            (Role::Bright, "prechorus") => ramp(down(0.35), up(0.4), x),
            // the peak is brighter, with a slow swell per four bars
            (Role::Bright, _) if peak => up(0.15) + 0.04 * ((bar / 4.0) * std::f32::consts::TAU + phase).sin(),
            // verses and loops breathe: a slow wave over two bars, a little
            (Role::Bright, _) => at + 0.06 * ((bar / 2.0) * std::f32::consts::TAU + phase).sin(),
            // space: big in the breakdown and outro, a wash into the next section, and short
            // throws at the end of each four-bar phrase on the lead and chords
            (Role::Space, "breakdown") | (Role::Space, "outro") => ramp(at, up(0.45), x),
            (Role::Space, "intro") => ramp(up(0.35), at, x),
            (Role::Space, "bridge") => ramp(at, up(0.3), x),
            // a swell of space over the pre-chorus's last bar, into the chorus
            (Role::Space, "prechorus") => up(last(1.0) * 0.4),
            (Role::Space, _) => {
                let wash = if kind != "loop" { last(1.0) * 0.3 } else { 0.0 };
                let in_bar = bar.fract() * 4.0; // beat in the bar
                let throw = if (part == "lead" || part == "chords") && (bar as usize % 4 == 3) && in_bar >= 3.0 { 0.25 } else { 0.0 };
                up(wash + throw)
            }
            // grit pushes in the peak, eases off in the breakdown
            (Role::Grit, _) if peak => up(0.2),
            (Role::Grit, "breakdown") => down(0.3),
            (Role::Grit, "prechorus") => ramp(at, up(0.25), x),
            (Role::Grit, _) => return None,
            // motion: deeper where there's room to hear it
            (Role::Motion, "breakdown") | (Role::Motion, "intro") | (Role::Motion, "bridge") => up(0.3),
            (Role::Motion, _) => at + 0.05 * ((bar / 8.0) * std::f32::consts::TAU + phase).cos(),
        })
    };
    let step = 0.25;
    let mut pts = Vec::new();
    let mut last = f32::NAN;
    let mut t = 0.0;
    while t < beats {
        let Some(y) = v(t / beats) else { return Vec::new() };
        let y = y.clamp(0.0, 1.0);
        // only a new step where the value really changes
        if !(y - last).abs().lt(&0.004) {
            pts.push((t, y));
            last = y;
        }
        t += step;
    }
    pts
}

/// What moves the knobs on a part's clip for its section: the arguments of each
/// `/live/clip/automate`, and what it moves ("filter cutoff (bright)").
pub fn moves(knobs: &[Knob], track: usize, slot: usize, part: &str, kind: &str, beats: f32, seed: u64) -> Vec<(Vec<Arg>, String)> {
    let mut out = Vec::new();
    // a sub stays put: any movement down there is a hole in the floor
    for k in knobs.iter().filter(|_| part != "sub") {
        let pts = curve(k.role, kind, part, beats, k.at, seed ^ (k.param as u64 * 131));
        if pts.len() < 2 {
            continue;
        }
        let mut args = vec![Arg::Int(track as i32), Arg::Int(slot as i32), Arg::Int(k.device as i32), Arg::Int(k.param as i32)];
        args.extend(pts.iter().flat_map(|(t, v)| [Arg::Float(*t), Arg::Float(*v)]));
        out.push((args, format!("{} ({:?})", k.name, k.role).to_lowercase()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knobs_get_roles_from_their_names() {
        assert_eq!(role_of("Filter Cutoff"), Some(Role::Bright));
        assert_eq!(role_of("Tone"), Some(Role::Bright));
        assert_eq!(role_of("Space Amount"), Some(Role::Space));
        assert_eq!(role_of("Reverb Decay"), Some(Role::Space));
        assert_eq!(role_of("Rack Dry/Wet"), Some(Role::Space));
        assert_eq!(role_of("Saturate"), Some(Role::Grit));
        assert_eq!(role_of("LFO Amount"), Some(Role::Motion));
        assert_eq!(role_of("Device On"), None);
        assert_eq!(role_of("Macro 9"), None);
        assert_eq!(role_of("Filter Reso"), None, "resonance can scream: left alone");
        assert_eq!(role_of("Volume"), None);
    }

    #[test]
    fn sections_shape_the_knobs() {
        let first = |c: &[(f32, f32)]| c.first().unwrap().1;
        let lastv = |c: &[(f32, f32)]| c.last().unwrap().1;
        // the intro opens, the outro closes
        let intro = curve(Role::Bright, "intro", "chords", 32.0, 0.6, 1);
        assert!(first(&intro) < 0.3 && lastv(&intro) > 0.55, "{intro:?}");
        let outro = curve(Role::Bright, "outro", "chords", 32.0, 0.6, 1);
        assert!(first(&outro) > 0.55 && lastv(&outro) < 0.25);
        // the breakdown rises at its end
        let bd = curve(Role::Bright, "breakdown", "chords", 32.0, 0.6, 1);
        assert!(lastv(&bd) > first(&bd) + 0.3, "{bd:?}");
        // a loop only breathes, never far from the setting
        let lp = curve(Role::Bright, "loop", "bass", 32.0, 0.5, 7);
        assert!(lp.iter().all(|p| (p.1 - 0.5).abs() <= 0.061) && lp.len() > 8);
        // everything in range and in time order
        for c in [intro, outro, bd, lp, curve(Role::Space, "verse", "lead", 64.0, 0.3, 2)] {
            assert!(c.iter().all(|p| (0.0..=1.0).contains(&p.1) && p.0 < 64.0));
            assert!(c.windows(2).all(|w| w[0].0 < w[1].0));
        }
        // the lead throws its echo at the end of each four-bar phrase
        let sp = curve(Role::Space, "verse", "lead", 64.0, 0.3, 2);
        assert!(sp.iter().any(|p| p.0 >= 15.0 && p.0 < 16.0 && p.1 > 0.4), "{sp:?}");
        // grit only moves where it means something
        assert!(curve(Role::Grit, "verse", "bass", 32.0, 0.3, 1).is_empty());
    }

    #[test]
    fn a_prechorus_winds_up_into_the_chorus() {
        let pre = curve(Role::Bright, "prechorus", "chords", 32.0, 0.5, 3);
        assert!(pre.last().unwrap().1 > pre.first().unwrap().1 + 0.35, "{pre:?}");
        let grit = curve(Role::Grit, "prechorus", "bass", 32.0, 0.3, 3);
        assert!(!grit.is_empty() && grit.last().unwrap().1 > 0.4);
        // space swells only in the last bar
        let sp = curve(Role::Space, "prechorus", "lead", 32.0, 0.3, 3);
        assert!(sp.iter().filter(|p| p.0 < 28.0).all(|p| (p.1 - 0.3).abs() < 0.01) && sp.last().unwrap().1 > 0.5, "{sp:?}");
        // a solo moves like a chorus
        assert_eq!(curve(Role::Grit, "solo", "lead", 16.0, 0.3, 1), curve(Role::Grit, "chorus", "lead", 16.0, 0.3, 1));
    }
}
