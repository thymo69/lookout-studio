# DAW control for Lookout Studio

Research notes for letting the agent drive a DAW on Windows. Key maps are in `daws/*.json`. They use the same format as `games/*.json` (see `src/games.rs`). Video editors are covered in `research/video-control.md` and `video/*.json`.

Only shortcuts found in a source went into the maps. Where the only source was third-party, the map's `source` field says **UNVERIFIED**. Default keys change between versions and users rebind them, so every map tells the user to check and edit it.

## 1. Comparison

| DAW | exe (unverified unless noted) | Free? | Keystroke coverage (source) | Best deeper control path | Setup needed |
|---|---|---|---|---|---|
| Ableton Live 12 | `Ableton Live 12 <Edition>.exe` | No (Lite bundled with hardware, trial) | High: 42 actions (official manual) | MIDI Remote Script (Python) or a control-surface slot fed by our MIDI port; Max for Live / Live Object Model in Suite | Copy a script folder into the User Library `Remote Scripts`, then pick it as a Control Surface in Settings > Link, Tempo & MIDI. Or MIDI-map (Ctrl+M) controls to our port |
| FL Studio 2024/2025 | `FL64.exe` | No (trial saves are locked) | Good: 28 actions (official manual) | MIDI scripting (official Python API, `device_*.py`) | Put the script in the user data `Settings\Hardware\<name>` folder, then pick it as the port's Controller type in MIDI settings |
| REAPER 7 | `reaper.exe` | Paid licence, uncrippled 60-day evaluation | Good: 34 actions (official Quick Start) | OSC or the built-in web remote (any action by ID); ReaScript (Lua/EEL2/Python) | Preferences > Control/OSC/web: add OSC (pick a port) or Web browser interface. No install |
| Bitwig Studio 5 | `Bitwig Studio.exe` | No (8-Track/trial) | Low: 12 actions, **UNVERIFIED** (third-party, v3.3) | Controller API extension (Java/JavaScript, official) | Drop a `.bwextension` or script in the Extensions/Controller Scripts folder, then add it in Dashboard > Settings > Controllers |
| Cubase 13/14 | `Cubase14.exe` | No (trial) | High: 38 actions (official help); record, cycle and project start are numpad-only | MIDI Remote API (JavaScript, Cubase 12+), Mackie Control, Generic Remote | Studio > Studio Setup: add Mackie Control or load a MIDI Remote script bound to our port |
| Studio One 6/7 | `Studio One.exe` | Paid; a free Prime tier existed earlier (unverified for 7) | Medium: 20 actions, **UNVERIFIED** (third-party) | Mackie Control / HUI or MIDI-learned keyboard shortcuts via External Devices | Options > External Devices > Add: Mackie Control, with our port as receive and send |
| Pro Tools | `ProTools.exe` | Pro Tools Intro is free (limited) | High: 32 actions (official 2025.10 guide) | Pro Tools Scripting SDK (PTSL, free, works on every tier incl. Intro), or HUI | Free Avid developer sign-up for the SDK. For HUI: Setup > Peripherals > MIDI Controllers, type HUI |
| Reason 13 | `Reason.exe` | No (trial) | Good: 25 actions (official manual) | Remote control-surface protocol (Lua codecs) | Preferences > Control Surfaces: add a surface (Mackie Control, or a custom Remote codec) on our port |
| LMMS | `lmms.exe` | **Yes, FOSS (GPL)** | Low: 17 actions (official docs). Most are global windows and file actions | Per-control MIDI "Connect to controller" | Right-click a knob > Connect to controller, then pick our port. No scripting/OSC API (unverified). Being open source, we could add one |

Deeper-control notes, one line each:

- **Mackie Control (MCU) / HUI**: a de facto protocol over plain MIDI notes and CCs. Almost every DAW above accepts it (LMMS does not, unverified). It covers transport, bank/track select, arm/mute/solo, faders and jog. The DAW usually wants a port pair (in and out). Note numbers are from the MCU spec as commonly documented (play 94, stop 93, record 95, rewind 91, ffwd 92): **unverified**, so check them before coding.
- **Ableton Remote Scripts**: Python 3 modules loaded by Live. Undocumented and unofficial, though widely used. Max for Live exposes the documented Live Object Model (Suite, or Standard plus the add-on). Third-party AbletonOSC adds an OSC API through a Remote Script (unverified).
- **FL Studio MIDI scripting**: an official Python API (transport, mixer, channels, patterns, ui modules). It runs inside FL when the chosen MIDI input sends events, so our virtual port can drive it.
- **REAPER**: OSC (configurable `.ReaperOSC` patterns, two-way), the web interface (HTTP; `/_/<command ID>` runs any action), ReaScript (EEL2, Lua 5.4, Python if installed), plus MCU/HUI. This is the most open DAW for an agent.
- **Bitwig Controller API**: official, Java (`.bwextension`) or legacy JavaScript. Full transport, track, device and clip access. The third-party DrivenByMoss extension adds OSC (unverified).
- **Cubase MIDI Remote API**: official JavaScript scripting of controllers (Cubase 12+), plus Mackie Control and Generic Remote.
- **Studio One**: no public scripting API found (unverified). Use Mackie Control, or map MIDI notes to its keyboard-shortcut commands in External Devices.
- **Pro Tools Scripting SDK (PTSL)**: free, language-independent, an external inter-process API that works on every tier including Intro. A community Python client (py-ptsl) exists. The gRPC transport is unverified. This is the only "real API" among the commercial big three.
- **Reason Remote**: Reason's control-surface layer (Lua codec + map files). It also supports standard surfaces.
- **LMMS**: MIDI-learn per control. No OSC or scripting API found (unverified).

## 2. What is the same across DAWs, and what differs

**Consistent** (safe to build in as generic actions):
- Play/stop on **Space**: all 9 DAWs.
- Undo **Ctrl+Z**, Save **Ctrl+S**: all where listed.
- New project **Ctrl+N**: Ableton, REAPER, Cubase, Studio One, Pro Tools, Reason, LMMS. **Not FL** (Ctrl+N = save new version).
- Save As **Ctrl+Shift+S**: Ableton, FL, Cubase, LMMS. REAPER and Pro Tools differ.
- Duplicate **Ctrl+D**: Ableton, Cubase, Pro Tools, Reason, Bitwig (notes). FL uses Ctrl+B, Studio One uses D.
- Delete **Delete**: everywhere. It always needs a yes.

**Differs** (must come from the per-DAW map):
- Redo: Ctrl+Y (Ableton, Studio One, Reason, LMMS) vs Ctrl+Shift+Z (Cubase, Pro Tools). FL lists no separate redo.
- Record: F9 (Ableton), R (FL), Ctrl+R (REAPER), Num * (Cubase, Studio One), Ctrl+Space or F12 (Pro Tools), Ctrl+Enter (Reason).
- Metronome: O (Ableton), Ctrl+M (FL), C (Cubase, Studio One, Reason). REAPER and Pro Tools have no plain default key.
- Loop: Ctrl+L (Ableton), R (REAPER), Num / (Cubase), / (Studio One), L (Reason), Ctrl+Shift+L (Pro Tools). In FL, L is pattern/song mode, not loop.
- Split at cursor: Ctrl+E (Ableton, Bitwig, Pro Tools "Separate"), S (REAPER), Alt+X (Cubase, Studio One, Reason).
- Quantize: Ctrl+U (Ableton), Q (Cubase, Studio One, Bitwig), Ctrl+K (Reason), Ctrl+Q in the piano roll (FL), Alt+0 / Ctrl+Alt+0 (Pro Tools).
- Mixer: Ctrl+Alt+M (Ableton), F9 (FL), Ctrl+M (REAPER), F3 (Cubase, Studio One), F5 (Reason), Ctrl+= window toggle (Pro Tools), M (Bitwig).
- Export: Ctrl+Shift+R (Ableton), Ctrl+R (FL), Ctrl+Alt+R (REAPER), Ctrl+Alt+B (Pro Tools), Ctrl+Shift+M (Studio One), Ctrl+E (LMMS). Cubase and Reason have no default key.
- Mute/solo/arm of the selected track: only Ableton (0 / S / C), Cubase (M / S / R), Studio One (M / S) and Pro Tools (Shift+M / Shift+S / Shift+R) have them. In Ableton, S solos the track; in REAPER, S splits. This is why a generic "solo" key is dangerous.
- Tap tempo: only Cubase (Shift+Space) has a default key.

## 3. Recommended plan for the harness

**A. Keys (game-map style), for focused-window, stateless, undoable actions.**
- Use for transport (play/stop, return to start), view switching (mixer, browser, editor), undo/redo, save, split, duplicate, quantize, zoom.
- Load `daws/*.json` like `games/*.json`. Add them to `BUILT_IN`, or ship them in a `daws` folder beside the exe. That needs a `src` change, which this task did not make.
- `confirm` holds delete, new project/song, close, render/export, remove track, cut/delete time, discard take.
- Harness gaps found while writing the maps (for whoever edits `src/act.rs`):
  1. There are no **numpad** key names. Cubase and Studio One record (Num \*), Cubase cycle (Num /) and project start (Num .) can't be sent.
  2. A literal **plus** key can't be written, because `+` is the separator. Ableton and CapCut zoom in (Ctrl and plus) is left out. Add a name such as `plus`.
  3. There is no `insert` key (Reason uses it for Create Instrument).
  4. `Game::parse` strips the LEAD words "start", "go", "to" and "turn". An action literally named "start" or "go to start" can never match. The maps use "return to start" instead.
  5. Title matching is substring-based, so a browser tab titled "Cubase shortcuts" would match the Cubase map. Prefer an exe match and use the title only as a fallback. The Reason and OBS maps have empty `title` lists for this reason.

**B. MIDI through the project's existing virtual MIDI port (`midi_out` / `alert_midi` in config), for state that must not depend on focus.**
- Arm/mute/solo, transport and tempo should go as MIDI when the DAW is set up for it. This works even when the DAW is not the focused window, and it doesn't fight the user's typing.
- Phase 1 (no DAW scripting): ship a "Lookout" MIDI map: fixed notes or CCs on one channel for play, stop, record, loop, metronome, undo, and next/previous track. Users MIDI-learn it once in any DAW (Ableton Ctrl+M map mode, FL "Link to controller", REAPER action-list MIDI shortcuts, Cubase Generic Remote / MIDI Remote, Studio One External Devices, Bitwig and Reason MIDI learn, LMMS per-knob).
- Phase 2: speak **Mackie Control** on a port pair. One protocol then works in Ableton, FL, REAPER, Bitwig, Cubase, Studio One, Pro Tools (HUI) and Reason without MIDI-learn, and it gives feedback (the DAW sends back track names and button LEDs). That fixes the "is the metronome on?" problem.
- Phase 3 (per-DAW): use the deep APIs where they exist: REAPER OSC or web remote (no install, any action ID), FL Python script, Bitwig extension, Cubase MIDI Remote script, Pro Tools PTSL.
- Windows has no built-in virtual MIDI loopback. The user needs a loopback driver (for example loopMIDI) for the DAW to see our port. Ship that as a documented setup step.

**C. Screen reading, for what neither keys nor MIDI can tell us or safely do.**
- Read toggle state (is loop, metronome or record armed?) when no MCU feedback is available.
- Read which track or clip is selected before "mute this" or "delete that".
- Read dialogs: export settings, "overwrite file?", "save changes?". Never auto-accept an overwrite.
- Read plugin windows and parameter values, and the clip/arrangement layout for "move the chorus".
- Read the tempo and position displays when OSC/MCU feedback is absent.

## 4. Sources

- Ableton Live 12 manual, Live Keyboard Shortcuts: https://www.ableton.com/en/live-manual/12/live-keyboard-shortcuts/
- FL Studio manual, Keyboard Shortcuts: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/basics_shortcuts.htm
- REAPER Quick Start Guide (PDF): https://www.reaper.fm/guides/REAPER%20Quick%20Start.pdf
- REAPER ReaScript: https://www.reaper.fm/sdk/reascript/reascript.php
- REAPER OSC / accessibility keymap list (OSARA keymap, not stock; used only for comparison): https://reaperaccessibility.com/wiki/Reaper_shortcut_key_list_by_headings
- Bitwig user guide, User Interfacing / Transport: https://www.bitwig.com/userguide/latest/user_interfacing , https://www.bitwig.com/userguide/latest/the_window_menus_transport_area
- Bitwig shortcuts (third-party, v3.3): https://www.muted.io/bitwig-keyboard-shortcuts/ ; https://create.routenote.com/blog/50-keyboard-shortcuts-for-faster-workflow-in-bitwig-studio/
- Cubase Pro 14 key commands (Transport, Edit, File, Devices, Zoom, Quantize, Project, Media categories): https://www.steinberg.help/r/cubase-pro/14.0/en/cubase_nuendo/topics/key_commands/key_commands_transport_category_c.html (sibling pages `key_commands_<category>_category_c.html`)
- Studio One shortcuts (third-party): https://www.audeobox.com/learn/studio-one/studio-one-keyboard-shortcuts-cheat-sheet/ ; https://www.production-expert.com/studio-pro-keyboard-shortcuts
- Pro Tools Shortcuts Guide 2025.10 (PDF): https://resources.avid.com/SupportFiles/PT/Pro_Tools_Shortcuts_2025.10.pdf
- Pro Tools Scripting SDK: https://developer.avid.com/scripting ; https://www.avid.com/press-room/2023/02/avid-delivers-new-era-of-openness-with-scripting-software-development-kit-for-pro-tools ; https://pypi.org/project/py-ptsl
- Reason 13 Key Commands: https://docs.reasonstudios.com/reason13/key-commands
- LMMS Key Mappings: https://docs.lmms.io/user-manual/resources/key-mappings

These were not re-fetched in this pass (from general knowledge, check before relying on them): FL Studio MIDI scripting API docs (image-line.com, "MIDI Scripting"), Cubase MIDI Remote API docs (steinberg.help, "MIDI Remote API"), Bitwig Controller API (shipped in the Bitwig installation / Dashboard > Help), Ableton Remote Scripts, AbletonOSC, DrivenByMoss, and the MCU note numbers.
