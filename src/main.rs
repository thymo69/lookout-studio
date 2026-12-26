//! Lookout: a click-through screen overlay that draws coloured outlines from a local vision model.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod act;
mod bench;
mod bluetooth;
mod brain;
mod claude;
mod agent;
mod capture;
mod config;
mod flip;
mod games;
mod guard;
mod alerts;
mod chords;
mod control;
mod cozy;
mod smoke;
mod jam;
mod osc;
mod producer;
mod hotkeys;
mod live;
mod mcp;
mod instant;
mod native;
mod breaks;
mod midisetup;
mod mixcheck;
mod recreate;
mod shape;
mod sky;
mod skyplay;
mod endless;
mod endless_view;
mod studio;
mod tray;
mod bands;
mod automation;
mod bass;
mod brief;
mod lingo;
mod theory;
mod harmony;
mod genres;
mod palette;
mod ears;
mod engineer;
mod taste;
mod teach;
mod reference;
mod memory;
mod samples;
mod dig;
mod model;
mod overlay;
mod uia;

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Ask Windows to leave this window out of screenshots, so the model never sees its own outlines.
fn setup_window(cc: &eframe::CreationContext<'_>, shared: &agent::Shared, hide: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE};
    if let Ok(h) = cc.window_handle() {
        if let RawWindowHandle::Win32(w) = h.as_raw() {
            shared.hwnd.store(w.hwnd.get(), std::sync::atomic::Ordering::Relaxed);
            return !hide || unsafe { SetWindowDisplayAffinity(w.hwnd.get() as _, WDA_EXCLUDEFROMCAPTURE) != 0 };
        }
    }
    false
}

fn main() -> eframe::Result {
    // this copy of Lookout is the model host: it runs the engine and nothing else
    if std::env::args().nth(1).as_deref() == Some(brain::HOST_FLAG) {
        std::process::exit(brain::host(std::env::args().skip(2).collect()));
    }
    // Physical pixels everywhere (cursor, UI Automation, clicks) from the very first line.
    unsafe { windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--mcp") {
        // stdout belongs to the MCP protocol: no overlay, no prints
        if let Err(e) = mcp::serve() {
            eprintln!("mcp: {e}");
        }
        return Ok(());
    }
    let cfg = match config::parse(&args) {
        Ok(c) => c,
        Err(msg) => {
            // Release builds have no console, so show help in a message-free way: write it next to the exe too.
            eprintln!("{msg}");
            let _ = std::fs::write(std::env::temp_dir().join("lookout-help.txt"), &msg);
            return Ok(());
        }
    };
    if let Some(path) = &cfg.dump {
        let text = uiautomation::UIAutomation::new()
            .map_err(|e| e.to_string())
            .and_then(|a| {
                let h = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } as isize;
                uia::read_window(&a, h)
                    .map(|s| {
                        // for the vision test: a screenshot and every control's true box
                        if let Ok(img) = capture::Grabber::new(0).and_then(|g| g.grab()) {
                            let _ = img.save(format!("{path}.png"));
                        }
                        let boxes: Vec<serde_json::Value> = s
                            .controls
                            .iter()
                            .enumerate()
                            .map(|(i, c)| serde_json::json!({"n": i + 1, "kind": format!("{:?}", c.kind), "name": c.name, "rect": [c.rect.0, c.rect.1, c.rect.2, c.rect.3]}))
                            .collect();
                        let _ = std::fs::write(format!("{path}.json"), serde_json::to_string_pretty(&boxes).unwrap_or_default());
                        uia::describe(&s)
                    })
                    .map_err(|e| e.to_string())
            })
            .unwrap_or_else(|e| format!("ERROR {e}"));
        let _ = std::fs::write(path, text);
        return Ok(());
    }
    if cfg.list_audio {
        println!("{}", live::list_devices());
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--record") {
        // --record DEVICE SECS FILE
        let g = |k: usize| args.get(i + k).cloned().unwrap_or_default();
        match alerts::record(&g(1), g(2).parse().unwrap_or(60.0), &g(3)) {
            Ok(m) => println!("{m}"),
            Err(e) => println!("record: {e}"),
        }
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--analyze") {
        match alerts::analyze(&args.get(i + 1).cloned().unwrap_or_default()) {
            Ok(m) => println!("{m}"),
            Err(e) => println!("analyze: {e}"),
        }
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--splash-demo") {
        let dev = args.get(i + 1).cloned().unwrap_or_default();
        if let Err(e) = alerts::play_demo(&dev, 4) {
            println!("splash demo: {e}");
        }
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--midi-monitor") {
        // --midi-monitor PORT SECS: print what arrives on a MIDI input (for checking routing)
        let want = args.get(i + 1).cloned().unwrap_or_default().to_lowercase();
        let secs: u64 = args.get(i + 2).and_then(|s| s.parse().ok()).unwrap_or(10);
        let m = midir::MidiInput::new("lookout-studio-monitor").expect("midi");
        let Some(p) = m.ports().into_iter().find(|p| m.port_name(p).map(|n| n.to_lowercase().contains(&want)).unwrap_or(false)) else {
            println!("no MIDI input matching {want}");
            return Ok(());
        };
        let _c = m.connect(&p, "mon", |t, msg, _| {
            let kind = match msg[0] & 0xF0 { 0x90 if msg[2] > 0 => "on ", 0x80 | 0x90 => "off", _ => "?  " };
            println!("{:>8.3}s ch{} {kind} {} vel {}", t as f64 / 1e6, (msg[0] & 0x0F) + 1, live::note_name(msg[1]), msg.get(2).copied().unwrap_or(0));
        }, ()).expect("connect");
        std::thread::sleep(std::time::Duration::from_secs(secs));
        return Ok(());
    }
    if args_has("--setup-midi") || args_has("--setup-midi-temp") {
        // make the jam's MIDI loopback and keep it across reboots (Windows asks for admin)
        // --setup-midi-temp: until the next reboot, no admin prompt
        match midisetup::ensure(!args_has("--setup-midi-temp")) {
            Ok(r) => println!("{r}"),
            Err(e) => println!("setup-midi: {e}"),
        }
        return Ok(());
    }
    if args_has("--jam-test") {
        println!("{}", jam::self_test());
        return Ok(());
    }
    if args_has("--chords-test") {
        println!("{}", chords::self_test());
        return Ok(());
    }
    if args_has("--loop-test") {
        match live::loop_test("CABLE Input", "CABLE Output") {
            Ok(r) => {
                println!("{r}");
                let _ = std::fs::write("loop-test.txt", r);
            }
            Err(e) => println!("loop test: {e}"),
        }
        return Ok(());
    }
    if cfg.latency_test {
        let r = format!("{}{}", live::latency_test(48000.0), live::latency_test(44100.0));
        println!("{r}");
        let _ = std::fs::write("latency-test.txt", r);
        return Ok(());
    }
    if let Some(cases) = &cfg.ground {
        let out = cfg.bench_out.clone().unwrap_or_else(|| "ground-results.json".into());
        let report = bench::ground(&cfg, cases, &out);
        let _ = std::fs::write(format!("{out}.txt"), report);
        return Ok(());
    }
    if let Some(cases) = &cfg.bench {
        let out = cfg.bench_out.clone().unwrap_or_else(|| "bench-results.json".into());
        let report = bench::run(&cfg, cases, &out);
        let _ = std::fs::write(format!("{out}.txt"), report);
        return Ok(());
    }
    let screen = capture::Grabber::new(cfg.monitor).map(|g| g.info()).unwrap_or(capture::ScreenInfo { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 });
    let shared = agent::Shared::new();
    if !cfg.auto && !cfg.mock {
        shared.paused.store(true, std::sync::atomic::Ordering::Relaxed);
        *shared.status.lock().unwrap() = "idle".into();
    }
    hotkeys::spawn(shared.clone());
    tray::spawn(shared.clone());
    shared.act_mode.store(cfg.act, std::sync::atomic::Ordering::Relaxed);
    act::spawn(cfg.clone(), shared.clone());
    control::spawn(shared.clone());
    cozy::spawn();
    if let Some(t) = &cfg.do_task {
        // before the overlay exists: the window in front now is the one the task is for
        let fg = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } as isize;
        shared.target_hwnd.store(fg, std::sync::atomic::Ordering::Relaxed);
        shared.request_hwnd.store(fg, std::sync::atomic::Ordering::Relaxed);
        *shared.act_request.lock().unwrap() = Some(t.clone());
    }
    {
        let cfg = cfg.clone();
        let shared = shared.clone();
        std::thread::spawn(move || agent::run(cfg, shared));
    }
    if cfg.alert_out.is_some() || cfg.alert_midi.is_some() {
        if let Err(e) = alerts::setup(cfg.alert_out.as_deref(), cfg.alert_midi.as_deref(), cfg.alert_note, cfg.alert_channel.clamp(1, 16) - 1) {
            *shared.status.lock().unwrap() = format!("alerts: {e}");
        }
    }
    if let Some(dev) = &cfg.watch {
        if let Err(e) = alerts::watch(dev, cfg.sensitivity) {
            *shared.status.lock().unwrap() = format!("watch: {e}");
        }
    }
    // the stream must live as long as the overlay
    let _studio = if cfg.studio {
        match live::start(cfg.input.clone(), cfg.midi_out.clone(), cfg.gate) {
            Ok(s) => Some(s),
            Err(e) => {
                *shared.status.lock().unwrap() = format!("studio: {e}");
                None
            }
        }
    } else {
        None
    };
    // one overlay at a time: a second copy would fight over the hotkeys and Ableton's reply port
    {
        use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows_sys::Win32::System::Threading::CreateMutexW;
        let name: Vec<u16> = "Local\\LookoutStudioOverlay\0".encode_utf16().collect();
        let m = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if !m.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            eprintln!("Lookout is already running (press Ctrl+Alt+K in it, or Ctrl+Alt+Q to quit it first)");
            std::process::exit(0);
        }
        // the handle stays open for the life of the process
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Lookout")
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            // never take focus on start: a fullscreen game would minimise behind us
            .with_active(false)
            .with_position([screen.x, screen.y])
            .with_inner_size([screen.width, screen.height]),
        ..Default::default()
    };
    let hold = shared.clone();
    let capturable = cfg.capturable;
    overlay::CAPTURABLE.store(capturable, std::sync::atomic::Ordering::Relaxed);
    // (for screenshots: open the endless mix at the start, from these words)
    if let Ok(w) = std::env::var("LOOKOUT_ENDLESS") {
        endless::start(&w);
    }
    let font = cfg.font;
    let result = eframe::run_native(
        "Lookout",
        options,
        Box::new(move |cc| {
            if !setup_window(cc, &shared, !capturable) {
                *shared.status.lock().unwrap() = "could not hide overlay from capture".into();
            }
            match cc.wgpu_render_state.as_ref().map(smoke::init) {
                Some(Ok(())) => eprintln!("mist: smoke shader on"),
                Some(Err(e)) => eprintln!("mist: smoke shader off ({e}); using stills"),
                None => eprintln!("mist: no wgpu; using stills"),
            }
            if let Some(f) = overlay::install_font(&cc.egui_ctx) {
                eprintln!("font: {f}");
            }
            Ok(Box::new(overlay::Overlay::new(shared, font)))
        }),
    );
    hold.quit.store(true, std::sync::atomic::Ordering::Relaxed);
    result
}

fn args_has(flag: &str) -> bool {
    std::env::args().any(|a| a == flag)
}
