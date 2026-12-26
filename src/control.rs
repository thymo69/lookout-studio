//! Control channel into a running overlay, so a coding assistant (through `--mcp`) can work *with*
//! the user on screen: say something, point at a spot, ask a yes/no question, run an Act task,
//! read the live studio view.
//!
//! Security: listens on 127.0.0.1 only, on a random port, and every request must carry a random
//! token that is written to a file only this user can read (%LOCALAPPDATA%\lookout-studio).
//! Act tasks go through the same guardrails and confirm cards as typed ones.

use crate::agent::Shared;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Highlight {
    /// physical screen pixels
    pub rect: (f32, f32, f32, f32),
    pub label: String,
    pub until: Instant,
}

pub fn highlights() -> &'static Mutex<Vec<Highlight>> {
    static H: OnceLock<Mutex<Vec<Highlight>>> = OnceLock::new();
    H.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn info_path() -> std::path::PathBuf {
    // In the user's profile, not AppData: packaged apps (e.g. Store Python) get AppData redirected
    // to a private copy and would read a stale file.
    let base = std::env::var("USERPROFILE").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    base.join(".lookout-studio").join("control.json")
}

pub fn random_token() -> String {
    // 128 bits from the OS RNG via a fresh RandomState pair; good enough for a local, per-run secret
    use std::hash::{BuildHasher, Hasher};
    let mut s = String::new();
    for _ in 0..4 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        s.push_str(&format!("{:016x}", h.finish()));
    }
    s
}

pub fn spawn(shared: Arc<Shared>) {
    let Ok(listener) = TcpListener::bind("127.0.0.1:0") else { return };
    let Ok(addr) = listener.local_addr() else { return };
    let token = random_token();
    let path = info_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, json!({"port": addr.port(), "token": token, "pid": std::process::id()}).to_string());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let shared = shared.clone();
            let token = token.clone();
            std::thread::spawn(move || {
                let _ = serve(stream, &shared, &token);
            });
        }
    });
}

fn serve(stream: TcpStream, shared: &Arc<Shared>, token: &str) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut w = stream.try_clone()?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    let req: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
    let reply = if req["token"].as_str() != Some(token) {
        json!({"ok": false, "error": "bad token"})
    } else {
        handle(&req, shared)
    };
    writeln!(w, "{reply}")
}

fn handle(req: &Value, shared: &Arc<Shared>) -> Value {
    let s = |k: &str| req[k].as_str().unwrap_or("").to_string();
    match req["cmd"].as_str().unwrap_or("") {
        "say" => {
            crate::overlay::caption_pub(shared, s("text"));
            json!({"ok": true})
        }
        "point" => {
            let r = &req["rect"];
            let f = |i: usize| r[i].as_f64().unwrap_or(0.0) as f32;
            let secs = req["secs"].as_f64().unwrap_or(6.0).clamp(1.0, 60.0);
            highlights().lock().unwrap().push(Highlight { rect: (f(0), f(1), f(2), f(3)), label: s("label"), until: Instant::now() + Duration::from_secs_f64(secs) });
            json!({"ok": true})
        }
        "ask" => {
            if shared.pending.lock().unwrap().is_some() {
                return json!({"ok": false, "error": "another question is already on screen"});
            }
            shared.confirm.store(0, Ordering::Relaxed);
            *shared.pending.lock().unwrap() = Some(format!("{}\n(from your coding assistant)", s("question")));
            let start = Instant::now();
            let secs = req["secs"].as_u64().unwrap_or(60).clamp(5, 300);
            let answer = loop {
                match shared.confirm.load(Ordering::Relaxed) {
                    1 => break "yes",
                    -1 => break "no",
                    _ if start.elapsed() > Duration::from_secs(secs) => break "no answer",
                    _ => std::thread::sleep(Duration::from_millis(40)),
                }
            };
            *shared.pending.lock().unwrap() = None;
            json!({"ok": true, "answer": answer})
        }
        "act" => {
            if shared.act_running.load(Ordering::Relaxed) {
                return json!({"ok": false, "error": "an Act task is already running"});
            }
            let log = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("act-log.txt"))).unwrap_or_default();
            let before = std::fs::read_to_string(&log).map(|t| t.lines().count()).unwrap_or(0);
            shared.request_hwnd.store(shared.target_hwnd.load(Ordering::Relaxed), Ordering::Relaxed);
            *shared.act_request.lock().unwrap() = Some(s("task"));
            let start = Instant::now();
            // wait for it to start, then to finish
            while !shared.act_running.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(3) {
                std::thread::sleep(Duration::from_millis(30));
            }
            while shared.act_running.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(180) {
                std::thread::sleep(Duration::from_millis(100));
            }
            let lines: Vec<String> = std::fs::read_to_string(&log).unwrap_or_default().lines().skip(before).map(|l| l.splitn(2, ' ').nth(1).unwrap_or("").to_string()).collect();
            json!({"ok": true, "log": lines})
        }
        "input" => input(req, shared),
        "app_action" => app_action(req, shared),
        "tuner" => {
            crate::overlay::address_tuner(req["secs"].as_f64().unwrap_or(10.0) as f32);
            json!({"ok": true})
        }
        "panel" => {
            let open = req["open"].as_bool().unwrap_or(true);
            shared.show.store(true, Ordering::Relaxed);
            shared.ask_open.store(open, Ordering::Relaxed);
            json!({"ok": true})
        }
        "alert" => {
            crate::alerts::fire(req["text"].as_str().unwrap_or("Test alert"));
            json!({"ok": true, "alerts": crate::alerts::state()})
        }
        "watch_state" => json!({"ok": true, "watch": crate::alerts::state()}),
        "jam" => {
            if let Some(on) = req["on"].as_bool() {
                crate::jam::set_on(on);
            }
            if let Some(s) = req["style"].as_str() {
                match crate::jam::Style::from_name(s) {
                    Some(st) => crate::jam::set_style(st),
                    None => return json!({"ok": false, "error": format!("unknown style {s}: pulse, half or walk")}),
                }
            }
            if let Some(ms) = req["offset_ms"].as_u64() {
                crate::jam::OFFSET_MS.store(ms.min(300) as u32, Ordering::Relaxed);
            }
            let j = crate::jam::view().lock().unwrap().clone();
            json!({"ok": true, "status": crate::jam::status(), "on": crate::jam::JAM_ON.load(Ordering::Relaxed), "bpm": j.bpm, "confidence": j.confidence,
                   "playing": j.playing, "beat": j.beat, "chord": j.root, "style": j.style.name(), "offset_ms": crate::jam::OFFSET_MS.load(Ordering::Relaxed)})
        }
        "heard" => {
            // what the jam has heard: tempo and chord loop (needs listening + jam's ears running)
            let key = crate::live::view().lock().unwrap().key.clone();
            match crate::jam::heard_song().lock().unwrap().clone() {
                Some(h) => json!({"ok": true, "bpm": h.bpm, "chords": h.chords, "looped": h.looped, "age_s": h.at.elapsed().as_secs_f32(), "key": key}),
                None => json!({"ok": false, "error": "nothing heard yet: turn on listening, then play a few bars (the chord loop needs to come round twice)"}),
            }
        }
        "view" => {
            let v = crate::live::view().lock().unwrap().clone();
            json!({
                "ok": true,
                "status": shared.status.lock().unwrap().clone(),
                "act_running": shared.act_running.load(Ordering::Relaxed),
                "studio": {
                    "listening": !v.input.is_empty(),
                    "note": v.note.map(crate::live::note_name),
                    "hz": v.hz, "cents": v.cents, "level": v.level,
                    "key": v.key, "scale": v.key.as_deref().and_then(crate::chords::scale_of),
                    "chord": crate::chords::view().lock().unwrap().chord.clone(),
                    "chord_notes": crate::chords::view().lock().unwrap().notes.iter().map(|n| crate::live::note_name(*n)).collect::<Vec<_>>(),
                    "recent_notes": v.recent.iter().map(|n| crate::live::note_name(*n)).collect::<Vec<_>>(),
                    "recent_chords": crate::chords::view().lock().unwrap().recent.clone(),
                    "input": v.input, "midi_out": v.midi_out, "latency_ms": v.latency_ms, "jam": crate::jam::status()
                }
            })
        }
        other => json!({"ok": false, "error": format!("unknown command {other}")}),
    }
}

/// Latest alert text for the overlay flash (e.g. "Splash!").
pub static LAST_ALERT: Mutex<Option<(String, Instant)>> = Mutex::new(None);

pub fn set_alert(what: &str) {
    *LAST_ALERT.lock().unwrap() = Some((what.to_string(), Instant::now()));
}

/// Activity energy for the border: each action adds some, it bleeds off with a ~1 s half-life.
static ACTIVITY: Mutex<(f32, Option<Instant>)> = Mutex::new((0.0, None));

pub fn bump(amount: f32) {
    let mut a = ACTIVITY.lock().unwrap();
    let now = activity_at(&a);
    *a = ((now + amount).min(1.6), Some(Instant::now()));
}

fn activity_at(a: &(f32, Option<Instant>)) -> f32 {
    match a.1 {
        Some(t) => a.0 * 0.5f32.powf(t.elapsed().as_secs_f32() / 1.0),
        None => 0.0,
    }
}

pub fn activity() -> f32 {
    activity_at(&ACTIVITY.lock().unwrap())
}

/// Ask on the overlay (same card as Act mode). True on yes.
fn confirm(shared: &Shared, what: &str, why: &str) -> bool {
    if shared.pending.lock().unwrap().is_some() {
        return false;
    }
    shared.confirm.store(0, Ordering::Relaxed);
    *shared.pending.lock().unwrap() = Some(format!("{what}\n({why})"));
    let start = Instant::now();
    let yes = loop {
        match shared.confirm.load(Ordering::Relaxed) {
            1 => break true,
            -1 => break false,
            _ if start.elapsed() > Duration::from_secs(60) => break false,
            _ => std::thread::sleep(Duration::from_millis(40)),
        }
    };
    *shared.pending.lock().unwrap() = None;
    yes
}

/// Don't fight the user for the mouse: if they are moving it, wait until it rests.
fn wait_for_still_mouse() -> bool {
    let start = Instant::now();
    let mut last = crate::act::cursor();
    let mut still = Instant::now();
    while start.elapsed() < Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(50));
        let now = crate::act::cursor();
        if now != last {
            last = now;
            still = Instant::now();
        } else if still.elapsed() > Duration::from_millis(250) {
            return true;
        }
    }
    false
}

fn show_cursor(shared: &Arc<Shared>, x: i32, y: i32) {
    *shared.ai_cursor.lock().unwrap() = Some((x as f32, y as f32));
    let sh = shared.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1800));
        let mut c = sh.ai_cursor.lock().unwrap();
        if *c == Some((x as f32, y as f32)) && !sh.act_running.load(Ordering::Relaxed) {
            *c = None;
        }
    });
}

/// Direct control for the coding assistant. Everything is visible (Lookout's cursor flies to the
/// spot first, the border brightens with activity) and goes through the same guards as Act
/// mode: secrets are never typed, Lookout's own keys can't be pressed, and risky clicks, keys or
/// text ask on the overlay. Your own cursor is put back after each click.
fn input(req: &Value, shared: &Arc<Shared>) -> Value {
    use crate::act::{guard_would_stop, looks_secret, Cmd};
    use enigo::{Axis, Button, Coordinate, Direction, Enigo, Keyboard, Mouse, Settings};
    if shared.act_running.load(Ordering::Relaxed) {
        return json!({"ok": false, "error": "an Act task is running"});
    }
    if unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() } != 0 {
        return json!({"ok": false, "error": "Lookout is running as administrator; direct control is off"});
    }
    let intent = req["intent"].as_str().unwrap_or("");
    let Ok(mut en) = Enigo::new(&Settings::default()) else { return json!({"ok": false, "error": "no input device"}) };
    let action = req["action"].as_str().unwrap_or("");
    let ask = |what: String, cmd: &Cmd, name: &str| -> Result<(), String> {
        if guard_would_stop(cmd, name, intent) {
            if confirm(shared, &what, "a guard flagged this; the assistant asked") {
                Ok(())
            } else {
                Err(format!("the user said no (or didn't answer) to: {what}"))
            }
        } else {
            Ok(())
        }
    };
    // keys and text go to the foreground window: if the caller named one that isn't in front,
    // bring it forward first (never another one)
    if matches!(action, "key" | "type") {
        if let Some(want) = req["window"].as_str().filter(|w| !w.is_empty()) {
            let fg = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } as isize;
            if !crate::act::window_title(fg).to_lowercase().contains(&want.to_lowercase()) {
                if let Some(w) = crate::mcp::find_window(want) {
                    bring_to_front(w.0);
                    std::thread::sleep(Duration::from_millis(150));
                }
            }
        }
    }
    // which window would get this input: the one under the point for mouse actions, else the
    // foreground one. Guards run on it, and if the caller named a window it must be that one.
    let (x0, y0) = (req["x"].as_f64(), req["y"].as_f64());
    let target = unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetAncestor, GetForegroundWindow, WindowFromPoint, GA_ROOT};
        match (x0, y0) {
            (Some(x), Some(y)) => GetAncestor(WindowFromPoint(windows_sys::Win32::Foundation::POINT { x: x as i32, y: y as i32 }), GA_ROOT),
            _ => GetForegroundWindow(),
        }
    } as isize;
    let title = crate::act::window_title(target);
    let exe = crate::guard::exe_of(target);
    if action != "move" {
        match crate::guard::check_window(&title, &exe) {
            crate::guard::Verdict::Block(why) => return json!({"ok": false, "error": format!("refused: {why}")}),
            crate::guard::Verdict::Confirm(why) => {
                if !confirm(shared, &format!("Let the assistant use \"{title}\""), &why) {
                    return json!({"ok": false, "error": format!("the user said no to using \"{title}\"")});
                }
            }
            crate::guard::Verdict::Allow => {}
        }
    }
    if let Some(want) = req["window"].as_str().filter(|w| !w.is_empty()) {
        // an untitled popup or tool window of the same app counts as that app (Live opens these);
        // for keys, hand focus back to the named main window first
        let same_app = !title.to_lowercase().contains(&want.to_lowercase())
            && crate::mcp::find_window(want).is_some_and(|w| {
                let ok = crate::guard::exe_of(w.0) == exe && !exe.is_empty();
                if ok && matches!(action, "key" | "type") && !bring_to_front(w.0) {
                    // the app won't give focus back: it is showing a modal box of its own
                    return false;
                }
                ok
            });
        if !same_app && title.is_empty() && crate::mcp::find_window(want).is_some_and(|w| crate::guard::exe_of(w.0) == exe) {
            return json!({"ok": false, "error": format!("\"{want}\" is showing a dialog box; answer it first: look with lookout_screenshot, then click its button or send the key without `window`")});
        }
        if !same_app && !title.to_lowercase().contains(&want.to_lowercase()) {
            return json!({"ok": false, "error": format!("\"{want}\" is not the window there (it is \"{title}\"); use action focus first")});
        }
    }
    let result: Result<String, String> = (|| match action {
        "focus" => {
            let want = req["window"].as_str().unwrap_or("").to_lowercase();
            let w = crate::mcp::find_window(&want).ok_or("no such window")?;
            if let crate::guard::Verdict::Block(why) = crate::guard::check_window(&w.1, &crate::guard::exe_of(w.0)) {
                return Err(format!("refused: {why}"));
            }
            if !bring_to_front(w.0) {
                return Err(format!("Windows would not bring \"{}\" to the front", w.1));
            }
            std::thread::sleep(Duration::from_millis(150));
            Ok(format!("brought \"{}\" to the front", w.1))
        }
        "click" | "double_click" | "right_click" | "move" => {
            let (x, y) = (req["x"].as_f64().ok_or("x missing")? as i32, req["y"].as_f64().ok_or("y missing")? as i32);
            let under = uiautomation::UIAutomation::new()
                .and_then(|a| a.element_from_point(uiautomation::types::Point::new(x, y)))
                .and_then(|e| e.get_name())
                .unwrap_or_default();
            show_cursor(shared, x, y);
            bump(0.5);
            if action == "move" {
                return Ok(format!("cursor shown at {x},{y} over \"{}\"", crate::uia::one_line(&under)));
            }
            ask(format!("Click \"{under}\""), &Cmd::ClickAt { x: 0.0, y: 0.0, label: String::new(), double: false, right: false }, &under)?;
            std::thread::sleep(Duration::from_millis(260)); // let the eye follow Lookout's cursor
            if !wait_for_still_mouse() {
                return Err("you were using the mouse, so I held off".into());
            }
            let back = crate::act::cursor();
            let b = if action == "right_click" { Button::Right } else { Button::Left };
            let _ = en.move_mouse(x, y, Coordinate::Abs);
            let _ = en.button(b, Direction::Click);
            if action == "double_click" {
                let _ = en.button(b, Direction::Click);
            }
            std::thread::sleep(Duration::from_millis(30));
            let _ = en.move_mouse(back.0, back.1, Coordinate::Abs);
            Ok(format!("{action} at {x},{y} on \"{}\"", crate::uia::one_line(&under)))
        }
        "type" => {
            let text = req["text"].as_str().unwrap_or("");
            if looks_secret(text) {
                return Err("that looks like a password or card number; I never type those".into());
            }
            ask(format!("Type \"{}\"", text.chars().take(60).collect::<String>()), &Cmd::Type(text.into()), "")?;
            bump(0.3 + (text.len() as f32 / 200.0).min(0.6));
            let _ = en.text(text);
            Ok(format!("typed {} characters", text.chars().count()))
        }
        "key" => {
            let k = req["keys"].as_str().unwrap_or("").to_lowercase().replace(' ', "");
            let keys = crate::act::parse_keys(&k).ok_or(format!("unknown keys {k}"))?;
            if guard_would_stop(&Cmd::Press(k.clone()), "", intent) && ["ctrl+alt+y", "ctrl+alt+n", "ctrl+alt+k", "ctrl+alt+l", "ctrl+alt+p", "ctrl+alt+q"].contains(&k.as_str()) {
                return Err("those are Lookout's own keys (yes/no/stop); only you press them".into());
            }
            ask(format!("Press {k}"), &Cmd::Press(k.clone()), "")?;
            bump(0.4);
            for key in &keys {
                let _ = en.key(*key, Direction::Press);
            }
            // hold_ms: keep the keys down (to sound a note through a DAW's computer keyboard)
            if let Some(ms) = req["hold_ms"].as_u64() {
                std::thread::sleep(Duration::from_millis(ms.min(5000)));
            }
            for key in keys.iter().rev() {
                let _ = en.key(*key, Direction::Release);
            }
            Ok(format!("pressed {k}"))
        }
        "scroll" => {
            let amount = req["amount"].as_i64().unwrap_or(-3) as i32;
            if let (Some(x), Some(y)) = (req["x"].as_f64(), req["y"].as_f64()) {
                show_cursor(shared, x as i32, y as i32);
                if !wait_for_still_mouse() {
                    return Err("you were using the mouse, so I held off".into());
                }
                let back = crate::act::cursor();
                let _ = en.move_mouse(x as i32, y as i32, Coordinate::Abs);
                let _ = en.scroll(-amount, Axis::Vertical);
                let _ = en.move_mouse(back.0, back.1, Coordinate::Abs);
            } else {
                let _ = en.scroll(-amount, Axis::Vertical);
            }
            bump(0.3);
            Ok(format!("scrolled {amount}"))
        }
        other => Err(format!("unknown action {other}")),
    })();
    match result {
        Ok(m) => json!({"ok": true, "done": m}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

/// Plain words ("new midi track", "start recording") -> the front app's key from its map, then
/// pressed through `input` (same guards). Actions on the map's confirm list ask first.
fn app_action(req: &Value, shared: &Arc<Shared>) -> Value {
    if let Some(want) = req["window"].as_str().filter(|w| !w.is_empty()) {
        if let Some(w) = crate::mcp::find_window(want) {
            bring_to_front(w.0);
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let h = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } as isize;
    let title = crate::act::window_title(h);
    let Some(map) = crate::games::for_window(&title, &crate::guard::exe_of(h)) else {
        return json!({"ok": false, "error": format!("no key map for \"{title}\"")});
    };
    let words = req["request"].as_str().unwrap_or("");
    if words.is_empty() || words == "list" {
        return json!({"ok": true, "app": map.name, "actions": map.keys.iter().map(|(a, k)| format!("{a} = {k}")).collect::<Vec<_>>()});
    }
    let Some((action, key)) = map.parse(words) else {
        return json!({"ok": false, "error": format!("\"{words}\" is not one action in the {} map; ask with request \"list\" for what it knows", map.name)});
    };
    if map.confirm.contains(&action) && !confirm(shared, &format!("{}: {action} ({key})", map.name), "this can lose work") {
        return json!({"ok": false, "error": format!("the user said no to {action}")});
    }
    let mut r = json!({"action": "key", "keys": key, "intent": format!("{words} in {}", map.name)});
    if let Some(w) = req["window"].as_str() {
        r["window"] = json!(w);
    }
    let mut out = input(&r, shared);
    out["app"] = json!(map.name);
    out["mapped"] = json!(format!("{action} = {key}"));
    out
}

/// Bring a window to the front reliably. Windows only lets the foreground app hand over focus,
/// so attach to the foreground thread's input for a moment (the usual, documented workaround).
pub fn bring_to_front(h: isize) -> bool {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};
    unsafe {
        if IsIconic(h as _) != 0 {
            ShowWindow(h as _, SW_RESTORE);
        }
        for _ in 0..3 {
            let fg = GetForegroundWindow();
            if fg as isize == h {
                return true;
            }
            let me = GetCurrentThreadId();
            let other = GetWindowThreadProcessId(fg, std::ptr::null_mut());
            AttachThreadInput(me, other, 1);
            BringWindowToTop(h as _);
            SetForegroundWindow(h as _);
            AttachThreadInput(me, other, 0);
            std::thread::sleep(Duration::from_millis(120));
        }
        GetForegroundWindow() as isize == h
    }
}

/// Client side (used by `--mcp`): send one command to the running overlay.
pub fn call(mut req: Value, wait: Duration) -> anyhow::Result<Value> {
    let info: Value = serde_json::from_str(&std::fs::read_to_string(info_path()).map_err(|_| anyhow::anyhow!("Lookout Studio overlay is not running (start lookout-studio.exe first)"))?)?;
    req["token"] = info["token"].clone();
    let port = info["port"].as_u64().unwrap_or(0) as u16;
    let mut s = TcpStream::connect(("127.0.0.1", port)).map_err(|_| anyhow::anyhow!("Lookout Studio overlay is not running (stale control file)"))?;
    s.set_read_timeout(Some(wait))?;
    writeln!(s, "{req}")?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line)?;
    Ok(serde_json::from_str(&line)?)
}
