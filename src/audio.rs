//! Which speakers, headphones and microphones this PC has, and where the sound is going. Finds the
//! output Live is really heard on, notices when Live has no working output at all, and picks a real
//! microphone over a virtual cable. It listens and reports; it never changes a Windows or Live setting.

use crate::osc::{Arg, Daw};
use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait};
use std::sync::Mutex;
use std::time::Duration;

/// What Live is told to use when its own output is gone.
const WHERE: &str = "In Live: Settings (Ctrl+,) → Audio";
/// quieter than this is nothing (the loopback hears Windows' volume, so real music can be faint)
const NOTHING: f32 = 3e-4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    // in the order to reach for them
    Interface,
    Headphones,
    Bluetooth,
    Speakers,
    Microphone,
    Screen,
    Other,
    /// a cable between programs: nobody hears it
    Virtual,
}

impl Kind {
    fn says(self) -> &'static str {
        match self {
            Kind::Interface => "audio interface",
            Kind::Headphones => "headphones",
            Kind::Bluetooth => "Bluetooth",
            Kind::Speakers => "speakers",
            Kind::Microphone => "microphone",
            Kind::Screen => "screen or TV",
            Kind::Other => "other",
            Kind::Virtual => "virtual cable, makes no sound itself",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dev {
    pub name: String,
    pub kind: Kind,
    /// the one Windows uses
    pub default: bool,
}

/// What a device is, from its name (Windows shows "Speakers (Maker's Thing)").
pub fn kind(name: &str) -> Kind {
    let l = name.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| l.contains(x));
    if has(&["vb-audio", "virtual", "voicemeeter", "cable input", "cable output", "cable in ", "blackhole", "soundflower", "loopback", "steam streaming", "stereo mix"]) {
        Kind::Virtual
    } else if has(&["hands-free", "bluetooth", "airpods", "buds"]) {
        Kind::Bluetooth
    } else if has(&["headphone", "headset", "earphone"]) {
        Kind::Headphones
    } else if has(&["hdmi", "displayport", "display audio", "nvidia high definition", "monitor"]) {
        Kind::Screen
    } else if has(&["focusrite", "scarlett", "minifuse", "arturia", "audiofuse", "motu", "presonus", "steinberg", "behringer", "universal audio", "apollo", "volt ", "audient", "rme", "fireface", "babyface", "komplete audio", "m-audio", "zoom ", "ssl 2", "asio", "analogue", "line (", "audio interface"]) {
        Kind::Interface
    } else if has(&["microphone", "mic ", "mic)", "webcam"]) {
        Kind::Microphone
    } else if has(&["speaker", "realtek"]) {
        Kind::Speakers
    } else {
        Kind::Other
    }
}

fn devices(input: bool) -> Vec<Dev> {
    let host = cpal::default_host();
    let name = |d: cpal::Device| d.description().map(|x| x.name().to_string()).unwrap_or_default();
    let main = if input { host.default_input_device() } else { host.default_output_device() }.map(name);
    let all: Vec<String> = if input { host.input_devices().map(|v| v.map(name).collect()) } else { host.output_devices().map(|v| v.map(name).collect()) }.unwrap_or_default();
    all.into_iter().filter(|n| !n.is_empty()).map(|n| Dev { kind: kind(&n), default: main.as_ref() == Some(&n), name: n }).collect()
}

pub fn outputs() -> Vec<Dev> {
    devices(false)
}

pub fn inputs() -> Vec<Dev> {
    devices(true)
}

/// The one to use: Windows' own choice, unless that is a virtual cable and there is a real one.
pub fn best(all: &[Dev]) -> Option<&Dev> {
    all.iter().find(|d| d.default && d.kind != Kind::Virtual).or_else(|| all.iter().filter(|d| d.kind != Kind::Virtual).min_by_key(|d| d.kind)).or_else(|| all.iter().find(|d| d.default)).or(all.first())
}

/// The output Live was last heard on, when that isn't the Windows default.
static HEARD_ON: Mutex<Option<String>> = Mutex::new(None);

/// The output Live plays to: the one named in LOOKOUT_DAW_OUT, the one it was heard on (while it is
/// still there), or the Windows default.
pub fn live_out() -> String {
    if let Ok(d) = std::env::var("LOOKOUT_DAW_OUT") {
        return d;
    }
    let mut heard = HEARD_ON.lock().unwrap();
    if heard.as_ref().is_some_and(|h| !outputs().iter().any(|o| o.name == *h)) {
        *heard = None;
    }
    heard.clone().unwrap_or_else(|| "default".into())
}

pub fn silent(x: &[f32]) -> bool {
    x.iter().all(|v| v.abs() < NOTHING)
}

/// Listen to every output at once; how loud each one is, loudest first.
fn hear(secs: f32) -> Vec<(Dev, f32)> {
    let threads: Vec<_> = outputs().into_iter().map(|o| std::thread::spawn(move || {
        let peak = crate::mixcheck::record(&o.name, secs, || true).map(|(x, _)| x.iter().fold(0.0f32, |m, v| m.max(v.abs()))).unwrap_or(0.0);
        (o, peak)
    })).collect();
    let mut v: Vec<_> = threads.into_iter().filter_map(|t| t.join().ok()).collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    v
}

/// Which of these Live is playing to: Windows' own when it has sound, else the loudest other one.
fn pick(heard: &[(Dev, f32)]) -> Option<&Dev> {
    let on = |x: &&(Dev, f32)| x.1 >= NOTHING;
    heard.iter().filter(on).find(|x| x.0.default).or_else(|| heard.iter().find(on)).map(|x| &x.0)
}

/// Find the output with sound on it while Live plays, and remember it.
pub fn find_live() -> Option<String> {
    let heard = hear(1.5);
    let d = pick(&heard)?;
    *HEARD_ON.lock().unwrap() = (!d.default).then(|| d.name.clone());
    Some(d.name.clone())
}

fn number(d: &Daw, what: &str) -> Option<f32> {
    let v = d.query_for(what, &[], Duration::from_millis(400)).ok()?;
    let a = v.first()?;
    a.as_f32().or_else(|| a.as_i32().map(|i| i as f32))
}

/// Is Live's audio running? Without a working output Live says it plays, but its clock stands
/// still. None: it isn't playing (or isn't answering), so there is no telling.
pub fn running(d: &Daw) -> Option<bool> {
    if number(d, "/live/song/get/is_playing")? == 0.0 {
        return None;
    }
    let from = number(d, "/live/song/get/current_song_time")?;
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(150));
        if number(d, "/live/song/get/current_song_time")? != from {
            return Some(true);
        }
    }
    // stopped while we looked?
    (number(d, "/live/song/get/is_playing")? != 0.0).then_some(false)
}

/// What to do about a Live without sound, naming the output that is there.
fn cure(all: &[Dev]) -> String {
    match best(all).filter(|b| b.kind != Kind::Virtual) {
        Some(b) => format!("Live has no working audio output, so nothing sounds and its clock stands still. Its saved device is probably unplugged. {WHERE}: set Driver Type to MME/DirectX and Audio Output Device to \"{}\"", b.name),
        None => format!("Live has no working audio output, and I can't find speakers or headphones on this PC either: plug some in or connect them, then pick them. {WHERE}"),
    }
}

/// A line to add after starting Live, only when it can't be heard.
pub fn trouble(d: &Daw) -> Option<String> {
    (running(d) == Some(false)).then(|| cure(&outputs()))
}

/// For a report: "\n⚠ …", or nothing.
pub fn warning(d: &Daw) -> String {
    trouble(d).map(|t| format!("\n⚠ {t}")).unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    List,
    /// "I can't hear anything"
    Why,
}

/// "what audio devices do I have", "there's no sound". Mix talk ("I can't hear the lead") is not this.
pub fn words(q: &str) -> Option<Ask> {
    let l = q.trim().trim_end_matches(['.', '!', '?']).to_lowercase().replace('’', "'");
    let is = |w: &[&str]| w.iter().any(|x| l == *x);
    let has = |w: &[&str]| w.iter().any(|x| l.contains(x));
    if has(&["audio device", "sound device", "audio output", "audio input", "sound card", "output device", "input device"]) || is(&["what speakers do i have", "what microphones do i have"]) {
        return Some(if has(&["fix", "wrong", "detect", "find", "check", "no "]) { Ask::Why } else { Ask::List });
    }
    let l2 = l.trim_start_matches("why ").trim_start_matches("is ").trim_start_matches("there ").trim_start_matches("there's ").trim_start_matches("is ").trim_start_matches("theres ");
    let nothing = ["no sound", "no audio", "no sound from live", "no sound in live", "no sound coming out"].contains(&l2);
    (nothing
        || is(&["i can't hear anything", "i cant hear anything", "can't hear anything", "cant hear anything", "why can't i hear anything", "why cant i hear anything", "i hear nothing", "i can't hear live", "i cant hear live", "live is silent", "why is live silent", "where is the sound going", "where's the sound going", "which speakers is live using"]))
    .then_some(Ask::Why)
}

pub fn list() -> String {
    let show = |title: &str, all: Vec<Dev>, none: &str| {
        let mut v = vec![title.to_string()];
        v.extend(all.iter().map(|d| format!("  {}: {}{}", d.name, d.kind.says(), if d.default { " ← Windows uses this" } else { "" })));
        if all.is_empty() {
            v.push(format!("  {none}"));
        }
        v.join("\n")
    };
    format!("{}\n{}", show("Audio outputs:", outputs(), "none: no speakers or headphones"), show("Audio inputs:", inputs(), "none: no microphone"))
}

pub fn run(a: Ask, say: &dyn Fn(String)) -> Result<String> {
    if a == Ask::List {
        return Ok(list());
    }
    let d = Daw::connect()?;
    let Some(playing) = number(&d, "/live/song/get/is_playing") else {
        return Ok(format!("Live isn't answering, so I can't tell what it plays to. This PC has:\n{}", list()));
    };
    if playing == 0.0 {
        return Ok("Live isn't playing. Start something, then ask again: I find its sound by listening".into());
    }
    if let Some(t) = trouble(&d) {
        return Ok(t);
    }
    say("Live is running: listening to every output…".into());
    Ok(match find_live() {
        Some(o) => {
            let all = outputs();
            let on = all.iter().find(|x| x.name == o);
            match on {
                Some(x) if x.kind == Kind::Virtual => format!("the sound is going to {o}, a virtual cable, so you can't hear it. {WHERE}: set Audio Output Device to \"{}\"", best(&all).map(|b| b.name.as_str()).unwrap_or("your speakers")),
                Some(x) if !x.default => format!("the sound is on {o}, not on the output Windows uses ({}). I'll listen to Live there from now on", all.iter().find(|x| x.default).map(|x| x.name.as_str()).unwrap_or("none")),
                _ => format!("there is sound on {o}, the output Windows uses. If you hear nothing, check its volume and that it is switched on"),
            }
        }
        None => {
            let level = d.query("/live/master/get/output_meter_level", &[Arg::Int(0)]).ok().and_then(|v| v.last().and_then(|a| a.as_f32()));
            match level {
                Some(l) if l > 0.01 => "Live is making sound, but none of it reaches an output Windows can hear: Windows may be muted, or Live is using an ASIO device directly".into(),
                _ => "Live is running, but I hear nothing on any output: this part may be silent or muted, or Windows is muted".into(),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(name: &str, default: bool) -> Dev {
        Dev { name: name.into(), kind: kind(name), default }
    }

    #[test]
    fn names_say_what_a_device_is() {
        for (n, k) in [
            ("Speakers (Realtek(R) Audio)", Kind::Speakers), ("CABLE Input (VB-Audio Virtual Cable)", Kind::Virtual), ("CABLE In 16ch (VB-Audio Virtual Cable)", Kind::Virtual),
            ("Headphones (USB Audio)", Kind::Headphones), ("Speakers (Scarlett 2i2 USB)", Kind::Interface), ("Microphone Array (Realtek(R) Audio)", Kind::Microphone),
            ("LG TV (NVIDIA High Definition Audio)", Kind::Screen), ("Headset (Some Buds Hands-Free)", Kind::Bluetooth),
        ] {
            assert_eq!(kind(n), k, "{n}");
        }
    }

    #[test]
    fn a_cable_is_never_picked_over_something_you_can_hear() {
        let cable = "CABLE Input (VB-Audio Virtual Cable)";
        let v = [dev(cable, true), dev("LG TV (HDMI)", false), dev("Speakers (Realtek(R) Audio)", false)];
        assert_eq!(best(&v).unwrap().name, "Speakers (Realtek(R) Audio)");
        // what Windows uses stays, whatever else is plugged in
        let v = [dev("Speakers (Realtek(R) Audio)", true), dev("Headphones (USB Audio)", false)];
        assert!(best(&v).unwrap().default);
        assert_eq!(best(&[dev(cable, true)]).unwrap().name, cable);
        assert!(best(&[]).is_none());
        assert!(cure(&[dev(cable, true)]).contains("can't find speakers") && cure(&v).contains("Speakers (Realtek(R) Audio)"));
    }

    #[test]
    fn live_is_where_the_sound_is() {
        let (a, b) = (dev("Speakers (Realtek(R) Audio)", true), dev("Headphones (USB Audio)", false));
        assert_eq!(pick(&[(b.clone(), 0.2), (a.clone(), 0.0)]), Some(&b));
        // both sound: the one Windows uses
        assert_eq!(pick(&[(b.clone(), 0.2), (a.clone(), 0.1)]), Some(&a));
        assert_eq!(pick(&[(b, 0.0), (a, 0.0)]), None);
    }

    #[test]
    fn words_about_devices_are_not_words_about_music() {
        for q in ["no sound", "There's no sound!", "why is there no sound?", "I can't hear anything", "where is the sound going", "detect my audio devices", "fix the audio output"] {
            assert_eq!(words(q), Some(Ask::Why), "{q}");
        }
        assert_eq!(words("what audio devices do I have?"), Some(Ask::List));
        for q in ["I can't hear the lead", "no bass", "another sound", "a song with no drums", "make it louder", "find bluetooth devices", "swap the sound of the lead"] {
            assert_eq!(words(q), None, "{q}");
        }
    }

    /// This PC's own devices: cargo test real_devices -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_devices() {
        println!("{}\nbest out: {:?}\nbest in: {:?}", list(), best(&outputs()), best(&inputs()));
        println!("{:?}", hear(1.0));
    }
}
