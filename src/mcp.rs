//! `lookout-studio --mcp`: a Model Context Protocol server over stdio, so a coding assistant
//! (Claude Code, or any MCP client) can use Lookout while working on a project with the user:
//! look at a window, take a screenshot, talk and point on the overlay, ask yes/no, run an Act
//! task (with Lookout's guardrails), and read / test the studio's live lane.

use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::time::Duration;

const PROTOCOL: &str = "2025-06-18";

/// The track a model means: a number, or a name ("1" is a number unless a track is called that).
fn track(d: &crate::osc::Daw, v: &Value) -> anyhow::Result<usize> {
    let (name, index) = track_said(v).ok_or_else(|| anyhow::anyhow!("track: an index or a name"))?;
    let Some(name) = name else { return Ok(index.unwrap_or(0)) };
    match (crate::producer::find_track(d, &name)?, index) {
        (Some(i), _) | (None, Some(i)) => Ok(i),
        _ => Ok(crate::producer::ensure_track(d, &name)?.0),
    }
}

/// (name, number) as said. Some models wrap it: {"type": "string", "value": "Bass"}.
fn track_said(v: &Value) -> Option<(Option<String>, Option<usize>)> {
    let v = v.get("value").unwrap_or(v);
    match v {
        Value::Number(n) => Some((None, Some(n.as_u64()? as usize))),
        // "808" is a name to make, not track 808
        Value::String(s) if !s.trim().is_empty() => Some((Some(s.trim().to_string()), s.trim().parse().ok().filter(|i| *i < 100))),
        _ => None,
    }
}

fn tools() -> Value {
    let t = |name: &str, desc: &str, props: Value, req: Value| json!({"name": name, "description": desc, "inputSchema": {"type": "object", "properties": props, "required": req}});
    json!([
        t("lookout_windows", "List the visible top-level windows (titles) on the user's screen.", json!({}), json!([])),
        t("lookout_screen", "Read a window's controls and text through UI Automation (names, values, rectangles in screen pixels). Fast and exact for normal apps; games and some DAW canvases show little.", json!({"window": {"type": "string", "description": "part of the window title"}}), json!(["window"])),
        t("lookout_screenshot", "Screenshot of the user's monitor, returned as an image. Lookout's own overlay is not in it.", json!({"max_width": {"type": "integer", "description": "downscale to this width (default 1600)"}}), json!([])),
        t("lookout_say", "Show a short message to the user on the Lookout overlay (needs the overlay running).", json!({"text": {"type": "string"}}), json!(["text"])),
        t("lookout_point", "Draw a labelled, pulsing box on the user's screen to point at something. Give a window + control name (found with UI Automation), or a rectangle in screen pixels.", json!({
            "window": {"type": "string"}, "control": {"type": "string", "description": "part of the control's name"},
            "x": {"type": "number"}, "y": {"type": "number"}, "w": {"type": "number"}, "h": {"type": "number"},
            "label": {"type": "string"}, "secs": {"type": "number"}
        }), json!([])),
        t("lookout_ask", "Ask the user a yes/no question on the overlay; they answer with Ctrl+Alt+Y / Ctrl+Alt+N. Returns yes, no or no answer.", json!({"question": {"type": "string"}, "secs": {"type": "integer"}}), json!(["question"])),
        t("lookout_act", "Have Lookout do a task on the user's PC with its own agent (Act mode). Risky steps show a confirm card the user must approve; passwords are never typed. Returns the step log.", json!({"task": {"type": "string"}}), json!(["task"])),
        t("lookout_input", "Use the user's mouse and keyboard directly, visibly: Lookout's cursor flies to the spot and the border glows with activity. Actions: focus (bring a window to front), click, double_click, right_click, move (just show the cursor), type, key (like ctrl+s, enter, space), scroll (amount: +down/-up, optional x,y). Coordinates are physical screen pixels (from lookout_screen rects). The user's own cursor is put back after each click; if they are moving the mouse it waits. Risky steps ask the user on the overlay; secrets are never typed.", json!({
            "action": {"type": "string", "enum": ["focus", "click", "double_click", "right_click", "move", "type", "key", "scroll"]},
            "window": {"type": "string", "description": "part of the title of the window this must land in; the action is refused if another window is there (focus: the window to bring to front)"},
            "x": {"type": "number"}, "y": {"type": "number"}, "text": {"type": "string"}, "keys": {"type": "string"}, "amount": {"type": "integer"}, "hold_ms": {"type": "integer", "description": "key: hold the keys down this long (max 5000)"},
            "intent": {"type": "string", "description": "what the user asked for, in their words (guards use it to tell expected from unexpected)"}
        }), json!(["action"])),
        t("alert_fire", "Fire the dedicated alerts now (chime on the alert audio device, MIDI note on the alert port, overlay flash). For testing routing.", json!({"text": {"type": "string"}}), json!([])),
        t("watch_status", "The listen-only sound watcher (e.g. fishing splash): what it listens to, where alerts go, hits so far, current level vs baseline. It never sends input to any game.", json!({}), json!([])),
        t("watch_selftest", "Offline check of the splash detector on synthetic audio (bursts vs tones).", json!({"sensitivity": {"type": "number"}}), json!([])),
        t("app_action", "Do one action in the app in front (DAW, video editor, game) by name, using its key map: e.g. \"play\", \"new midi track\", \"metronome\", \"split\", \"undo\". request \"list\" returns the actions the map knows. Destructive actions (delete, new project, export) ask the user first. Maps: games/, daws/, video/.", json!({"request": {"type": "string"}, "window": {"type": "string", "description": "refuse unless this window is in front"}}), json!(["request"])),
        t("lookout_tuner", "Show the note name on the tuner for a few seconds (the tuner hides it unless hovered or addressed).", json!({"secs": {"type": "number"}}), json!([])),
        t("lookout_jam", "Jam: Lookout hears your tempo and plays a bass line that follows your chords (MIDI channel 3). Set on/off, style (pulse, half, walk) and offset_ms (how early notes go out, to cover latency). Returns tempo, confidence and what it is playing.", json!({"on": {"type": "boolean"}, "style": {"type": "string", "enum": ["pulse", "half", "walk"]}, "offset_ms": {"type": "integer"}}), json!([])),
        t("daw_status", "Ableton Live through AbletonOSC: version, tempo, playing, and every track with its devices. Fails with a hint if Live or the control surface is not running.", json!({}), json!([])),
        t("daw_sketch", "The producer: write a song sketch into Live. Give a free-text `request` (e.g. 'lofi in D minor at 85 bpm, 8 bars, with a lead') and/or fields key, bpm, style (lofi house hiphop trap pop ambient), bars, lead. Creates or reuses 'Lookout drums/bass/chords/lead' MIDI tracks, writes clips into scene `slot` (default 0), sets tempo and key, and with play=true fires the scene. dry_run=true only returns the notes plan. Tracks with no instrument get a style-matched Live sound (instruments=false to skip). Never deletes your tracks.", json!({"request": {"type": "string"}, "key": {"type": "string"}, "bpm": {"type": "number"}, "style": {"type": "string"}, "bars": {"type": "integer"}, "lead": {"type": "boolean"}, "slot": {"type": "integer"}, "play": {"type": "boolean"}, "dry_run": {"type": "boolean"}, "instruments": {"type": "boolean"}}), json!([])),
        t("daw_change", "Change the last sketch in plain words and rebuild it in Live: 'darker', 'busier hats', 'swap the piano for a pad', 'louder drums', 'more reverb on the lead', 'pan the chords left', 'no bass', 'add a lead', 'faster' / '92 bpm', 'in F minor', 'make a chorus' (a new scene), 'another take'. play defaults to true.", json!({"request": {"type": "string"}, "play": {"type": "boolean"}}), json!(["request"])),
        t("daw_arrange", "Lay the last sketch out as a whole song on Live's arrangement timeline: intro, verse, chorus (drop for dance styles), breakdown, chorus, outro, each section built into its own scene and copied along the timeline. play=true starts it from the top.", json!({"play": {"type": "boolean"}}), json!([])),
        t("daw_check", "The producer checks its own mix by ear: plays the current section, records what Live sends to the speakers, reads every Lookout track's meter, and reports tempo, key, loudness, clipping, low end and each part's balance; fix=true (default) moves the faders that are off, up to `passes` (default 2) listens. device = the output Live plays to (part of its name; default LOOKOUT_DAW_OUT or the Windows default). seconds = how long to listen (default one loop, 6-16 s). parts=true (default) then solos each part for 4-6 s: which part strays out of key (with a sound to swap to), who carries the low end, chords muddying the bass.", json!({"parts": {"type": "boolean"}, "fix": {"type": "boolean"}, "passes": {"type": "integer"}, "device": {"type": "string"}, "seconds": {"type": "number"}}), json!([])),
        t("sky_play", "Play the sky in Live: an opus of about nine minutes in seven movements, written from the real sky between tonight and the Moon's return. Keys follow the Moon round the circle of fifths, the theme is tonight's planets read round the zodiac, the aspects choose the chords, the full moon is the climax and the new moon the dark movement. Seven tracks (strings, celesta, low strings, harp, horn, choir, drums), laid out on the timeline. At Live's track limit it removes empty tracks and Lookout's own older ones. on=false stops it; dry_run=true only describes it.", json!({"on": {"type": "boolean"}, "dry_run": {"type": "boolean"}}), json!([])),
        t("endless", "The endless mix: Lookout keeps a queue of song ideas, writes the next one on a silent second deck and mixes into it without a gap. do = start (words: what to open with), status, add (words: a song idea), change (line 1-5, words: a change or a new idea, or a button: more energy, less energy, switch the vibe, darker, brighter, longer, shorter, another take), front (line), remove (line), skip (mix now), hold (keep this one going), last (this song is the last), stop. It runs in the program that starts it: say \"enter endless\" on the overlay's own line to get the window.", json!({"do": {"type": "string"}, "words": {"type": "string"}, "line": {"type": "integer"}}), json!(["do"])),
        t("sky_chart", &format!("A pocket sky chart from the clock alone (no location): the geocentric ecliptic longitude, sign, latitude, angle from the Sun and from the galactic centre, and distance of the Sun, Moon, the planets and Pluto; the Moon's phase; the galactic centre's hour angle; close pairs. About 0.5 degrees accurate for 1800-2050, microseconds to compute. date = \"YYYY-MM-DD\" or \"YYYY-MM-DD HH:MM\" (UTC; default now). How to check a number by hand: {}", crate::sky::METHOD), json!({"date": {"type": "string"}}), json!([])),
        t("studio_say", "Say it like the artist would, in plain words, and Lookout does it in Ableton Live through the same router as its input line: \"make a lofi hiphop beat\", \"make it darker\", \"turn it into a song\", \"check the mix\", \"listen to this track and rebuild it\", \"jam with me\", \"stop\". Returns what it did, or how it understood the words when nothing matched.", json!({"request": {"type": "string"}}), json!(["request"])),
        t("daw_recreate", "Listen to a track and recreate it in Ableton Live: NoiseNerd finds tempo (with swing), key, kick/snare/hat hits, the bass line and the melody with chords; Lookout writes song-long drums, bass, chords and lead clips (a new scene, and the arrangement from bar 1) with sounds for a style. file = an audio file (wav, mp3, flac, ogg), or record_seconds (10-600) of what device plays (default \"default\" = the Windows default output; loopback:NAME for another output). style (optional; guessed from tempo and key). dry_run=true only reports what was heard.", json!({"file": {"type": "string"}, "record_seconds": {"type": "number"}, "device": {"type": "string"}, "style": {"type": "string"}, "play": {"type": "boolean"}, "dry_run": {"type": "boolean"}}), json!([])),
        t("daw_listen", "The producer that listens: take the chord loop and tempo Lookout heard you play (overlay running, listening on, a few bars played) and build drums, bass, chords (and lead) around it in Live, in the key those chords suggest. style, bars, lead, slot, play; waits for a full loop unless force=true; dry_run=true only says what was heard.", json!({"force": {"type": "boolean"}, "style": {"type": "string"}, "bars": {"type": "integer"}, "lead": {"type": "boolean"}, "slot": {"type": "integer"}, "play": {"type": "boolean"}, "dry_run": {"type": "boolean"}}), json!([])),
        t("daw_jam_track", "Make a 'Lookout jam' track in Live that plays the jam's bass: input from the Lookout loopback MIDI port (default 'Lookout Jam In'), channel 3, monitoring In, a bass sound (default Electric Bass Soft). Run the overlay with --midi-out \"Lookout Jam\" and turn the jam on.", json!({"port": {"type": "string"}, "sound": {"type": "string"}}), json!([])),
        t("daw_sound", "Load a sound from Live's browser onto a track (after what is already there). track: index or name; name: e.g. 'E-Piano Rusty', '909 Core Kit', 'Drift'; category: sounds (presets, default), drums (kits), instruments, audio_effects, midi_effects. With list=true returns names in the category instead (filter by `name` substring).", json!({"track": {"type": "string", "description": "track name or number"}, "name": {"type": "string"}, "category": {"type": "string", "enum": ["sounds", "drums", "instruments", "audio_effects", "midi_effects"]}, "list": {"type": "boolean"}}), json!([])),
        t("daw_clip", "Write your own MIDI clip into Live: track (index or name; a new MIDI track is made for an unknown name), slot, beats (clip length), name, notes as [[pitch, start_beat, dur_beats, velocity], ...]. Replaces the clip in that slot.", json!({"track": {"type": "string", "description": "track name or number"}, "slot": {"type": "integer"}, "beats": {"type": "number"}, "name": {"type": "string"}, "notes": {"type": "array"}}), json!(["track", "notes"])),
        t("daw_call", "Send any AbletonOSC message (address starts with /live/) and return the reply, e.g. /live/song/set/tempo [120], /live/song/start_playing, /live/clip/fire [track, slot]. Anything that deletes needs confirm=true.", json!({"address": {"type": "string"}, "args": {"type": "array"}, "reply": {"type": "boolean"}, "confirm": {"type": "boolean"}}), json!(["address"])),
        t("lookout_panel", "Open (or close) Lookout's input panel at the top of the screen.", json!({"open": {"type": "boolean"}}), json!([])),
        t("studio_view", "What the studio's live lane hears right now: note, Hz, cents, key, input device, MIDI port.", json!({}), json!([])),
        t("studio_test", "Run a studio self-test: 'latency' (synthetic notes through the detector) or 'loop' (plays into VB-Audio Cable and listens on its output), 'chords', or 'jam' (a 30 s groove in real time through the ears, chord model and bass player; scores timing and notes).", json!({"kind": {"type": "string", "enum": ["latency", "loop", "chords", "jam"]}}), json!(["kind"])),
        t("studio_devices", "List audio outputs and inputs (what each one is, and which Windows uses) and MIDI outputs. To find out why Live is silent, use studio_say \"no sound\".", json!({}), json!([])),
        t("samples", "The user's own sample library (Music/Lookout Samples): what is in it by kind, with its tempo and key. Empty query: a summary. \"scan\": listen to new files (seconds to a minute). Other words search it. Songs use these on their own; to ask for them say \"use my samples\", \"use my breaks\" or \"another kit\" to studio_say.", json!({"query": {"type": "string"}}), json!([])),
        t("memory_recall", "Lookout's persistent memory (kept across sessions in ~/.lookout-studio/memory.jsonl): the memories that best fit `query`, ranked by relevance (BM25), recency and importance. Empty query: what it has learned (lessons it applies to new sketches, recent notes). Call this at the start of a session to pick up where the user left off.", json!({"query": {"type": "string"}, "k": {"type": "integer", "description": "how many (default 8)"}}), json!([])),
        t("memory_remember", "Remember something for future sessions: a preference, a decision, what worked or didn't (\"likes the snare a little late in hiphop\", \"the user's interface is a Scarlett 2i2\"). Keep it to one fact, in plain words. Never store passwords, keys or personal identifiers.", json!({"text": {"type": "string"}, "importance": {"type": "integer", "description": "1 (trivia) to 10 (core), default 6"}}), json!(["text"])),
        t("memory_forget", "Forget memories: give an id (from memory_recall) or words every forgotten memory contains. Returns how many were removed.", json!({"what": {"type": "string"}}), json!(["what"]))
    ])
}

fn text(s: impl Into<String>) -> Value {
    json!({"content": [{"type": "text", "text": s.into()}]})
}
fn fail(s: impl Into<String>) -> Value {
    json!({"content": [{"type": "text", "text": s.into()}], "isError": true})
}

fn windows() -> Vec<(isize, String)> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsWindowVisible};
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> windows_sys::core::BOOL {
        let out = unsafe { &mut *(l as *mut Vec<(isize, String)>) };
        if unsafe { IsWindowVisible(h) } != 0 {
            let mut buf = [0u16; 256];
            let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), 256) };
            if n > 0 {
                out.push((h as isize, String::from_utf16_lossy(&buf[..n as usize])));
            }
        }
        1
    }
    let mut out: Vec<(isize, String)> = Vec::new();
    unsafe { EnumWindows(Some(cb), &mut out as *mut _ as LPARAM) };
    out.retain(|(_, t)| !matches!(t.as_str(), "Program Manager" | "Lookout" | "Windows Input Experience"));
    out
}

pub fn find_window(part: &str) -> Option<(isize, String)> {
    let p = part.to_lowercase();
    windows().into_iter().find(|(_, t)| t.to_lowercase().contains(&p))
}

fn call_tool(name: &str, a: &Value) -> Value {
    let s = |k: &str| a[k].as_str().unwrap_or("").to_string();
    let overlay = |req: Value, secs: u64| match crate::control::call(req, Duration::from_secs(secs)) {
        Ok(v) if v["ok"].as_bool() == Some(true) => Ok(v),
        Ok(v) => Err(v["error"].as_str().unwrap_or("failed").to_string()),
        Err(e) => Err(e.to_string()),
    };
    match name {
        "lookout_windows" => text(windows().into_iter().map(|(_, t)| t).collect::<Vec<_>>().join("\n")),
        "lookout_screen" => {
            let Some((h, _)) = find_window(&s("window")) else { return fail(format!("no window matching \"{}\"", s("window"))) };
            let auto = match uiautomation::UIAutomation::new() {
                Ok(a) => a,
                Err(e) => return fail(e.to_string()),
            };
            match crate::uia::read_window(&auto, h) {
                Ok(sc) => {
                    let mut out = crate::guard::clean_untrusted(&crate::uia::describe(&sc));
                    out.push_str("\nRects (screen px, left top right bottom):\n");
                    for (i, c) in sc.controls.iter().enumerate() {
                        out.push_str(&format!("#{} {:?}\n", i + 1, c.rect));
                    }
                    text(out)
                }
                Err(e) => fail(e.to_string()),
            }
        }
        "lookout_screenshot" => {
            let w = a["max_width"].as_u64().unwrap_or(1600).clamp(320, 3840) as u32;
            match crate::capture::Grabber::new(0).and_then(|g| g.grab()) {
                Ok(img) => {
                    let small = crate::capture::downscale(&img, w);
                    let mut png = Vec::new();
                    if let Err(e) = image::DynamicImage::ImageRgba8(small).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png) {
                        return fail(e.to_string());
                    }
                    use base64::Engine;
                    json!({"content": [
                        {"type": "image", "data": base64::engine::general_purpose::STANDARD.encode(&png), "mimeType": "image/png"},
                        {"type": "text", "text": format!("screen {}x{} px, shown at width {w}", img.width(), img.height())}
                    ]})
                }
                Err(e) => fail(e.to_string()),
            }
        }
        "lookout_say" => match overlay(json!({"cmd": "say", "text": s("text")}), 5) {
            Ok(_) => text("shown"),
            Err(e) => fail(e),
        },
        "lookout_point" => {
            let mut rect = [a["x"].as_f64(), a["y"].as_f64(), a["w"].as_f64(), a["h"].as_f64()];
            let mut label = s("label");
            if !s("window").is_empty() && !s("control").is_empty() {
                let Some((h, _)) = find_window(&s("window")) else { return fail("no such window") };
                let Ok(auto) = uiautomation::UIAutomation::new() else { return fail("UI Automation unavailable") };
                let Ok(sc) = crate::uia::read_window(&auto, h) else { return fail("could not read the window") };
                let want = s("control").to_lowercase();
                let Some(c) = sc.controls.iter().find(|c| c.name.to_lowercase().contains(&want)) else { return fail(format!("no control named like \"{}\"", s("control"))) };
                let (l, t, r, b) = c.rect;
                rect = [Some(l as f64), Some(t as f64), Some((r - l) as f64), Some((b - t) as f64)];
                if label.is_empty() {
                    label = c.name.clone();
                }
            }
            let [Some(x), Some(y), Some(w), Some(h)] = rect else { return fail("give window + control, or x, y, w, h") };
            match overlay(json!({"cmd": "point", "rect": [x, y, w, h], "label": label, "secs": a["secs"].as_f64().unwrap_or(6.0)}), 5) {
                Ok(_) => text(format!("pointing at {x:.0},{y:.0} {w:.0}x{h:.0}")),
                Err(e) => fail(e),
            }
        }
        "lookout_ask" => {
            let secs = a["secs"].as_u64().unwrap_or(60);
            match overlay(json!({"cmd": "ask", "question": s("question"), "secs": secs}), secs + 10) {
                Ok(v) => text(v["answer"].as_str().unwrap_or("no answer")),
                Err(e) => fail(e),
            }
        }
        "lookout_act" => match overlay(json!({"cmd": "act", "task": s("task")}), 200) {
            Ok(v) => text(v["log"].as_array().map(|l| l.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default()),
            Err(e) => fail(e),
        },
        "lookout_input" => {
            let mut req = a.clone();
            req["cmd"] = json!("input");
            match overlay(req, 75) {
                Ok(v) => text(v["done"].as_str().unwrap_or("done")),
                Err(e) => fail(e),
            }
        }
        "alert_fire" => match overlay(json!({"cmd": "alert", "text": if s("text").is_empty() { "Test alert".into() } else { s("text") }}), 5) {
            Ok(v) => text(serde_json::to_string_pretty(&v["alerts"]).unwrap_or_default()),
            Err(e) => fail(e),
        },
        "watch_status" => match overlay(json!({"cmd": "watch_state"}), 5) {
            Ok(v) => text(serde_json::to_string_pretty(&v["watch"]).unwrap_or_default()),
            Err(e) => fail(e),
        },
        "watch_selftest" => text(crate::alerts::self_test(a["sensitivity"].as_f64().unwrap_or(4.0) as f32)),
        "app_action" => match overlay(json!({"cmd": "app_action", "request": s("request"), "window": a["window"].clone()}), 75) {
            Ok(v) => text(serde_json::to_string_pretty(&v).unwrap_or_default()),
            Err(e) => fail(e),
        },
        "lookout_tuner" => match overlay(json!({"cmd": "tuner", "secs": a["secs"].as_f64().unwrap_or(10.0)}), 5) {
            Ok(_) => text("ok"),
            Err(e) => fail(e),
        },
        "lookout_jam" => {
            let mut req = json!({"cmd": "jam"});
            for k in ["on", "style", "offset_ms"] {
                if !a[k].is_null() {
                    req[k] = a[k].clone();
                }
            }
            match overlay(req, 5) {
                Ok(v) => text(serde_json::to_string_pretty(&v).unwrap_or_default()),
                Err(e) => fail(e),
            }
        }
        "daw_status" => match crate::osc::Daw::connect().and_then(|d| crate::producer::status(&d)) {
            Ok(v) => text(serde_json::to_string_pretty(&v).unwrap_or_default()),
            Err(e) => fail(e.to_string()),
        },
        "daw_sketch" => {
            // everything the fields and words leave open is rolled fresh, as for studio_say
            let key = a["key"].as_str().map(|k| format!(" in {k}")).unwrap_or_default();
            let mut spec = crate::studio::fresh_spec(&format!("{} {}{key}", a["request"].as_str().unwrap_or(""), a["style"].as_str().unwrap_or("")));
            if let Some((r, m)) = a["key"].as_str().and_then(crate::producer::parse_key) {
                spec.root = r;
                spec.minor = m;
            }
            if let Some(st) = a["style"].as_str().and_then(crate::producer::Style::parse) {
                spec.style = st;
                if a["bpm"].is_null() && !a["request"].as_str().unwrap_or("").to_lowercase().contains("bpm") {
                    spec.bpm = st.default_bpm();
                }
            }
            if let Some(b) = a["bpm"].as_f64() {
                spec.bpm = (b as f32).clamp(40.0, 220.0);
            }
            if let Some(b) = a["bars"].as_u64() {
                spec.bars = (b as usize).clamp(1, 32);
            }
            if let Some(l) = a["lead"].as_bool() {
                spec.lead = l;
            }
            let sk = crate::producer::sketch(&spec);
            if a["dry_run"].as_bool().unwrap_or(false) {
                let parts: Vec<Value> = sk.parts.iter().map(|p| json!({"part": p.name, "notes": p.notes.iter().map(|n| json!([n.pitch, n.start, n.dur, n.vel])).collect::<Vec<_>>()})).collect();
                return text(serde_json::to_string(&json!({"key": spec.key_name(), "bpm": spec.bpm, "style": spec.style.name(), "bars": spec.bars, "chords": sk.chords, "parts": parts})).unwrap_or_default());
            }
            let sess = crate::producer::Session::new(spec, a["slot"].as_u64().unwrap_or(0) as usize);
            match crate::producer::build(&sess, a["play"].as_bool().unwrap_or(false), a["instruments"].as_bool().unwrap_or(true)) {
                Ok(r) => {
                    sess.save();
                    text(r)
                }
                Err(e) => fail(e.to_string()),
            }
        }
        "sky_play" => {
            if a["dry_run"].as_bool().unwrap_or(false) {
                return text(crate::skyplay::describe());
            }
            let steps = std::sync::Mutex::new(Vec::new());
            let r = if a["on"].as_bool().unwrap_or(true) { crate::skyplay::play(&|m| steps.lock().unwrap().push(m)) } else { crate::skyplay::stop() };
            match r {
                Ok(s) => text(s),
                Err(e) => fail(e.to_string()),
            }
        }
        "endless" => {
            let words = a["words"].as_str().unwrap_or("");
            let line = || crate::endless::id_at(a["line"].as_u64().unwrap_or(1) as usize);
            let said = match a["do"].as_str().unwrap_or("status") {
                "start" => crate::endless::start(words),
                "add" => crate::endless::add(words),
                "change" => line().map(|id| crate::endless::say(id, words)).unwrap_or_else(|| "no such line".into()),
                "front" => {
                    line().map(crate::endless::first);
                    crate::endless::report()
                }
                "remove" => {
                    line().map(crate::endless::remove);
                    crate::endless::report()
                }
                "skip" => crate::endless::skip(),
                "hold" => crate::endless::hold(),
                "last" => crate::endless::last_song(true),
                "stop" => crate::endless::run(crate::endless::Ask::Leave),
                _ => crate::endless::report(),
            };
            text(said)
        }
        "sky_chart" => match a["date"].as_str() {
            None | Some("") => text(crate::sky::now().chart()),
            Some(d) => match crate::sky::parse_date(d) {
                Some(days) => text(crate::sky::at(days).chart()),
                None => fail(format!("date: use YYYY-MM-DD or YYYY-MM-DD HH:MM (UTC), got {d:?}")),
            },
        },
        "studio_say" => {
            let q = a["request"].as_str().unwrap_or("");
            let i = crate::studio::route(q, crate::producer::Session::load().is_some());
            if let crate::studio::Intent::Model(crate::brain::Ask::Online(..)) = i {
                return fail("going online costs the user money and sends their screen out: only they can switch, by typing it in Lookout");
            }
            let what = format!("{i:?}");
            let steps = std::sync::Mutex::new(Vec::new());
            match crate::studio::run(i, &|m| steps.lock().unwrap().push(m)) {
                Some(r) => text(format!("{}\n{r}", steps.into_inner().unwrap().join("\n")).trim().to_string()),
                None => text(format!("not a studio request ({what}): the overlay handles it")),
            }
        }
        "daw_recreate" => {
            let src = if let Some(f) = a["file"].as_str().filter(|f| !f.is_empty()) {
                crate::recreate::Source::File(f.to_string())
            } else if let Some(secs) = a["record_seconds"].as_f64() {
                crate::recreate::Source::Playing(secs as f32)
            } else {
                return fail("give file (an audio file) or record_seconds (how long to listen to what's playing)");
            };
            let style = a["style"].as_str().and_then(crate::producer::Style::parse);
            if a["dry_run"].as_bool().unwrap_or(false) {
                let clip = match &src {
                    crate::recreate::Source::File(f) => noisenerd::audio::load_file(std::path::Path::new(f)),
                    crate::recreate::Source::Playing(secs) => crate::recreate::record(a["device"].as_str().unwrap_or("default"), *secs),
                };
                return match clip.and_then(|c| crate::recreate::listen(&c)) {
                    Ok(h) => text(crate::recreate::describe(&h, style.unwrap_or_else(|| crate::recreate::guess_for(&h)))),
                    Err(e) => fail(e.to_string()),
                };
            }
            if let Some(d) = a["device"].as_str() {
                unsafe { std::env::set_var("LOOKOUT_DAW_OUT", d) };
            }
            let steps = std::sync::Mutex::new(Vec::new());
            match crate::recreate::run(src, style, &|m| steps.lock().unwrap().push(m)) {
                Ok(r) => text(format!("{}\n{r}", steps.into_inner().unwrap().join("\n"))),
                Err(e) => fail(e.to_string()),
            }
        }
        "daw_arrange" => {
            let Some(mut sess) = crate::producer::Session::load() else { return fail("no sketch yet: make one with daw_sketch or daw_listen first") };
            match crate::producer::arrange(&mut sess, a["play"].as_bool().unwrap_or(true)) {
                Ok(r) => {
                    sess.save();
                    text(r)
                }
                Err(e) => fail(e.to_string()),
            }
        }
        "daw_check" => {
            let Some(mut sess) = crate::producer::Session::load() else { return fail("no sketch yet: make one with daw_sketch or daw_listen first") };
            let device = a["device"].as_str().map(String::from).unwrap_or_else(crate::audio::live_out);
            match crate::mixcheck::check(&mut sess, &device, a["seconds"].as_f64().unwrap_or(0.0) as f32, a["fix"].as_bool().unwrap_or(true), a["passes"].as_u64().unwrap_or(2) as usize, a["parts"].as_bool().unwrap_or(true)) {
                Ok(r) => text(r),
                Err(e) => fail(e.to_string()),
            }
        }
        "daw_change" => {
            let Some(mut sess) = crate::producer::Session::load() else { return fail("no sketch yet: make one with daw_sketch or daw_listen first") };
            let rq = s("request").to_lowercase();
            if rq.contains("song") || rq.contains("arrange") {
                return match crate::producer::arrange(&mut sess, a["play"].as_bool().unwrap_or(true)) {
                    Ok(r) => {
                        sess.save();
                        text(r)
                    }
                    Err(e) => fail(e.to_string()),
                };
            }
            if rq.contains("check") && rq.contains("mix") || rq.contains("fix the mix") {
                let device = crate::audio::live_out();
                return match crate::mixcheck::check(&mut sess, &device, 0.0, true, 2, true) {
                    Ok(r) => text(r),
                    Err(e) => fail(e.to_string()),
                };
            }
            let before = sess.clone();
            let did = crate::producer::revise(&mut sess, &s("request"));
            if did.is_empty() {
                return fail("didn't understand that change. Try: darker / brighter, busier / sparser, faster / slower / 92 bpm, in F minor, swap the piano for a pad, louder drums, more reverb on the lead, pan the chords left, no bass / bring back the bass, add a lead, make a chorus / bridge / intro, another take");
            }
            match crate::producer::apply_change(&before, &mut sess, a["play"].as_bool().unwrap_or(true)) {
                Ok(r) => {
                    sess.save();
                    text(format!("changed: {}\n{r}", did.join(", ")))
                }
                Err(e) => fail(e.to_string()),
            }
        }
        "daw_listen" => {
            let heard = match overlay(json!({"cmd": "heard"}), 5) {
                Ok(v) => v,
                Err(e) => return fail(format!("{e} (the overlay has to be running with listening on)")),
            };
            let chords: Vec<String> = heard["chords"].as_array().map(|v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            if chords.is_empty() {
                return fail("no chords heard yet");
            }
            if heard["looped"].as_bool() != Some(true) && !a["force"].as_bool().unwrap_or(false) {
                return fail(format!("still learning the loop (so far: {}). Keep playing until it comes round twice, or pass force=true", chords.join(" ")));
            }
            let bpm = heard["bpm"].as_f64().unwrap_or(0.0) as f32;
            let style = a["style"].as_str().and_then(crate::producer::Style::parse);
            let spec = crate::producer::spec_from_heard(&chords, bpm, heard["key"].as_str(), style, a["bars"].as_u64().map(|b| b as usize), a["lead"].as_bool().unwrap_or(false));
            let note = format!("heard {} at {:.0} BPM{} → {} ({})", chords.join(" "), bpm, if heard["looped"].as_bool() == Some(true) { " (a loop)" } else { " (not a full loop yet)" }, spec.key_name(), spec.heard.as_deref().unwrap_or_default().join(" "));
            if a["dry_run"].as_bool().unwrap_or(false) {
                return text(note);
            }
            let sess = crate::producer::Session::new(spec, a["slot"].as_u64().unwrap_or(0) as usize);
            match crate::producer::build(&sess, a["play"].as_bool().unwrap_or(false), true) {
                Ok(r) => {
                    sess.save();
                    text(format!("{note}\n{r}"))
                }
                Err(e) => fail(e.to_string()),
            }
        }
        "daw_jam_track" => match crate::producer::jam_track(a["port"].as_str().unwrap_or("Lookout Jam In"), a["sound"].as_str()) {
            Ok(r) => text(r),
            Err(e) => fail(e.to_string()),
        },
        "daw_sound" => {
            let run = || -> anyhow::Result<String> {
                use crate::osc::Arg;
                let d = crate::osc::Daw::connect()?;
                let cat = a["category"].as_str().unwrap_or("sounds");
                let name = a["name"].as_str().unwrap_or("");
                if a["list"].as_bool().unwrap_or(false) {
                    let v = d.query("/live/browser/list", &[Arg::Str(cat.into()), Arg::Int(1500)])?;
                    let want = name.to_lowercase();
                    let names: Vec<String> = v.iter().filter_map(|x| if let Arg::Str(s) = x { Some(s.clone()) } else { None }).filter(|s| s.to_lowercase().contains(&want)).take(200).collect();
                    return Ok(serde_json::to_string(&names).unwrap_or_default());
                }
                if name.is_empty() {
                    anyhow::bail!("name: which sound to load (or list=true to see them)");
                }
                let track = track(&d, &a["track"])?;
                let v = d.query_for("/live/browser/load", &[Arg::Int(track as i32), Arg::Str(cat.into()), Arg::Str(name.into())], std::time::Duration::from_secs(8))?;
                let got = v.iter().filter_map(|x| if let Arg::Str(s) = x { Some(s.clone()) } else { None }).collect::<Vec<_>>().join(" ");
                Ok(format!("loaded {got} onto track {track}"))
            };
            match run() {
                Ok(r) => text(r),
                Err(e) => fail(e.to_string()),
            }
        }
        "daw_clip" => {
            let run = || -> anyhow::Result<String> {
                let d = crate::osc::Daw::connect()?;
                let track = track(&d, &a["track"])?;
                let notes: Vec<crate::producer::Note> = a["notes"].as_array().map(|v| v.iter().filter_map(|n| {
                    let n = n.as_array()?;
                    Some(crate::producer::Note { pitch: n.first()?.as_u64()? as u8, start: n.get(1)?.as_f64()? as f32, dur: n.get(2)?.as_f64()? as f32, vel: n.get(3).and_then(|v| v.as_u64()).unwrap_or(100) as u8 })
                }).collect()).unwrap_or_default();
                if notes.is_empty() {
                    anyhow::bail!("no notes (want [[pitch, start, dur, velocity], ...])");
                }
                let beats = a["beats"].as_f64().map(|b| b as f32).unwrap_or_else(|| (notes.iter().map(|n| n.start + n.dur).fold(0.0f32, f32::max) / 4.0).ceil().max(1.0) * 4.0);
                let slot = a["slot"].as_u64().unwrap_or(0) as usize;
                crate::producer::write_clip(&d, track, slot, beats, a["name"].as_str().unwrap_or("Lookout clip"), &notes)?;
                Ok(format!("wrote {} notes into track {track}, slot {slot} ({beats} beats)", notes.len()))
            };
            match run() {
                Ok(r) => text(r),
                Err(e) => fail(e.to_string()),
            }
        }
        "samples" => match a["query"].as_str().unwrap_or("").trim() {
            "scan" => crate::samples::scan(&|_| {}).map(text).unwrap_or_else(|e| fail(e.to_string())),
            q => text(crate::samples::look_up(q)),
        },
        "memory_recall" => {
            let q = a["query"].as_str().unwrap_or("");
            if q.trim().is_empty() {
                return text(crate::memory::summary());
            }
            let r = crate::memory::recall(q, a["k"].as_u64().unwrap_or(8) as usize);
            text(if r.is_empty() {
                format!("nothing remembered about {q:?}")
            } else {
                r.iter().map(|(s, m)| format!("[{}] ({}, {:.2}) {}", m.id, m.kind, s, m.text)).collect::<Vec<_>>().join("\n")
            })
        }
        "memory_remember" => {
            let t = a["text"].as_str().unwrap_or("").trim();
            if t.is_empty() {
                return fail("text: what to remember");
            }
            let imp = a["importance"].as_u64().unwrap_or(6).clamp(1, 10) as u8;
            match crate::memory::add("note", t, imp, None, serde_json::Value::Null) {
                Ok(m) => text(format!("remembered [{}]: {}", m.id, m.text)),
                Err(e) => fail(format!("couldn't write the memory file: {e}")),
            }
        }
        "memory_forget" => match crate::memory::forget(a["what"].as_str().unwrap_or("")) {
            Ok(n) => text(format!("forgot {n}")),
            Err(e) => fail(format!("couldn't change the memory file: {e}")),
        },
        "daw_call" => {
            let addr = s("address");
            if !addr.starts_with("/live/") {
                return fail("address must start with /live/");
            }
            if addr.contains("delete") && !a["confirm"].as_bool().unwrap_or(false) {
                return fail(format!("{addr} deletes something in your set: call again with confirm=true if that is what you want"));
            }
            let args: Vec<crate::osc::Arg> = a["args"].as_array().map(|v| v.iter().filter_map(crate::osc::Arg::from_json).collect()).unwrap_or_default();
            let run = || -> anyhow::Result<String> {
                let d = crate::osc::Daw::connect()?;
                if a["reply"].as_bool().unwrap_or(addr.contains("/get/")) {
                    let r = d.query(&addr, &args)?;
                    Ok(serde_json::to_string(&r.iter().map(|x| x.to_json()).collect::<Vec<_>>()).unwrap_or_default())
                } else {
                    d.send(&addr, &args)?;
                    Ok("sent".into())
                }
            };
            match run() {
                Ok(r) => text(r),
                Err(e) => fail(e.to_string()),
            }
        }
        "lookout_panel" => match overlay(json!({"cmd": "panel", "open": a["open"].as_bool().unwrap_or(true)}), 5) {
            Ok(_) => text("ok"),
            Err(e) => fail(e),
        },
        "studio_view" => match overlay(json!({"cmd": "view"}), 5) {
            Ok(v) => text(serde_json::to_string_pretty(&v).unwrap_or_default()),
            Err(e) => fail(e),
        },
        "studio_test" => match s("kind").as_str() {
            "chords" => text(crate::chords::self_test()),
            "jam" => text(crate::jam::self_test()),
            "latency" => text(format!("{}{}", crate::live::latency_test(48000.0), crate::live::latency_test(44100.0))),
            "loop" => match crate::live::loop_test("CABLE Input", "CABLE Output") {
                Ok(r) => text(r),
                Err(e) => fail(e.to_string()),
            },
            k => fail(format!("unknown test {k}")),
        },
        "studio_devices" => text(crate::live::list_devices()),
        _ => fail(format!("unknown tool {name}")),
    }
}

pub fn serve() -> anyhow::Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue }; // notifications need no reply
        let method = msg["method"].as_str().unwrap_or("");
        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or(PROTOCOL),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "lookout-studio", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Lookout Studio: see and point at the user's screen, ask them yes/no on their overlay, run guarded Act tasks, and read or test the live audio-to-note lane. lookout_say / point / ask / act / studio_view need the overlay (lookout-studio.exe) running."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" => Ok(call_tool(msg["params"]["name"].as_str().unwrap_or(""), &msg["params"]["arguments"])),
            _ => Err(json!({"code": -32601, "message": format!("method not found: {method}")})),
        };
        let reply = match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
        };
        writeln!(out, "{reply}")?;
        out.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_by_name_number_or_wrapped() {
        let name = |s: &str, i| Some((Some(s.to_string()), i));
        assert_eq!(track_said(&json!(2)), Some((None, Some(2))));
        assert_eq!(track_said(&json!("Bass")), name("Bass", None));
        assert_eq!(track_said(&json!("2")), name("2", Some(2)));
        assert_eq!(track_said(&json!("808")), name("808", None), "a kit, not track 808");
        assert_eq!(track_said(&json!({"type": "string", "value": "Drums"})), name("Drums", None));
        assert_eq!(track_said(&json!(null)), None);
    }
}
