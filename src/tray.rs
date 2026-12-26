//! An icon in the Windows notification area (the tray by the clock): click it to open the line,
//! right-click for the few things an artist reaches for. Drawn at start-up as a small orb, gold on
//! one limb and shadow on the other, like the tuner; nothing is shipped as an image.

use crate::agent::Shared;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

/// Put a line in the captions from anywhere (nothing if there is no overlay, or it is busy
/// with a request of yours).
pub fn tell(m: String) {
    if let Some(sh) = SHARED.get().filter(|s| !s.busy.load(Ordering::Relaxed)) {
        *sh.reading.lock().unwrap() = (crate::model::Reading { summary: m, ..Default::default() }, std::time::Instant::now());
    }
}
const WM_TRAY: u32 = WM_APP + 7;
const TIMER_QUIT: usize = 1;
const CMD_LINE: usize = 1;
const CMD_JAM: usize = 2;
const CMD_STOP: usize = 3;
const CMD_SHOW: usize = 4;
const CMD_HELP: usize = 5;
const CMD_QUIT: usize = 9;
const CMD_RECREATE: usize = 6;
const CMD_LISTEN: usize = 10;
const CMD_MIDI: usize = 11;
const CMD_CHORDS: usize = 12;
const CMD_WATCH: usize = 13;
const CMD_TUNER: usize = 14;
/// 100 + index into `Voice::ALL`
const CMD_VOICE: usize = 100;
const CMD_LENGTH: usize = 200;
const CMD_UNLOAD: usize = 299;
/// 300 + index into `MODELS`, the list the open menu shows
const CMD_MODEL: usize = 300;
static MODELS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The icon's pixels, BGRA, `n`×`n`: a violet sphere with a gold limb on the right and a shadowed
/// one on the left, soft-edged.
pub fn orb_pixels(n: usize) -> Vec<u8> {
    let mut px = vec![0u8; n * n * 4];
    let c = (n as f32 - 1.0) / 2.0;
    let r = n as f32 * 0.46;
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = ((x as f32 - c) / r, (y as f32 - c) / r);
            let d = (dx * dx + dy * dy).sqrt();
            let a = (1.0 - (d - 0.92) / 0.08).clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            // violet body, lighter towards the upper left
            let lift = (1.0 - ((dx + 0.35).powi(2) + (dy + 0.4).powi(2)).sqrt()).clamp(0.0, 1.0);
            let mut col = [140.0 + 90.0 * lift, 100.0 + 90.0 * lift, 225.0 + 25.0 * lift];
            // gold limb (right) and shadow (left): the tuner's sharp and flat
            let z = (1.0 - d * d).max(0.0).sqrt();
            let gold = ((dx - 0.55 * z).max(0.0) * 2.2).clamp(0.0, 1.0);
            let shade = ((-dx - 0.55 * z).max(0.0) * 2.2).clamp(0.0, 1.0);
            for (i, g) in [255.0, 196.0, 84.0].iter().enumerate() {
                col[i] = col[i] * (1.0 - gold) + g * gold;
                col[i] *= 1.0 - 0.85 * shade;
            }
            let o = (y * n + x) * 4;
            // BGRA, premultiplied
            px[o] = (col[2] * a) as u8;
            px[o + 1] = (col[1] * a) as u8;
            px[o + 2] = (col[0] * a) as u8;
            px[o + 3] = (255.0 * a) as u8;
        }
    }
    px
}

unsafe fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid
    }
}

unsafe fn menu(hwnd: HWND) {
    unsafe {
        let Some(sh) = SHARED.get() else { return };
        let m = CreatePopupMenu();
        let item = |id: usize, text: &str, checked: bool| {
            let t = wide(text);
            AppendMenuW(m, MF_STRING | if checked { MF_CHECKED } else { 0 }, id, t.as_ptr());
        };
        item(CMD_LINE, "Ask Lookout…\tCtrl+Alt+K", false);
        item(CMD_RECREATE, "Rebuild what's playing in Ableton", false);
        item(CMD_JAM, "Jam with me", crate::jam::JAM_ON.load(Ordering::Relaxed));
        item(CMD_STOP, "Stop", false);
        AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
        // the options, in their own menu
        let opts = CreatePopupMenu();
        let opt = |id: usize, text: &str, checked: bool| {
            let t = wide(text);
            AppendMenuW(opts, MF_STRING | if checked { MF_CHECKED } else { 0 }, id, t.as_ptr());
        };
        opt(CMD_SHOW, "Show the orb\tCtrl+Alt+L", sh.show.load(Ordering::Relaxed));
        opt(CMD_LISTEN, "Listen (orb, tuner, jam)", crate::live::LISTEN.load(Ordering::Relaxed));
        opt(CMD_CHORDS, "Name the chords", crate::chords::CHORDS_ON.load(Ordering::Relaxed));
        opt(CMD_MIDI, "Send notes and chords to MIDI", crate::live::MIDI_SEND.load(Ordering::Relaxed));
        opt(CMD_TUNER, "Show the note for a while", false);
        AppendMenuW(opts, MF_SEPARATOR, 0, std::ptr::null());
        opt(CMD_WATCH, "Watch the screen (chat model)", !sh.paused.load(Ordering::Relaxed));
        let voices = CreatePopupMenu();
        let current = *sh.voice.lock().unwrap();
        for (i, (name, v)) in crate::config::Voice::ALL.iter().enumerate() {
            let t = wide(name);
            AppendMenuW(voices, MF_STRING | if *v == current { MF_CHECKED } else { 0 }, CMD_VOICE + i, t.as_ptr());
        }
        let vt = wide("Voice");
        AppendMenuW(opts, MF_POPUP, voices as usize, vt.as_ptr());
        // how long "Rebuild what's playing" listens before it picks a loop
        let lengths = CreatePopupMenu();
        let now = crate::recreate::default_secs() as u32;
        for (i, secs) in crate::recreate::LENGTHS.iter().enumerate() {
            let t = wide(&if *secs >= 60 && secs % 60 == 0 { format!("{} min", secs / 60) } else if *secs > 60 { format!("{} min {} s", secs / 60, secs % 60) } else { format!("{secs} s") });
            AppendMenuW(lengths, MF_STRING | if *secs == now { MF_CHECKED } else { 0 }, CMD_LENGTH + i, t.as_ptr());
        }
        let lt = wide(&format!("Rebuild listens for ({now} s)"));
        AppendMenuW(opts, MF_POPUP, lengths as usize, lt.as_ptr());
        let found = crate::brain::models();
        if !found.is_empty() {
            let models = CreatePopupMenu();
            let loaded = crate::brain::current();
            for (i, m) in found.iter().enumerate() {
                let t = wide(&format!("{}\t{:.1} GB", m.name, m.gb));
                AppendMenuW(models, MF_STRING | if loaded.as_ref() == Some(&m.name) { MF_CHECKED } else { 0 }, CMD_MODEL + i, t.as_ptr());
            }
            AppendMenuW(models, MF_SEPARATOR, 0, std::ptr::null());
            let ut = wide("Unload");
            AppendMenuW(models, MF_STRING | if loaded.is_none() { MF_GRAYED } else { 0 }, CMD_UNLOAD, ut.as_ptr());
            let mt = wide("Model");
            AppendMenuW(opts, MF_POPUP, models as usize, mt.as_ptr());
        }
        *MODELS.lock().unwrap() = found.into_iter().map(|m| m.name).collect();
        let ot = wide("Options");
        AppendMenuW(m, MF_POPUP, opts as usize, ot.as_ptr());
        item(CMD_HELP, "What can I say?", false);
        AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
        item(CMD_QUIT, "Quit Lookout\tCtrl+Alt+Q", false);
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        // the menu closes properly when clicked away only if our window is in front
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, p.x, p.y, 0, hwnd, std::ptr::null()) as usize;
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(m);
        command(hwnd, cmd);
    }
}

unsafe fn command(hwnd: HWND, cmd: usize) {
    unsafe {
        let Some(sh) = SHARED.get() else { return };
        match cmd {
            CMD_LINE => {
                sh.show.store(true, Ordering::Relaxed);
                sh.ask_open.store(true, Ordering::Relaxed);
            }
            CMD_JAM => crate::jam::set_on(!crate::jam::JAM_ON.load(Ordering::Relaxed)),
            CMD_STOP => {
                sh.act_stop.store(true, Ordering::Relaxed);
                std::thread::spawn(|| crate::studio::run(crate::studio::Intent::Stop, &|_| {}));
            }
            CMD_SHOW => {
                let v = sh.show.load(Ordering::Relaxed);
                sh.show.store(!v, Ordering::Relaxed);
            }
            CMD_RECREATE => {
                std::thread::spawn(|| {
                    let sh = SHARED.get().unwrap();
                    let say = |m: String| *sh.reading.lock().unwrap() = (crate::model::Reading { summary: m, ..Default::default() }, std::time::Instant::now());
                    if let Some(r) = crate::studio::run(crate::studio::Intent::Recreate(crate::recreate::Source::Playing(crate::recreate::default_secs()), None, None), &say) {
                        say(r);
                    }
                });
            }
            c if c == CMD_UNLOAD || c >= CMD_MODEL => {
                let ask = match MODELS.lock().unwrap().get(c.wrapping_sub(CMD_MODEL)) {
                    Some(n) => crate::brain::Ask::Load(n.clone(), false),
                    None => crate::brain::Ask::Unload,
                };
                std::thread::spawn(move || {
                    if let Some(r) = crate::studio::run(crate::studio::Intent::Model(ask), &tell) {
                        tell(r);
                    }
                });
            }
            CMD_LISTEN => crate::live::LISTEN.store(!crate::live::LISTEN.load(Ordering::Relaxed), Ordering::Relaxed),
            CMD_CHORDS => crate::chords::CHORDS_ON.store(!crate::chords::CHORDS_ON.load(Ordering::Relaxed), Ordering::Relaxed),
            CMD_MIDI => crate::live::MIDI_SEND.store(!crate::live::MIDI_SEND.load(Ordering::Relaxed), Ordering::Relaxed),
            CMD_TUNER => crate::overlay::address_tuner(10.0),
            CMD_WATCH => {
                let v = sh.paused.load(Ordering::Relaxed);
                sh.paused.store(!v, Ordering::Relaxed);
            }
            c if (CMD_LENGTH..CMD_LENGTH + crate::recreate::LENGTHS.len()).contains(&c) => {
                crate::recreate::set_default_secs(crate::recreate::LENGTHS[c - CMD_LENGTH]);
            }
            c if (CMD_VOICE..CMD_VOICE + crate::config::Voice::ALL.len()).contains(&c) => {
                crate::overlay::set_voice(sh, crate::config::Voice::ALL[c - CMD_VOICE].1);
            }
            CMD_HELP => {
                sh.show.store(true, Ordering::Relaxed);
                *sh.reading.lock().unwrap() = (crate::model::Reading { summary: crate::studio::HELP.into(), ..Default::default() }, std::time::Instant::now());
            }
            CMD_QUIT => {
                sh.quit.store(true, Ordering::Relaxed);
                DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_TRAY => {
                match (l & 0xffff) as u32 {
                    WM_LBUTTONUP => command(hwnd, CMD_LINE),
                    WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd),
                    _ => {}
                }
                0
            }
            WM_TIMER if w == TIMER_QUIT => {
                if SHARED.get().is_some_and(|s| s.quit.load(Ordering::Relaxed)) {
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_DESTROY => {
                let nid = icon_data(hwnd);
                Shell_NotifyIconW(NIM_DELETE, &nid);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

pub fn spawn(shared: Arc<Shared>) {
    let _ = SHARED.set(shared);
    std::thread::spawn(|| unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let class = wide("LookoutStudioTray");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
        if hwnd.is_null() {
            eprintln!("tray: no window");
            return;
        }
        let n = 32;
        let and_mask = vec![0u8; n * n / 8];
        let icon = CreateIcon(inst, n as i32, n as i32, 1, 32, and_mask.as_ptr(), orb_pixels(n).as_ptr());
        let mut nid = icon_data(hwnd);
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = icon;
        for (i, c) in "Lookout Studio: click to ask, right-click for more".encode_utf16().take(127).enumerate() {
            nid.szTip[i] = c;
        }
        if Shell_NotifyIconW(NIM_ADD, &nid) == 0 {
            eprintln!("tray: icon not added");
        }
        // notice a quit from the hotkey or the line, and take the icon away
        SetTimer(hwnd, TIMER_QUIT, 300, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        DestroyIcon(icon);
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_is_a_round_orb_gold_right_dark_left() {
        let n = 32;
        let px = super::orb_pixels(n);
        let at = |x: usize, y: usize| &px[(y * n + x) * 4..(y * n + x) * 4 + 4];
        assert_eq!(at(0, 0)[3], 0, "corners are clear");
        assert_eq!(at(16, 16)[3], 255, "the middle is solid");
        let (right, left) = (at(28, 16), at(3, 16));
        // BGRA: the right limb is gold (red over blue), the left is dark
        assert!(right[2] > right[0] + 60, "{right:?}");
        assert!((left[0] as u32 + left[1] as u32 + left[2] as u32) < (right[0] as u32 + right[1] as u32 + right[2] as u32) / 2, "{left:?}");
    }
}
