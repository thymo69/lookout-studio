//! Study a song you like for how it works, not what it plays: tempo, swing, major or minor, how
//! busy and how bright it is, and its shape (which bars are quiet, full or stripped back). Then
//! "make a song like it" borrows those. The melody, chords and key are never taken down.

use crate::producer::{Section, Spec, Style};
use noisenerd::analysis;
use noisenerd::audio::AudioClip;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Study {
    pub name: String,
    pub bpm: f32,
    /// how far the off-beat eighth is late, in beats
    pub swing: f32,
    pub minor: bool,
    pub style: Style,
    /// drum hits a bar
    pub hits: f32,
    pub energy: i8,
    /// centre of its spectrum, Hz
    pub bright: f32,
    pub dark: i8,
    /// its sections; empty when only a piece of it was heard
    pub form: Vec<Section>,
}

fn path() -> std::path::PathBuf {
    crate::memory::path().with_file_name("references.json")
}

pub fn all() -> Vec<Study> {
    std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Keep a study (the newest last, one per name, the last thirty).
pub fn keep(s: &Study) -> anyhow::Result<()> {
    let mut v = all();
    v.retain(|x| !x.name.eq_ignore_ascii_case(&s.name));
    v.push(s.clone());
    let from = v.len().saturating_sub(30);
    if let Some(d) = path().parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(path(), serde_json::to_string_pretty(&v[from..])?)?;
    Ok(())
}

/// The study a request means: "like the reference", "like that song", or "like <its name>".
pub fn named_in(req: &str, studies: &[Study]) -> Option<Study> {
    let l = format!(" {} ", req.to_lowercase());
    if !["like ", "in the style of ", "in the manner of ", "inspired by "].iter().any(|w| l.contains(w)) {
        return None;
    }
    let by_name = studies.iter().rev().find(|s| s.name.len() > 2 && l.contains(&s.name.to_lowercase()));
    let last = ["the reference", "my reference", "that song", "that track", "that one", "what you studied", "the one you studied", "the song you studied"].iter().any(|w| l.contains(w));
    by_name.or(studies.last().filter(|_| last)).cloned()
}

/// "study C:\music\song.mp3", "study this song", "study what's playing": Some(file or None).
pub fn asked(q: &str) -> Option<Option<String>> {
    let l = q.trim().to_lowercase();
    let rest = l.strip_prefix("study ").or(l.strip_prefix("learn from "))?;
    let file = ["mp3", "wav", "flac", "ogg"].iter().any(|x| rest.trim_end_matches('"').ends_with(&format!(".{x}")));
    if file {
        return Some(Some(q.trim()[l.len() - rest.len()..].trim().trim_matches('"').to_string()));
    }
    ["this song", "this track", "this", "the song", "the track", "what's playing", "whats playing", "what is playing"].iter().any(|w| rest.starts_with(w)).then_some(None)
}

/// (level in dB, low share, brightness) of each four bars.
fn blocks(clip: &AudioClip, from: f32, bar: f32) -> Vec<(f32, f32, f32)> {
    let sr = clip.sample_rate as f32;
    let len = (bar * 4.0 * sr) as usize;
    // the beat may only start after an intro: keep the four-bar grid, but begin at the beginning
    let start = (from.max(0.0).rem_euclid(bar * 4.0) * sr) as usize;
    clip.samples.get(start.min(clip.samples.len())..).unwrap_or(&[]).chunks(len.max(1)).filter(|c| c.len() * 2 > len).map(|c| {
        let e = (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).max(1e-10);
        // one-pole twice at 150 Hz
        let a = 1.0 - (-std::f32::consts::TAU * 150.0 / sr).exp();
        let (mut y, mut z, mut low) = (0.0f32, 0.0f32, 0.0f32);
        for v in c {
            y += a * (v - y);
            z += a * (y - z);
            low += z * z;
        }
        (10.0 * e.log10(), (low / c.len() as f32 / e).min(1.0), crate::ears::tone(c, sr).0)
    }).collect()
}

/// Sections from what each four bars sound like: a new one where the level, the low end or the
/// brightness changes, named by how full it is next to the rest.
fn sections(b: &[(f32, f32, f32)], dance: bool) -> Vec<Section> {
    if b.len() < 4 {
        return Vec::new();
    }
    let far = |x: &(f32, f32, f32), y: &(f32, f32, f32)| (x.0 - y.0).abs() / 3.0 + (x.1 - y.1).abs() * 2.0 + (x.2.max(50.0) / y.2.max(50.0)).log2().abs() * 1.2;
    // (first block, how many, mean)
    let mut seg: Vec<(usize, usize, (f32, f32, f32))> = Vec::new();
    for (i, x) in b.iter().enumerate() {
        match seg.last_mut() {
            Some((_, n, m)) if far(x, m) < 0.7 => {
                let k = *n as f32;
                *m = ((m.0 * k + x.0) / (k + 1.0), (m.1 * k + x.1) / (k + 1.0), (m.2 * k + x.2) / (k + 1.0));
                *n += 1;
            }
            _ => seg.push((i, 1, *x)),
        }
    }
    // Live Lite holds sixteen scenes: join the most alike neighbours until it fits
    while seg.len() > 14 {
        let i = (0..seg.len() - 1).min_by(|a, b| far(&seg[*a].2, &seg[a + 1].2).total_cmp(&far(&seg[*b].2, &seg[b + 1].2))).unwrap();
        let next = seg.remove(i + 1);
        seg[i].1 += next.1;
    }
    let loud = seg.iter().map(|s| s.2 .0).fold(f32::MIN, f32::max);
    let low = seg.iter().map(|s| s.2 .1).fold(0.0f32, f32::max);
    let n = seg.len();
    let full = |i: usize| seg[i].2 .0 > loud - 1.5 && seg[i].2 .1 > low * 0.4;
    (0..n).map(|i| {
        let m = seg[i].2;
        let kind = if i == 0 && !full(i) {
            "intro"
        } else if i + 1 == n && n > 1 && !full(i) {
            "outro"
        } else if full(i) {
            if dance { "drop" } else { "chorus" }
        } else if m.0 < loud - 7.0 || m.1 < low * 0.25 {
            "breakdown"
        } else if i + 1 < n && full(i + 1) && seg[i].1 <= 2 && i > 1 {
            "prechorus"
        } else {
            "verse"
        };
        Section { kind: kind.into(), bars: (seg[i].1 * 4).min(32), lift: 0, fade: false, only: Vec::new() }
    }).collect()
}

/// Listen to a clip for how it works. `whole` = it is the whole song, so its shape counts.
pub fn study(clip: &AudioClip, whole: bool) -> anyhow::Result<Study> {
    let a = analysis::analyze(clip);
    let (Some(t), Some(d)) = (a.tempo.as_ref(), a.drums.as_ref()) else {
        anyhow::bail!("couldn't find a beat in {} ({:.0} s): try a longer stretch with drums", clip.name, clip.duration());
    };
    let bar = t.beat_period * 4.0;
    let from = t.first_beat + d.bar00_beat as f32 * t.beat_period;
    let bars = (clip.duration() / bar).max(1.0);
    let hits = d.hits.len() as f32 / bars;
    let kicks: Vec<usize> = d.hits.iter().filter(|h| h.lane == analysis::Lane::Kick).map(|h| h.step).collect();
    let on = (0..d.total_steps / 4).filter(|b| kicks.contains(&(b * 4))).count();
    let four = on * 10 >= d.total_steps / 4 * 7;
    let minor = analysis::key::estimate_key(clip, None).is_some_and(|k| k.key.minor);
    let style = crate::recreate::guess_style_heard(t.bpm, minor, four);
    let bright = crate::ears::tone(&clip.samples, clip.sample_rate as f32).0;
    let swing = a.swing.as_ref().map(|s| (s.percent() - 50.0) / 100.0).filter(|s| *s > 0.03).unwrap_or(0.0).min(0.17);
    let dance = matches!(style, Style::House | Style::DarkTechno | Style::Trap | Style::Jungle | Style::Ebm);
    Ok(Study {
        name: clip.name.rsplit(['\\', '/']).next().unwrap_or(&clip.name).trim_end_matches(".mp3").trim_end_matches(".wav").trim_end_matches(".flac").trim_end_matches(".ogg").to_string(),
        bpm: t.bpm,
        swing,
        minor,
        style,
        hits,
        energy: if hits < 5.0 { -2 } else if hits < 9.0 { -1 } else if hits < 15.0 { 0 } else if hits < 21.0 { 1 } else { 2 },
        bright,
        dark: if bright < 1500.0 { 1 } else if bright > 4500.0 { -1 } else { 0 },
        form: if whole { sections(&blocks(clip, from, bar), dance) } else { Vec::new() },
    })
}

impl Study {
    pub fn describe(&self) -> String {
        let mut v = vec![format!(
            "{}: {:.0} BPM{}, {}, {} drums ({:.0} hits a bar), {}",
            self.name,
            self.bpm,
            if self.swing > 0.0 { format!(", swung ({:.0}% of a beat late)", self.swing * 100.0) } else { ", straight".into() },
            if self.minor { "minor" } else { "major" },
            ["very sparse", "sparse", "steady", "busy", "very busy"][(self.energy + 2) as usize],
            self.hits,
            match self.dark { 1 => "dark in tone", -1 => "bright in tone", _ => "balanced in tone" }
        )];
        if !self.form.is_empty() {
            v.push(format!("  its shape: {}", self.form.iter().map(|s| format!("{} {}", s.kind, s.bars)).collect::<Vec<_>>().join(" → ")));
        }
        v.join("\n")
    }

    /// Lean a new song towards it, leaving alone what the words already said. Call before the
    /// music is rolled (so the chords fit) and `feel` after.
    pub fn lean(&self, spec: &mut Spec, given: crate::theory::Given, song: bool, own_form: bool) {
        if !given.bpm {
            spec.bpm = self.bpm.round();
        }
        if !given.mode {
            spec.minor = self.minor;
        }
        spec.energy = self.energy;
        spec.dark = self.dark;
        if song && !own_form && self.form.len() >= 3 {
            spec.form = self.form.clone();
        }
    }
    pub fn feel(&self, spec: &mut Spec) {
        if let Some(r) = spec.roll.as_mut() {
            r.swing = self.swing;
            r.form.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up track at 120 BPM: bars listed as (drums, bass, chords level).
    fn track(plan: &[(usize, bool, bool, f32)]) -> AudioClip {
        let sr = 22050u32;
        let beat = 0.5f32;
        let mut x = Vec::new();
        let mut noise = 1u32;
        for (bars, drums, bass, chords) in plan {
            for i in 0..(*bars as f32 * 4.0 * beat * sr as f32) as usize {
                let t = i as f32 / sr as f32;
                let b = (t / beat).fract() * beat;
                let tau = std::f32::consts::TAU;
                noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
                let hiss = noise as f32 / u32::MAX as f32 - 0.5;
                let mut v = [220.0, 261.63, 329.63].iter().map(|f| (tau * f * t).sin()).sum::<f32>() * 0.06 * chords;
                if *drums {
                    v += (tau * 55.0 * b).sin() * (-b * 18.0).exp() * 0.6 + hiss * (-((t / 0.25).fract() * 0.25) * 90.0).exp() * 0.25;
                }
                if *bass {
                    v += (tau * 55.0 * t).sin() * 0.2;
                }
                x.push(v);
            }
        }
        AudioClip { name: "C:\\music\\Night Drive.mp3".into(), samples: x, sample_rate: sr, source_channels: 1 }
    }

    #[test]
    fn it_hears_how_a_song_works() {
        let s = study(&track(&[(8, false, false, 0.7), (16, true, true, 1.0), (8, false, false, 1.0), (16, true, true, 1.0), (4, false, false, 0.4)]), true).unwrap();
        assert!((s.bpm - 120.0).abs() < 2.0, "{s:?}");
        assert!(s.minor && s.name == "Night Drive", "{s:?}");
        let kinds: Vec<&str> = s.form.iter().map(|x| x.kind.as_str()).collect();
        assert_eq!(kinds.first(), Some(&"intro"), "{:?}", s.form);
        assert_eq!(kinds.iter().filter(|k| **k == "drop" || **k == "chorus").count(), 2, "{:?}", s.form);
        assert!(kinds.contains(&"breakdown"), "{:?}", s.form);
        let bars: usize = s.form.iter().map(|x| x.bars).sum();
        assert!((44..=56).contains(&bars), "{bars}");
    }

    #[test]
    fn it_is_asked_for_in_words() {
        assert_eq!(asked("study C:\\music\\a song.mp3"), Some(Some("C:\\music\\a song.mp3".into())));
        assert_eq!(asked("study this song"), Some(None));
        assert_eq!(asked("study beats to relax to"), None);
        let s = Study { name: "Night Drive".into(), bpm: 97.0, swing: 0.1, minor: true, style: Style::HipHop, hits: 8.0, energy: -1, bright: 1200.0, dark: 1, form: Vec::new() };
        let v = [s];
        assert!(named_in("make a song like night drive", &v).is_some());
        assert!(named_in("make a house song like the reference", &v).is_some());
        assert!(named_in("make a song about a night drive", &v).is_none());
        assert!(named_in("make a song like a storm", &v).is_none());
    }
}
