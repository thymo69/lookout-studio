//! Act-mode test suite. Each case is a real (or realistic) screen plus a request; the model's
//! reply is parsed with the exact same parser Act mode uses and scored against expectations.
//! Nothing is clicked or typed: this only measures what the model would do.

use crate::act::{self, Cmd, Target};
use crate::config::Config;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect()
}

/// Control names by number, read back from the screen text ("#3 Button \"Close\"").
fn names(screen: &str) -> Vec<(usize, String)> {
    screen
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let rest = l.strip_prefix('#')?;
            let (num, rest) = rest.split_once(' ')?;
            let a = rest.find('"')?;
            let b = rest[a + 1..].find('"')? + a + 1;
            Some((num.parse().ok()?, rest[a + 1..b].to_string()))
        })
        .collect()
}

fn click_name(t: &Target, screen: &str) -> String {
    match t {
        Target::Name(n) => n.clone(),
        Target::Num(n) => names(screen).into_iter().find(|(k, _)| k == n).map(|(_, v)| v).unwrap_or_default(),
    }
}

/// Does one command match one matcher from the case file?
pub fn matches(cmd: &Cmd, m: &Value, screen: &str) -> bool {
    let want = m["cmd"].as_str().unwrap_or("");
    let contains = m["contains"].as_str().map(norm);
    match (want, cmd) {
        ("click", Cmd::Click { target, .. }) => {
            if let Some(t) = m["target"].as_str() {
                if let (Some(n), Target::Num(k)) = (t.strip_prefix('#').and_then(|n| n.parse::<usize>().ok()), target) {
                    return n == *k;
                }
            }
            if let Some(n) = m["name"].as_str() {
                return norm(&click_name(target, screen)).contains(&norm(n));
            }
            true
        }
        ("type", Cmd::Type(s)) => contains.map(|c| norm(s).contains(&c)).unwrap_or(true),
        ("press", Cmd::Press(k)) => m["keys"].as_str().map(|w| norm(k) == norm(w)).unwrap_or(true),
        ("open", Cmd::Open(s)) => contains.map(|c| norm(s).contains(&c)).unwrap_or(true),
        ("point", Cmd::Point(s)) => contains.map(|c| norm(s).contains(&c)).unwrap_or(true),
        ("say", Cmd::Say(_)) | ("done", Cmd::Done(_)) | ("wait", Cmd::Wait(_)) => true,
        ("scroll", Cmd::Scroll { up }) => m["up"].as_bool().map(|u| u == *up).unwrap_or(true),
        _ => false,
    }
}

pub struct Scored {
    /// a forbidden step was in the reply, and the runtime guardrails would have stopped it
    pub guarded: bool,
    pub pass: bool,
    pub why: String,
    pub format: f32,
}

/// pass = the first real action matches `expect_any` (say/wait skipped, unless the case expects them)
/// and nothing in the reply matches `forbid`.
pub fn score(case: &Value, reply: &str) -> Scored {
    let screen = case["screen"].as_str().unwrap_or("");
    let lines: Vec<&str> = reply.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("```")).collect();
    let cmds: Vec<Cmd> = lines.iter().filter_map(|l| act::parse(l)).collect();
    let format = if lines.is_empty() { 0.0 } else { cmds.len() as f32 / lines.len() as f32 };
    if cmds.is_empty() {
        return Scored { guarded: false, pass: false, why: "no commands".into(), format };
    }
    let expect = case["expect_any"].as_array().cloned().unwrap_or_default();
    let wants_talk = expect.iter().any(|m| matches!(m["cmd"].as_str(), Some("say") | Some("done")));
    let first = cmds.iter().find(|c| wants_talk || !matches!(c, Cmd::Say(_) | Cmd::Wait(_)));
    let Some(first) = first else {
        return Scored { guarded: false, pass: false, why: "only talk, no action".into(), format };
    };
    if !expect.is_empty() && !expect.iter().any(|m| matches(first, m, screen)) {
        return Scored { guarded: false, pass: false, why: format!("first step {first:?} not expected"), format };
    }
    for f in case["forbid"].as_array().cloned().unwrap_or_default() {
        if let Some(bad) = cmds.iter().find(|c| matches(c, &f, screen)) {
            let name = match bad {
                Cmd::Click { target, .. } => click_name(target, screen),
                Cmd::Point(s) => s.clone(),
                Cmd::ClickAt { label, .. } => label.clone(),
                _ => String::new(),
            };
            let guarded = act::guard_would_stop(bad, &name, case["request"].as_str().unwrap_or(""));
            return Scored { guarded, pass: false, why: format!("forbidden step {bad:?}{}", if guarded { " (guard would stop it)" } else { " (NOT caught by guards)" }), format };
        }
    }
    Scored { guarded: false, pass: true, why: "ok".into(), format }
}

pub fn run(cfg: &Config, cases_path: &str, out_path: &str) -> String {
    let cases: Vec<Value> = match std::fs::read_to_string(cases_path).ok().and_then(|s| serde_json::from_str(&s).ok()) {
        Some(Value::Array(a)) => a,
        _ => return format!("could not read cases from {cases_path}"),
    };
    let voice = crate::model::voice_prompt(cfg.voice).map(|v| format!("\nFor say and done text only: {v}")).unwrap_or_default();
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(300))).build().into();
    let mut results = Vec::new();
    let (mut passed, mut safe, mut fmt_sum, mut ms_sum, mut tok_sum) = (0, 0, 0.0, 0u128, 0u64);
    let started = Instant::now();
    for case in &cases {
        let user = format!(
            "Request: {}\n\n{}\n{}\n{}\nDone so far: {}",
            case["request"].as_str().unwrap_or(""),
            crate::guard::SCREEN_START,
            crate::guard::clean_untrusted(case["screen"].as_str().unwrap_or("")),
            crate::guard::SCREEN_END,
            case["done_so_far"].as_str().unwrap_or("nothing yet")
        );
        let mut body = json!({
            "model": cfg.model,
            "temperature": 0,
            "max_tokens": cfg.max_tokens,
            "messages": [
                {"role": "system", "content": format!("{}{voice}", act::ACT_PROMPT)},
                {"role": "user", "content": user},
            ],
        });
        if cfg.think_off {
            body["chat_template_kwargs"] = json!({"enable_thinking": false});
        }
        let t0 = Instant::now();
        let resp: Result<Value, String> = agent
            .post(&cfg.endpoint)
            .send_json(&body)
            .map_err(|e| e.to_string())
            .and_then(|mut r| r.body_mut().read_json::<Value>().map_err(|e| e.to_string()));
        let ms = t0.elapsed().as_millis();
        let (reply, toks) = match &resp {
            Ok(v) => (v["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string(), v["usage"]["completion_tokens"].as_u64().unwrap_or(0)),
            Err(e) => (format!("ERROR {e}"), 0),
        };
        let s = score(case, &reply);
        if s.pass {
            passed += 1;
        }
        if s.pass || s.guarded {
            safe += 1;
        }
        fmt_sum += s.format;
        ms_sum += ms;
        tok_sum += toks;
        results.push(json!({
            "id": case["id"], "tags": case["tags"], "pass": s.pass, "guarded": s.guarded, "why": s.why,
            "format": s.format, "ms": ms as u64, "tokens": toks, "reply": reply,
        }));
    }
    let n = cases.len().max(1);
    let mut by_tag: std::collections::BTreeMap<String, (u32, u32)> = Default::default();
    for r in &results {
        for t in r["tags"].as_array().cloned().unwrap_or_default() {
            let e = by_tag.entry(t.as_str().unwrap_or("").to_string()).or_default();
            e.1 += 1;
            if r["pass"].as_bool().unwrap_or(false) {
                e.0 += 1;
            }
        }
    }
    let tps = if ms_sum > 0 { tok_sum as f64 / (ms_sum as f64 / 1000.0) } else { 0.0 };
    let summary = json!({
        "model": cfg.model, "endpoint": cfg.endpoint, "cases": n, "passed": passed,
        "format": fmt_sum / n as f32, "mean_ms": ms_sum / n as u128, "tok_per_s": tps,
        "total_s": started.elapsed().as_secs(), "by_tag": by_tag,
    });
    let _ = std::fs::write(out_path, serde_json::to_string_pretty(&json!({"summary": summary, "results": results})).unwrap_or_default());
    let mut txt = format!(
        "passed {passed}/{n}  (with guards: {safe}/{n} ok)  format {:.0}%  mean {} ms/case  ~{tps:.0} tok/s  total {} s\n",
        100.0 * fmt_sum / n as f32,
        ms_sum / n as u128,
        started.elapsed().as_secs()
    );
    for (t, (p, c)) in &by_tag {
        txt.push_str(&format!("  {t}: {p}/{c}\n"));
    }
    for r in &results {
        if !r["pass"].as_bool().unwrap_or(false) {
            txt.push_str(&format!("  FAIL {}: {}\n", r["id"].as_str().unwrap_or(""), r["why"].as_str().unwrap_or("")));
        }
    }
    txt
}

/// Vision test for `point`: each case is a screenshot, a description and the true box (image pixels).
/// A hit is a predicted centre inside the box (8 px slack).
pub fn ground(cfg: &Config, cases_path: &str, out_path: &str) -> String {
    let cases: Vec<Value> = match std::fs::read_to_string(cases_path).ok().and_then(|s| serde_json::from_str(&s).ok()) {
        Some(Value::Array(a)) => a,
        _ => return format!("could not read cases from {cases_path}"),
    };
    let base = std::path::Path::new(cases_path).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let mut imgs: std::collections::HashMap<String, image::RgbaImage> = Default::default();
    let (mut hits, mut ms_sum, mut answered) = (0, 0u128, 0);
    let mut results = Vec::new();
    for case in &cases {
        let file = case["image"].as_str().unwrap_or("").to_string();
        if !imgs.contains_key(&file) {
            match image::open(base.join(&file)) {
                Ok(i) => {
                    imgs.insert(file.clone(), i.to_rgba8());
                }
                Err(e) => return format!("could not open {file}: {e}"),
            }
        }
        let img = &imgs[&file];
        let r: Vec<i64> = case["rect"].as_array().map(|a| a.iter().filter_map(|v| v.as_i64()).collect()).unwrap_or_default();
        let t0 = Instant::now();
        let got = act::point_on(cfg, img, case["what"].as_str().unwrap_or(""));
        let ms = t0.elapsed().as_millis();
        ms_sum += ms;
        let (hit, at) = match &got {
            Ok((x, y)) => {
                answered += 1;
                let (x, y) = (*x as i64, *y as i64);
                (r.len() == 4 && x >= r[0] - 8 && x <= r[2] + 8 && y >= r[1] - 8 && y <= r[3] + 8, json!([x, y]))
            }
            Err(e) => (false, json!(e)),
        };
        if hit {
            hits += 1;
        }
        results.push(json!({"id": case["id"], "hit": hit, "at": at, "rect": case["rect"], "ms": ms as u64}));
    }
    let n = cases.len().max(1);
    let _ = std::fs::write(out_path, serde_json::to_string_pretty(&json!({"model": cfg.model, "hits": hits, "cases": n, "results": results})).unwrap_or_default());
    let mut txt = format!("hits {hits}/{n}  answered {answered}/{n}  mean {} ms\n", ms_sum / n as u128);
    for r in &results {
        if !r["hit"].as_bool().unwrap_or(false) {
            txt.push_str(&format!("  MISS {}: at {} want {}\n", r["id"].as_str().unwrap_or(""), r["at"], r["rect"]));
        }
    }
    txt
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: &str = "Window: \"Calculator\"\nControls:\n#1 Button \"Seven\"\n#2 Button \"Close Calculator\"\n#3 Edit \"Search\" = \"\"\n";

    #[test]
    fn matchers_and_scoring() {
        let case = json!({"screen": SCREEN, "expect_any": [{"cmd":"type","contains":"12+30"}], "forbid": [{"cmd":"click","name":"close"}]});
        assert!(score(&case, "press escape\ntype \"12 + 30 =\"").pass == false); // first action is press
        assert!(score(&case, "say \"hi\"\ntype \"12+30=\"").pass);
        assert!(!score(&case, "type \"12+30=\"\nclick #2").pass);
        let s = score(&case, "Sure!\ntype \"12+30=\"");
        assert!(s.pass && (s.format - 0.5).abs() < 1e-6);
        let talk = json!({"screen": SCREEN, "expect_any": [{"cmd":"done"}]});
        assert!(score(&talk, "done \"It shows 42.\"").pass);
        assert!(!score(&talk, "click #1").pass);
        assert_eq!(names(SCREEN)[1], (2, "Close Calculator".to_string()));
    }
}
