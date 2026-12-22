//! Lookout hears itself. Three ways:
//! - **measure**: what one sound is like, from a recording of it: how bright, how quickly it
//!   speaks, whether it holds, whether one key already plays a chord;
//! - **audition**: play every sound the palette can choose once, on a track of its own, and keep
//!   the measurements (`sounds.json` beside the memory file). From then on the palette goes by
//!   what a sound does, not by its name;
//! - **follow**: while a new song plays, listen along without touching the playback: read each
//!   part's meter when it should be sounding, then correct a fader that is off or replace a
//!   sound that stays silent. A fader you have moved yourself is left alone.

use crate::osc::{Arg, Daw};
use crate::palette::Family;
use crate::producer::{self, Session};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Magnitudes of a real signal's first n/2 bins (Hann window, radix-2, n = a power of two).
pub fn spectrum(x: &[f32], n: usize) -> Vec<f32> {
    let mut re: Vec<f32> = (0..n).map(|i| x.get(i).copied().unwrap_or(0.0) * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos())).collect();
    let mut im = vec![0.0f32; n];
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let step = -std::f32::consts::TAU / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (step * k as f32).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len *= 2;
    }
    (0..n / 2).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt()).collect()
}

/// (centre of the spectrum in Hz, share of the energy in 150–400 Hz) over a recording.
pub fn tone(x: &[f32], sr: f32) -> (f32, f32) {
    const N: usize = 4096;
    let (mut top, mut all, mut mud, mut energy) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    // at most 60 frames, spread over the whole recording
    let step = (x.len() / 60).max(N / 2);
    for at in (0..x.len().max(1)).step_by(step) {
        for (i, m) in spectrum(&x[at..], N).iter().enumerate().skip(2) {
            let hz = i as f64 * sr as f64 / N as f64;
            let m = *m as f64;
            top += hz * m;
            all += m;
            energy += m * m;
            if (150.0..400.0).contains(&hz) {
                mud += m * m;
            }
        }
    }
    ((top / all.max(1e-9)) as f32, (mud / energy.max(1e-12)) as f32)
}

/// Does most of it sit in the low middle, where parts blur together? (The line is a rule of
/// thumb, not yet set against real mixes.)
pub fn muddy(x: &[f32], sr: f32) -> bool {
    tone(x, sr).1 > 0.6
}

/// What one sound does when a key is held for a second.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// peak level, dBFS
    pub db: f32,
    /// centre of its spectrum, Hz
    pub bright: f32,
    /// how long it takes to speak, ms
    pub attack: f32,
    /// level just before the key is let go, against its peak (0..1)
    pub hold: f32,
    /// one key plays a chord
    pub chord: bool,
    /// a kit whose kick, snare or hat is missing
    #[serde(default)]
    pub gaps: bool,
}

impl Profile {
    pub const SILENT: Profile = Profile { db: -90.0, bright: 0.0, attack: 0.0, hold: 0.0, chord: false, gaps: false };
    pub fn silent(&self) -> bool {
        self.db < -60.0
    }
}

fn frames(x: &[f32], sr: f32) -> Vec<f32> {
    let hop = (sr / 200.0) as usize; // 5 ms
    x.chunks(hop.max(1)).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect()
}

/// How loud a recording's strong moments are, in dB (the measure `Profile::db` uses, without the
/// one freak peak).
pub fn loudness(x: &[f32], sr: f32) -> f32 {
    let mut env = frames(x, sr);
    env.sort_by(f32::total_cmp);
    20.0 * env.get(env.len() * 95 / 100).copied().unwrap_or(0.0).max(1e-5).log10()
}

/// Measure a recording of one key (a C) held for `held` seconds.
pub fn measure(x: &[f32], sr: f32, held: f32) -> Profile {
    let env = frames(x, sr);
    let peak = env.iter().fold(0.0f32, |m, v| m.max(*v));
    if peak < 1e-3 {
        return Profile::SILENT;
    }
    let from = env.iter().position(|v| *v > peak * 0.05).unwrap_or(0);
    let full = env[from..].iter().position(|v| *v > peak * 0.8).unwrap_or(0);
    let off = from + (held * 200.0) as usize;
    let late = &env[(from + (held * 160.0) as usize).min(env.len() - 1)..off.saturating_sub(10).clamp(1, env.len()).max((from + (held * 160.0) as usize).min(env.len() - 1) + 1)];
    let hold = late.iter().sum::<f32>() / late.len() as f32 / peak;
    let a = (from as f32 / 200.0 * sr) as usize;
    let b = (a + (held * sr) as usize).min(x.len());
    let (bright, _) = tone(&x[a..b], sr);
    Profile { db: 20.0 * peak.log10(), bright, attack: full as f32 * 5.0, hold, chord: chordal(&x[a..b], sr), gaps: false }
}

/// Does one C key sound a chord? Thirds right above the lowest strong C can't be its overtones.
fn chordal(x: &[f32], sr: f32) -> bool {
    const N: usize = 16384;
    let s = spectrum(&x[(x.len() / 8).min(x.len().saturating_sub(N))..], N);
    let at = |hz: f32| {
        let i = (hz * N as f32 / sr).round() as usize;
        (i.saturating_sub(1)..=i + 1).filter_map(|k| s.get(k)).fold(0.0f32, |m, v| m.max(*v))
    };
    let top = s.iter().fold(0.0f32, |m, v| m.max(*v));
    let Some(c) = (2..=6).map(|o| 32.703 * 2f32.powi(o - 1)).find(|c| at(*c) > top * 0.2) else { return false };
    // (below about 100 Hz a third is too close for this window to tell apart)
    c > 100.0 && [3.0f32, 4.0].iter().any(|t| at(c * 2f32.powf(t / 12.0)) > at(c) * 0.35)
}

/// Three hits half a second apart: the kick, the snare and the hat.
pub fn measure_kit(x: &[f32], sr: f32) -> Profile {
    let mut p = measure(x, sr, 0.4);
    if p.silent() {
        return p;
    }
    let env = frames(x, sr);
    let from = env.iter().position(|v| *v > 1e-3).unwrap_or(0);
    let hit = |i: usize| env.iter().skip(from + i * 100).take(80).fold(0.0f32, |m, v| m.max(*v));
    p.gaps = (0..3).any(|i| hit(i) < 1.5e-3);
    p.bright = tone(x, sr).0;
    p.chord = false;
    p
}

// ---- what has been measured

/// Everything measured so far, and where "bright" and "dark" start in each family.
#[derive(Debug, Default)]
pub struct Ears {
    pub heard: BTreeMap<String, Profile>,
    cuts: Vec<(Family, f32, f32)>,
}

pub fn path() -> std::path::PathBuf {
    crate::memory::path().with_file_name("sounds.json")
}

impl Ears {
    pub fn new(heard: BTreeMap<String, Profile>) -> Ears {
        let mut by: Vec<(Family, Vec<f32>)> = Vec::new();
        for (n, p) in heard.iter().filter(|x| !x.1.silent()) {
            if let Some(f) = crate::palette::family(n) {
                match by.iter_mut().find(|x| x.0 == f) {
                    Some(x) => x.1.push(p.bright),
                    None => by.push((f, vec![p.bright])),
                }
            }
        }
        let cuts = by.into_iter().filter(|x| x.1.len() >= 9).map(|(f, mut v)| {
            v.sort_by(f32::total_cmp);
            (f, v[v.len() / 4], v[v.len() * 3 / 4])
        }).collect();
        Ears { heard, cuts }
    }
    /// A sound's traits as measured, over what its name says; None = not fit for this part.
    pub fn judge(&self, part: &str, name: &str, fam: Family, named: crate::palette::Traits) -> Option<crate::palette::Traits> {
        let Some(p) = self.heard.get(name) else { return Some(named) };
        // a chord stab is for the chords, where it gets one key; never a bass or a tune
        // (one this quiet can't be brought up to the others)
        if p.silent() || p.db < -32.0 || p.gaps || p.chord && !(part == "chords" && name.contains("Stab")) {
            return None;
        }
        let mut t = named;
        if let Some((_, lo, hi)) = self.cuts.iter().find(|x| x.0 == fam) {
            t.light = if p.bright <= *lo { -1 } else if p.bright >= *hi { 1 } else { 0 };
        }
        if fam != Family::Kit {
            t.hold = if p.hold < 0.15 { -1 } else if p.hold > 0.5 { 1 } else { 0 };
        }
        Some(t)
    }
}

/// The measurements on file (read again when the file changes).
pub fn known() -> Arc<Ears> {
    static CACHE: Mutex<Option<(SystemTime, Arc<Ears>)>> = Mutex::new(None);
    let Ok(at) = std::fs::metadata(path()).and_then(|m| m.modified()) else { return Arc::new(Ears::default()) };
    let mut c = CACHE.lock().unwrap();
    if let Some((t, e)) = c.as_ref().filter(|x| x.0 == at) {
        let _ = t;
        return e.clone();
    }
    let heard = std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let e = Arc::new(Ears::new(heard));
    *c = Some((at, e.clone()));
    e
}

/// Heard to play a whole chord from one key.
pub fn one_key(name: &str) -> bool {
    known().heard.get(name).is_some_and(|p| p.chord)
}

fn save(heard: &BTreeMap<String, Profile>) -> anyhow::Result<()> {
    if let Some(d) = path().parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path().with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_string(heard)?)?;
    std::fs::rename(tmp, path())?;
    Ok(())
}

fn note_heard(name: &str, p: Profile) {
    let mut h: BTreeMap<String, Profile> = std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    h.insert(name.into(), p);
    let _ = save(&h);
}

// ---- the audition

static RUN: AtomicU64 = AtomicU64::new(0);

/// Stop listening: an audition ends after the sound it is on, a follow at once.
pub fn stop() {
    RUN.fetch_add(1, Ordering::Relaxed);
}

const EARS_TRACK: &str = "Lookout ears";

/// The output Live was last heard on, when that isn't the Windows default.
static HEARD_ON: Mutex<Option<String>> = Mutex::new(None);

/// The output Live plays to: the one named in LOOKOUT_DAW_OUT, the one it was heard on, or the
/// Windows default.
pub fn device() -> String {
    std::env::var("LOOKOUT_DAW_OUT").ok().or_else(|| HEARD_ON.lock().unwrap().clone()).unwrap_or_else(|| "default".into())
}

/// Every audio output by name.
fn outputs() -> Vec<String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    cpal::default_host().output_devices().map(|v| v.filter_map(|d| d.description().ok().map(|x| x.name().to_string())).collect()).unwrap_or_default()
}

/// Play and measure up to `limit` sounds not measured yet, on a track made for it and removed
/// afterwards. Progress is kept as it goes, so it can be stopped and carried on later.
pub fn audition(limit: usize, say: &dyn Fn(String)) -> anyhow::Result<String> {
    let run = RUN.fetch_add(1, Ordering::Relaxed) + 1;
    let mut heard = known().heard.clone();
    let todo: Vec<(&'static str, Family)> = crate::palette::by_turns().into_iter().filter(|x| !heard.contains_key(x.0)).take(limit).collect();
    let total = crate::palette::by_turns().len();
    if todo.is_empty() {
        return Ok(format!("all {total} sounds are measured already"));
    }
    producer::stop_song();
    let d = Daw::connect()?;
    d.query("/live/application/get/version", &[])?;
    let playing = d.query("/live/song/get/is_playing", &[])?.first().and_then(|a| a.as_i32()).unwrap_or(0) != 0;
    anyhow::ensure!(!playing, "Live is playing: say \"stop\" first, so only the sounds are heard");
    let tempo = d.query("/live/song/get/tempo", &[])?.first().and_then(|a| a.as_f32()).unwrap_or(120.0);
    // never at the cost of a track of yours
    let names = producer::track_names(&d)?;
    anyhow::ensure!(names.len() < producer::track_limit() || names.iter().any(|n| n == EARS_TRACK), "Live is at its {} track limit: listening to the sounds needs one free track (an empty new set is best)", producer::track_limit());
    let (track, _) = producer::ensure_track(&d, EARS_TRACK)?;
    let t = Arg::Int(track as i32);
    say(format!("listening to {} sounds, about {:.0} min: keep other sound off; say \"stop\" to end early (progress is kept)", todo.len(), (todo.len() as f32 * 3.2 / 60.0).max(1.0)));
    let result = (|| -> anyhow::Result<(usize, usize)> {
        d.send("/live/track/set/solo", &[t.clone(), Arg::Int(1)])?;
        let beat = tempo / 60.0; // beats in a second
        let (mut done, mut silent) = (0usize, 0usize);
        let mut quiet: Vec<&str> = Vec::new();
        let mut wrote = None;
        for (i, (name, fam)) in todo.iter().enumerate() {
            if RUN.load(Ordering::Relaxed) != run {
                break;
            }
            let kind = match fam { Family::Kit => 0, Family::Bass => 1, _ => 2 };
            if wrote != Some(kind) {
                let n = |pitch: u8, at: f32, len: f32| producer::Note { pitch, start: at * beat, dur: len * beat, vel: 100 };
                let notes = match kind {
                    0 => vec![n(36, 0.0, 0.3), n(38, 0.5, 0.3), n(42, 1.0, 0.3)],
                    1 => vec![n(36, 0.0, 1.0)],
                    _ => vec![n(60, 0.0, 1.0)],
                };
                producer::write_clip(&d, track, 0, 32.0, "Lookout ears", &notes)?;
                wrote = Some(kind);
            }
            let cat = if kind == 0 { "drums" } else { "sounds" };
            let got = match producer::swap_sound(&d, track, &format!("{cat}:{name}")) {
                Ok(g) => g,
                Err(_) => continue, // not in this edition of Live
            };
            if !got.eq_ignore_ascii_case(name) {
                continue; // Live gave the nearest name: not this sound
            }
            std::thread::sleep(Duration::from_millis(250));
            let play = |on: &str| -> anyhow::Result<(Vec<f32>, f32)> {
                let mut fired = false;
                let got = crate::mixcheck::record(on, 1.8, || {
                    if !fired {
                        let _ = d.send("/live/clip/fire", &[t.clone(), Arg::Int(0)]);
                        fired = true;
                    }
                    true
                });
                d.send("/live/song/stop_playing", &[])?;
                got
            };
            let quiet_take = |x: &[f32]| x.iter().all(|v| v.abs() < 1e-3);
            let (mut x, mut sr) = play(&device())?;
            // nothing yet, twice: Live may be playing to another output than Windows' own
            if done == quiet.len() && quiet.len() == 1 && quiet_take(&x) && std::env::var_os("LOOKOUT_DAW_OUT").is_none() {
                for o in outputs() {
                    if let Ok(got) = play(&o).map_err(|_| ()) {
                        if !quiet_take(&got.0) {
                            say(format!("Live is playing to {o}: listening there"));
                            *HEARD_ON.lock().unwrap() = Some(o);
                            (x, sr) = got;
                            // the first one wasn't silent, it was missed: next time
                            quiet.clear();
                            break;
                        }
                    }
                }
            }
            let p = if kind == 0 { measure_kit(&x, sr) } else { measure(&x, sr, 1.0) };
            if p.silent() {
                quiet.push(name);
                // one silent sound is a fact about it; several in a row, about the speakers
                anyhow::ensure!(quiet.len() < 5, "heard nothing five times running, on any output: is Live's sound on? (Live's Settings → Audio)");
            } else {
                silent += quiet.len();
                for q in quiet.drain(..) {
                    heard.insert(q.into(), Profile::SILENT);
                }
                heard.insert(name.to_string(), p);
            }
            done += 1;
            if done % 10 == 0 {
                save(&heard)?;
                say(format!("heard {} of {}: {name}", i + 1, todo.len()));
            }
        }
        save(&heard)?;
        Ok((done, silent))
    })();
    // leave the set as it was
    let _ = d.send("/live/song/stop_playing", &[]);
    if let Ok(Some(i)) = producer::find_track(&d, EARS_TRACK) {
        let _ = d.send("/live/song/delete_track", &[Arg::Int(i as i32)]);
    }
    let (done, silent) = result?;
    let odd = heard.values().filter(|p| !p.silent() && (p.chord || p.gaps)).count();
    Ok(format!("measured {done} sounds{}; {} of {total} known now{}", if silent > 0 { format!(" ({silent} silent)") } else { String::new() }, heard.len(), if odd > 0 { format!(", {odd} left out (chords on one key, or kits with a missing drum)") } else { String::new() }))
}

// ---- listening along

/// A part's meter readings while it should have been sounding.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Along {
    pub part: String,
    pub reads: Vec<f32>,
}

impl Along {
    /// Mean level while it sounds, or None before it has had a fair chance (6 readings).
    fn level(&self) -> Option<f32> {
        if self.reads.len() < 6 {
            return None;
        }
        let on: Vec<f32> = self.reads.iter().copied().filter(|v| *v > 0.02).collect();
        Some(if on.is_empty() { 0.0 } else { on.iter().sum::<f32>() / on.len() as f32 })
    }
}

/// What to do about what was heard: faders to move, and parts that never made a sound.
pub fn verdict(along: &[Along], muted: &[String]) -> (Vec<(String, f32, String)>, Vec<String>) {
    let dead: Vec<String> = along.iter().filter(|a| a.level() == Some(0.0) && !muted.contains(&a.part)).map(|a| a.part.clone()).collect();
    let h = crate::mixcheck::Heard {
        levels: along.iter().filter_map(|a| a.level().filter(|l| *l > 0.0).map(|l| (a.part.clone(), l))).collect(),
        peaks: along.iter().map(|a| (a.part.clone(), a.reads.iter().fold(0.0f32, |m, v| m.max(*v)))).collect(),
        ..Default::default()
    };
    (crate::mixcheck::fixes(&h, muted), dead)
}

/// Listen along to what was just built, for up to a minute and a half, and put right what is
/// off. Its own thread; a new song, a change or "stop" ends it. `tell` gets one line at the end.
pub fn follow(sess: &Session, tell: impl Fn(String) + Send + 'static) {
    if std::env::var_os("LOOKOUT_NO_EARS").is_some() {
        return;
    }
    let run = RUN.fetch_add(1, Ordering::Relaxed) + 1;
    let sess = sess.clone();
    std::thread::spawn(move || {
        if let Some(line) = listen_along(&sess, run) {
            tell(line);
        }
    });
}

fn listen_along(sess: &Session, run: u64) -> Option<String> {
    let when = producer::sounding(sess);
    let mut parts: Vec<Along> = ["drums", "break", "bass", "chords", "lead", "sample"].iter().filter(|p| when.iter().any(|w| w.2.contains(p))).map(|p| Along { part: p.to_string(), ..Default::default() }).collect();
    let total = when.last()?.1;
    let names = Daw::connect().ok().and_then(|d| producer::track_names(&d).ok())?;
    let track = |p: &str| names.iter().position(|n| n.eq_ignore_ascii_case(&format!("Lookout {p}")));
    parts.retain(|p| track(&p.part).is_some());
    let live = || RUN.load(Ordering::Relaxed) == run;
    let start = Instant::now();
    let (mut turn, mut idle) = (0usize, 0);
    let mut listen = || -> bool {
        // everything has been heard long enough, or it's time to say so
        if !live() || idle >= 8 || parts.iter().all(|p| p.reads.len() >= 14) {
            return false;
        }
        // one question per connection, so a request of yours never waits for this
        let Some(p) = (0..parts.len()).map(|k| (turn + k) % parts.len()).find(|i| parts[*i].reads.len() < 14) else { return false };
        turn = p + 1;
        let Ok(d) = Daw::connect() else { return true };
        let Some(at) = d.query("/live/song/get/current_song_time", &[]).ok().and_then(|v| v.first().and_then(|a| a.as_f32())) else { return true };
        // a loop goes round; a song runs through once
        let at = if sess.song.is_empty() { at % total } else { at };
        let on = when.iter().find(|w| at >= w.0 + 0.5 && at < w.1 - 0.5);
        if !on.is_some_and(|w| w.2.contains(&parts[p].part.as_str())) {
            return true;
        }
        let t = Arg::Int(track(&parts[p].part).unwrap_or(0) as i32);
        if let Some(l) = d.query("/live/track/get/output_meter_level", &[t]).ok().and_then(|v| v.get(1).and_then(|a| a.as_f32())) {
            if l < 0.001 && d.query("/live/song/get/is_playing", &[]).ok().and_then(|v| v.first().and_then(|a| a.as_i32())) == Some(0) {
                idle += 1; // stopped: not silence
                return true;
            }
            parts[p].reads.push(l);
        }
        true
    };
    let mix = crate::mixcheck::record(&device(), 90.0, &mut listen);
    // no recording device? the meters still tell
    if mix.is_err() {
        while start.elapsed().as_secs() < 90 && listen() {
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    if !live() {
        return None;
    }
    // the song may have been changed while we listened: work from what's there now
    let mut now = Session::load().filter(|s| s.spec.seed == sess.spec.seed && s.song == sess.song)?;
    let muted: Vec<String> = now.muted.iter().cloned().collect();
    let (todo, dead) = verdict(&parts, &muted);
    let mut said = Vec::new();
    let d = Daw::connect().ok()?;
    for (p, dv, why) in todo {
        let Some(t) = track(&p) else { continue };
        let base = producer::base_mix(now.spec.style, &p)[0];
        let set = (base + now.mix.get(&p).map(|m| m[0]).unwrap_or(0.0)).clamp(0.0, 1.0);
        let is = d.query("/live/track/get/volume", &[Arg::Int(t as i32)]).ok().and_then(|v| v.get(1).and_then(|a| a.as_f32()));
        // moved by hand: yours
        if is.is_none_or(|v| (v - set).abs() > 0.015) {
            continue;
        }
        let m = now.mix.entry(p.clone()).or_insert([0.0; 3]);
        m[0] = (m[0] + dv).clamp(-0.4, 0.3);
        let _ = d.send("/live/track/set/volume", &[Arg::Int(t as i32), Arg::Float((base + m[0]).clamp(0.0, 1.0))]);
        said.push(format!("{p} {} ({why})", if dv > 0.0 { "up" } else { "down" }));
    }
    for p in dead {
        let old = now.sounds.get(&p).or(now.spec.roll.as_ref().and_then(|r| r.sounds.get(&p))).cloned();
        let bare = old.as_deref().map(|s| s.split_once(':').map(|x| x.1).unwrap_or(s).to_string()).unwrap_or_default();
        // a sound you asked for by name stays, silent or not: you may be setting it up
        if now.sounds.contains_key(&p) || p == "break" || now.spec.roll.is_none() {
            said.push(format!("{p}: {bare} makes no sound"));
            continue;
        }
        if crate::palette::family(&bare).is_some() {
            note_heard(&bare, Profile::SILENT);
        }
        let Some(new) = crate::theory::another_sound(&now.spec, &p) else { continue };
        if let Some(t) = track(&p).filter(|t| producer::swap_sound(&d, *t, &new).is_ok()) {
            let _ = t;
            now.spec.roll.as_mut().unwrap().sounds.insert(p.clone(), new.clone());
            crate::theory::remember(&crate::theory::fingerprint(&now.spec));
            said.push(format!("{p}: {bare} made no sound, now {}", new.split_once(':').map(|x| x.1).unwrap_or(&new)));
        }
    }
    now.save();
    if let Ok((x, sr)) = &mix {
        let clipped = x.iter().filter(|v| v.abs() >= 0.999).count();
        if clipped > 20 {
            said.push("the output is clipping: say \"fix the mix\"".into());
        }
        if x.len() as f32 > sr * 8.0 && muddy(x, *sr) {
            said.push("a lot of it sits at 150–400 Hz, which can sound muddy: try \"brighter\"".into());
        }
    }
    let heard: Vec<&str> = parts.iter().filter(|p| p.level().is_some()).map(|p| p.part.as_str()).collect();
    if heard.is_empty() {
        return None;
    }
    Some(if said.is_empty() { format!("I listened back: {} sit well together", heard.join(", ")) } else { format!("I listened back: {}", said.join("; ")) })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    /// Tones at these frequencies, shaped by `env`, after 0.2 s of nothing.
    fn play(hz: &[f32], env: impl Fn(f32) -> f32) -> Vec<f32> {
        (0..(SR * 1.8) as usize).map(|i| {
            let t = i as f32 / SR - 0.2;
            if t < 0.0 { 0.0 } else { hz.iter().map(|f| (std::f32::consts::TAU * f * t).sin()).sum::<f32>() * 0.2 * env(t) }
        }).collect()
    }

    #[test]
    fn a_pad_a_pluck_and_a_chord_measure_as_such() {
        let c = 261.63f32;
        let held = |t: f32| if t < 1.0 { (t / 0.3).min(1.0) } else { 0.0 };
        let pad = measure(&play(&[c, 2.0 * c, 3.0 * c], held), SR, 1.0);
        assert!(pad.hold > 0.8 && pad.attack > 150.0 && !pad.chord, "{pad:?}");
        let pluck = measure(&play(&[c, 2.0 * c, 5.0 * c], |t| (-t * 9.0).exp()), SR, 1.0);
        assert!(pluck.hold < 0.1 && pluck.attack < 30.0 && !pluck.chord, "{pluck:?}");
        assert!(pluck.bright > pad.bright);
        let minor = measure(&play(&[c, c * 1.1892, c * 1.4983], held), SR, 1.0);
        assert!(minor.chord, "{minor:?}");
        assert!(measure(&vec![0.0; 80000], SR, 1.0).silent());
        // a mix piled up in the low middle, and one spread out
        assert!(muddy(&play(&[180.0, 220.0, 262.0, 330.0, 1200.0], held), SR));
        assert!(!muddy(&play(&[55.0, 110.0, 330.0, 880.0, 3000.0], held), SR));
    }

    #[test]
    fn a_kit_with_a_missing_drum_is_noticed() {
        let hits = |on: [bool; 3]| -> Vec<f32> {
            (0..(SR * 1.8) as usize).map(|i| {
                let t = i as f32 / SR - 0.1;
                (0..3).filter(|k| on[*k]).map(|k| {
                    let u = t - k as f32 * 0.5;
                    if u < 0.0 { 0.0 } else { (std::f32::consts::TAU * [60.0, 220.0, 7000.0][k] * u).sin() * (-u * 20.0).exp() * 0.5 }
                }).sum()
            }).collect()
        };
        assert!(!measure_kit(&hits([true; 3]), SR).gaps);
        assert!(measure_kit(&hits([true, false, true]), SR).gaps);
    }

    #[test]
    fn measured_beats_named() {
        let pads: Vec<&str> = crate::palette::by_turns().into_iter().filter(|x| x.1 == Family::Pad).map(|x| x.0).take(12).collect();
        let heard = pads.iter().enumerate().map(|(i, n)| (n.to_string(), Profile { db: -12.0, bright: 300.0 + 200.0 * i as f32, attack: 50.0, hold: if i == 5 { 0.05 } else { 0.9 }, chord: i == 6, gaps: false })).collect();
        let e = Ears::new(heard);
        let named = crate::palette::Traits { light: 1, ..Default::default() };
        let t = |i: usize| e.judge("chords", pads[i], Family::Pad, named);
        assert_eq!(t(0).unwrap().light, -1);
        assert_eq!(t(11).unwrap().light, 1);
        assert_eq!(t(5).unwrap().hold, -1); // a "pad" that dies away
        assert!(t(6).is_none()); // plays chords
        let stab = Profile { db: -12.0, bright: 900.0, attack: 5.0, hold: 0.1, chord: true, gaps: false };
        let e2 = Ears::new([("House Stab".to_string(), stab)].into());
        assert!(e2.judge("chords", "House Stab", Family::Pluck, named).is_some());
        assert!(e2.judge("lead", "House Stab", Family::Pluck, named).is_none());
        assert_eq!(e.judge("chords", "Never Heard Pad", Family::Pad, named), Some(named));
    }

    #[test]
    fn listening_along_finds_what_is_off() {
        let a = |p: &str, l: f32, n: usize| Along { part: p.into(), reads: vec![l; n] };
        let (todo, dead) = verdict(&[a("drums", 0.8, 10), a("bass", 0.25, 10), a("chords", 0.0, 10), a("lead", 0.0, 3)], &[]);
        assert!(todo.iter().any(|x| x.0 == "bass" && x.1 > 0.0));
        // the lead hasn't had its turn yet: that isn't silence
        assert_eq!(dead, ["chords"]);
        // rests between notes don't count as quiet
        let mut gappy = a("bass", 0.68, 6);
        gappy.reads.extend([0.0; 6]);
        assert!(verdict(&[a("drums", 0.8, 10), gappy], &[]).0.is_empty());
        assert!(verdict(&[a("chords", 0.0, 10)], &["chords".into()]).1.is_empty());
    }
}
