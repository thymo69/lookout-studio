//! Global hotkeys. The overlay is click-through and never has focus, so keys are the control surface.

use crate::agent::Shared;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

const ID_TOGGLE: i32 = 1;
const ID_PAUSE: i32 = 2;
const ID_QUIT: i32 = 3;
const ID_ASK: i32 = 4;
const ID_YES: i32 = 5;
const ID_NO: i32 = 6;

pub fn spawn(shared: Arc<Shared>) {
    std::thread::spawn(move || unsafe {
        let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
        let ok = [(ID_TOGGLE, b'L'), (ID_PAUSE, b'P'), (ID_QUIT, b'Q'), (ID_ASK, b'K'), (ID_YES, b'Y'), (ID_NO, b'N')]
            .iter()
            .all(|(id, key)| RegisterHotKey(std::ptr::null_mut(), *id, mods, *key as u32) != 0);
        if !ok {
            *shared.status.lock().unwrap() = "hotkeys unavailable (already taken)".into();
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                match msg.wParam as i32 {
                    ID_TOGGLE => {
                        let v = shared.show.load(Ordering::Relaxed);
                        shared.show.store(!v, Ordering::Relaxed);
                    }
                    ID_PAUSE => {
                        let v = shared.paused.load(Ordering::Relaxed);
                        shared.paused.store(!v, Ordering::Relaxed);
                    }
                    ID_ASK => {
                        let v = shared.ask_open.load(Ordering::Relaxed);
                        shared.ask_open.store(!v, Ordering::Relaxed);
                    }
                    ID_YES => shared.confirm.store(1, Ordering::Relaxed),
                    ID_NO => shared.confirm.store(-1, Ordering::Relaxed),
                    ID_QUIT => {
                        shared.quit.store(true, Ordering::Relaxed);
                        break;
                    }
                    _ => {}
                }
            }
        }
        for id in [ID_TOGGLE, ID_PAUSE, ID_QUIT, ID_ASK, ID_YES, ID_NO] {
            UnregisterHotKey(std::ptr::null_mut(), id);
        }
    });
}
