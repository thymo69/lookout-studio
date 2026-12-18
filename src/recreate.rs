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

/// Listen to a clip (whole song or a recording) with NoiseNerd.
pub fn listen(clip: &AudioClip) -> anyhow::Result<Heard> {
    let a = analysis::analyze(clip);
    let (Some(t), Some(d)) = (a.tempo.as_ref(), a.drums.as_ref()) else {
        anyhow::bail!("couldn't find a beat in {} ({:.0} s): try a longer stretch with drums", clip.name, clip.duration());
    };
    let line = bass::track(clip, false);
    let k = key::estimate_key(clip, Some(&line));
    let bass_grid = line.to_grid(t, d);
    let mel = melody::transcribe(clip, false)?.without_bass(&line);
    let mel_grid = mel.to_grid(t, d);
    Ok(heard_from(clip, t, a.swing.as_ref().map(|s| s.percent()), d, &bass_grid, &mel_grid, k.as_ref().map(|k| (k.key.tonic, k.key.minor, k.name()))))
}

fn heard_from(clip: &AudioClip, t: &TempoEstimate, swing: Option<f32>, d: &DrumTranscription, b: &bass::BassGrid, m: &melody::MelodyGrid, k: Option<(u8, bool, String)>) -> Heard {
    let parts = notes_from(d, b, m);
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
