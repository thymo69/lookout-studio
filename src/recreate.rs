//! Listen to a track and recreate it in Ableton Live. NoiseNerd (the same author's audio-to-
//! project engine) does the listening: tempo and beat grid with swing, kick / snare / hat hits,
//! the bass line, the melody with up to four notes at once, and the key. Lookout turns that into
//! Live clips: drums, bass, chords (the melody's lower voices) and lead (its top voice), each as
//! long as the song, so the song's own structure (intro, drops, breaks) comes along for free.
//! Sounds come from the producer's tables for a style (given, or guessed from tempo and key).

use crate::osc::{Arg, Daw};
use crate::producer::{self, Note, Style};
use noisenerd::analysis::{self, bass, key, melody, DrumTranscription, TempoEstimate};
use noisenerd::audio::AudioClip;

/// What was heard, as notes in beats from the first bar.
#[derive(Debug, Clone)]
pub struct Heard {
    pub name: String,
    pub secs: f32,
    pub bpm: f32,
    pub tempo_confidence: f32,
    pub swing: Option<f32>,
    pub root: u8,
    pub minor: bool,
    pub key_name: String,
    pub bars: usize,
    /// part name → notes ("drums", "bass", "chords", "lead")
    pub parts: Vec<(&'static str, Vec<Note>)>,
    /// a chord name per bar, from the bass and melody together
    pub chords: Vec<String>,
    /// heard on separated parts (Demucs) rather than the full mix
    pub isolated: bool,
}

/// Where 16th step `step` falls, in beats: whole beats plus the swung position inside the beat.
fn beat_of(step: usize, pos: &[f32; 4]) -> f32 {
    (step / 4) as f32 + pos[step % 4]
}

/// Notes from NoiseNerd's grids. Melody notes are split per onset: the highest note that starts
/// at a step is the lead, the rest are chords.
pub fn notes_from(d: &DrumTranscription, bass: &bass::BassGrid, mel: &melody::MelodyGrid) -> Vec<(&'static str, Vec<Note>)> {
    use noisenerd::analysis::drums::LANES;
    let pos = d.beat_positions;
    let bars = d.bars();
    let mut drums = Vec::new();
    for (step, cell) in d.bar_range(0, bars).cells.iter().enumerate() {
        for (lane, v) in LANES.iter().zip(cell) {
            if let Some(v) = v {
                drums.push(Note { pitch: lane.gm_note(), start: beat_of(step, &pos), dur: 0.125, vel: (*v).clamp(1, 127) });
            }
        }
    }
    let len_beats = |step: usize, len: usize| (beat_of(step + len.max(1), &pos) - beat_of(step, &pos)).max(0.1);
    let bass_notes: Vec<Note> = bass.notes.iter().map(|n| Note { pitch: n.midi, start: beat_of(n.step, &pos), dur: len_beats(n.step, n.len) * 0.95, vel: n.velocity.clamp(1, 127) }).collect();
    let mut lead = Vec::new();
    let mut chords = Vec::new();
    let mut by_step: std::collections::BTreeMap<usize, Vec<&melody::MelodyGridNote>> = Default::default();
    for n in &mel.notes {
        by_step.entry(n.step).or_default().push(n);
    }
    for (step, mut ns) in by_step {
        ns.sort_by_key(|n| std::cmp::Reverse(n.midi));
        for (i, n) in ns.iter().enumerate() {
            let note = Note { pitch: n.midi, start: beat_of(step, &pos), dur: len_beats(step, n.len) * 0.95, vel: n.velocity.clamp(1, 127) };
            if i == 0 { lead.push(note) } else { chords.push(note) }
        }
    }
    vec![("drums", drums), ("bass", bass_notes), ("chords", chords), ("lead", lead)]
}

/// Tidy what the transcriber hands over:
/// - bass notes that leaked into chords or lead (low, and the bass plays that pitch class then) go;
/// - a lead note that drops well below its neighbours onto a chord tone was a chord tone showing
///   through a rest in the lead: it moves to chords;
/// - a held chord tone that was heard as several pieces in a bar is joined into one note.
pub fn tidy(parts: &mut [(&'static str, Vec<Note>)]) {
    let get = |parts: &[(&'static str, Vec<Note>)], n: &str| parts.iter().position(|p| p.0 == n);
    let (Some(bi), Some(ci), Some(li)) = (get(parts, "bass"), get(parts, "chords"), get(parts, "lead")) else { return };
    let bass = parts[bi].1.clone();
    let bass_at = |n: &Note| bass.iter().any(|b| b.pitch % 12 == n.pitch % 12 && b.start <= n.start + 0.13 && b.start + b.dur >= n.start - 0.13);
    for i in [ci, li] {
        parts[i].1.retain(|n| !(n.pitch < 52 && bass_at(n)));
    }
    // chord pitch classes per bar
    let bar_pcs = |chords: &[Note], bar: usize| -> Vec<u8> { chords.iter().filter(|c| (c.start / 4.0) as usize == bar).map(|c| c.pitch % 12).collect() };
    let lead = parts[li].1.clone();
    let mut moved = Vec::new();
    let mut keep = Vec::new();
    for (k, n) in lead.iter().enumerate() {
        let mut nb: Vec<u8> = lead[k.saturating_sub(3)..(k + 4).min(lead.len())].iter().enumerate().filter(|(j, _)| *j + k.saturating_sub(3) != k).map(|(_, x)| x.pitch).collect();
        nb.sort();
        let med = nb.get(nb.len() / 2).copied().unwrap_or(n.pitch);
        if nb.len() >= 3 && n.pitch + 7 < med && bar_pcs(&parts[ci].1, (n.start / 4.0) as usize).contains(&(n.pitch % 12)) {
            moved.push(n.clone());
        } else {
            keep.push(n.clone());
        }
    }
    parts[li].1 = keep;
    parts[ci].1.extend(moved);
    // join pieces of one held chord tone inside a bar
    let c = &mut parts[ci].1;
    c.sort_by(|a, b| a.pitch.cmp(&b.pitch).then(a.start.partial_cmp(&b.start).unwrap()));
    let mut out: Vec<Note> = Vec::new();
    for n in c.drain(..) {
        if let Some(p) = out.last_mut() {
            if p.pitch == n.pitch && (p.start / 4.0).floor() == (n.start / 4.0).floor() && n.start <= p.start + p.dur + 0.3 {
                p.dur = (n.start + n.dur - p.start).max(p.dur);
                continue;
            }
        }
        out.push(n);
    }
    out.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap().then(a.pitch.cmp(&b.pitch)));
    *c = out;
}

/// A chord name for each bar, weighing every bass and melody note by how long it sounds there.
pub fn bar_chords(parts: &[(&'static str, Vec<Note>)], bars: usize) -> Vec<String> {
    (0..bars)
        .map(|bar| {
            let (a, b) = (bar as f32 * 4.0, bar as f32 * 4.0 + 4.0);
            let mut w = [0.0f32; 12];
            let mut low: Option<(u8, f32)> = None;
            for (name, notes) in parts.iter().filter(|p| p.0 != "drums") {
                for n in notes {
                    let o = (n.start + n.dur).min(b) - n.start.max(a);
                    if o > 0.0 {
                        let k = if *name == "bass" { 1.5 } else { 1.0 };
                        w[(n.pitch % 12) as usize] += o * k;
                        if *name == "bass" && low.is_none_or(|l| o > l.1) {
                            low = Some((n.pitch, o));
                        }
                    }
                }
            }
            // the three strongest pitch classes, bass note first
            let mut pcs: Vec<usize> = (0..12).filter(|i| w[*i] > 0.0).collect();
            pcs.sort_by(|x, y| w[*y].partial_cmp(&w[*x]).unwrap());
            pcs.truncate(3);
            let mut notes: Vec<u8> = pcs.iter().map(|p| 60 + *p as u8).collect();
            if let Some((p, _)) = low {
                notes.insert(0, 36 + p % 12);
            }
            crate::chords::name_chord(&notes).unwrap_or_else(|| "·".into())
        })
        .collect()
}

/// A style for the sounds when none is asked for: from tempo and key.
pub fn guess_style(bpm: f32, minor: bool) -> Style {
    match bpm {
        b if b >= 155.0 => Style::Jungle,
        b if b >= 135.0 => if minor { Style::DarkTechno } else { Style::Trap },
        b if b >= 115.0 => if minor { Style::DarkTechno } else { Style::House },
        b if b >= 100.0 => Style::Pop,
        b if b >= 80.0 => Style::HipHop,
        _ => Style::Lofi,
    }
}

/// Two groups in some values (log scale, 2-means): (threshold, how far apart the group centres are).
fn split(vals: &[f32]) -> (f32, f32) {
    let l: Vec<f32> = vals.iter().map(|v| (v.max(1e-9)).ln()).collect();
    let (mut lo, mut hi) = (l.iter().cloned().fold(f32::MAX, f32::min), l.iter().cloned().fold(f32::MIN, f32::max));
    for _ in 0..20 {
        let mid = (lo + hi) / 2.0;
        let (a, b): (Vec<f32>, Vec<f32>) = l.iter().partition(|v| **v < mid);
        if a.is_empty() || b.is_empty() {
            break;
        }
        lo = a.iter().sum::<f32>() / a.len() as f32;
        hi = b.iter().sum::<f32>() / b.len() as f32;
    }
    (((lo + hi) / 2.0).exp(), (hi - lo).exp())
}

/// Check NoiseNerd's drum hits against the band energies on the beat grid, which is cleaner on a
/// full mix: hats where the top band clearly jumps; snares only where the noise stands out over
/// the hats; on a bass-note onset a kick needs much more low end than a bass note alone gives.
fn refine_drums(drums: Vec<Note>, f: &analysis::drums::BandFeatures, t: &TempoEstimate, d: &DrumTranscription, bass: &[Note]) -> Vec<Note> {
    let steps = d.total_steps.max(16);
    let flux_at = |step: usize| {
        let time = t.first_beat + (d.bar00_beat as f32 + (step / 4) as f32 + d.beat_positions[step % 4]) * t.beat_period;
        let fr = ((time - f.time_offset) * f.frame_rate).round() as isize;
        let mut mx = [0f32; 4];
        for k in (fr - 2).max(0)..=fr + 2 {
            if let Some(v) = f.flux.get(k as usize) {
                for b in 0..4 {
                    mx[b] = mx[b].max(v[b]);
                }
            }
        }
        mx
    };
    let fl: Vec<[f32; 4]> = (0..steps).map(flux_at).collect();
    let at = |n: &Note| -> usize { ((n.start * 4.0).round() as usize).min(steps - 1) };
    let vel = |v: f32, top: f32| (40.0 + 87.0 * (v / top.max(1e-9)).sqrt().min(1.0)) as u8;
    let (kick, snare, hat) = (|p: u8| p == 35 || p == 36, |p: u8| (37..=40).contains(&p), |p: u8| p == 42 || p == 44);
    let mut out: Vec<Note> = Vec::new();

    // hats: a clean on/off split in the top band replaces the closed hats
    let hv: Vec<f32> = fl.iter().map(|x| x[3]).collect();
    let (hth, hsep) = split(&hv);
    let mut hat_steps: Vec<usize> = (0..steps).filter(|s| hv[*s] > hth).collect();
    // a faint bleed between real hats isn't a hat: well under the usual hat level
    let mut hs: Vec<f32> = hat_steps.iter().map(|s| hv[*s]).collect();
    hs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let hat_med = hs.get(hs.len() / 2).copied().unwrap_or(0.0);
    hat_steps.retain(|s| hv[*s] > 0.25 * hat_med);
    let grid_hats = hsep >= 4.0 && hat_steps.len() * 10 >= steps;
    if grid_hats {
        let top = hat_steps.iter().map(|s| hv[*s]).fold(0.0, f32::max);
        for s in &hat_steps {
            out.push(Note { pitch: 42, start: beat_of(*s, &d.beat_positions), dur: 0.125, vel: vel(hv[*s], top) });
        }
    }
    // snares: noise and top band together, well over the plain hat steps
    let sn = |s: usize| fl[s][2] + fl[s][3];
    let mut base: Vec<f32> = if grid_hats { hat_steps.iter().map(|s| sn(*s)).collect() } else { (0..steps).map(sn).collect() };
    base.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let sn_med = base.get(base.len() / 2).copied().unwrap_or(0.0);
    // kicks: bass onsets set how much low end a bass note alone brings
    let bass_on: std::collections::HashSet<usize> = bass.iter().map(at).collect();
    let mut bk: Vec<f32> = bass_on.iter().filter(|s| **s < steps).map(|s| fl[*s][0]).collect();
    bk.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let b_med = bk.get(bk.len() / 2).copied();
    let kick_top = fl.iter().map(|x| x[0]).fold(0.0, f32::max);
    for n in drums {
        let s = at(&n);
        if hat(n.pitch) && grid_hats {
            continue;
        }
        if snare(n.pitch) && sn(s) < 1.6 * sn_med {
            continue;
        }
        if kick(n.pitch) {
            if let Some(m) = b_med {
                let need = if bass_on.contains(&s) { 1.6 * m } else { 0.5 * m };
                if fl[s][0] < need {
                    continue;
                }
            }
            out.push(Note { vel: vel(fl[s][0], kick_top), ..n });
            continue;
        }
        out.push(n);
    }
    // the low end alone can show a kick NoiseNerd missed (no bass note there)
    if let Some(m) = b_med {
        for s in 0..steps {
            if !bass_on.contains(&s) && fl[s][0] > 0.8 * m && !out.iter().any(|n| kick(n.pitch) && at(n) == s) {
                out.push(Note { pitch: 36, start: beat_of(s, &d.beat_positions), dur: 0.125, vel: vel(fl[s][0], kick_top) });
            }
        }
    }
    out.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap().then(a.pitch.cmp(&b.pitch)));
    out.dedup_by(|a, b| a.pitch == b.pitch && (a.start - b.start).abs() < 0.01);
    out
}

/// Where the HTDemucs model is: NOISENERD_MODEL, NoiseNerd's own places, or a NoiseNerd checkout
/// next to this one.
pub fn demucs_model() -> Option<std::path::PathBuf> {
    std::env::var("NOISENERD_MODEL")
        .ok()
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(noisenerd::separate::find_model)
        .or_else(|| {
            let exe = std::env::current_exe().ok()?;
            exe.ancestors().map(|d| d.join("noisenerd").join("models").join("htdemucs.onnx")).find(|p| p.is_file()).or_else(|| {
                exe.ancestors().map(|d| d.join("..").join("noisenerd").join("models").join("htdemucs.onnx")).find(|p| p.is_file())
            })
        })
}

/// Split the song into drums, bass, other and vocals (HTDemucs), when the model is here.
pub fn separate(clip: &AudioClip) -> Option<noisenerd::separate::Stems> {
    let m = demucs_model()?;
    let sep = noisenerd::separate::Separator::load(&m).ok()?;
    sep.separate(clip, &noisenerd::separate::Progress::default()).ok()
}

/// Listen to a clip (whole song or a recording) with NoiseNerd: on separated parts when the
/// Demucs model is here (much cleaner: bass stops showing as kicks, keys as hats), else the mix.
pub fn listen(clip: &AudioClip) -> anyhow::Result<Heard> {
    let stems = if std::env::var("LOOKOUT_NO_STEMS").is_ok() { None } else { separate(clip) };
    listen_with(clip, stems.as_ref())
}

pub fn listen_with(clip: &AudioClip, stems: Option<&noisenerd::separate::Stems>) -> anyhow::Result<Heard> {
    let drum_clip = stems.and_then(|s| s.mono_clip("drums", "drums"));
    let dclip = drum_clip.as_ref().unwrap_or(clip);
    let a = analysis::analyze(dclip);
    let (Some(t), Some(d)) = (a.tempo.as_ref(), a.drums.as_ref()) else {
        anyhow::bail!("couldn't find a beat in {} ({:.0} s): try a longer stretch with drums", clip.name, clip.duration());
    };
    let line = match stems.and_then(|s| s.mono_clip("bass", "bass")) {
        Some(b) => bass::track(&b, true),
        None => bass::track(clip, false),
    };
    let harmony = stems.and_then(|s| s.mono_mix(&["other", "vocals"], &clip.name));
    let k = key::estimate_key(harmony.as_ref().unwrap_or(clip), Some(&line));
    let bass_grid = line.to_grid(t, d);
    let mel = match stems {
        Some(s) => melody::transcribe_stems(s, &clip.name)?,
        None => melody::transcribe(clip, false)?.without_bass(&line),
    };
    let mel_grid = mel.to_grid(t, d);
    let mut h = heard_from(clip, t, a.swing.as_ref().map(|s| s.percent()), d, &bass_grid, &mel_grid, k.as_ref().map(|k| (k.key.tonic, k.key.minor, k.name())));
    let f = analysis::drums::band_features(&dclip.samples, dclip.sample_rate);
    // on the drum part alone the low end is all kick: no bass to tell apart
    let bass_notes = if stems.is_some() { vec![] } else { h.parts[1].1.clone() };
    h.isolated = stems.is_some();
    h.parts[0].1 = refine_drums(std::mem::take(&mut h.parts[0].1), &f, t, d, &bass_notes);
    Ok(h)
}

fn heard_from(clip: &AudioClip, t: &TempoEstimate, swing: Option<f32>, d: &DrumTranscription, b: &bass::BassGrid, m: &melody::MelodyGrid, k: Option<(u8, bool, String)>) -> Heard {
    let mut parts = notes_from(d, b, m);
    tidy(&mut parts);
    let bars = d.bars().max(1);
    let (root, minor, key_name) = k.unwrap_or((0, true, "unclear".into()));
    Heard {
        name: clip.name.clone(),
        secs: clip.duration(),
        bpm: t.bpm,
        tempo_confidence: t.confidence,
        swing,
        root: root % 12,
        minor,
        key_name,
        bars,
        chords: bar_chords(&parts, bars),
        isolated: false,
        parts,
    }
}

/// Record what an output plays (`loopback:` name, or "default") or an input, for `secs`.
pub fn record(device: &str, secs: f32) -> anyhow::Result<AudioClip> {
    let want = device.trim_start_matches("loopback:").to_lowercase();
    let loop_wanted = device.starts_with("loopback:") || device == "default";
    let choices = noisenerd::audio::list_inputs();
    let pick = choices
        .iter()
        .find(|c| {
            let l = c.label.to_lowercase();
            let is_loop = l.contains("loopback");
            is_loop == loop_wanted && (want == "default" && l.contains("default") || want != "default" && l.contains(&want))
        })
        .ok_or_else(|| anyhow::anyhow!("no audio source matching \"{device}\" (try loopback:NAME for what an output plays)"))?;
    let rec = noisenerd::audio::LiveRecorder::start(pick)?;
    std::thread::sleep(std::time::Duration::from_secs_f32(secs.clamp(10.0, 600.0)));
    let mut clip = rec.stop();
    clip.name = format!("recording from {}", pick.label);
    Ok(clip)
}

/// Pitch classes of a heard chord name, for the summary ("Am", "F/C").
fn summary_chords(c: &[String]) -> String {
    // collapse repeats: "Am ×4 – F ×2"
    let mut out: Vec<(String, usize)> = Vec::new();
    for x in c.iter().take(32) {
        match out.last_mut() {
            Some((y, n)) if y == x => *n += 1,
            _ => out.push((x.clone(), 1)),
        }
    }
    out.iter().map(|(x, n)| if *n > 1 { format!("{x} ×{n}") } else { x.clone() }).collect::<Vec<_>>().join(" – ")
}

/// What was heard, in words (for a dry run).
pub fn describe(h: &Heard, style: Style) -> String {
    let mut out = vec![format!(
        "{}: {:.0} s, {:.1} BPM (confidence {:.0}%){}, {}, {} bars; sounds would be {}",
        h.name,
        h.secs,
        h.bpm,
        h.tempo_confidence * 100.0,
        h.swing.filter(|s| (*s - 50.0).abs() > 3.0).map(|s| format!(", swing {s:.0}%")).unwrap_or_default(),
        h.key_name,
        h.bars,
        style.name()
    )];
    out.push(format!("  chords: {}", summary_chords(&h.chords)));
    for (p, n) in &h.parts {
        out.push(format!("  {p}: {} notes", n.len()));
    }
    out.join("\n")
}

/// Put what was heard into Live: tempo, key, one song-long clip per part in a scene of its own,
/// the same clips on the arrangement timeline from bar 1, sounds for `style`.
pub fn build(h: &Heard, style: Style, play: bool) -> anyhow::Result<String> {
    let d = Daw::connect()?;
    d.query("/live/application/get/version", &[])?;
    d.send("/live/song/set/tempo", &[Arg::Float(h.bpm)])?;
    d.send("/live/song/set/root_note", &[Arg::Int(h.root as i32)])?;
    d.send("/live/song/set/scale_name", &[Arg::Str(if h.minor { "Minor".into() } else { "Major".into() })])?;
    let beats = h.bars as f32 * 4.0;
    // a fresh scene after everything there
    let slot = d.query("/live/song/get/num_scenes", &[])?.first().and_then(|a| a.as_i32()).unwrap_or(0).max(0) as usize;
    let mut report = vec![format!(
        "recreated {}: {:.0} s, {:.1} BPM (confidence {:.0}%){}, {}, {} bars, scene {}",
        h.name,
        h.secs,
        h.bpm,
        h.tempo_confidence * 100.0,
        h.swing.filter(|s| (*s - 50.0).abs() > 3.0).map(|s| format!(", swing {s:.0}%")).unwrap_or_default(),
        h.key_name,
        h.bars,
        slot + 1
    )];
    report.push(format!("  chords: {}{}", summary_chords(&h.chords), if h.chords.len() > 32 { " …" } else { "" }));
    report.push(if h.isolated { "  heard on separated parts (Demucs)".into() } else { "  heard on the full mix (no Demucs model found: drums and chords are rougher)".into() });
    let mut placed = Vec::new();
    for (part, notes) in &h.parts {
        if notes.is_empty() {
            report.push(format!("  {part}: nothing heard"));
            continue;
        }
        let name = format!("Lookout {part}");
        let (track, _) = producer::ensure_track(&d, &name)?;
        let mut devs = producer::devices(&d, track);
        let (cat, names) = producer::sounds(style, part);
        let inst: Vec<&String> = devs.iter().filter(|x| !producer::is_our_fx(x)).collect();
        if inst.is_empty() || !names.iter().any(|n| n.eq_ignore_ascii_case(inst[0])) {
            for n in names.iter() {
                if producer::swap_sound(&d, track, &format!("{cat}:{n}")).is_ok() {
                    break;
                }
            }
            let _ = producer::set_fx(&d, track, producer::fx(style, part));
            devs = producer::devices(&d, track);
        }
        producer::write_clip(&d, track, slot, beats, &format!("{} {part}", h.name), notes)?;
        let base = producer::base_mix(style, part);
        let _ = d.send("/live/track/set/volume", &[Arg::Int(track as i32), Arg::Float(base[0])]);
        let _ = d.send("/live/track/set/mute", &[Arg::Int(track as i32), Arg::Int(0)]);
        let range = notes.iter().map(|n| n.pitch).fold((127u8, 0u8), |r, p| (r.0.min(p), r.1.max(p)));
        report.push(format!(
            "  {part}: {} notes{} → {}",
            notes.len(),
            if *part == "drums" { String::new() } else { format!(", {}–{}", crate::live::note_name(range.0), crate::live::note_name(range.1)) },
            devs.join(", ")
        ));
        placed.push(track);
    }
    // the timeline: the Lookout tracks get the recreation from bar 1
    for t in &placed {
        let _ = d.query("/live/arrangement/clear", &[Arg::Int(*t as i32)]);
        let _ = d.query("/live/arrangement/place", &[Arg::Int(*t as i32), Arg::Int(slot as i32), Arg::Float(0.0)]);
    }
    // a part with nothing heard shouldn't keep playing an older clip
    for part in ["drums", "bass", "chords", "lead", "break"] {
        if h.parts.iter().any(|p| p.0 == part && !p.1.is_empty()) {
            continue;
        }
        if let Ok(Some(t)) = producer::find_track(&d, &format!("Lookout {part}")) {
            let _ = d.query("/live/arrangement/clear", &[Arg::Int(t as i32)]);
        }
    }
    let gone = producer::take_removed();
    if !gone.is_empty() {
        report.push(format!("  removed empty tracks to stay within Live's track limit: {}", gone.join(", ")));
    }
    report.push(format!("  sounds: {} (say \"make it industrial\"-style words to /recreate for others)", style.name()));
    if play {
        d.send("/live/scene/fire", &[Arg::Int(slot as i32)])?;
        report.push(format!("  playing scene {} (the same is on the arrangement from bar 1)", slot + 1));
    }
    Ok(report.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swung_steps_land_late() {
        let straight = [0.0, 0.25, 0.5, 0.75];
        let swung = [0.0, 0.3, 0.5, 0.8];
        assert_eq!(beat_of(5, &straight), 1.25);
        assert!((beat_of(5, &swung) - 1.3).abs() < 1e-6);
        assert_eq!(beat_of(16, &swung), 4.0);
    }

    #[test]
    fn chords_per_bar_from_bass_and_melody() {
        let n = |pitch: u8, start: f32, dur: f32| Note { pitch, start, dur, vel: 100 };
        let parts = vec![
            ("drums", vec![n(36, 0.0, 0.1)]),
            ("bass", vec![n(45, 0.0, 4.0), n(41, 4.0, 4.0)]),
            ("chords", vec![n(60, 0.0, 4.0), n(64, 0.0, 4.0), n(60, 4.0, 4.0), n(65, 4.0, 4.0)]),
            ("lead", vec![n(76, 0.0, 2.0), n(69, 4.0, 4.0)]),
        ];
        assert_eq!(bar_chords(&parts, 2), vec!["Am", "F"]);
    }

    #[test]
    fn styles_from_tempo() {
        assert_eq!(guess_style(172.0, true), Style::Jungle);
        assert_eq!(guess_style(124.0, false), Style::House);
        assert_eq!(guess_style(90.0, true), Style::HipHop);
    }

    /// The notes NoiseNerd's melody demo 1 was rendered from (examples/melody_demos.rs), in beats.
    fn demo1_truth(loops: usize) -> Vec<(&'static str, Vec<Note>)> {
        let n = |pitch: u8, step: f32, len: f32| Note { pitch, start: step / 4.0, dur: len / 4.0, vel: 100 };
        let hook: [&[(usize, usize, u8)]; 4] = [
            &[(0, 2, 76), (2, 2, 72), (4, 4, 69), (10, 2, 72), (12, 4, 74), (16, 6, 76), (24, 4, 72), (28, 4, 71)],
            &[(0, 2, 77), (2, 2, 72), (4, 4, 69), (10, 2, 72), (12, 4, 74), (16, 6, 77), (24, 4, 76), (28, 4, 74)],
            &[(0, 2, 79), (2, 2, 74), (4, 4, 71), (10, 2, 74), (12, 4, 76), (16, 6, 79), (24, 4, 77), (28, 4, 74)],
            &[(0, 2, 76), (2, 2, 71), (4, 4, 68), (10, 2, 71), (12, 4, 74), (16, 8, 76), (26, 2, 74), (28, 4, 71)],
        ];
        let roots = [33u8, 29, 31, 28];
        let chords: [&[u8]; 4] = [&[57, 60, 64], &[53, 57, 60], &[55, 59, 62], &[52, 56, 59]];
        let (mut d, mut b, mut c, mut l) = (vec![], vec![], vec![], vec![]);
        for bar in 0..8 * loops {
            let o = (bar * 16) as f32;
            for (s, p) in [(0, 36), (10, 36), (4, 38), (12, 38)] {
                d.push(n(p, o + s as f32, 1.0));
            }
            for s in (0..16).step_by(2) {
                d.push(n(42, o + s as f32, 1.0));
            }
            let r = roots[(bar % 8) / 2];
            for (s, len, p) in [(0, 3, r), (4, 2, r), (6, 2, r + 12), (8, 4, r), (12, 2, r + 7), (14, 2, r + 3)] {
                b.push(n(p, o + s as f32, len as f32));
            }
            for p in chords[(bar % 8) / 2] {
                c.push(n(*p, o, 16.0));
            }
            if bar % 2 == 0 {
                for (s, len, p) in hook[(bar % 8) / 2] {
                    l.push(n(*p, o + *s as f32, *len as f32));
                }
            }
        }
        vec![("drums", d), ("bass", b), ("chords", c), ("lead", l)]
    }

    /// F1 of heard against true notes: onset within a 16th, same pitch (pitch class for chords,
    /// drums by kick/snare/hat). Tries whole-16th shifts of the heard grid and keeps the best.
    fn score(heard: &[(&'static str, Vec<Note>)], truth: &[(&'static str, Vec<Note>)]) -> Vec<(&'static str, f32, i32)> {
        let lane = |p: u8| match p { 35 | 36 => 0, 37..=40 => 1, _ => 2 };
        truth
            .iter()
            .map(|(part, tn)| {
                let hn = &heard.iter().find(|h| h.0 == *part).unwrap().1;
                let same = |a: &Note, b: &Note| match *part {
                    "drums" => lane(a.pitch) == lane(b.pitch),
                    "chords" => a.pitch % 12 == b.pitch % 12,
                    _ => a.pitch == b.pitch,
                };
                let mut best = (0.0f32, 0i32);
                for shift in -8..=8 {
                    let sh = shift as f32 * 0.25;
                    let mut used = vec![false; tn.len()];
                    let mut hit = 0;
                    for h in hn {
                        if let Some(i) = (0..tn.len()).find(|i| !used[*i] && (h.start + sh - tn[*i].start).abs() < 0.13 && same(h, &tn[*i])) {
                            used[i] = true;
                            hit += 1;
                        }
                    }
                    let f1 = if hn.is_empty() || tn.is_empty() { 0.0 } else { 2.0 * hit as f32 / (hn.len() + tn.len()) as f32 };
                    if f1 > best.0 {
                        best = (f1, shift);
                    }
                }
                (*part, best.0, best.1)
            })
            .collect()
    }

    #[test]
    #[ignore]
    fn score_the_listening() {
        // NOISENERD_DEMO=…/noisenerd/demo cargo test --release score_the_listening -- --ignored --nocapture
        let dir = std::path::PathBuf::from(std::env::var("NOISENERD_DEMO").unwrap());
        let clip = noisenerd::audio::load_file(&dir.join("demo-melody-1.wav")).unwrap();
        let model = demucs_model();
        println!("demucs model: {model:?}");
        for (loops, iso) in [(1usize, false), (1, true), (4, false), (4, true)] {
            if iso && model.is_none() {
                continue;
            }
            let mut c = clip.clone();
            // exactly 8 bars per repeat (the file has 0.7 s of tail after them)
            let bar8 = (8.0 * 4.0 * 60.0 / 110.0 * c.sample_rate as f32).round() as usize;
            c.samples = if loops == 1 { c.samples.clone() } else { c.samples[..bar8].repeat(loops) };
            let t0 = std::time::Instant::now();
            let stems = if iso { separate(&c) } else { None };
            let h = listen_with(&c, stems.as_ref()).unwrap();
            print!("{} {:.0}s ", if iso { "stems" } else { "mix  " }, t0.elapsed().as_secs_f32());
            let s = score(&h.parts, &demo1_truth(loops));
            println!(
                "×{loops}: {:.1} BPM, {} (want A minor), {} bars (want {}), {}",
                h.bpm,
                h.key_name,
                h.bars,
                8 * loops,
                s.iter().map(|(p, f, sh)| format!("{p} {:.0}% (shift {sh})", f * 100.0)).collect::<Vec<_>>().join(", ")
            );
            println!("   chords: {}", summary_chords(&h.chords));
            if loops == 1 {
                for i in [2usize, 3] {
                    println!("   {} w/ len: {}", h.parts[i].0, h.parts[i].1.iter().filter(|n| n.start < 8.0).map(|n| format!("{}@{:.2}+{:.2}", n.pitch, n.start, n.dur)).collect::<Vec<_>>().join(" "));
                }
            }
            if loops == 1 && !iso {
                let lane = |p: u8| match p { 35 | 36 => "kick", 37..=40 => "snare", _ => "hat" };
                let d = &h.parts[0].1;
                for l in ["kick", "snare", "hat"] {
                    let v: Vec<String> = d.iter().filter(|n| lane(n.pitch) == l && n.start < 8.0).map(|n| format!("{:.2}", n.start)).collect();
                    println!("   {l} (want {}): {}", match l { "kick" => "0 2.5 4 6.5", "snare" => "1 3 5 7", _ => "every 0.5" }, v.join(" "));
                }
                let show = |i: usize| h.parts[i].1.iter().filter(|n| n.start < 8.0).map(|n| format!("{}@{:.2}", n.pitch, n.start)).collect::<Vec<_>>().join(" ");
                println!("   bass: {}", show(1));
                println!("   chords: {}", show(2));
                println!("   lead: {}", show(3));
            }
        }
    }

    #[test]
    #[ignore]
    fn band_flux_on_the_grid() {
        let dir = std::path::PathBuf::from(std::env::var("NOISENERD_DEMO").unwrap());
        let clip = noisenerd::audio::load_file(&dir.join("demo-melody-1.wav")).unwrap();
        let a = analysis::analyze(&clip);
        let (t, d) = (a.tempo.unwrap(), a.drums.unwrap());
        let f = analysis::drums::band_features(&clip.samples, clip.sample_rate);
        println!("bands: kick, snare body, snare noise, hat; flux ×1000 (max ±2 frames), level ×1000");
        for step in 0..32 {
            let time = t.first_beat + (d.bar00_beat as f32 + (step / 4) as f32 + d.beat_positions[step % 4]) * t.beat_period;
            let fr = ((time - f.time_offset) * f.frame_rate).round() as isize;
            let mut mx = [0f32; 4];
            for k in fr - 2..=fr + 2 {
                if let Some(v) = f.flux.get(k.max(0) as usize) {
                    for b in 0..4 { mx[b] = mx[b].max(v[b]); }
                }
            }
            let lv = f.level.get(fr.max(0) as usize).copied().unwrap_or_default();
            println!("{step:2} t={time:5.2}  flux {:6.1} {:6.1} {:6.1} {:6.1}   level {:6.1} {:6.1} {:6.1} {:6.1}", mx[0]*1e3, mx[1]*1e3, mx[2]*1e3, mx[3]*1e3, lv[0]*1e3, lv[1]*1e3, lv[2]*1e3, lv[3]*1e3);
        }
    }

    #[test]
    #[ignore]
    fn listen_to_a_file() {
        // RECREATE_FILE=path cargo test --release listen_to_a_file -- --ignored --nocapture
        let p = std::env::var("RECREATE_FILE").unwrap();
        let clip = noisenerd::audio::load_file(std::path::Path::new(&p)).unwrap();
        let h = listen(&clip).unwrap();
        println!("{} {:.1} BPM {} {} bars", h.name, h.bpm, h.key_name, h.bars);
        for (p, n) in &h.parts {
            println!("{p}: {} notes, first {:?}", n.len(), n.iter().take(4).map(|x| (x.pitch, x.start)).collect::<Vec<_>>());
        }
        println!("chords: {}", summary_chords(&h.chords));
    }
}
