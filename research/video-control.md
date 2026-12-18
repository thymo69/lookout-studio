# Video app control for Lookout Studio

This is the companion to `research/daw-control.md`, and the same rules apply. Key maps are in `video/*.json` (games format). Only sourced shortcuts are included, and third-party-only maps are marked **UNVERIFIED** in their `source` field.

## 1. Comparison

| App | exe (unverified) | Free? | Keystroke coverage (source) | Best deeper control path | Setup needed |
|---|---|---|---|---|---|
| DaVinci Resolve 19/20 | `Resolve.exe` | Free tier + paid Studio | Good: 19 actions, from the official Resolve 15 sheet (Mac labels mapped to Ctrl); **unverified for 19/20** | Resolve scripting API (Python/Lua) | Free: console scripting only, no external scripting. Puget Systems reports that 21.1 Free dropped Python scripting entirely. Studio: Preferences > General > External scripting using: Local |
| Adobe Premiere Pro | `Adobe Premiere Pro.exe` | No (subscription) | Medium: 13 actions, **UNVERIFIED** (Adobe helpx blocked automated reads; third-party list) | UXP plugins (newer) / ExtendScript via CEP panels (legacy) | Install a plugin or panel (developer mode or packaged). Details unverified |
| VEGAS Pro | `vegasNNN.exe` | No | Good: 22 actions (official VEGAS Pro 2026 help) | VEGAS scripting (.NET: C#/JScript, Tools > Scripting); unverified | Put a script in the Script Menu folder and run it from Tools > Scripting |
| Kdenlive | `kdenlive.exe` | **Yes, FOSS** | Good: 19 actions (official manual) | None live; MLT XML project files + `melt` CLI rendering (unverified) | None for keys. File-level editing only while the project is closed |
| Shotcut | `shotcut.exe` | **Yes, FOSS** | Good: 19 actions (official how-to) | None live; MLT XML project files (unverified) | Same as Kdenlive |
| OBS Studio | `obs64.exe` | **Yes, FOSS** | **None by design**: OBS ships with no hotkeys assigned | **obs-websocket v5** (built in since OBS 28) | Tools > WebSocket Server Settings: enable it, default port 4455, set a password |
| CapCut desktop | `CapCut.exe` | Freemium | Good: 17 actions (official CapCut tutorial page) | None (no public API) | n/a |

## 2. What is the same and what differs

**Consistent:**
- Space plays/pauses.
- J/K/L shuttle (Resolve, VEGAS, Kdenlive, Shotcut, CapCut; not confirmed for Premiere in the list read).
- I/O mark in/out (Resolve, Premiere, VEGAS, Kdenlive, Shotcut).
- M adds a marker (Resolve, Premiere, VEGAS, Shotcut; Kdenlive uses G for guides).
- Ctrl+Z undo, Ctrl+S save.
- Home goes to the start (Ctrl+Home in VEGAS and Kdenlive).

**Differs:**
- Split at playhead: Ctrl+B (Resolve, CapCut), Ctrl+K (Premiere "Add Edit"), S (VEGAS, Shotcut), Shift+R (Kdenlive).
- Ripple delete: Shift+Backspace (Resolve, unverified), Shift+Delete (Premiere; Kdenlive "Extract"), X (Shotcut), Ctrl+Shift+D (CapCut). VEGAS uses ripple mode (Ctrl+L) plus Delete.
- Snapping: N (Resolve, CapCut), S (Premiere), F8 (VEGAS), Ctrl+P (Shotcut).
- Export: Ctrl+M (Premiere; in VEGAS Ctrl+M is "render to new track"), Ctrl+E (Shotcut, CapCut), Ctrl+Enter (Kdenlive). Resolve has no default key read (Deliver page).
- Redo: Ctrl+Shift+Z (Resolve, VEGAS, Kdenlive, CapCut) vs Ctrl+Y (Shotcut).

## 3. Plan for the harness

- **Keys** for transport, marks, split, zoom, snapping and markers, the same as the DAW maps. Confirm: ripple delete, delete, new project, export/render.
- **OBS**: never use keystrokes; OBS has none by default. Add a small obs-websocket v5 client: JSON over WebSocket, auth with the user's password. The relevant requests are StartRecord/StopRecord, StartStream/StopStream and SetCurrentProgramScene (request names from the obs-websocket protocol; unverified here). Start/stop recording or streaming always needs the user's yes. Streaming is public.
- **Resolve**: on Studio with external scripting set to Local, use the Python API for timeline, markers and render queue. On Free, keys plus screen reading only.
- **Screen reading** for: the current page (Resolve Edit vs Cut vs Deliver changes what keys do), which panel has focus (Premiere and Shotcut keys are panel-specific), export dialogs and overwrite prompts, and clip selection before deletes.
- The harness gaps from the DAW notes apply here too: there is no literal plus key, so Premiere and CapCut zoom-in are left out.

## 4. Sources

- DaVinci Resolve 15 Keyboard Shortcuts (PDF): https://documents.blackmagicdesign.com/UserManuals/DaVinci-Resolve-15-Keyboard-Shortcuts.pdf
- Resolve scripting, free vs Studio: https://forum.blackmagicdesign.com/viewtopic.php?p=429728 ; https://www.pugetsystems.com/?p=49790 ; https://resolvedevdoc.readthedocs.io/en/latest/API_intro.html
- Premiere Pro shortcuts (third-party; Adobe helpx returned 403): https://www.evercast.us/blog/premiere-pro-shortcuts ; Adobe reference (not readable by tool): https://helpx.adobe.com/premiere-pro/using/default-keyboard-shortcuts.html
- VEGAS Pro 2026 keyboard shortcuts: https://cdn.borisfx.com/borisfx/Documentation/vegas/2026/en/content/topics/13-appendix/shortcutkeys.htm
- Kdenlive keyboard shortcuts: https://docs.kdenlive.org/en/user_interface/shortcuts.html
- Shotcut keyboard shortcuts: https://www.shotcut.org/howtos/keyboard-shortcuts/
- OBS hotkeys unassigned by default (forum): https://obsproject.com/forum/threads/can-i-stop-spacebar-from-acting-as-a-hotkey.66796/ ; obs-websocket bundled since 28: https://obsproject.com/blog/obs-studio-and-obs-websocket-join-forces ; https://github.com/obsproject/obs-websocket
- CapCut desktop tutorial: https://www.capcut.com/resource/capcut-desktop-tutorial

Not re-fetched here (check before relying on them): Premiere UXP/ExtendScript docs, VEGAS scripting docs, the MLT/melt docs, and the obs-websocket request names.
