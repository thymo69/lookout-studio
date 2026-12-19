//! Lookout's memory: what it learns from session to session, in one plain file
//! (`~/.lookout-studio/memory.jsonl`, a line per memory, yours to read, edit or delete).
//!
//! Three kinds:
//! - **note**: something to remember, said outright ("remember I like my snares late") or
//!   handed over by an agent through MCP;
//! - **episode**: what was asked and what came of it (a sketch, a song, a change);
//! - **pref**: a lesson from what you did: a change you keep making to a style ("lofi: darker"),
//!   a sound you keep swapping in ("lofi chords: Grand Piano"). Lessons seen twice or more are
//!   applied to the next sketch in that style, and said so.
//!
//! Recall ranks memories the way Generative Agents (Park et al., 2023) does: relevance (BM25 over
//! the words), recency (0.995 a hour since it was made), and importance (1–10), each scaled to
//! 0..1 and added. No embeddings and no server: it works offline, and nothing leaves the PC.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Memory {
    pub id: u64,
    /// unix seconds when it was made
    pub t: f64,
    pub kind: String,
    pub text: String,
    /// 1 (trivia) ..= 10 (core)
    pub importance: u8,
    /// a pref's key ("lofi:dark", "lofi:chords:sound") and value (+1, "Grand Piano")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub value: serde_json::Value,
}

pub fn path() -> PathBuf {
    // tests never touch the real memory
    if cfg!(test) {
        return std::env::temp_dir().join(format!("lookout-mem-{}", std::process::id())).join("memory.jsonl");
    }
    if let Some(p) = std::env::var_os("LOOKOUT_MEMORY") {
        return PathBuf::from(p);
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default();
    home.join(".lookout-studio").join("memory.jsonl")
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Everything remembered, oldest first (lines that don't parse are skipped, not lost: they stay
/// in the file).
pub fn all() -> Vec<Memory> {
    let Ok(s) = std::fs::read_to_string(path()) else { return Vec::new() };
    s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Remember something. Appends a line, so the overlay and the MCP harness can both write.
pub fn add(kind: &str, text: &str, importance: u8, key: Option<&str>, value: serde_json::Value) -> anyhow::Result<Memory> {
    let p = path();
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let t = now();
    // an id from the time and the text: unique enough without reading the whole file
    let id = (t * 1000.0) as u64 ^ text.bytes().fold(0u64, |h, b| h.wrapping_mul(31).wrapping_add(b as u64)) & 0xffff;
    let m = Memory { id, t, kind: kind.into(), text: text.trim().into(), importance: importance.clamp(1, 10), key: key.map(|k| k.to_string()), value };
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p)?;
    writeln!(f, "{}", serde_json::to_string(&m)?)?;
    Ok(m)
}

/// Forget the memories matching `what` (an id, or words they all contain). Returns how many.
pub fn forget(what: &str) -> anyhow::Result<usize> {
    let all = all();
    let id = what.trim().parse::<u64>().ok();
    let words = tokens(what);
    let gone = |m: &Memory| match id {
        Some(i) => m.id == i,
        None => !words.is_empty() && {
            let mt = tokens(&format!("{} {}", m.text, m.key.clone().unwrap_or_default()));
            words.iter().all(|w| mt.contains(w))
        },
    };
    let keep: Vec<&Memory> = all.iter().filter(|m| !gone(m)).collect();
    let n = all.len() - keep.len();
    if n > 0 {
        let p = path();
        let tmp = p.with_extension("jsonl.tmp");
        let mut s = String::new();
        for m in keep {
            s.push_str(&serde_json::to_string(m)?);
            s.push('\n');
        }
        std::fs::write(&tmp, s)?;
        std::fs::rename(&tmp, &p)?;
    }
    Ok(n)
}

const STOP: &[&str] = &["the", "a", "an", "and", "or", "of", "to", "in", "on", "it", "is", "i", "my", "me", "for", "with", "that", "this", "be", "at", "as", "do", "you", "what", "about"];

pub fn tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '#')
        .filter(|w| !w.is_empty() && !STOP.contains(w))
        .map(stem)
        .filter(|w| !w.is_empty())
        .collect()
}

/// A light stem, so "recording", "recorded" and "records" all meet at "record".
fn stem(w: &str) -> String {
    let mut w = w.to_string();
    for (suf, min) in [("ing", 6), ("ed", 5), ("s", 4)] {
        if w.len() >= min && w.ends_with(suf) && !w.ends_with("ss") {
            w.truncate(w.len() - suf.len());
            break;
        }
    }
    w
}

/// The `k` memories that best fit `query`, best first, with their scores. An empty query ranks
/// by recency and importance alone.
pub fn recall(query: &str, k: usize) -> Vec<(f32, Memory)> {
    rank(&all(), query, k, now())
}

pub fn rank(mems: &[Memory], query: &str, k: usize, at: f64) -> Vec<(f32, Memory)> {
    if mems.is_empty() {
        return Vec::new();
    }
    let q = tokens(query);
    let docs: Vec<Vec<String>> = mems.iter().map(|m| tokens(&format!("{} {}", m.text, m.key.clone().unwrap_or_default().replace(':', " ")))).collect();
    let n = docs.len() as f32;
    let avg = docs.iter().map(|d| d.len()).sum::<usize>() as f32 / n;
    let mut df: HashMap<&str, f32> = HashMap::new();
    for d in &docs {
        let mut seen: Vec<&str> = d.iter().map(|w| w.as_str()).collect();
        seen.sort();
        seen.dedup();
        for w in seen {
            *df.entry(w).or_default() += 1.0;
        }
    }
    // BM25 (k1 1.2, b 0.75)
    let bm25: Vec<f32> = docs
        .iter()
        .map(|d| {
            q.iter()
                .map(|w| {
                    let f = d.iter().filter(|x| *x == w).count() as f32;
                    if f == 0.0 {
                        return 0.0;
                    }
                    let nq = df.get(w.as_str()).copied().unwrap_or(0.0);
                    let idf = ((n - nq + 0.5) / (nq + 0.5) + 1.0).ln();
                    idf * f * 2.2 / (f + 1.2 * (0.25 + 0.75 * d.len() as f32 / avg.max(1.0)))
                })
                .sum()
        })
        .collect();
    let top = bm25.iter().cloned().fold(0.0f32, f32::max);
    let mut scored: Vec<(f32, Memory)> = mems
        .iter()
        .zip(bm25)
        .filter(|(_, r)| q.is_empty() || *r > 0.0)
        .map(|(m, r)| {
            let hours = ((at - m.t) / 3600.0).max(0.0) as f32;
            let recency = 0.995f32.powf(hours);
            let rel = if top > 0.0 { r / top } else { 0.0 };
            (rel + recency + m.importance as f32 / 10.0, m.clone())
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.truncate(k);
    scored
}

/// The memories worth showing an agent about `query`, as lines ("- [note] I like late snares").
pub fn context(query: &str, k: usize) -> String {
    recall(query, k).iter().map(|(_, m)| format!("- [{}] {}", m.kind, m.text)).collect::<Vec<_>>().join("\n")
}

// ---- lessons from what you do ----

/// A pref's weight: lessons fade with a 60-day half-life, so tastes can change.
fn weight(m: &Memory, at: f64) -> f32 {
    0.5f32.powf(((at - m.t) / 86_400.0 / 60.0).max(0.0) as f32)
}

/// What the prefs add up to: for numeric keys the faded sum, for text keys the value chosen
/// most (faded), each with how strongly (≥ 1.5 means seen about twice: a lesson).
pub fn lessons(mems: &[Memory], at: f64) -> Vec<(String, serde_json::Value, f32)> {
    let mut num: HashMap<String, f32> = HashMap::new();
    let mut txt: HashMap<String, HashMap<String, f32>> = HashMap::new();
    for m in mems.iter().filter(|m| m.kind == "pref") {
        let Some(k) = &m.key else { continue };
        let w = weight(m, at);
        match &m.value {
            serde_json::Value::Number(x) => *num.entry(k.clone()).or_default() += x.as_f64().unwrap_or(0.0) as f32 * w,
            serde_json::Value::String(s) => *txt.entry(k.clone()).or_default().entry(s.clone()).or_default() += w,
            _ => {}
        }
    }
    let mut out: Vec<(String, serde_json::Value, f32)> = num.into_iter().map(|(k, v)| (k, serde_json::json!(v.signum() as i64), v.abs())).collect();
    for (k, vals) in txt {
        if let Some((v, w)) = vals.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
            out.push((k, serde_json::json!(v), w));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Learn from a change: what the session was before and after "make it darker", "swap the
/// piano for a pad" and so on. Returns what was learned.
pub fn learn_change(before: &crate::producer::Session, after: &crate::producer::Session, words: &str) -> Vec<String> {
    let style = after.spec.style.name().to_lowercase();
    let mut learned = Vec::new();
    let mut pref = |key: String, v: serde_json::Value, text: String| {
        if add("pref", &text, 5, Some(&key), v).is_ok() {
            learned.push(text);
        }
    };
    let d = after.spec.dark - before.spec.dark;
    if d != 0 {
        pref(format!("{style}:dark"), serde_json::json!(d.signum()), format!("{style}: made it {} (\"{words}\")", if d > 0 { "darker" } else { "brighter" }));
    }
    let e = after.spec.energy - before.spec.energy;
    if e != 0 {
        pref(format!("{style}:energy"), serde_json::json!(e.signum()), format!("{style}: made it {} (\"{words}\")", if e > 0 { "busier" } else { "sparser" }));
    }
    if after.spec.lead != before.spec.lead {
        pref(format!("{style}:lead"), serde_json::json!(if after.spec.lead { 1 } else { -1 }), format!("{style}: {} the lead", if after.spec.lead { "added" } else { "took out" }));
    }
    let p = after.pump - before.pump;
    if p != 0 {
        pref(format!("{style}:pump"), serde_json::json!(p.signum()), format!("{style}: {} sidechain pump", if p > 0 { "more" } else { "less" }));
    }
    for (part, sound) in &after.sounds {
        if before.sounds.get(part) != Some(sound) {
            let name = sound.split_once(':').map(|x| x.1).unwrap_or(sound);
            pref(format!("{style}:{part}:sound"), serde_json::json!(sound), format!("{style}: {name} on the {part}"));
        }
    }
    learned
}

/// Lean a new sketch on what was learned: a style when none was named (the one you make most,
/// once there are a few), then that style's lessons seen about twice or more. Returns what was
/// applied, for the report.
pub fn lean(spec: &mut crate::producer::Spec, sounds: &mut std::collections::BTreeMap<String, String>, words: &str) -> Vec<String> {
    lean_with(&all(), now(), spec, sounds, words)
}

pub fn lean_with(mems: &[Memory], at: f64, spec: &mut crate::producer::Spec, sounds: &mut std::collections::BTreeMap<String, String>, words: &str) -> Vec<String> {
    use crate::producer::Style;
    let mut said = Vec::new();
    if !crate::lingo::names_a_style(words, crate::producer::bpm_bars_in(words).0) {
        let mut count: HashMap<String, f32> = HashMap::new();
        for m in mems.iter().filter(|m| m.kind == "episode") {
            if let Some(s) = m.key.as_deref().and_then(|k| k.strip_prefix("made:")) {
                *count.entry(s.to_string()).or_default() += weight(m, at);
            }
        }
        if let Some((fav, n)) = count.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
            if n >= 2.5 {
                if let Some(st) = Style::parse(&fav) {
                    if st != spec.style {
                        spec.style = st;
                        said.push(format!("{} (what you make most)", st.name().to_lowercase()));
                    }
                }
            }
        }
    }
    let style = spec.style.name().to_lowercase();
    let w = words.to_lowercase();
    for (key, v, strength) in lessons(mems, at) {
        if strength < 1.5 {
            continue;
        }
        let Some(rest) = key.strip_prefix(&format!("{style}:")) else { continue };
        let n = v.as_i64().unwrap_or(0) as i8;
        match rest {
            // the words win: "bright" asked for outright isn't overruled by a habit of darker
            "dark" if !w.contains("dark") && !w.contains("bright") => {
                spec.dark = (spec.dark + n).clamp(-2, 2);
                said.push(if n > 0 { "a shade darker" } else { "a shade brighter" }.into());
            }
            "energy" if !w.contains("busy") && !w.contains("sparse") && !w.contains("chill") => {
                spec.energy = (spec.energy + n).clamp(-2, 2);
                said.push(if n > 0 { "a little busier" } else { "a little sparser" }.into());
            }
            "lead" if !w.contains("lead") && !w.contains("melody") => {
                spec.lead = n > 0;
                said.push(if n > 0 { "with a lead" } else { "no lead" }.into());
            }
            _ => {
                if let (Some(part), Some(s)) = (rest.strip_suffix(":sound"), v.as_str()) {
                    if !sounds.contains_key(part) {
                        sounds.insert(part.to_string(), s.to_string());
                        said.push(format!("{} on the {part}", s.split_once(':').map(|x| x.1).unwrap_or(s)));
                    }
                }
            }
        }
    }
    said
}

/// Note what was made, for "what you make most" and recall.
pub fn note_made(what: &str, spec: &crate::producer::Spec, words: &str) {
    let style = spec.style.name().to_lowercase();
    let _ = add(
        "episode",
        &format!("made a {what}: {} {style}, {:.0} BPM (\"{}\")", spec.key_name(), spec.bpm, words.trim()),
        3,
        Some(&format!("made:{style}")),
        serde_json::Value::Null,
    );
}

/// What Lookout has learned, in plain words (for "what have you learned").
pub fn summary() -> String {
    let mems = all();
    if mems.is_empty() {
        return format!("nothing remembered yet ({})", path().display());
    }
    let at = now();
    let mut out = vec![format!("{} memories in {}", mems.len(), path().display())];
    let ls: Vec<String> = lessons(&mems, at)
        .into_iter()
        .filter(|l| l.2 >= 1.5)
        .map(|(k, v, s)| format!("  {k} → {} (seen ×{s:.1})", v.as_str().map(|x| x.to_string()).unwrap_or_else(|| v.to_string())))
        .collect();
    if !ls.is_empty() {
        out.push("lessons applied to new sketches:".into());
        out.extend(ls);
    }
    let notes: Vec<String> = mems.iter().rev().filter(|m| m.kind == "note").take(8).map(|m| format!("  [{}] {}", m.id, m.text)).collect();
    if !notes.is_empty() {
        out.push("notes:".into());
        out.extend(notes);
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: u64, t: f64, kind: &str, text: &str, imp: u8, key: Option<&str>, value: serde_json::Value) -> Memory {
        Memory { id, t, kind: kind.into(), text: text.into(), importance: imp, key: key.map(|k| k.into()), value }
    }

    #[test]
    fn recall_weighs_relevance_recency_and_importance() {
        let day = 86_400.0;
        let now = 100.0 * day;
        let mems = vec![
            m(1, now - 30.0 * day, "note", "the user likes late snares in hiphop", 8, None, serde_json::Value::Null),
            m(2, now - 3600.0, "episode", "made a sketch: A minor lofi, 82 BPM", 3, None, serde_json::Value::Null),
            m(3, now - 60.0, "note", "snare too loud last time in the trap beat", 4, None, serde_json::Value::Null),
        ];
        let r = rank(&mems, "snares", 5, now);
        assert_eq!(r.len(), 2, "only what's about snares");
        // the fresh one wins on recency, the old one stays in on importance
        assert_eq!(r[0].1.id, 3);
        let r = rank(&mems, "hiphop snare", 5, now);
        assert_eq!(r[0].1.id, 1, "more of the words, and important");
        // no query: recency and importance alone
        assert_eq!(rank(&mems, "", 1, now)[0].1.id, 3);
    }

    #[test]
    fn habits_become_lessons_and_lean_the_next_sketch() {
        let day = 86_400.0;
        let now = 400.0 * day;
        let p = |t: f64, k: &str, v: serde_json::Value| m(0, t, "pref", "", 5, Some(k), v);
        let mut mems = vec![p(now - day, "lofi:dark", serde_json::json!(1))];
        let mut spec = crate::producer::parse_request("make a lofi beat");
        let mut sounds = Default::default();
        assert!(lean_with(&mems, now, &mut spec.clone(), &mut sounds, "make a lofi beat").is_empty(), "once is not a habit");
        mems.push(p(now - 2.0 * day, "lofi:dark", serde_json::json!(1)));
        mems.push(p(now - 2.0 * day, "lofi:chords:sound", serde_json::json!("sounds:Grand Piano")));
        mems.push(p(now - 3.0 * day, "lofi:chords:sound", serde_json::json!("sounds:Grand Piano")));
        let said = lean_with(&mems, now, &mut spec, &mut sounds, "make a lofi beat");
        assert_eq!(spec.dark, 1, "{said:?}");
        assert_eq!(sounds.get("chords").map(|s| s.as_str()), Some("sounds:Grand Piano"));
        // the words win over the habit
        let mut bright = crate::producer::parse_request("make a bright lofi beat");
        let before = bright.dark;
        lean_with(&mems, now, &mut bright, &mut Default::default(), "make a bright lofi beat");
        assert_eq!(bright.dark, before);
        // other styles aren't touched
        let mut trap = crate::producer::parse_request("make a trap beat");
        assert!(lean_with(&mems, now, &mut trap, &mut Default::default(), "make a trap beat").is_empty());
        // lessons fade: a year on, two darkers are no longer a habit
        assert!(lean_with(&mems, now + 365.0 * day, &mut crate::producer::parse_request("lofi"), &mut Default::default(), "lofi").is_empty());
    }

    #[test]
    fn the_style_you_make_most_is_the_default() {
        let now = 1000.0 * 86_400.0;
        let e = |k: &str| m(0, now - 100.0, "episode", "made", 3, Some(k), serde_json::Value::Null);
        let mems = vec![e("made:darkwave"), e("made:darkwave"), e("made:darkwave"), e("made:lofi")];
        let mut spec = crate::producer::parse_request("make a song");
        let said = lean_with(&mems, now, &mut spec, &mut Default::default(), "make a song");
        assert_eq!(spec.style, crate::producer::Style::Darkwave, "{said:?}");
        // a style named in the words always wins
        let mut named = crate::producer::parse_request("make a house song");
        lean_with(&mems, now, &mut named, &mut Default::default(), "make a house song");
        assert_eq!(named.style, crate::producer::Style::House);
    }

    #[test]
    fn remembers_and_forgets_on_disk() {
        // a temp file in tests (see path); this is the only test that writes it
        let dir = path().parent().unwrap().to_path_buf();
        let _ = std::fs::remove_dir_all(&dir);
        add("note", "likes tape hiss on everything", 8, None, serde_json::Value::Null).unwrap();
        add("note", "hates the 808 cowbell", 7, None, serde_json::Value::Null).unwrap();
        assert_eq!(all().len(), 2);
        assert_eq!(recall("cowbell", 3)[0].1.text, "hates the 808 cowbell");
        assert_eq!(forget("cowbell").unwrap(), 1);
        assert_eq!(all().len(), 1);
        assert!(context("tape", 3).contains("tape hiss"));
        assert_eq!(tokens("recording records recorded snares"), vec!["record", "record", "record", "snare"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
