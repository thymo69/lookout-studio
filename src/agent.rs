//! Background worker: grabs the screen, decides when to ask the model, stores the answer.

use crate::capture::{change_amount, downscale, thumb, Grabber};
use crate::config::{Config, Voice};
use crate::model::{self, Category, Detection, Reading};
use image::RgbaImage;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI8, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Shared {
    pub reading: Mutex<(Reading, Instant)>,
    pub status: Mutex<String>,
    pub latency_ms: Mutex<u128>,
    pub show: AtomicBool,
    pub paused: AtomicBool,
    pub quit: AtomicBool,
    pub busy: AtomicBool,
    pub hwnd: AtomicIsize,
    pub query: Mutex<Option<String>>,
    pub ask_open: AtomicBool,
    pub voice: Mutex<Voice>,
    // Act mode
    pub act_mode: AtomicBool,
    pub act_request: Mutex<Option<String>>,
    pub act_running: AtomicBool,
    pub act_stop: AtomicBool,
    pub act_stop_why: Mutex<String>,
    pub act_quiet_until: Mutex<Instant>,
    pub ai_cursor: Mutex<Option<(f32, f32)>>,
    pub pending: Mutex<Option<String>>,
    pub confirm: AtomicI8,
    pub target_hwnd: AtomicIsize,
    /// the window the user was in when they gave the request: an Act run is tied to it
    pub request_hwnd: AtomicIsize,
    pub expected_cursor: Mutex<(i32, i32)>,
}

impl Shared {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            reading: Mutex::new((Reading::default(), Instant::now())),
            status: Mutex::new("starting".into()),
            latency_ms: Mutex::new(0),
            show: AtomicBool::new(true),
            paused: AtomicBool::new(false),
            quit: AtomicBool::new(false),
            busy: AtomicBool::new(false),
            hwnd: AtomicIsize::new(0),
            query: Mutex::new(None),
            ask_open: AtomicBool::new(false),
            voice: Mutex::new(Voice::Lynch),
            act_mode: AtomicBool::new(false),
            act_request: Mutex::new(None),
            act_running: AtomicBool::new(false),
            act_stop: AtomicBool::new(false),
            act_stop_why: Mutex::new(String::new()),
            act_quiet_until: Mutex::new(Instant::now()),
            ai_cursor: Mutex::new(None),
            pending: Mutex::new(None),
            confirm: AtomicI8::new(0),
            target_hwnd: AtomicIsize::new(0),
            request_hwnd: AtomicIsize::new(0),
            expected_cursor: Mutex::new((0, 0)),
        })
    }

    fn set_status(&self, s: impl Into<String>) {
        if self.act_running.load(Ordering::Relaxed) {
            return; // Act mode owns the status line while it runs
        }
        *self.status.lock().unwrap() = s.into();
    }
}

fn mock_reading(tick: u64) -> Reading {
    let cats = [Category::Text, Category::Button, Category::Input, Category::Image, Category::Window, Category::Person, Category::Object, Category::Alert];
    let mut detections = Vec::new();
    for (i, c) in cats.iter().enumerate() {
        let col = (i % 4) as f32;
        let row = (i / 4) as f32;
        let wob = ((tick as f32 * 0.4 + i as f32).sin() * 0.01).abs();
        detections.push(Detection {
            label: format!("{} demo", c.name()),
            category: c.clone(),
            x0: 0.06 + col * 0.22 + wob,
            y0: 0.12 + row * 0.35,
            x1: 0.06 + col * 0.22 + 0.18 + wob,
            y1: 0.12 + row * 0.35 + 0.22,
        });
    }
    Reading { detections, summary: "mock mode: fake boxes, no model".into() }
}

pub fn run(cfg: Config, shared: Arc<Shared>) {
    *shared.voice.lock().unwrap() = cfg.voice;
    let grabber = match Grabber::new(cfg.monitor) {
        Ok(g) => g,
        Err(e) => {
            shared.set_status(format!("capture failed: {e}"));
            return;
        }
    };
    let mut ring: VecDeque<RgbaImage> = VecDeque::new();
    let mut last_sent: Vec<u8> = Vec::new();
    let mut last_send_at = Instant::now() - Duration::from_secs(3600);
    let mut tick = 0u64;
    while !shared.quit.load(Ordering::Relaxed) {
        // Sleep in short steps so a typed question is picked up quickly.
        let mut waited = 0;
        while waited < cfg.interval_ms && shared.query.lock().unwrap().is_none() && !shared.quit.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
            waited += 50;
        }
        tick += 1;
        let task = shared.query.lock().unwrap().take();
        if task.is_some() {
            shared.paused.store(false, Ordering::Relaxed);
        }
        if shared.paused.load(Ordering::Relaxed) {
            shared.set_status("paused");
            continue;
        }
        let frame = match grabber.grab() {
            Ok(f) => downscale(&f, cfg.max_width),
            Err(e) => {
                shared.set_status(format!("capture error: {e}"));
                continue;
            }
        };
        let th = thumb(&frame);
        ring.push_back(frame);
        while ring.len() > cfg.frames {
            ring.pop_front();
        }
        if cfg.mock {
            *shared.reading.lock().unwrap() = (mock_reading(tick), Instant::now());
            // demo the "model is acting" torch glow for a few seconds out of every twelve
            shared.busy.store((tick / 5) % 2 == 1, Ordering::Relaxed);
            shared.set_status("mock");
            continue;
        }
        // an online model is asked only when you ask: watching would send every change of the screen
        let mut now = cfg.clone();
        crate::brain::apply(&mut now);
        if task.is_none() && (now.blind || now.endpoint != cfg.endpoint && !crate::act::is_local(&now.endpoint)) {
            shared.set_status("ready (watching needs a local model that sees)");
            continue;
        }
        let change = change_amount(&last_sent, &th);
        let idle = last_send_at.elapsed() >= Duration::from_millis(cfg.max_idle_ms);
        if task.is_none() && change < cfg.change_threshold && !idle {
            shared.set_status(format!("watching (change {change:.1})"));
            continue;
        }
        now.voice = *shared.voice.lock().unwrap();
        let frames: Vec<RgbaImage> = ring.iter().cloned().collect();
        shared.busy.store(true, Ordering::Relaxed);
        shared.set_status(format!("asking model ({} frame{})", frames.len(), if frames.len() == 1 { "" } else { "s" }));
        match model::ask(&now, &frames, task.as_deref()) {
            Ok((reading, ms)) => {
                shared.set_status(format!("ok, {} boxes", reading.detections.len()));
                *shared.latency_ms.lock().unwrap() = ms;
                *shared.reading.lock().unwrap() = (reading, Instant::now());
            }
            Err(e) => shared.set_status(format!("model error: {e}")),
        }
        shared.busy.store(false, Ordering::Relaxed);
        last_sent = th;
        last_send_at = Instant::now();
    }
}
