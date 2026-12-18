//! Make sure the jam's MIDI loopback ("Lookout Jam" -> "Lookout Jam In") exists, using the
//! `midi` tool that ships with Windows MIDI Services. Nothing is downloaded: if the tool isn't
//! installed, this says so. Without admin rights the pair lasts until the MIDI service restarts
//! (a reboot); `save` asks Windows for admin (a UAC prompt the user answers) to keep it for good.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

/// The port Lookout sends to ("Lookout Jam"; LOOKOUT_MIDI_LOOP renames it, e.g. for tests).
pub fn out_port() -> String {
    std::env::var("LOOKOUT_MIDI_LOOP").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Lookout Jam".into())
}
/// The port Live listens on.
pub fn in_port() -> String {
    format!("{} In", out_port())
}

fn midi_tool() -> Option<PathBuf> {
    let base = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let p = PathBuf::from(base).join("Windows MIDI Services").join("Tools").join("midi.exe");
    p.exists().then_some(p)
}

/// Both ports exist (as MIDI 1.0 ports apps can open).
pub fn ports_exist() -> bool {
    let outs = midir::MidiOutput::new("lookout-studio-check").map(|m| m.ports().iter().filter_map(|p| m.port_name(p).ok()).collect::<Vec<_>>()).unwrap_or_default();
    let ins = midir::MidiInput::new("lookout-studio-check").map(|m| m.ports().iter().filter_map(|p| m.port_name(p).ok()).collect::<Vec<_>>()).unwrap_or_default();
    let (o, i) = (out_port(), in_port());
    outs.iter().any(|n| n.trim() == o) && ins.iter().any(|n| n.trim() == i)
}

/// Create the pair if it's missing. `save`: also keep it across reboots (asks for admin).
pub fn ensure(save: bool) -> anyhow::Result<String> {
    let (out_name, in_name) = (out_port(), in_port());
    #[allow(non_snake_case)]
    let (OUT_PORT, IN_PORT) = (out_name.as_str(), in_name.as_str());
    if ports_exist() && !save {
        return Ok(format!("MIDI loopback ready: {OUT_PORT} -> {IN_PORT}"));
    }
    let Some(tool) = midi_tool() else {
        anyhow::bail!("Windows MIDI Services isn't installed (no midi.exe), so Lookout can't make its MIDI loopback. Install it from Microsoft (aka.ms/midi), or use any loopback MIDI driver and pass its port name to --midi-out.");
    };
    if save {
        // the pair may already exist unsaved: make a saved one only if it isn't there, else
        // explain (removing a working pair from here could pull it out from under Live)
        if ports_exist() {
            return Ok(format!("MIDI loopback already there: {OUT_PORT} -> {IN_PORT}. If it was made without --save-to-config it goes away on reboot; after that, run --setup-midi again to make it saved."));
        }
        // Start-Process -Verb RunAs: Windows shows its admin prompt; nothing runs elevated
        // without the user saying yes there. Fixed program, fixed arguments.
        let args = format!("'loopback','create','--name-a','{OUT_PORT}','--name-b','{IN_PORT}','--save-to-config'");
        let ps = format!("Start-Process -FilePath '{}' -ArgumentList {args} -Verb RunAs -Wait -WindowStyle Hidden", tool.display());
        let st = Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &ps]).status()?;
        if !st.success() {
            anyhow::bail!("the admin prompt was declined or the tool failed (exit {st})");
        }
    } else {
        let out = Command::new(&tool).args(["loopback", "create", "--name-a", OUT_PORT, "--name-b", IN_PORT]).output()?;
        if !out.status.success() || !String::from_utf8_lossy(&out.stdout).contains("created") {
            anyhow::bail!("couldn't make the MIDI loopback: {}", String::from_utf8_lossy(&out.stdout).lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("no output"));
        }
    }
    for _ in 0..20 {
        if ports_exist() {
            return Ok(format!("made MIDI loopback {OUT_PORT} -> {IN_PORT}{}", if save { ", saved (survives reboots)" } else { " (until the next reboot; --setup-midi saves it)" }));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    anyhow::bail!("the loopback was created but its ports didn't show up yet; try again in a few seconds")
}
