//! The producer checks its own mix by ear: while a sketch plays, record what Live sends to the
//! speakers (loopback) and read every Lookout track's meter, then measure tempo, key, loudness,
//! clipping and low end, compare each part's level with where the style wants it, and nudge the
//! faders that are off. Fixes go into the session's mix, so later changes keep them.

use crate::osc::{Arg, Daw};
use crate::producer::{base_mix, sketch, Session};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What one listen found.
#[derive(Debug, Clone, Default)]
pub struct Heard {
    pub secs: f32,
    pub peak: f32,
    pub rms_db: f32,
    pub clipped: usize,
    /// share of the energy below ~150 Hz (0..1)
    pub low_share: f32,
    pub bpm: Option<(f32, f32)>,
    pub key: Option<String>,
    /// energy per pitch class (C first), broadband noise (drums) taken out frame by frame
    pub chroma: [f32; 12],
    /// onset envelope at 100 Hz, for checking a known tempo
    pub env: Vec<f32>,
    /// part -> loudest meter reading
    pub peaks: Vec<(String, f32)>,
    /// part -> mean meter level while playing
    pub levels: Vec<(String, f32)>,
    /// a heavy band: its guitars are as much the song as the bass is
    pub riffs: bool,
}

/// Where each part's meter should sit relative to the loudest rhythm part (drums or break).
fn target(part: &str) -> f32 {
    match part {
        "drums" | "break" | "kick" => 1.0,
        "bass" => 0.85,
        "chords" => 0.6,
        _ => 0.65,
    }
}

/// Record what an output plays for `secs`, or until `poll` (called about eight times a second)
/// returns false.
pub fn record(device: &str, secs: f32, mut poll: impl FnMut() -> bool) -> anyhow::Result<(Vec<f32>, f32)> {
    use cpal::traits::{DeviceTrait, StreamTrait};
    let dev = crate::alerts::find_output(device)?;
    let cfg = dev.default_output_config()?;
    let sr = cfg.sample_rate() as f32;
    let ch = cfg.channels() as usize;
    let buf: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
    let b2 = buf.clone();
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => dev.build_input_stream(
            cfg.into(),
            move |d: &[f32], _| {
                let mut b = b2.lock().unwrap();
                b.extend(d.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32));
            },
            |e| eprintln!("mix check: {e}"),
            None,
        )?,
        cpal::SampleFormat::I16 => dev.build_input_stream(
            cfg.into(),
            move |d: &[i16], _| {
                let mut b = b2.lock().unwrap();
                b.extend(d.chunks(ch).map(|f| f.iter().map(|x| *x as f32 / 32768.0).sum::<f32>() / ch as f32));
            },
            |e| eprintln!("mix check: {e}"),
            None,
        )?,
        f => anyhow::bail!("can't record {f:?} audio"),
    };
    stream.play()?;
    let start = Instant::now();
    while start.elapsed().as_secs_f32() < secs {
        if !poll() {
            break;
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    drop(stream);
    let v = std::mem::take(&mut *buf.lock().unwrap());
    Ok((v, sr))
}

fn lp(x: &[f32], sr: f32, hz: f32) -> Vec<f32> {
    let a = 1.0 - (-2.0 * std::f32::consts::PI * hz / sr).exp();
    let mut y = 0.0;
    x.iter().map(|v| {
        y += a * (v - y);
        y
    }).collect()
}

/// Loudness, clipping, low end, tempo and key of a mono recording.
pub fn analyse(x: &[f32], sr: f32) -> Heard {
    let mut h = Heard { secs: x.len() as f32 / sr, ..Default::default() };
    if x.is_empty() {
        return h;
    }
    h.peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    h.clipped = x.iter().filter(|v| v.abs() >= 0.999).count();
    let total = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).max(1e-12);
    h.rms_db = 10.0 * total.log10();
    let low = lp(&lp(x, sr, 150.0), sr, 150.0);
    h.low_share = (low.iter().map(|v| v * v).sum::<f32>() / x.len() as f32 / total).min(1.0);
    // tempo: onset envelope at 100 Hz (rise in energy per 10 ms), through the jam's tempo finder
    let hop = (sr / 100.0) as usize;
    let energy: Vec<f32> = x.chunks(hop.max(1)).map(|c| c.iter().map(|v| v * v).sum::<f32>().sqrt()).collect();
    let env: Vec<f32> = energy.windows(2).map(|w| (w[1] - w[0]).max(0.0)).collect();
    h.bpm = crate::jam::tempo(&env, 100.0).map(|(b, c, _)| (b, c));
    h.env = env;
    // key: energy at each note from E2 to C6 (Goertzel on a 4x-decimated signal), folded into
    // pitch classes, through the overlay's key finder
    let dec: Vec<f32> = lp(x, sr, 2500.0).iter().step_by(4).copied().collect();
    let dsr = sr / 4.0;
    let mut chroma = [0.0f32; 12];
    let frame = (dsr * 0.5) as usize;
    let coeffs: Vec<f32> = (40..=84u8).map(|m| 2.0 * (2.0 * std::f32::consts::PI * 440.0 * 2f32.powf((m as f32 - 69.0) / 12.0) / dsr).cos()).collect();
    for c in dec.chunks(frame.max(1)) {
        let mut fc = [0.0f32; 12];
        for (k, coeff) in coeffs.iter().enumerate() {
            let (mut s1, mut s2) = (0.0f32, 0.0f32);
            for v in c {
                let s0 = v + coeff * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            // square-rooted so one loud bass note doesn't decide the key
            fc[(40 + k) % 12] += (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0).sqrt().sqrt();
        }
        // drums and noise light up every pitch class about equally: take the frame's median out
        let mut sorted = fc;
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let floor = (sorted[5] + sorted[6]) / 2.0;
        for (i, v) in fc.iter().enumerate() {
            chroma[i] += (v - floor).max(0.0);
        }
    }
    h.chroma = chroma;
    h.key = crate::live::KeyTracker::from_chroma(chroma).key();
    h
}

/// Same key, or its relative (A minor = C major)?
#[cfg(test)]
pub fn same_key(a: &str, b: &str) -> bool {
    let (Some((ra, ma)), Some((rb, mb))) = (crate::producer::parse_key(a), crate::producer::parse_key(b)) else { return false };
    if ma == mb {
        return ra == rb;
    }
    let (minor, major) = if ma { (ra, rb) } else { (rb, ra) };
    (minor + 3) % 12 == major
}

/// Share of the pitched energy that falls inside a scale (pitch classes, root already added).
pub fn in_key(chroma: &[f32; 12], scale: &[usize]) -> f32 {
    let total: f32 = chroma.iter().sum::<f32>().max(1e-9);
    scale.iter().map(|pc| chroma[pc % 12]).sum::<f32>() / total
}

/// How well an onset envelope (100 Hz) pulses at `bpm` (or half / double): its autocorrelation
/// at that beat length against the strongest one between 60 and 200 BPM. 1.0 = the best fit.
pub fn tempo_fit(env: &[f32], bpm: f32) -> f32 {
    let n = env.len();
    if n < 400 {
        return 0.0;
    }
    let mean = env.iter().sum::<f32>() / n as f32;
    let x: Vec<f32> = env.iter().map(|v| v - mean).collect();
    let ac = |lag: usize| if lag + 10 >= n { 0.0 } else { (0..n - lag).map(|i| x[i] * x[i + lag]).sum::<f32>() / (n - lag) as f32 };
    let at = |b: f32| {
        let lag = 6000.0 / b;
        // the beat length rarely lands on a whole 10 ms frame: take the best neighbour
        [lag.floor() as usize, lag.round() as usize, lag.ceil() as usize].iter().map(|l| ac(*l)).fold(f32::MIN, f32::max)
    };
    let best = (30..=100).map(ac).fold(1e-9f32, f32::max);
    let want = [bpm, bpm / 2.0, bpm * 2.0].iter().filter(|b| (55.0..=210.0).contains(*b)).map(|b| at(*b)).fold(f32::MIN, f32::max);
    (want / best).clamp(0.0, 1.0)
}

/// Does a heard tempo match (also at half or double time)?
#[cfg(test)]
pub fn same_tempo(heard: f32, want: f32) -> bool {
    [0.5, 1.0, 2.0].iter().any(|k| (heard * k - want).abs() / want < 0.03)
}

/// Fader changes for one listen: (part, change, why).
pub fn fixes(h: &Heard, muted: &[String]) -> Vec<(String, f32, String)> {
    let mut out = Vec::new();
    let level = |p: &str| h.levels.iter().find(|x| x.0 == p).map(|x| x.1);
    let reference = ["drums", "break"].iter().filter_map(|p| level(p)).fold(0.0f32, f32::max);
    if h.peak >= 0.999 && h.clipped > 20 {
        for (p, _) in &h.levels {
            out.push((p.clone(), -0.05, format!("clipping ({} samples at full scale)", h.clipped)));
        }
        return out;
    }
    for (p, l) in &h.levels {
        if muted.contains(p) {
            continue;
        }
        if h.peaks.iter().any(|(q, pk)| q == p && *pk >= 0.995) {
            out.push((p.clone(), -0.05, "its meter hits the top".into()));
            continue;
        }
        if *l < 0.02 && reference > 0.1 {
            out.push((p.clone(), 0.1, "barely heard".into()));
            continue;
        }
        if reference < 0.05 || p == "drums" || p == "kick" || p == "break" && level("drums").is_none() {
            continue;
        }
        // a break beside a kit is a texture behind it, or its equal (jungle): both are fine
        let ratio = l / reference / if h.riffs && p == "chords" { target("bass") } else { target(p) };
        if p == "break" && (0.3..1.3).contains(&ratio) {
            continue;
        }
        if ratio < 0.5 {
            out.push((p.clone(), 0.08, format!("buried ({:.0}% of where it should sit)", ratio * 100.0)));
        } else if ratio < 0.75 {
            out.push((p.clone(), 0.04, format!("a bit low ({:.0}%)", ratio * 100.0)));
        } else if ratio > 1.6 {
            out.push((p.clone(), -0.08, format!("on top of everything ({:.0}%)", ratio * 100.0)));
        } else if ratio > 1.3 {
            out.push((p.clone(), -0.04, format!("a bit loud ({:.0}%)", ratio * 100.0)));
        }
    }
    // (the low end is reported, not acted on: laptop speakers and Windows sound effects can cut
    // the lows before the loopback hears them)
    out
}

/// Play the current sketch, listen, and (if `fix`) correct the faders, up to `passes` times.
/// `device`: the output Live plays to (part of its name; "default" = the Windows default).
pub fn check(sess: &mut Session, device: &str, secs: f32, fix: bool, passes: usize, by_part: bool) -> anyhow::Result<String> {
    let d = Daw::connect()?;
    let parts: Vec<String> = sketch(&sess.spec).parts.iter().map(|p| p.name.to_string()).collect();
    let names = crate::producer::track_names(&d)?;
    // only parts with a clip in this section's scene (a verse may have no lead)
    let tracks: Vec<(String, usize)> = parts
        .iter()
        .filter_map(|p| names.iter().position(|n| n.eq_ignore_ascii_case(&format!("Lookout {p}"))).map(|i| (p.clone(), i)))
        .filter(|(_, t)| d.query("/live/clip_slot/get/has_clip", &[Arg::Int(*t as i32), Arg::Int(sess.slot as i32)]).ok().and_then(|v| v.get(2).and_then(|a| a.as_i32())) == Some(1))
        .collect();
    anyhow::ensure!(!tracks.is_empty(), "no Lookout tracks in Live: build a sketch first");
    // play the section from the start so the whole loop is heard
    let playing = d.query("/live/song/get/is_playing", &[])?.first().and_then(|a| a.as_i32()).unwrap_or(0) == 1;
    d.send("/live/scene/fire", &[Arg::Int(sess.slot as i32)])?;
    if !playing {
        std::thread::sleep(Duration::from_millis(300));
    }
    std::thread::sleep(Duration::from_millis(1200)); // the launch waits for the next bar
    if let Some(t) = crate::audio::trouble(&d) {
        anyhow::bail!(t);
    }
    // no sound there? Live may be playing to another output
    let mut device = device.to_string();
    if record(&device, 0.6, || true).map(|(x, _)| crate::audio::silent(&x)).unwrap_or(true) {
        if let Some(o) = crate::audio::find_live() {
            device = o;
        }
    }
    let loop_secs = sess.spec.bars as f32 * 4.0 * 60.0 / sess.spec.bpm;
    let secs = if secs > 0.0 { secs } else { loop_secs.clamp(6.0, 16.0) };
    let mut report = Vec::new();
    let mut total: Vec<(String, f32)> = Vec::new();
    for pass in 0..passes.max(1) {
        let mut sums: Vec<(f32, usize, f32)> = vec![(0.0, 0, 0.0); tracks.len()];
        let (x, sr) = record(&device, secs, || {
            for (i, (_, t)) in tracks.iter().enumerate() {
                if let Ok(v) = d.query("/live/track/get/output_meter_level", &[Arg::Int(*t as i32)]) {
                    if let Some(l) = v.get(1).and_then(|a| a.as_f32()) {
                        sums[i].0 += l;
                        sums[i].1 += 1;
                        sums[i].2 = sums[i].2.max(l);
                    }
                }
            }
            true
        })?;
        let mut h = analyse(&x, sr);
        h.levels = tracks.iter().zip(&sums).map(|((p, _), (s, n, _))| (p.clone(), s / (*n).max(1) as f32)).collect();
        h.riffs = crate::heavy::of(&sess.spec).is_some();
        h.peaks = tracks.iter().zip(&sums).map(|((p, _), (_, _, m))| (p.clone(), *m)).collect();
        if x.is_empty() || h.rms_db < -60.0 {
            anyhow::bail!("heard silence from \"{device}\": the part may be muted, or Windows is (say \"no sound\" and I'll look for it)");
        }
        // tempo: does the sound pulse at the sketch's tempo? (a free guess at a jungle break
        // easily lands on 2/3 of it, so the known tempo is tested directly)
        let fit = tempo_fit(&h.env, sess.spec.bpm);
        let guess = h.bpm.map(|(b, _)| format!(", free guess {b:.0}")).unwrap_or_default();
        let tempo = if fit >= 0.7 { format!("pulses at {:.0} BPM ✓ ({:.0}% fit{guess})", sess.spec.bpm, fit * 100.0) } else { format!("weak pulse at {:.0} BPM ({:.0}% fit{guess}) — check timing by ear", sess.spec.bpm, fit * 100.0) };
        // key: how much of what's pitched is in the sketch's scale
        let scale = allowed(sess);
        let ink = in_key(&h.chroma, &scale);
        let heard = h.key.clone().map(|k| format!(", sounds like {k}")).unwrap_or_default();
        let csum: f32 = h.chroma.iter().sum::<f32>().max(1e-9);
        let stray = (0..12).filter(|pc| !scale.contains(pc)).max_by(|a, b| h.chroma[*a].partial_cmp(&h.chroma[*b]).unwrap()).map(|pc| format!(", most outside it: {} {:.0}%", crate::producer::NAMES[pc], h.chroma[pc] / csum * 100.0)).unwrap_or_default();
        let key = if ink >= 0.7 { format!("{:.0}% in {} ✓{heard}{stray}", ink * 100.0, sess.spec.key_name()) } else { format!("only {:.0}% in {}{heard}{stray} — check by ear", ink * 100.0, sess.spec.key_name()) };
        report.push(format!(
            "pass {}: {:.1} s, peak {:.2}{}, {:.1} dBFS RMS, {:.0}% under 150 Hz, {tempo}, {key}",
            pass + 1,
            h.secs,
            h.peak,
            if h.clipped > 0 { format!(" ({} clipped)", h.clipped) } else { String::new() },
            h.rms_db,
            h.low_share * 100.0
        ));
        report.push(format!("  levels: {}", h.levels.iter().map(|(p, l)| format!("{p} {l:.2}")).collect::<Vec<_>>().join(", ")));
        let muted: Vec<String> = sess.muted.iter().cloned().collect();
        let todo = fixes(&h, &muted);
        if todo.is_empty() {
            report.push("  balance ✓ nothing to fix".into());
            break;
        }
        for (p, dv, why) in &todo {
            report.push(format!("  {p}: {why} → {}{:.2}", if *dv > 0.0 { "+" } else { "" }, dv));
        }
        if !fix {
            report.push("  (not changed: pass fix=true to apply)".into());
            break;
        }
        for (p, dv, _) in &todo {
            let m = sess.mix.entry(p.clone()).or_insert([0.0; 3]);
            m[0] = (m[0] + dv).clamp(-0.4, 0.3);
            if let Some((_, t)) = tracks.iter().find(|x| &x.0 == p) {
                let vol = (base_mix(sess.spec.style, p)[0] + m[0]).clamp(0.0, 1.0);
                d.send("/live/track/set/volume", &[Arg::Int(*t as i32), Arg::Float(vol)])?;
            }
            match total.iter_mut().find(|x| &x.0 == p) {
                Some(x) => x.1 += dv,
                None => total.push((p.clone(), *dv)),
            }
        }
        sess.save();
    }
    if by_part {
        match part_check(&d, sess, &device, &tracks) {
            Ok((lines, heard)) => {
                report.extend(lines);
                for (p, dv, why) in low_end(&heard).into_iter().filter(|_| fix) {
                    // too much bottom in the chords is the EQ's job, not the fader's
                    if let (true, Some((_, t))) = (p == "chords", tracks.iter().find(|x| x.0 == p)) {
                        let e = sess.desk.entry(p.clone()).or_insert([0.0; 4]);
                        e[0] = (e[0] - 3.0).max(-12.0);
                        sess.remix = [p.clone()].into();
                        let devs = crate::producer::devices(&d, *t);
                        crate::engineer::desk_on(&d, sess, &p, *t, &devs);
                        report.push(format!("  {p}: lows down 3 dB: {why}"));
                        sess.save();
                        continue;
                    }
                    let m = sess.mix.entry(p.clone()).or_insert([0.0; 3]);
                    m[0] = (m[0] + dv).clamp(-0.4, 0.3);
                    if let Some((_, t)) = tracks.iter().find(|x| x.0 == p) {
                        d.send("/live/track/set/volume", &[Arg::Int(*t as i32), Arg::Float((base_mix(sess.spec.style, &p)[0] + m[0]).clamp(0.0, 1.0))])?;
                    }
                    report.push(format!("  {p} down a little: {why}"));
                    sess.save();
                }
            }
            Err(e) => report.push(format!("part by part: {e}")),
        }
    }
    if !total.is_empty() {
        report.push(format!("changed: {} (saved in the session)", total.iter().map(|(p, v)| format!("{p} {}{v:.2}", if *v > 0.0 { "+" } else { "" })).collect::<Vec<_>>().join(", ")));
    }
    Ok(report.join("\n"))
}

/// One part heard on its own.
#[derive(Debug, Clone)]
pub struct PartHeard {
    pub part: String,
    pub in_key: f32,
    pub stray: Option<(usize, f32)>,
    /// low-band energy (below ~150 Hz), linear
    pub low: f32,
    pub low_share: f32,
    /// Live's meter for the track while it played alone (0..1)
    pub meter: f32,
    /// how loud it is on its own, in dB
    pub db: f32,
}

/// The pitch classes a part of this sketch may sound: its scale, or for a riff the notes it really
/// plays (heavy music leaves the scale on purpose).
fn allowed(sess: &Session) -> Vec<usize> {
    if crate::heavy::of(&sess.spec).is_none() {
        return sess.spec.scale().iter().map(|pc| (*pc as usize + sess.spec.root as usize) % 12).collect();
    }
    let mut v: Vec<usize> = sketch(&sess.spec).parts.iter().filter(|p| p.name != "drums" && p.name != "kick").flat_map(|p| p.notes.iter().map(|n| n.pitch as usize % 12).collect::<Vec<_>>()).collect();
    v.sort();
    v.dedup();
    v
}

/// What to say about the parts heard alone: who strays out of key, who owns the low end.
pub fn part_notes(heard: &[PartHeard], key: &str, swap: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    let mut out = Vec::new();
    for h in heard {
        if h.meter < 0.02 {
            out.push(format!("  {}: silent on its own — no instrument, or muted", h.part));
            continue;
        }
        let stray = h.stray.map(|(pc, sh)| format!(" (most outside: {} {:.0}%)", crate::producer::NAMES[pc], sh * 100.0)).unwrap_or_default();
        let pitched = !["drums", "break", "kick"].contains(&h.part.as_str());
        let mut line = if pitched {
            if h.in_key >= 0.7 {
                format!("  {}: {:.0}% in {key} ✓", h.part, h.in_key * 100.0)
            } else {
                let tip = swap(&h.part).map(|x| format!(" — try \"{x}\"")).unwrap_or_default();
                format!("  {}: only {:.0}% in {key}{stray}: its sound bends or smears pitch{tip}", h.part, h.in_key * 100.0)
            }
        } else {
            format!("  {}:", h.part)
        };
        line.push_str(&format!(" {:.0}% low end, {:.1} dB", h.low_share * 100.0, h.db));
        out.push(line);
    }
    // the low end: who carries it
    let low = |p: &str| heard.iter().find(|h| h.part == p && h.meter >= 0.02).map(|h| h.low);
    let kit = low("drums").unwrap_or(0.0).max(low("break").unwrap_or(0.0)).max(low("kick").unwrap_or(0.0));
    if let Some(b) = low("bass") {
        if kit > 2.0 * b {
            out.push(format!("  low end: the kick is {:.1}x the bass under 150 Hz — the bass may be thin here (laptop speakers cut lows), check on headphones", kit / b.max(1e-12)));
        } else if b > 4.0 * kit && kit > 0.0 {
            out.push(format!("  low end: the bass is {:.1}x the kick under 150 Hz — it may bury the kick", b / kit.max(1e-12)));
        } else {
            out.push("  low end: kick and bass share it ✓".into());
        }
    }
    if let Some(c) = low("chords") {
        if let Some(b) = low("bass") {
            if c > 0.5 * b {
                out.push("  low end: the chords reach down into the bass's range — mud; try \"brighter\" or a lighter pad".into());
            }
        }
    }
    out
}

/// Solo each Lookout part for a few seconds and listen to it alone. Solo states are put back.
fn part_check(d: &Daw, sess: &Session, device: &str, tracks: &[(String, usize)]) -> anyhow::Result<(Vec<String>, Vec<PartHeard>)> {
    let names = crate::producer::track_names(d)?;
    let before: Vec<i32> = (0..names.len()).map(|i| d.query("/live/track/get/solo", &[Arg::Int(i as i32)]).ok().and_then(|v| v.get(1).and_then(|a| a.as_i32())).unwrap_or(0)).collect();
    let solo = |t: usize, on: bool| d.send("/live/track/set/solo", &[Arg::Int(t as i32), Arg::Int(on as i32)]);
    for (i, s) in before.iter().enumerate() {
        if *s != 0 {
            let _ = solo(i, false);
        }
    }
    let scale = allowed(sess);
    let secs = (sess.spec.bars as f32 * 4.0 * 60.0 / sess.spec.bpm).clamp(4.0, 6.0);
    let mut heard = Vec::new();
    let mut result = Ok(());
    for (p, t) in tracks {
        if sess.muted.contains(p) {
            continue;
        }
        // the bass is heard with the sub that plays under it
        let under = names.iter().position(|n| p == "bass" && n.eq_ignore_ascii_case("Lookout sub"));
        let _ = solo(*t, true);
        if let Some(u) = under {
            let _ = solo(u, true);
        }
        std::thread::sleep(Duration::from_millis(400));
        let (mut msum, mut mn) = (0.0f32, 0usize);
        match record(device, secs, || {
            if let Some(l) = d.query("/live/track/get/output_meter_level", &[Arg::Int(*t as i32)]).ok().and_then(|v| v.get(1).and_then(|a| a.as_f32())) {
                msum += l;
                mn += 1;
            }
            true
        }) {
            Ok((x, sr)) => {
                let h = analyse(&x, sr);
                let total: f32 = h.chroma.iter().sum::<f32>().max(1e-9);
                let stray = (0..12).filter(|pc| !scale.contains(pc)).max_by(|a, b| h.chroma[*a].partial_cmp(&h.chroma[*b]).unwrap()).map(|pc| (pc, h.chroma[pc] / total));
                let lin = 10f32.powf(h.rms_db / 10.0);
                heard.push(PartHeard { part: p.clone(), in_key: in_key(&h.chroma, &scale), stray, low: lin * h.low_share, low_share: h.low_share, meter: msum / mn.max(1) as f32, db: h.rms_db });
            }
            Err(e) => result = Err(e),
        }
        let _ = solo(*t, false);
        if let Some(u) = under {
            let _ = solo(u, false);
        }
        if result.is_err() {
            break;
        }
    }
    for (i, s) in before.iter().enumerate() {
        if *s != 0 {
            let _ = solo(i, true);
        }
    }
    result?;
    // a swap to suggest: the style's next sound for that part
    let style = sess.spec.style;
    let current = |p: &str| sess.sounds.get(p).cloned();
    let swap = |p: &str| -> Option<String> {
        // a band is guitars
        if crate::heavy::of(&sess.spec).is_some() {
            return None;
        }
        let (_, names) = crate::producer::sounds(style, p);
        let now = current(p).unwrap_or_default().to_lowercase();
        let pick = names.iter().skip(1).find(|n| !now.contains(&n.to_lowercase()))?;
        Some(format!("swap the {p} for {}", pick.to_lowercase()))
    };
    let mut lines = vec![format!("part by part ({secs:.0} s each, soloed):")];
    lines.extend(part_notes(&heard, &sess.spec.key_name(), &swap));
    Ok((lines, heard))
}

/// What hearing the parts alone says about the low end: faders to move.
pub fn low_end(heard: &[PartHeard]) -> Vec<(String, f32, &'static str)> {
    let low = |p: &str| heard.iter().find(|h| h.part == p && h.meter >= 0.02).map(|h| h.low);
    let mut out = Vec::new();
    let Some(b) = low("bass") else { return out };
    if let Some(k) = low("drums").filter(|k| *k > 0.0 && b > 4.0 * k) {
        let _ = k;
        out.push(("bass".to_string(), -0.05, "it buries the kick"));
    }
    if low("chords").is_some_and(|c| c > 0.5 * b) {
        out.push(("chords".to_string(), -0.05, "it crowds the bass"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `OUT=take.wav SECS=8 DEVICE=Speakers cargo test records_the_output -- --ignored`: what an
    /// output plays, as a file to measure.
    #[test]
    fn a_quiet_break_behind_the_kit_is_left_alone() {
        let l = |v: &[(&str, f32)]| Heard { levels: v.iter().map(|x| (x.0.to_string(), x.1)).collect(), peak: 0.8, ..Default::default() };
        assert!(fixes(&l(&[("drums", 0.6), ("break", 0.3), ("bass", 0.5)]), &[]).is_empty());
        assert_eq!(fixes(&l(&[("drums", 0.6), ("break", 0.9), ("bass", 0.75)]), &[]).len(), 0);
        assert!(fixes(&l(&[("drums", 0.6), ("break", 0.1), ("bass", 0.5)]), &[])[0].1 > 0.0);
    }

    #[test]
    #[ignore]
    fn records_the_output() {
        let get = |k: &str, or: &str| std::env::var(k).unwrap_or_else(|_| or.into());
        let (x, sr) = record(&get("DEVICE", "default"), get("SECS", "8").parse().unwrap(), || true).unwrap();
        let spec = hound::WavSpec { channels: 1, sample_rate: sr as u32, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
        let mut w = hound::WavWriter::create(get("OUT", "take.wav"), spec).unwrap();
        x.iter().for_each(|v| w.write_sample(*v).unwrap());
        w.finalize().unwrap();
    }

    fn tone(sr: f32, secs: f32, f: impl Fn(f32) -> f32) -> Vec<f32> {
        (0..(sr * secs) as usize).map(|i| f(i as f32 / sr)).collect()
    }

    #[test]
    fn hears_tempo_key_and_low_end() {
        let sr = 22050.0;
        // a kick (low sine burst) every beat at 120 BPM over an A minor triad
        let pi2 = 2.0 * std::f32::consts::PI;
        let x = tone(sr, 8.0, |t| {
            let beat = (t * 2.0).fract() / 2.0;
            let kick = (pi2 * 55.0 * t).sin() * (-beat * 25.0).exp() * 0.6;
            let triad = [220.0, 261.63, 329.63, 440.0, 523.25].iter().map(|f| (pi2 * f * t).sin()).sum::<f32>() * 0.06;
            kick + triad
        });
        let h = analyse(&x, sr);
        let (b, _) = h.bpm.expect("a tempo");
        assert!(same_tempo(b, 120.0), "{b}");
        assert!(same_key(h.key.as_deref().unwrap(), "A minor"), "{:?}", h.key);
        assert!(h.low_share > 0.3, "{}", h.low_share);
        assert!(tempo_fit(&h.env, 120.0) > 0.9);
        assert!(tempo_fit(&h.env, 97.0) < 0.7, "{}", tempo_fit(&h.env, 97.0));
        // A minor's notes = C major's
        let am: Vec<usize> = vec![9, 11, 0, 2, 4, 5, 7];
        assert!(in_key(&h.chroma, &am) > 0.8, "{}", in_key(&h.chroma, &am));
        let fsharp: Vec<usize> = vec![6, 8, 10, 11, 1, 3, 5];
        assert!(in_key(&h.chroma, &fsharp) < 0.5);
        assert_eq!(h.clipped, 0);
    }

    #[test]
    fn keys_and_tempos_match_loosely() {
        assert!(same_key("A minor", "C major") && same_key("F minor", "F minor") && !same_key("F minor", "C minor"));
        assert!(same_tempo(85.1, 170.0) && same_tempo(170.0, 170.0) && !same_tempo(160.0, 170.0));
    }

    #[test]
    fn fixes_buried_and_loud_parts() {
        let h = Heard {
            peak: 0.8,
            low_share: 0.4,
            levels: vec![("drums".into(), 0.8), ("bass".into(), 0.2), ("chords".into(), 0.48), ("lead".into(), 0.95)],
            ..Default::default()
        };
        let f = fixes(&h, &[]);
        let get = |p: &str| f.iter().find(|x| x.0 == p).map(|x| x.1);
        assert_eq!(get("bass"), Some(0.08));
        assert_eq!(get("chords"), None); // 0.48 / 0.8 / 0.6 = 100%
        assert_eq!(get("lead"), Some(-0.08)); // 0.95 / 0.8 / 0.65 = 183%
        assert_eq!(get("drums"), None);
        // muted parts are left alone; clipping turns everything down
        assert!(fixes(&h, &["bass".into()]).iter().all(|x| x.0 != "bass"));
        let loud = Heard { peak: 1.0, clipped: 500, ..h.clone() };
        assert!(fixes(&loud, &[]).iter().all(|x| x.1 < 0.0));
    }

    #[test]
    fn part_notes_name_the_problem() {
        let ph = |part: &str, in_key: f32, low: f32| PartHeard { part: part.into(), in_key, stray: Some((4, 0.12)), low, low_share: 0.3, meter: 0.6, db: -20.0 };
        let heard = vec![ph("drums", 0.0, 1.0), ph("bass", 0.9, 0.2), ph("lead", 0.5, 0.0), ph("chords", 0.8, 0.15)];
        let n = part_notes(&heard, "F minor", &|p| Some(format!("swap the {p} for dub siren")));
        let all = n.join("\n");
        assert!(all.contains("lead: only 50% in F minor (most outside: E 12%)"), "{all}");
        assert!(all.contains("swap the lead for dub siren"));
        assert!(all.contains("bass: 90% in F minor ✓"));
        assert!(all.contains("the kick is 5.0x the bass"));
        assert!(all.contains("chords reach down"));
        // and what it does about it
        let moved = low_end(&heard);
        assert_eq!(moved.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["chords"]);
        assert_eq!(low_end(&[ph("drums", 0.0, 0.1), ph("bass", 0.9, 1.0)])[0].0, "bass");
    }
}
