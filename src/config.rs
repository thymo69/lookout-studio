//! Command-line settings. Small hand-written parser, no extra crates.

#[derive(Clone, Debug)]
pub struct Config {
    pub endpoint: String,
    pub model: String,
    /// sent as "Authorization: Bearer …" (the built-in host's own key, or an online API's)
    pub key: Option<String>,
    /// ask this Claude model instead of `endpoint`
    pub claude: Option<String>,
    /// the model reads words only: send no pictures
    pub blind: bool,
    /// the model always thinks before it answers, so replies need room for that
    pub thinks: bool,
    pub interval_ms: u64,
    pub frames: usize,
    pub max_width: u32,
    pub coords: CoordMode,
    pub monitor: usize,
    pub mock: bool,
    pub change_threshold: f32,
    pub max_idle_ms: u64,
    pub prompt_file: Option<String>,
    pub think_off: bool,
    pub max_tokens: u32,
    pub capturable: bool,
    pub auto: bool,
    pub voice: Voice,
    pub font: f32,
    pub act: bool,
    /// internal: ask for one box only (Act mode's `point`)
    pub grounding: bool,
    /// Act mode sees a live screenshot each round and waits for the screen to settle instead of fixed waits
    pub live: bool,
    /// studio: listen to audio and show / send notes
    pub studio: bool,
    pub input: Option<String>,
    pub midi_out: Option<String>,
    pub gate: f32,
    pub list_audio: bool,
    pub latency_test: bool,
    /// alerts: dedicated audio / MIDI outputs, and the listen-only sound watcher
    pub alert_out: Option<String>,
    pub alert_midi: Option<String>,
    pub alert_note: u8,
    pub alert_channel: u8,
    pub watch: Option<String>,
    pub sensitivity: f32,
    /// a second, small vision server for `point` (e.g. LFM3-VL-2B)
    pub eyes: Option<String>,
    /// drive with a computer-use model in its own trained format: fara | sico | qwen
    pub native: Option<String>,
    pub do_task: Option<String>,
    pub dump: Option<String>,
    pub bench: Option<String>,
    pub ground: Option<String>,
    pub bench_out: Option<String>,
}

impl Config {
    /// How long the model may think. One that can't stop thinking gets a short think (shorter for a
    /// `quick` step) and room for it, so the answer isn't cut off.
    pub fn thinking(&self, body: &mut serde_json::Value, quick: bool) {
        if self.thinks {
            body["max_tokens"] = (body["max_tokens"].as_u64().unwrap_or(0) + 2000).into();
            body["chat_template_kwargs"] = serde_json::json!({"reasoning_effort": if quick { "low" } else { "medium" }});
        } else if self.think_off {
            body["chat_template_kwargs"] = serde_json::json!({"enable_thinking": false});
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Voice {
    Lynch,
    Cooper,
    LogLady,
    Gordon,
    Albert,
    Truman,
    Giant,
    Audrey,
    Plain,
}

impl Voice {
    pub const ALL: [(&'static str, Voice); 9] = [
        ("lynch", Voice::Lynch),
        ("cooper", Voice::Cooper),
        ("loglady", Voice::LogLady),
        ("gordon", Voice::Gordon),
        ("albert", Voice::Albert),
        ("truman", Voice::Truman),
        ("giant", Voice::Giant),
        ("audrey", Voice::Audrey),
        ("plain", Voice::Plain),
    ];

    pub fn from_name(s: &str) -> Option<Voice> {
        let s = s.trim().to_lowercase().replace([' ', '-', '_'], "");
        Self::ALL.iter().find(|(n, _)| *n == s).map(|(_, v)| *v)
    }

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, v)| *v == self).map(|(n, _)| *n).unwrap_or("plain")
    }
}


#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CoordMode {
    Auto,
    Norm1000,
    Unit,
    Pixel,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            endpoint: "http://127.0.0.1:8080/v1/chat/completions".into(),
            key: None,
            claude: None,
            blind: false,
            thinks: false,
            model: "local".into(),
            interval_ms: 1000,
            frames: 1,
            max_width: 1024,
            coords: CoordMode::Auto,
            monitor: 0,
            mock: false,
            change_threshold: 4.0,
            max_idle_ms: 8000,
            prompt_file: None,
            think_off: true,
            max_tokens: 900,
            capturable: false,
            auto: false,
            voice: Voice::Lynch,
            font: 68.0,
            act: false,
            grounding: false,
            live: false,
            studio: true,
            input: None,
            midi_out: None,
            gate: 0.01,
            list_audio: false,
            latency_test: false,
            alert_out: None,
            alert_midi: None,
            alert_note: 84,
            alert_channel: 16,
            watch: None,
            sensitivity: 4.0,
            eyes: None,
            native: None,
            do_task: None,
            dump: None,
            bench: None,
            ground: None,
            bench_out: None,
        }
    }
}

pub const HELP: &str = "lookout studio - an artist's companion for Ableton Live

USAGE: lookout-studio [options]
  --input NAME       what to listen to: part of a device name, or loopback:default for what the PC
                     plays (default: the Windows default input, your mic or interface)
  --no-listen        don't listen at all (no orb, no tuner, no jam)
  --midi-out NAME    send live notes and chords to a MIDI port (part of its name)
Press Ctrl+Alt+K and say what you want in plain words (\"make a lofi beat\", \"check the mix\",
\"listen to this song and rebuild it\"); type help there for more.

ADVANCED (the chat model and screen tools):
  --endpoint URL     chat completions URL   (default http://127.0.0.1:8080/v1/chat/completions)
  --model NAME       model name sent to the server (default local)
  --interval-ms N    time between screen checks (default 1000)
  --frames N         send the last N frames as video context (default 1)
  --max-width N      downscale frames to this width before sending (default 1024)
  --coords MODE      auto | norm1000 | unit | pixel   (default auto)
  --monitor N        monitor index (default 0)
  --change N         mean-brightness change that triggers a request (default 4.0)
  --max-idle-ms N    send at least this often even if nothing changed (default 8000)
  --prompt-file PATH use your own prompt text
  --think            do not send enable_thinking=false
  --max-tokens N     reply token limit (default 900)
  --auto             start watching the screen at once (default: stay idle until asked)
  --voice NAME       how the agent talks to you (default lynch):
                     lynch cooper loglady gordon albert truman giant audrey plain
                     (switch any time by typing /voice NAME in the ask bar)
  --font N           text size of the ask bar; everything else scales from it (default 68)
  --do TASK          run one Act request straight away (for testing and scripts)
  --dump PATH        write what Act mode sees of the foreground window to PATH, then exit
  --bench CASES.json run the Act test suite against --endpoint and exit (--bench-out PATH for results)
  --ground CASES.json  run the vision (point) test against --endpoint and exit
  --live             Act mode watches live frames: a screenshot each round, settle-waits, click at X Y
  --native NAME      drive with a computer-use model in its own format: fara | sico | qwen (Holo); implies --live
  --eyes URL         small vision server for point (e.g. http://127.0.0.1:8081/v1/chat/completions)
  --act              start with Act mode on (the ask bar drives the PC)
  --mock             draw fake boxes, no model needed
  --capturable       debug: let screenshots see the overlay (normally it hides itself)
  --setup-midi       make the jam's MIDI loopback (Lookout Jam -> Lookout Jam In) and keep it (asks for admin)
  --setup-midi-temp  the same until the next reboot, no admin prompt (Lookout also does this by itself)
HOTKEYS: Ctrl+Alt+Y / N  yes / no to a risky Act step   Esc twice: stop Act
         Ctrl+Alt+K ask bar   Ctrl+Alt+L show/hide   Ctrl+Alt+P pause/resume agent   Ctrl+Alt+Q quit";

pub fn parse(args: &[String]) -> Result<Config, String> {
    let mut c = Config::default();
    let mut i = 0;
    let val = |i: &mut usize, name: &str| -> Result<String, String> {
        *i += 1;
        args.get(*i).cloned().ok_or_else(|| format!("{name} needs a value"))
    };
    while i < args.len() {
        match args[i].as_str() {
            "--endpoint" => c.endpoint = val(&mut i, "--endpoint")?,
            "--model" => c.model = val(&mut i, "--model")?,
            "--interval-ms" => c.interval_ms = val(&mut i, "--interval-ms")?.parse().map_err(|_| "bad --interval-ms")?,
            "--frames" => c.frames = val(&mut i, "--frames")?.parse::<usize>().map_err(|_| "bad --frames")?.clamp(1, 8),
            "--max-width" => c.max_width = val(&mut i, "--max-width")?.parse().map_err(|_| "bad --max-width")?,
            "--monitor" => c.monitor = val(&mut i, "--monitor")?.parse().map_err(|_| "bad --monitor")?,
            "--change" => c.change_threshold = val(&mut i, "--change")?.parse().map_err(|_| "bad --change")?,
            "--max-idle-ms" => c.max_idle_ms = val(&mut i, "--max-idle-ms")?.parse().map_err(|_| "bad --max-idle-ms")?,
            "--max-tokens" => c.max_tokens = val(&mut i, "--max-tokens")?.parse().map_err(|_| "bad --max-tokens")?,
            "--prompt-file" => c.prompt_file = Some(val(&mut i, "--prompt-file")?),
            "--coords" => {
                c.coords = match val(&mut i, "--coords")?.as_str() {
                    "auto" => CoordMode::Auto,
                    "norm1000" => CoordMode::Norm1000,
                    "unit" => CoordMode::Unit,
                    "pixel" => CoordMode::Pixel,
                    other => return Err(format!("unknown --coords {other}")),
                }
            }
            "--think" => c.think_off = false,
            "--mock" => c.mock = true,
            "--capturable" => c.capturable = true,
            "--auto" => c.auto = true,
            "--act" => c.act = true,
            "--live" => c.live = true,
            "--studio" => c.studio = true,
            "--input" => { c.input = Some(val(&mut i, "--input")?); c.studio = true; }
            "--no-listen" => c.studio = false,
            "--midi-out" => { c.midi_out = Some(val(&mut i, "--midi-out")?); c.studio = true; }
            "--gate" => c.gate = val(&mut i, "--gate")?.parse().map_err(|e| format!("--gate: {e}"))?,
            "--list-audio" => c.list_audio = true,
            "--latency-test" => c.latency_test = true,
            "--alert-out" => c.alert_out = Some(val(&mut i, "--alert-out")?),
            "--alert-midi" => c.alert_midi = Some(val(&mut i, "--alert-midi")?),
            "--alert-note" => c.alert_note = val(&mut i, "--alert-note")?.parse().map_err(|e| format!("--alert-note: {e}"))?,
            "--alert-channel" => c.alert_channel = val(&mut i, "--alert-channel")?.parse().map_err(|e| format!("--alert-channel: {e}"))?,
            "--watch" => c.watch = Some(val(&mut i, "--watch")?),
            "--fishing" => { if c.watch.is_none() { c.watch = Some("default".into()); } }
            "--sensitivity" => c.sensitivity = val(&mut i, "--sensitivity")?.parse().map_err(|e| format!("--sensitivity: {e}"))?,
            "--loop-test" => {}
            "--chords-test" | "--jam-test" | "--setup-midi" | "--setup-midi-temp" => {}
            "--midi-monitor" => { i += 2; }
            "--record" => { i += 3; }
            "--analyze" => { let _ = val(&mut i, "--analyze")?; }
            "--splash-demo" => { let _ = val(&mut i, "--splash-demo")?; }
            "--native" => {
                c.native = Some(val(&mut i, "--native")?);
                c.live = true;
            }
            "--eyes" => c.eyes = Some(val(&mut i, "--eyes")?),
            "--do" => c.do_task = Some(val(&mut i, "--do")?),
            "--dump" => c.dump = Some(val(&mut i, "--dump")?),
            "--bench" => c.bench = Some(val(&mut i, "--bench")?),
            "--ground" => c.ground = Some(val(&mut i, "--ground")?),
            "--bench-out" => c.bench_out = Some(val(&mut i, "--bench-out")?),
            "--font" => c.font = val(&mut i, "--font")?.parse::<f32>().map_err(|_| "bad --font")?.clamp(10.0, 160.0),
            "--voice" => {
                let v = val(&mut i, "--voice")?;
                c.voice = Voice::from_name(&v).ok_or_else(|| format!("unknown --voice {v}"))?;
            }
            "-h" | "--help" => return Err(HELP.into()),
            other => return Err(format!("unknown option {other}\n\n{HELP}")),
        }
        i += 1;
    }
    Ok(c)
}
