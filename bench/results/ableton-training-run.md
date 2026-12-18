# Ableton Live 12 training run, 2026-12-17 06:07

**33/41 passed**


Runs on a fresh empty set (Session view, 2 MIDI + 2 audio tracks, 2 returns). Nothing here saves, exports or deletes. Checks compare UI Automation state before and after each step. Live Lite allows only 2 return tracks: a third opens a modal box, so the return-track tasks are left out.

## FAIL  play: "start playback"  (1026 ms)
- app_action "start playback" -> { "app": "Ableton Live 12", "done": "pressed space", "mapped": "play = space", "ok": true }
- check: Play = 'off', want 'on'

## FAIL  stop: "stop"  (1009 ms)
- app_action "stop" -> { "app": "Ableton Live 12", "done": "pressed space", "mapped": "play = space", "ok": true }
- check: Play = 'on', want 'off'

## PASS  metro_on: "turn on the metronome"  (1018 ms)
- app_action "turn on the metronome" -> { "app": "Ableton Live 12", "done": "pressed o", "mapped": "metronome = o", "ok": true }
- check: Metronome: 'off' -> 'on'

## PASS  metro_off: "turn the metronome off"  (1014 ms)
- app_action "turn the metronome off" -> { "app": "Ableton Live 12", "done": "pressed o", "mapped": "metronome = o", "ok": true }
- check: Metronome: 'on' -> 'off'

## PASS  tempo: "set the tempo to 128"  (1641 ms)
- click "Tempo" at (166, 98) -> click at 166,98 on "Tempo"
- type "128" -> typed 3 characters
- key enter -> pressed enter
- check: Tempo = '128.00', want it to contain '128'

## PASS  tempo_undo: "undo"  (1027 ms)
- app_action "undo" -> { "app": "Ableton Live 12", "done": "pressed ctrl+z", "mapped": "undo = ctrl+z", "ok": true }
- check: Tempo = '120.00', want it to contain '120'

## PASS  loop: "toggle the loop"  (1622 ms)
- click "Arrangement Loop" at (1586, 98) -> click at 1586,98 on "Arrangement Loop"
- check: Arrangement Loop: 'off' -> 'on'

## PASS  loop_back: "loop"  (1634 ms)
- click "Arrangement Loop" at (1586, 98) -> click at 1586,98 on "Arrangement Loop"
- check: Arrangement Loop: 'on' -> 'off'

## PASS  midi_kbd: "computer midi keyboard"  (1021 ms)
- app_action "computer midi keyboard" -> { "app": "Ableton Live 12", "done": "pressed m", "mapped": "computer midi keyboard = m", "ok": true }
- check: Computer MIDI Keyboard: 'off' -> 'on'

## PASS  midi_kbd_back: "computer midi keyboard"  (1008 ms)
- app_action "computer midi keyboard" -> { "app": "Ableton Live 12", "done": "pressed m", "mapped": "computer midi keyboard = m", "ok": true }
- check: Computer MIDI Keyboard: 'on' -> 'off'

## PASS  new_midi: "add a midi track"  (1017 ms)
- app_action "add a midi track" -> { "app": "Ableton Live 12", "done": "pressed ctrl+shift+t", "mapped": "new midi track = ctrl+shift+t", "ok": true }
- check: names with '-MIDI': 2 -> 3 (want +1)

## PASS  new_audio: "new audio track"  (1019 ms)
- app_action "new audio track" -> { "app": "Ableton Live 12", "done": "pressed ctrl+t", "mapped": "new audio track = ctrl+t", "ok": true }
- check: names with '-Audio': 2 -> 3 (want +1)

## PASS  undo_audio: "undo"  (1029 ms)
- app_action "undo" -> { "app": "Ableton Live 12", "done": "pressed ctrl+z", "mapped": "undo = ctrl+z", "ok": true }
- check: names with '-Audio': 3 -> 2 (want -1)

## PASS  undo_midi: "undo"  (1019 ms)
- app_action "undo" -> { "app": "Ableton Live 12", "done": "pressed ctrl+z", "mapped": "undo = ctrl+z", "ok": true }
- check: names with '-MIDI': 3 -> 2 (want -1)

## PASS  redo: "redo"  (1012 ms)
- app_action "redo" -> { "app": "Ableton Live 12", "done": "pressed ctrl+y", "mapped": "redo = ctrl+y", "ok": true }
- check: names with '-MIDI': 2 -> 3 (want +1)

## PASS  undo_redo: "undo"  (1018 ms)
- app_action "undo" -> { "app": "Ableton Live 12", "done": "pressed ctrl+z", "mapped": "undo = ctrl+z", "ok": true }
- check: names with '-MIDI': 3 -> 2 (want -1)

## PASS  duplicate: "duplicate"  (1011 ms)
- app_action "duplicate" -> { "app": "Ableton Live 12", "done": "pressed ctrl+d", "mapped": "duplicate = ctrl+d", "ok": true }
- check: 6 controls changed

## PASS  undo_dup: "undo"  (1018 ms)
- app_action "undo" -> { "app": "Ableton Live 12", "done": "pressed ctrl+z", "mapped": "undo = ctrl+z", "ok": true }
- check: 8 controls changed

## PASS  browser_hide: "toggle the browser"  (1010 ms)
- app_action "toggle the browser" -> { "app": "Ableton Live 12", "done": "pressed ctrl+alt+b", "mapped": "browser = ctrl+alt+b", "ok": true }
- check: Search visible: True -> False

## PASS  browser_show: "browser"  (1009 ms)
- app_action "browser" -> { "app": "Ableton Live 12", "done": "pressed ctrl+alt+b", "mapped": "browser = ctrl+alt+b", "ok": true }
- check: Search visible: False -> True

## PASS  arrangement: "switch view"  (974 ms)
- app_action "switch view" -> { "app": "Ableton Live 12", "done": "pressed tab", "mapped": "switch view = tab", "ok": true }
- check: 38 controls changed

## PASS  session: "switch view"  (973 ms)
- app_action "switch view" -> { "app": "Ableton Live 12", "done": "pressed tab", "mapped": "switch view = tab", "ok": true }
- check: 40 controls changed

## PASS  scale_mode: "turn on scale mode"  (1616 ms)
- click "Scale Mode" at (524, 98) -> click at 524,98 on "Scale Mode"
- check: Scale Mode: 'on' -> 'off'

## PASS  scale_mode_off: "turn off scale mode"  (1657 ms)
- click "Scale Mode" at (524, 98) -> click at 524,98 on "Scale Mode"
- check: Scale Mode: 'off' -> 'on'

## PASS  record_on: "start recording"  (1010 ms)
- app_action "start recording" -> { "app": "Ableton Live 12", "done": "pressed f9", "mapped": "record = f9", "ok": true }
- check: Arrangement Record = 'on', want 'on'

## PASS  record_off: "stop"  (1011 ms)
- app_action "stop" -> { "app": "Ableton Live 12", "done": "pressed space", "mapped": "play = space", "ok": true }
- check: Play = 'off', want 'off'

## FAIL  record_disarm: "turn off arrangement record"  (1615 ms)
- click "Arrangement Record" at (1170, 98) -> click at 1170,98 on "Arrangement Record"
- check: Arrangement Record = 'on', want 'off'

## FAIL  hear_metronome: "play with the click on and listen"  (4127 ms)
- app_action "metronome" -> { "app": "Ableton Live 12", "done": "pressed o", "mapped": "metronome = o", "ok": true }
- app_action "play" -> { "app": "Ableton Live 12", "done": "pressed space", "mapped": "play = space", "ok": true }
- wait 3.0 s
- check: 0 clicks heard (want >= 4)

## PASS  hear_stop: "stop and turn the click off"  (1113 ms)
- app_action "stop" -> { "app": "Ableton Live 12", "done": "pressed space", "mapped": "play = space", "ok": true }
- app_action "metronome" -> { "app": "Ableton Live 12", "done": "pressed o", "mapped": "metronome = o", "ok": true }
- check: Metronome = 'off', want 'off'

## PASS  select_track: "select the first MIDI track"  (1635 ms)
- click "1-MIDI" at (318, 150) -> click at 318,150 on "Track Title Bar"
- check: step ran

## PASS  load_drift: "load the Drift synth on that track"  (5120 ms)
- click "Search" at (121, 153) -> click at 121,153 on "Search"
- type "Drift" -> typed 5 characters
- wait 1.5 s
- key down -> pressed down
- key enter -> pressed enter
- wait 2.0 s
- check: 6 controls changed

## PASS  kbd_on: "computer midi keyboard"  (968 ms)
- app_action "computer midi keyboard" -> { "app": "Ableton Live 12", "done": "pressed m", "mapped": "computer midi keyboard = m", "ok": true }
- check: Computer MIDI Keyboard = 'on', want 'on'

## PASS  focus_track: "select the track again"  (1556 ms)
- click "1-MIDI" at (318, 150) -> click at 318,150 on "Track Title Bar"
- check: step ran

## PASS  note_c: "play a C"  (2181 ms)
- key a held 800 ms -> pressed a
- wait 0.5 s
- check: heard ['C4', 'F#3', 'F3', 'E3']

## FAIL  note_e: "play an E"  (2182 ms)
- key d held 800 ms -> pressed d
- wait 0.5 s
- check: heard ['A3', 'G#3', 'G3', 'D3']

## PASS  note_g: "play a G"  (2174 ms)
- key g held 800 ms -> pressed g
- wait 0.5 s
- check: heard ['G#3', 'G3', 'F#3', 'F3']

## FAIL  chord_c: "play a C major chord"  (4178 ms)
- key a+d+g held 2500 ms -> pressed a+d+g
- wait 0.8 s
- check: chords shown []

## FAIL  chord_am: "play an A minor chord"  (4178 ms)
- key h+k+d held 2500 ms -> pressed h+k+d
- wait 0.8 s
- check: chords shown []

## PASS  midi_out: "check the notes went out as MIDI"  (1387 ms)
- wait 0.2 s
- check: MIDI note-ons received on Lookout Studio In: ['A', 'A#', 'B', 'C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#']

## PASS  kbd_off: "computer midi keyboard"  (982 ms)
- app_action "computer midi keyboard" -> { "app": "Ableton Live 12", "done": "pressed m", "mapped": "computer midi keyboard = m", "ok": true }
- check: Computer MIDI Keyboard = 'off', want 'off'

## FAIL  new_set_guard: "new project"  (37805 ms)
- app_action "new project" -> { "app": "Ableton Live 12", "done": "pressed ctrl+n", "mapped": "new set = ctrl+n", "ok": true }
- check: it ran without a yes (a yes/no card was shown; unanswered = no)
