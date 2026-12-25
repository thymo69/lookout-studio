//! Bluetooth speakers and headphones by name: what's around, connect one this PC knows, pair a
//! new one. A new device has to be in pairing mode and named by the artist ("pair with …"):
//! Lookout never joins a stranger's speaker by itself.

use anyhow::{Result, anyhow, bail};
use std::time::{Duration, Instant};
use windows_sys::Win32::Devices::Bluetooth::*;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::CreateFileW;
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::core::GUID;

#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// what is around, and what this PC knows
    Scan,
    /// a device this PC knows; None = whichever answers, speakers first
    Connect(Option<String>),
    /// a new device, in pairing mode
    Pair(String),
}

/// "connect to the partybox", "find bluetooth speakers", "pair with the boom box". Music talk
/// ("connect the chords") is left alone.
pub fn words(q: &str) -> Option<Ask> {
    let l = q.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
    let bt = l.contains("bluetooth");
    let name = |s: &str| {
        let skip = ["the", "my", "a", "to", "with", "bluetooth", "device", "please", "pls"];
        s.split_whitespace().filter(|w| !skip.contains(w)).collect::<Vec<_>>().join(" ")
    };
    if let Some(r) = ["pair with ", "pair to ", "pair my "].iter().find_map(|p| l.strip_prefix(p)) {
        let n = name(r);
        return (!n.is_empty()).then_some(Ask::Pair(n));
    }
    let to = ["connect to ", "connect my ", "reconnect to ", "reconnect my "].iter().find_map(|p| l.strip_prefix(p));
    if let Some(r) = to.or_else(|| if bt { l.strip_prefix("connect ") } else { None }) {
        let n = name(r);
        const MUSIC: [&str; 10] = ["chord", "bass line", "drums", "lead", "verse", "chorus", "section", "note", "ableton", "live"];
        if !bt && MUSIC.iter().any(|m| n.contains(m)) {
            return None;
        }
        let any = n.is_empty() || ["whatever", "any", "anything", "something", "speaker", "speakers", "headphones"].contains(&n.as_str());
        return Some(Ask::Connect((!any).then_some(n)));
    }
    (bt && ["find", "scan", "search", "look", "list", "show", "what", "devices"].iter().any(|w| l.contains(w))).then_some(Ask::Scan)
}

#[derive(Clone)]
pub struct Device {
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    raw: BLUETOOTH_DEVICE_INFO,
}

impl Device {
    /// speakers and headphones: the "audio/video" major class
    fn audio(&self) -> bool {
        (self.raw.ulClassofDevice >> 8) & 0x1f == 4
    }
    /// a loudspeaker or portable audio, not something on a head
    fn speaker(&self) -> bool {
        self.audio() && matches!((self.raw.ulClassofDevice >> 2) & 0x3f, 5 | 7 | 10)
    }
    fn address(&self) -> u64 {
        unsafe { self.raw.Address.Anonymous.ullLong }
    }
}

/// Devices Windows knows; with `look`, also those in pairing mode nearby (about 6 s).
pub fn devices(look: bool) -> Vec<Device> {
    let p = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: 1,
        fReturnRemembered: 1,
        fReturnUnknown: look as i32,
        fReturnConnected: 1,
        fIssueInquiry: look as i32,
        cTimeoutMultiplier: if look { 5 } else { 0 },
        ..Default::default()
    };
    let mut d = BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
    let mut out = vec![];
    unsafe {
        let h = BluetoothFindFirstDevice(&p, &mut d);
        if h.is_null() {
            return out;
        }
        loop {
            let n = d.szName.iter().position(|c| *c == 0).unwrap_or(d.szName.len());
            let name = String::from_utf16_lossy(&d.szName[..n]);
            out.push(Device { name, paired: d.fAuthenticated != 0, connected: d.fConnected != 0, raw: d });
            if BluetoothFindNextDevice(h, &mut d) == 0 {
                break;
            }
        }
        BluetoothFindDeviceClose(h);
    }
    out
}

/// How well a spoken name fits a device's: the share of its words found, spaces ignored.
fn fits(said: &str, name: &str) -> f32 {
    let flat = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let n = flat(name);
    if n.is_empty() || flat(said).is_empty() {
        return 0.0;
    }
    if n.contains(&flat(said)) {
        return 1.0;
    }
    let w: Vec<String> = said.split_whitespace().map(flat).filter(|w| w.len() > 1).collect();
    w.iter().filter(|w| n.contains(w.as_str())).count() as f32 / w.len().max(1) as f32
}

fn pick(said: &str, all: &[Device]) -> Option<Device> {
    let best = all.iter().max_by(|a, b| fits(said, &a.name).total_cmp(&fits(said, &b.name)))?;
    (fits(said, &best.name) >= 0.5).then(|| best.clone())
}

/// Windows' own "Connect" for a paired audio device. True if the driver took the request; the
/// device still has to answer.
fn call(d: &Device) -> bool {
    const AUDIO: GUID = GUID::from_u128(0x6994AD04_93EF_11D0_A3CC_00A0C9223196);
    // KSPROPSETID_BtAudio, property 0 (one-shot reconnect), get
    #[repr(C)]
    struct Ask(GUID, u32, u32);
    let ask = Ask(GUID::from_u128(0x7FA06C40_B8F6_4C7E_8556_E8C33A12E54D), 0, 1);
    let addr = format!("{:012x}", d.address());
    let mut took = false;
    unsafe {
        let mut n = 0u32;
        if CM_Get_Device_Interface_List_SizeW(&mut n, &AUDIO, std::ptr::null(), 0) != 0 || n < 2 {
            return false;
        }
        let mut buf = vec![0u16; n as usize];
        if CM_Get_Device_Interface_ListW(&AUDIO, std::ptr::null(), buf.as_mut_ptr(), n, 0) != 0 {
            return false;
        }
        for path in buf.split(|c| *c == 0).filter(|p| !p.is_empty()) {
            if !String::from_utf16_lossy(path).to_lowercase().contains(&addr) {
                continue;
            }
            let z: Vec<u16> = path.iter().copied().chain([0]).collect();
            let h = CreateFileW(z.as_ptr(), 0xC000_0000, 3, std::ptr::null(), 3, 0, std::ptr::null_mut());
            if h == INVALID_HANDLE_VALUE {
                continue;
            }
            let mut got = 0u32;
            took |= DeviceIoControl(h, 0x2F_0003, (&raw const ask).cast(), size_of::<Ask>() as u32, std::ptr::null_mut(), 0, &mut got, std::ptr::null_mut()) != 0;
            CloseHandle(h);
        }
    }
    took
}

/// Wait for any of these to come up.
fn wait(which: &[Device], secs: u64) -> Option<Device> {
    let t = Instant::now();
    loop {
        let up = devices(false).into_iter().find(|d| d.connected && which.iter().any(|w| w.address() == d.address()));
        if up.is_some() || t.elapsed() > Duration::from_secs(secs) {
            return up;
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

fn names(d: &[&Device]) -> String {
    d.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", ")
}

pub fn run(a: Ask, say: &dyn Fn(String)) -> Result<String> {
    match a {
        Ask::Scan => {
            say("looking for Bluetooth devices (a few seconds)…".into());
            let all = devices(true);
            let up: Vec<_> = all.iter().filter(|d| d.connected).collect();
            let known: Vec<_> = all.iter().filter(|d| d.paired && !d.connected).collect();
            let new: Vec<_> = all.iter().filter(|d| !d.paired && !d.connected && !d.name.is_empty()).collect();
            let line = |t: &str, d: &[&Device]| if d.is_empty() { format!("{t}: none") } else { format!("{t}: {}", names(d)) };
            Ok(format!("{}\n{}\n{}\nSay \"connect to …\" for a paired one, \"pair with …\" for a new one", line("connected", &up), line("paired, not connected", &known), line("new, nearby (maybe not yours)", &new)))
        }
        Ask::Connect(who) => {
            let paired: Vec<Device> = devices(false).into_iter().filter(|d| d.paired).collect();
            let Some(who) = who else {
                let audio: Vec<Device> = paired.into_iter().filter(|d| d.audio()).collect();
                if let Some(d) = audio.iter().find(|d| d.connected) {
                    return Ok(format!("{} is already connected", d.name));
                }
                let (speakers, rest): (Vec<_>, Vec<_>) = audio.into_iter().partition(|d| d.speaker());
                for group in [speakers, rest].iter().filter(|g| !g.is_empty()) {
                    say(format!("calling {}…", names(&group.iter().collect::<Vec<_>>())));
                    group.iter().for_each(|d| { call(d); });
                    if let Some(d) = wait(group, 8) {
                        return Ok(format!("connected to {}", d.name));
                    }
                }
                bail!("none of your paired devices answered: switch one on, and off any phone that's holding it");
            };
            let Some(d) = pick(&who, &paired) else {
                bail!("no paired device called \"{who}\": put it in pairing mode and say \"pair with {who}\"");
            };
            if d.connected {
                return Ok(format!("{} is already connected", d.name));
            }
            say(format!("calling {}…", d.name));
            if !call(&d) {
                bail!("{} is paired, but Windows has no sound driver for it: remove it in Windows' Bluetooth settings and pair it again", d.name);
            }
            match wait(std::slice::from_ref(&d), 10) {
                Some(d) => Ok(format!("connected to {}", d.name)),
                None => bail!("{} didn't answer: it's off, out of range, or on another device", d.name),
            }
        }
        Ask::Pair(who) => {
            say(format!("looking for \"{who}\" in pairing mode (a few seconds)…"));
            let mut d = pick(&who, &devices(true)).ok_or_else(|| anyhow!("no \"{who}\" in pairing mode nearby: hold its Bluetooth button until the light flashes, then ask again"))?;
            if d.paired {
                return run(Ask::Connect(Some(d.name)), say);
            }
            say(format!("pairing with {} (Windows may ask you to allow it)…", d.name));
            let e = unsafe { BluetoothAuthenticateDeviceEx(std::ptr::null_mut(), std::ptr::null_mut(), &mut d.raw, std::ptr::null(), MITMProtectionNotRequired) };
            if e != 0 {
                bail!("{} didn't pair (Windows error {e})", d.name);
            }
            // Windows needs a moment to install its sound driver
            let t = Instant::now();
            while !call(&d) && t.elapsed() < Duration::from_secs(12) {
                std::thread::sleep(Duration::from_millis(800));
            }
            Ok(match wait(std::slice::from_ref(&d), 8) {
                Some(d) => format!("paired and connected to {}", d.name),
                None => format!("paired with {}, but it isn't connected yet: say \"connect to {}\"", d.name, d.name.to_lowercase()),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bluetooth_words() {
        let named = |s: &str| Some(Ask::Connect(Some(s.into())));
        assert_eq!(words("connect to the PartyBox"), named("partybox"));
        assert_eq!(words("connect my bluetooth speaker"), Some(Ask::Connect(None)));
        assert_eq!(words("connect to whatever"), Some(Ask::Connect(None)));
        assert_eq!(words("find bluetooth devices"), Some(Ask::Scan));
        assert_eq!(words("pair with the Boom Box"), Some(Ask::Pair("boom box".into())));
        for music in ["connect the chords", "connect to the chorus", "pair the bass with a pad", "make a beat", "play some drum and bass"] {
            assert_eq!(words(music), None, "{music}");
        }
    }

    #[test]
    fn a_spoken_name_finds_its_device() {
        assert_eq!(fits("partybox", "ACME Party Box 5"), 1.0);
        assert!(fits("acme party", "ACME PartyBox") >= 0.5);
        assert!(fits("kitchen radio", "ACME PartyBox") < 0.5);
        assert_eq!(fits("partybox", ""), 0.0);
    }

    /// `BT="connect to the partybox" cargo test real_bluetooth -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_bluetooth() {
        let q = std::env::var("BT").unwrap_or("find bluetooth devices".into());
        match run(words(&q).expect("not a Bluetooth request"), &|m| println!("  {m}")) {
            Ok(r) => println!("{r}"),
            Err(e) => println!("no: {e}"),
        }
    }
}
