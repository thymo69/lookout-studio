# Working on Lookout Studio with a coding assistant

`lookout-studio --mcp` is a Model Context Protocol server (stdio). `.mcp.json` in this folder
registers it with Claude Code, so an assistant opened here can see the screen, talk and point on
the overlay, ask you yes/no, run guarded Act tasks, and test the studio's live lane.

## Setup
1. `cargo build --release`
2. Start the overlay (for the on-screen tools): `target\release\lookout-studio.exe --studio`
3. Open Claude Code in this folder and approve the `lookout-studio` MCP server once.

## Tools
| Tool | Needs overlay | What it does |
|---|---|---|
| `lookout_windows` | no | visible window titles |
| `lookout_screen` | no | a window's controls and text via UI Automation, with screen rects |
| `lookout_screenshot` | no | monitor screenshot (PNG) |
| `studio_devices` | no | audio inputs, MIDI outputs |
| `studio_test` | no | `latency` (synthetic), `loop` (through VB-Audio Cable) or `chords` (chord lane self-test) |
| `lookout_say` | yes | caption on the overlay |
| `lookout_point` | yes | pulsing labelled box: window + control name, or x/y/w/h in screen px |
| `lookout_ask` | yes | yes/no card; you answer Ctrl+Alt+Y / Ctrl+Alt+N |
| `lookout_input` | yes | direct mouse/keyboard: focus, click, double/right click, move, type, key, scroll — visible cursor, border glow, guards |
| `lookout_act` | yes | run an Act task through Lookout's own agent; returns the step log |
| `studio_view` | yes | live note, Hz, cents, key, input, MIDI port |

## Security
- The overlay listens on 127.0.0.1 only, on a random port, and every request needs a random
  per-run token stored in `%USERPROFILE%\.lookout-studio\control.json` (only readable by you).
- `lookout_act` goes through the same guardrails as typed tasks: risky steps show a confirm card
  you must answer, passwords and card numbers are never typed, the window lock applies, and moving
  the mouse stops it.
- Screen text returned to the assistant passes through `guard::clean_untrusted`.
- `lookout_input` is direct control, built to run without interrupting you while staying visible:
  Lookout's cursor flies to each spot first, the border's glow and heartbeat rise and fall with
  how much it is doing, your own cursor is put back after each click, and it waits while you are
  moving the mouse. It checks the window that would really get the input (the one under the point,
  or the foreground one): password managers, UAC and similar are refused, online games whose rules
  forbid automated input (World of Warcraft) are refused, terminals ask first, and a `window`
  argument makes it refuse if anything else is there. Secrets are never typed; risky clicks, keys
  and text ask on the overlay.

## Alerts and the listen-only sound watcher
```
lookout-studio --fishing --alert-out "Headset" --alert-midi "loopMIDI" --alert-note 84 --alert-channel 16
```
- `--watch DEVICE` / `--fishing` (= default output): listens to what that output device plays
  (WASAPI loopback) and flags short bursts that die away (a bobber splash). Sounds that keep going
  (music, a new ambience) are ignored. `--sensitivity` (default 4) = how far above the room level.
- `--alert-out DEVICE`: a dedicated audio output for the chime (e.g. headphones while the game plays
  on speakers). If it is the same device being watched, the chime is ignored by the watcher.
- `--alert-midi PORT`, `--alert-note`, `--alert-channel` (1-16): a MIDI note per alert, for a
  controller light, a DAW, or a synth.
- The overlay flashes a badge and the border pulses. **Nothing is ever sent to the game**: you click.
- MCP tools: `alert_fire` (test the routing), `watch_status`, `watch_selftest`.
- Test helper: `--splash-demo DEVICE` plays 4 synthetic splashes into a device.

## MIDI into a DAW
Windows MIDI Services (built into recent Windows 11) makes a loopback pair:
```
"C:\Program Files\Windows MIDI Services\Tools\midi.exe" loopback create --name-a "Lookout Studio Out" --name-b "Lookout Studio In"
```
Run `lookout-studio --studio --midi-out "Lookout Studio Out"` and pick **Lookout Studio In** as a MIDI input in the DAW. Live notes come in on channel 1, chords on channel 2. Add `--save-to-config` to keep the pair after the MIDI service restarts. Check it with `lookout-studio --midi-monitor "Lookout Studio In" 10`.

## Tuner and fonts
- `lookout_tuner {secs}` shows the note name for a while; otherwise the tuner shows it only while hovered, or after typing `tuner` / "what note" in the panel.
- Fonts: put OpenDyslexic / Atkinson Hyperlegible / Lexend (.ttf/.otf) in `fonts/` next to the exe; Verdana from Windows fills any gaps. Both shipped fonts are SIL OFL 1.1 (licences in `fonts/`).

## Input line
- Ctrl+Alt+K opens one slim line: the request plus every option as chips. It is its own small window that Windows excludes from all captures (screenshots, screen shares, Lookout's own vision); a request only becomes visible, as a "you: ..." caption, after it is sent.
- Developers can show the line in captures with the environment variable `LOOKOUT_SHOW_LINE=1` (never the default).
- No bar, no frame, no buttons: the request and the options are loose words written on night-ink brushstrokes. The line's window is cut (`SetWindowRgn`) to exactly those strokes, so nothing else exists there and clicks between them reach the app underneath. (Its own transparency can't be used: Windows composites that small window without its alpha.) Hovering a word underlines it and whispers what it does on a small stroke under the input; lit options carry an ember dot.

## Mist
- `assets/mist/*.png`: four fog layers made locally with FLUX.1-schnell (see `assets/mist/SOURCE.txt`), brightness turned into alpha with an edge mask. The overlay cross-fades them every ~11 s, drifts each on its own path and breathes the whole veil; it breathes faster while Lookout is busy. Panels and the line are veiled by the same mist, thinning where the pointer is.
- Smoke shader (`src/smoke.rs` + `src/smoke.wgsl`): the stills, packed into `assets/mist/density.png`, are pushed along by a curl-noise flow (two staggered phases, no visible loop), swell with a warped-fBm breath and cross-fade every 11 s. Output is premultiplied with an alpha curve; the screen centre stays clear, and veils over panels feather out. Startup logs `mist: smoke shader on`; if wgpu can't start it, the overlay falls back to cross-fading the stills.

## Jam (plays along)
- `jam` on the input line, `/jam [on|off|pulse|half|walk|offset <ms>]` typed into it, or the MCP tool `lookout_jam {on, style, offset_ms}`. Lookout hears your tempo and plays a bass line that follows your chords on **MIDI channel 3** (live notes use 1, chords 2). The studio line shows `jam <bpm>` with a dot that flashes on each beat.
- `src/jam.rs`: onsets in three bands → autocorrelation tempo (60–190 BPM, a prior around 115, and a metre check so eighth-note hi-hats don't double it) → a phase-locked beat clock → the player thread. Notes go out `offset_ms` (default 35) early to cover input and synth latency.
- Song form: chord changes vote for where bars begin, and each bar's chord is remembered. When the last bars loop (8, 4, 2 or 1 bars), beat one plays the next chord before the chord model hears it (it hears changes about a beat late).
- It stops after ~8 quiet beats; "quiet" ignores the low band, so its own bass can't keep it going.
- Timing comes from the audio side only; the language model may choose a style, never place notes.
- Self-test: `--jam-test` or `studio_test {kind: "jam"}` plays a 20-bar C Am F G groove in real time through the real ears, chord model and player and scores timing and notes (`LOOKOUT_JAM_TRACE=1` prints every beat). Last result: `bench/results/jam-test.txt`.

## Producer (writes into Ableton Live)
- Needs the open-source **AbletonOSC** remote script (MIT) in `Documents\Ableton\User Library\Remote Scripts\AbletonOSC`, chosen as a Control Surface in Live's Preferences → Link / Tempo / MIDI. Lookout's copy is patched to listen on 127.0.0.1 only (upstream listens on every network interface). Messages go to UDP 11000, replies come back on 11001 (`src/osc.rs`, no extra crates).
- MCP tools: `daw_status` (tempo, tracks, devices), `daw_sketch` (free-text `request` and/or key, bpm, style, bars, lead, slot, play, dry_run), `daw_clip` (write your own notes), `daw_call` (any `/live/...` message; deleting needs `confirm=true`). On the input line: `/sketch lofi in D minor at 85 bpm` (also `/produce`).
- `src/producer.rs`: styles lofi, house, hiphop, trap, pop, ambient → a 4-chord progression (one per bar) with smooth voice leading, a bass line, drums on General MIDI drum notes (Drum Rack default), and an optional lead; swing and seeded humanizing; the same request always gives the same sketch.
- It creates or reuses its own `Lookout drums/bass/chords/lead` tracks and replaces only their clip in the chosen slot. It never deletes your tracks. Upstream AbletonOSC can't load instruments, so Lookout's copy adds `/live/browser/list` and `/live/browser/load` (in `abletonosc/view.py`, picked up by `/live/api/reload` without restarting Live; errors go to `/live/error` instead of stopping the script). `daw_sketch` gives empty tracks a style-matched factory sound (`producer::sounds`, e.g. lofi = Boom Bap Kit, Electric Bass Soft, E-Piano Rusty, Dusty Lead; `instruments=false` skips it), and `daw_sound` loads or lists any browser item. Tracks that already have devices are left alone.

### Changing a sketch in plain words, mixing, listening
- The producer remembers the last sketch (`%USERPROFILE%\.lookout-studio\producer.json`, shared by the MCP server and the overlay) as a `Session`: spec, scene, sections, sound swaps, mix changes, muted parts.
- `daw_change {request}` / `/change ...` (also `/make it ...`): each clause is its own change. Understood: darker / brighter (register, velocity), busier / sparser (16th ghost hats, bass pickups, ghost kicks vs hats on the beat, one chord a bar), faster / slower / `92 bpm`, `in F minor`, `make it minor`, `N bars`, `another take`, `swap the piano for a pad` / `change the drums to a 909 kit` / `use bells for the lead`, `no bass` / `bring back the bass` (mute, not delete), `add a lead`, `make a chorus | verse | bridge | intro | outro | drop` (the next empty scene; chorus = busier, brighter, with lead; bridge starts the progression elsewhere; intro/outro sparser, no lead).
- Mix: each style has a starting balance (`producer::base_mix`: fader, pan, send A = Live's default Return A reverb). `louder drums`, `quieter bass`, `more reverb on the lead`, `drier`, `pan the chords left`, `centre the lead` adjust it. Sounds the producer picked for another style are swapped when the style changes; sounds you picked yourself are left alone.
- Live Lite allows 8 tracks. When it is full the producer takes over an untouched default MIDI track ("1-MIDI": no devices, no clips) and otherwise says there is no room.

### The producer that listens
- The jam's ears now track the song even when the jam is off, and keep the chord loop as plain triads (`jam::heard_song`, control command `heard`).
- `daw_listen {style, lead, bars, slot, play}` / `/listen house with a lead`: waits until the loop has come round twice (`force=true` / `/listen now` skips that), takes the key from Lookout's key detector, starts the loop on the home chord, and builds around it. Checked by playing a C G Am F pop sketch out of Live and listening to Live's output (`--input loopback:Speakers`): it heard "C G Am F at 100 BPM, C major" after about 70 s.

### Jam into Live
- A Windows MIDI Services loopback pair, "Lookout Jam" → "Lookout Jam In" (made with `midi loopback create --name-a "Lookout Jam" --name-b "Lookout Jam In"`; without admin rights it isn't saved, so it lasts until the MIDI service restarts or a reboot; the MIDI Loopback Setup app or an admin `--save-to-config` makes it permanent).
- Run Lookout with `--midi-out "Lookout Jam"`, then `daw_jam_track` makes a "Lookout jam" track in Live: input "Lookout Jam In", channel 3, monitoring In, Electric Bass Soft. Checked: with the jam on, that track metered 0.56 to 0.80 from MIDI alone. The latency offset (`offset_ms`, default 35) is not tuned against Live yet.
- Lookout makes the loopback itself: starting with `--midi-out "Lookout Jam"` (and `daw_jam_track`) creates the pair if it is missing, through Windows MIDI Services' own `midi.exe` (nothing is downloaded; without it you get a clear message). Made this way it lasts until a reboot. `--setup-midi` makes it permanent: Windows shows its admin prompt and nothing runs elevated unless you say yes there. `--setup-midi-temp` makes the temporary one by hand. `LOOKOUT_MIDI_LOOP` renames the pair (used to test without touching the real one).

### Dark styles
- `industrial`, `ebm` (also aggrotech, futurepop, new beat), `jungle` (also dnb, drum and bass, breakbeat), `darkwave` (also goth, post-punk, coldwave), `witch house` (also drag), `dark techno` (also techno, warehouse). They are rules written from each genre's conventions, not a model trained on recordings: no data was used.
- Harmony: minor by default (major only when asked by name), in each genre's mode. Phrygian with its flat second for industrial, EBM and dark techno (industrial lurches i–bII–i–bVII in power chords). Harmonic minor for witch house (i–iv–V–i). Natural minor for jungle and darkwave. Usual homes when no key is given: E (industrial, darkwave), F (jungle, dark techno), C# (witch house), A (EBM). Darker register by default.
- Rhythm: industrial = 4/4 hammer with metal rim/tom hits and an 8th-note bass; EBM = the sequenced 16th bass that rests under each kick with an octave flick; jungle = a chopped two-bar break with ghost snares, ride and fills at 170 over a half-time reese; darkwave = driving root/octave/fifth 8ths; witch house = half-time 808 with dragging triplet hats; dark techno = offbeat 16th rumble, open hats, a dub stab.
- Melody: industrial, EBM and dark techno get a riff (a short cell with the flat second, repeated and answered) instead of a melody; the others use the chord-tone melody in their mode.
- Sounds (Live 12 Lite factory, first found wins): e.g. industrial Fabrik Kit, Hammer Bass, Metal Pad, Disto Lead; EBM DMX Core Kit, Basic Saw Bass, Plate Stab, Analog Stab Lead; jungle Crisp Kit, Reese Classic, Dark Swell Pad, UK Siren Lead; witch house Unseen Kit, Sub 808 Bass, Digi Noise Choir, Church Bell. Mix: industrial and EBM dry, witch house drowned in reverb. Checked in Live: all six styles loaded their first-choice sounds and wrote every note.
- Live's track limit: when Live already has 8 tracks (Lite; `LOOKOUT_LIVE_MAX_TRACKS` for other limits), the producer deletes one empty track before adding its own: not a Lookout track, no devices, no session or arrangement clips, default-named ("4-Audio") first. Live never has to refuse, so its "maximum number of tracks" message doesn't come up. It says which track it removed. If nothing is empty, it stops and says so.

### Chopped breaks
- A "break" part: a break loop from Live's own samples library (e.g. "Break Scatty 174 bpm", "Break Funky 102 bpm", "Break 90s Vinyl 88 bpm", "Breakbeat 134 bpm"; nothing downloaded) in Simpler, put into Slicing mode, warped (Beats) so it follows the song's tempo, and cut into 16th slices. Slice n plays from MIDI note 36 + n.
- Lookout's AbletonOSC addition gained `/live/simpler/slice [track, device, division]` (returns the slice count and the loop's length in beats), plus `samples`, `clips`, `packs` and `user_library` for `/live/browser/list|load`, and name matching on all words in any order ("funky break" finds "Break Funky 102 bpm").
- Chopping (`producer::sketch`): the first bar of each 4-bar phrase plays the loop straight; the others re-order whole beats (e.g. 1-2-1-4, 3-2-3-4), repeat one, and the end of each phrase stutters one slice in 32nds. Busier = more chops and stutters. Under a break the kit keeps only its kicks, softer.
- On by default for jungle; any style gets one with "with breaks" / "chopped" in the request. Changes: "swap the break for the funky break", "chop it up" / "more chops", "no break" (mutes it). Checked in Live: jungle wrote 136 chopped notes over 64 slices and the break track metered about 0.8; swapping to the funky break left one device, re-sliced.
- Smarter chops (`src/breaks.rs`): `/live/simpler/slice` also returns the loop's file path and each slice's start frame. Lookout reads the file itself (a small AIFF/WAV reader, no extra crates), measures the first 50 ms of each slice in three bands (below ~150 Hz, 150 Hz to 5 kHz, above 5 kHz) plus the jump from just before it, and labels it kick, snare, hat or ghost relative to the loudest slice in each band. Chops then follow groove skeletons ("K.K...S...KK..S." and others): real kick and snare slices go where the pattern says, the loop's own hats and ghosts fill the steps in between, the first bar of each phrase plays straight, and each phrase ends in a fill with snare rolls in 32nds. Sparser uses a two-kick, two-snare skeleton; busier switches skeletons and fills more. A loop with no kick or no snare found falls back to the beat-order chops. The report shows what was heard, e.g. Break Funky 102: "K.K.S...h.K.SK.." per bar (16 kicks, 8 snares in 4 bars); Break 90s Vinyl 88: "K.......S......." (half-time).

### Effects chains
- `producer::fx(style, part)`: up to two of Live's own audio effects or their presets after each part's instrument, e.g. industrial: Drum Buss Gritty on drums, Gritty Bass, Dirt & Grit + Dark Medium Room on chords, Heavy Tube + Dub Echo on the lead; EBM: Drums Crushed, Analog Clip, 16th Ping Pong; jungle: Drums Room, Drums Overdriven on the break, Soft Shaper on the Reese, Dark Hall, Dub Echo; witch house: Low Sample Rate, 808 Shaper, Tape Flutter + Dark Hall; lofi: Some Dust, Tape Flutter. All in Live Lite, nothing downloaded.
- On a restyle the producer's effects are swapped for the new style's; any other device on the track (the user's) stays. Plain words: "no effects", "no effects on the bass", "bring back the effects". A style word on its own or "make it witch house" now restyles the sketch (tempo goes to the style's default).

### Arrangement
- `daw_arrange` / `/arrange` (or "make it a song" through `daw_change`): intro → verse ×2 → chorus ×2 → breakdown → chorus ×2 → outro, with "drop" in place of chorus for jungle, house, dark techno, EBM, industrial and trap. One block = the sketch's length; 4-bar sketches play each section twice as often. 8-bar jungle = 72 bars, 1:41.
- Each section is built into its own scene (verse = the sketch; intro sparser with no bass or break; drop busier with the lead; breakdown only chords and lead, chords rotated; outro without break and lead), then copied along the arrangement timeline. Only the Lookout tracks' timeline is replaced.
- AbletonOSC addition: `/live/arrangement/place [track, slot, beat]` (Track.duplicate_clip_to_arrangement), `/live/arrangement/clear [track]`, `/live/app/show ["Arranger"|"Session"]`.
- Playback: Live resumes from where it last stopped, so the producer starts it and then moves the playhead to 0 (and checks).
- Pitfall found: deleting a clip from an empty slot makes Live reply with an error that the next query then reads as its answer. `delete_clip` checks `has_clip` first.

### Self-checking mix
- `daw_check` / `/check` (or "check the mix" through `daw_change`): plays the current section, records what Live sends to an output (WASAPI loopback; `device`, or LOOKOUT_DAW_OUT, or the Windows default) for one loop (6–16 s), and reads every Lookout track's meter about 8 times a second.
- What it checks: whether the sound pulses at the sketch's tempo (onset-envelope autocorrelation at that beat length vs the strongest one, ✓ at 70% or more; jam::tempo's free guess often lands on 2/3 of a jungle tempo, so the known tempo is tested directly), how much pitched energy is inside the sketch's scale (Goertzel chroma E2–C6 with each frame's median taken out to remove drums, ✓ at 70% or more, naming the strongest out-of-scale note), each part's level against the loudest rhythm part with targets (bass 85%, chords 60%, lead 65%), meters hitting the top, and recording clipping.
- Fixes: fader nudges (±0.04 or ±0.08, +0.1 for a part barely heard), saved in the session's mix so later changes keep them, up to `passes` (default 2) listens; fix=false reports only. Low end is reported, not acted on: laptop speakers and Windows sound effects can cut the lows before the loopback hears them.
- The loopback hears the signal after Windows' volume (here peak about 0.02), so absolute loudness and clipping from the recording are only meaningful at full system volume; levels come from Live's own meters.
- Checked in Live (jungle, Speakers): pulse at 170 ✓ (88–93% fit), 72% in F minor (strongest outside: E), lead 132% of target → −0.04, then balance ✓.

### Transitions
- `producer::transition(prev, prev_kind, next_kind)`: the last bars of a section replaced on the timeline. Into a chorus or drop, two bars of build: snare roll 8ths → 16ths → 32nds getting louder over kicks, bass pumping the section's last root (an octave up on the last beat), chord stabs speeding up, a lead run climbing the scale. Out of a breakdown, the last beat is silent so the drop lands. Into a calmer section, a one-bar fill: snares on beat 3, toms tumbling down on beat 4. Sections other than the intro and breakdown open on a crash (`Spec.crash`).
- `arrange` writes each fill into its own scene ("fill verse→drop") and copies it over the end of the section; Live trims the section clip underneath (checked with `/live/arrangement/clips [track]` → start, end, name per clip, a new AbletonOSC addition).

### Per-part mix check
- After the full listen, `daw_check` (parts=true, default) / `/check` (`/check quick` skips it) solos each part that has a clip in the playing scene for 4–6 s, and reports per part: % in key with the strongest out-of-key note and, under 70%, a sound to swap to ("swap the lead for dub siren"); its share of low end. Then who carries the low end (kick vs bass under 150 Hz), and chords reaching into the bass's range. Solo states are read first and put back. A part counts as silent when Live's own meter stays under 0.02 while it plays alone (the loopback recording is too quiet for an absolute threshold).
- Only parts with a clip in the current scene are checked (a verse may have no lead), so the balance pass doesn't "fix" an absent part.
- Checked in Live (jungle verse): drums/break/bass/chords soloed; bass 90% in F minor, chords 78%; kick 2.8× the bass under 150 Hz on laptop speakers.

### Border fog and audio glow
- Over the whole screen the fog hugs the border: a band about a twelfth of the screen deep whose inner edge wanders with the noise; the middle stays almost clear (3%). Small veils behind panels are unchanged.
- A soft violet glow hugs the screen edge and swells with what Lookout hears (`--input`, including `loopback:`), and tints the fog near it. Auto-gain: the loudest recent level is full glow and 30 dB below it none, so the quiet loopback signal (after Windows' volume) moves it as much as a hot interface. Fast up (≈55 ms), slow down (≈400 ms). Nothing heard = a faint resting glow. `LOOKOUT_GLOW_DEBUG=1` logs the level twice a second.
- Note: WASAPI loopback delivers no audio at all while the output is silent, so the glow rests then.
- Checked: with a 110 Hz pulse on the default output, the right edge's blue went from 58 (silent) to 105–126, pulsing, and back after.
- The neon frame ("tube") that ran round the screen just inside the edge is gone; the fog and the glow mark the edge.

## Listen and recreate (/recreate, daw_recreate)

- Feed it an audio file (wav, mp3, flac, ogg) or N seconds of whatever is playing (loopback). NoiseNerd does the listening:
  - tempo and beat grid, with swing;
  - kick, snare and hat hits;
  - the bass line;
  - the melody, up to four notes at once;
  - the key.
- Lookout writes four song-long clips into a new scene and onto the arrangement from bar 1:
  - drums;
  - bass;
  - chords (the melody's lower voices);
  - lead (the melody's top voice).
- Sounds come from the producer's style tables. Name a style ("/recreate song.mp3 industrial"), or it is guessed from tempo and key.
- `dry_run` in the MCP tool reports what was heard (tempo, key, chord per bar, notes per part) without touching Live.
- Long clips are read back in 16-beat windows so each reply fits one UDP packet.
- Listening is sharper on separated parts. With NoiseNerd's HTDemucs model (`models/htdemucs.onnx` in a NoiseNerd checkout next to this one, or `NOISENERD_MODEL`):
  - drums are heard on the drum part, bass on the bass part, and melody and key on the rest;
  - it costs about 0.5 s per second of audio on the CPU;
  - `LOOKOUT_NO_STEMS=1` skips it.
- On the full mix, a grid check refines the drums using band energies:
  - hats come from a clean on/off split of the top band;
  - snares must stand out over the hats;
  - on a bass onset, a kick needs about 1.6× a bass note's low-end burst.
- A tidy pass cleans the notes:
  - bass bleed is dropped from chords and lead;
  - lead dips onto chord tones move to chords;
  - pieces of one held chord tone are joined.
- Scores against NoiseNerd's melody demo 1, whose notes are known (`score_the_listening`, ignored test, NOISENERD_DEMO=dir):

  | Part | Full mix | Separated |
  |---|---|---|
  | drums | 98% | 100% |
  | bass | 90% | 100% |
  | chords | 62% | 91% |
  | lead | 87% | 98% |
- Tested on a real song captured live from the PC's output with `/recreate 60` (the recording is never kept in the repo).
  - It heard 130 BPM, D major, a G – C – D – A cycle, and a rock backbeat.
  - The real song needed these fixes:
    - snares must stand out (noise and top band) and fall in the strong snare-body group;
    - a kick on a snare step needs real low end;
    - lead notes more than 14 semitones off their neighbours go;
    - chords are named by the best-fitting triad, with the bass note weighted;
    - only a four-on-the-floor kick makes the style guess dance music.
- `LOOKOUT_RECORD_SAVE=path.wav` keeps a copy of a live recording; `RECREATE_DEBUG=1` prints the drum split.
- Chords know the key:
  - a chord that leaves the key needs clearly stronger evidence, so a stray C natural over an A bar in D major no longer reads as Am, while a real C chord with C in the bass still does;
  - chord-part notes outside both the key and their bar's chord snap to the nearest chord tone;
  - two-note hits with no third (power chords) get the in-key third;
  - a mostly single-note chord part gets each bar's chord held underneath.
- Checked by listening back to the recreation itself. The live-recorded song first re-read as A minor (no thirds in the parts); after these fixes it re-reads as the original: 130 BPM, D major, G – C – D – A.
- Plain words work: on the input line, "listen to this track and make a jam in ableton", "recreate this song as industrial" or "remake C:\music\song.mp3" start the recreation.
  - A **recreate** option on the line listens for 45 s.
  - Captions show each step: listening, picking out parts, building.
  - Live's playback stops before it records, so it doesn't hear itself.
  - Silence is reported with a hint to check the default output device.
- Only one overlay runs at a time: a second copy exits, because two would fight over the hotkeys and Ableton's reply port.

## Artist's companion (slimmed interface)

- **One line.** Ctrl+Alt+K opens the only bar, and so does hovering the orb: it closes again 1.5 s after the pointer leaves the orb and the line, unless something is typed. A hover-opened line takes the keyboard only when the pointer moves onto it, so it never pulls focus from Ableton.
  - Its hint cycles through things you can say ("make a lofi hiphop beat", "listen to this song and rebuild it", "make it darker", ...).
  - It keeps five options: **recreate**, **jam**, **help**, **stop**, **×**.
  - Everything else is plain words or a slash shortcut. The old screen / act / listen / chords / midi / voice options are gone: `/watch`, `/do TASK`, `/midi on|off` and `/voice NAME` still work.
- **The orb** replaces the tuner band and the chord/key strip.
  - It floats at the top centre, drifting slowly.
  - It swells on every beat Lookout hears, more on the one, sending a ripple outward. With no beat it breathes slowly.
  - Its colour goes from violet to gold as the note comes in tune, and its bright core leans toward sharp or flat.
  - The cents live in a small galaxy around the orb: 18 dim, soft glows on two spiral arms, never as bright as the orb. They always answer the sound, swelling and brightening with the level and the beat, each with its own shimmer. The galaxy turns slowly through a 4D axis (the x-w and z-w planes, about 2 and 3 minutes a turn) and is projected down, so glows grow as they swing near and dim as they go. Off pitch, the arms lean towards the off side, and the glows there catch the light: small gold lens rings and glare when sharp (right), a soft pooled shade with a faint rim of bent light when flat (left).
  - The chronosphere: the points between the glows, and a faint ring of 24 sidereal-hour ticks around the galaxy, show the real sky now (from the clock alone, no location). A violet marker for the galactic centre turns once per sidereal day (up = due south at Greenwich); a gold Sun marker sits at its true angle from it, meeting it around 18 December. The points between the glows brighten where they face the galactic centre. Hovering the orb also shows "sun N° from the galactic centre".
- **Tray icon** (by the clock; Windows may tuck it under ^ at first, drag it out to keep it visible): click it to open the line; right-click for Ask, Jam with me, Stop, Show the orb, What can I say?, Quit. The icon is drawn at start-up (a small violet orb, gold limb right, shadow left).
  - Hovering it (or asking "what note") shows the note, cents, chord, key and BPM.
  - Captions appear under it; the bottom-left status chip is gone.
- **One router** (`src/studio.rs`): every line from the input bar, and the `studio_say` MCP tool, goes through `studio::route`. It maps plain words and shortcuts to:
  - sketch, change, arrange, check (report or fix);
  - recreate, build-from-loop, jam;
  - stop, tuner, help;
  - screen tasks, voice, watch, MIDI.
  - A line goes to the chat model only when none of these match. A change counts only if the producer actually understands it.
- **Listening is on by default** (the default input; `--input loopback:default` for what the PC plays; `--no-listen` to turn it off), since the orb, tuner and jam all need it.

## Sky chart (`src/sky.rs`, `sky_chart`)

- **What it covers:** the Sun, Moon, Mercury through Neptune, and Pluto, plus the galactic centre. It uses the clock alone (no location) and takes microseconds a call.
- **Math:**
  - Planets: JPL mean Keplerian elements (Standish, Table 1, 1800-2050) with linear rates; Kepler's equation solved with 5 Newton steps.
  - Moon: the Astronomical Almanac's low-precision series.
  - General precession is added so longitudes are of date (the Sun is 270° at the December solstice).
- **Tested against known events, within 0.5° unless noted:**
  - the 2026 solstice;
  - the 2020 Jupiter–Saturn great conjunction;
  - the 2019 Mercury and 2012 Venus transits;
  - the Mars 2020, Saturn 2023 and Neptune 2023 oppositions (within 2°);
  - the 2024-04-08 new moon and the 2025-03-14 full moon.
- **`sky_chart` (MCP tool):**
  - returns a one-line-per-body table: longitude, sign, latitude, angle from the Sun and from the galactic centre, distance, heliocentric longitude;
  - then the Moon's phase, the galactic centre's hour angle, and close pairs;
  - optional `date` = "YYYY-MM-DD[ HH:MM]" UTC;
  - its description carries the hand-steppable method (`sky::METHOD`), so a small local model can check a number.
- **On screen:** the chronosphere ring around the orb shows every body as a tiny dim glow at its true longitude from the galactic-centre marker, nudged in or out by its latitude. The Moon carries a soft shade for its phase. Hovering the orb shows the Moon's lit percentage and the closest planet pair.

## Shortcut and tray

- `scripts/add-shortcut.ps1` adds **Lookout Studio** to the Start menu with the orb icon (`assets/lookout.ico`, drawn by the same formula as the tray icon), listening to what the PC plays (`--input loopback:default`).
  - Search "Lookout" in Start to launch it, or right-click it there and choose Pin to taskbar.
  - If Lookout has run once, the script also tells Windows to keep its tray icon visible instead of under the ^.
  - Run it from a normal terminal: `powershell -ExecutionPolicy Bypass -File .\scripts\add-shortcut.ps1`.

## The line, quieter

- No option words on the line any more: the tray icon's right-click menu has them (Ask, Rebuild what's playing, Jam, Stop; Options: show the orb, listen, chord names, MIDI out, show the note, watch the screen, voice; What can I say?; Quit).
- The line sits centred under the orb: a frosted mist in the background's own colour (thickest in the middle, gone at the edges, a few drifting wisps) with the words centred on it.
- Each letter takes the inverse colour of what is behind it, pushed towards black or white so it always reads. `cozy.rs` samples 96 slices of the screen behind the line four times a second while it is open; the overlay is excluded from capture, so it sees the real background.
- The line's own window only takes the keys: it is cut to an empty region (Windows won't blend a second transparent window), and the overlay draws the mist and the words. Moving the pointer onto the line after a hover-open gives it the keyboard.

## Sidechain compression

- The producer ducks parts under the kick with Live's Compressor, keyed from the Lookout drums track after its effects, sidechain EQ low-passed at 120 Hz so the kick's thump does the ducking (a kit can hold several kick pads, and keying from one the beat doesn't play does nothing). Measured on a soloed dark techno bass: 4.9 dB of swing per beat with it on, 1.4 dB with it off. The compressor is renamed "Lookout Sidechain" and kept last in the chain; it is the producer's to replace, yours are left alone.
- Per style (`producer::duck`):
  - house and dark techno pump bass and pads on purpose (release about half a beat, pads slower);
  - trap and witch house duck the 808/bass deep and fast; witch house pads wobble slowly;
  - EBM and industrial duck the bass only, tight;
  - pop, hip hop, lofi, jungle and darkwave duck the bass gently (lofi chords breathe too);
  - ambient never ducks;
  - drums never duck.
  - Releases are in beats, so they follow the tempo.
- Plain words: "more pump", "sidechain it harder", "less pump", "no sidechain" (also "pump", "ducking"). "No effects on the bass" also removes its sidechain. Listen-and-recreate builds get the style's sidechain too.
- Needs the updated `abletonosc/lookout-additions.patch` (`/live/device/sidechain`); reload AbletonOSC or restart Live after applying it.

## The border: pale cumulus that churns, twirls and blows on the beat

- The screen edge is a thin ring of pale lavender-white cumulus (`smoke.wgsl`, edge mode): puffy
  billows lit from the upper left, see-through, clear in the middle of the screen.
- It churns like smoke in a scrying orb: a two-fold curl-noise swirl that turns over time.
- Four twirls are real vortices: the mist spins fastest at the core (about 1.5 turns) and slower
  outward, winding it into log-spiral streaks with clear gaps; each rolls up, holds, frays out.
- Each beat is a gust blowing out from the orb: it reaches the top edge first and the far corners
  last, pushes the mist outward and streaks it along the wind. Louder sound blows harder.
  Lookout passes seconds-since-the-beat (`smoke::set_beat`) from `jam::view()`.
- The old grain and the heavy edge darkening are gone; only a faint shadow remains.

## The orb, lower, and its lights as parts of the music

- The orb floats lower now (`ORB_Y` = 150 points from the top); the line follows it.
- `bands.rs`: 18 band-pass filters, log-spaced from about 35 Hz to 14 kHz, each with its own
  auto-gain and a silence gate. Each of the 18 lights around the orb is one band: sub and kick
  nearest the orb, then bass, the body of the chords, voices and leads, snares, hats and air at
  the arm tips (the two arms take alternate bands). Low parts glow deeper violet, high ones paler.

## Rebuilds are seamless loops, and listen as long as you like

- `recreate::seamless` cuts what was heard down to one loop. `best_loop` tries 1, 2, 4, 8 and 16
  bars at every start (skipping the cut-off first and last bars). It scores each by how closely
  the other turns of it match, with notes compared by drum or pitch class and forgiving a
  sixteenth either way, part by part with the drums counting half (a beat that repeats every bar
  makes any length look like a loop). When the recording is too short to hear a loop twice it
  compares at least half a second turn. 4- and 8-bar phrases are favoured. Among near-equal starts it takes one on
  the key's home chord, else the earliest.
- At the seam: a hit played a hair early for the next downbeat wraps to beat 1; a pad or bass note
  still ringing at the start comes in held; nothing runs past the end.
- Loop length in words: "as an 8 bar loop", "a four-bar loop", `/recreate 30s 8 bars`.
- Listening length in words: "for 20 seconds", "half a minute", "two minutes". Otherwise the tray's
  Options → "Rebuild listens for" (15 s to 2 min; 45 s by default, kept until Lookout quits).
- Offline check: `NOISENERD_DEMO=…/noisenerd/demo cargo test --release the_demo_song_loops -- --ignored --nocapture`
  (the demo, started 1.3 s in and run three times round, gives an 8-bar loop).
- The key comes from what was heard, not only the audio (`key_scores`): the notes' pitch
  classes against the Krumhansl profiles (bass counted more, most on the downbeat), plus what the
  bar chords do in each key. The home chord counts most, then V (a major V marks a minor key),
  then IV/iv; chords with out-of-key notes count against. The audio's guess is a small nudge.
  The demo (Am Am F F G G E E) now reads A minor; it read E minor or C major before.
- The loop starts where the home chord arrives (its first bar, not the second of a pair). If the
  recording is too short to hold the loop from there, the loop is turned round on itself so it
  does; notes ringing across the turn are split.

## Clicking the orb or the line

- The line's own window is cut to nothing (it only takes keys), so clicks used to fall through
  to the app underneath (usually Ableton), which took the keyboard back. Now the overlay catches
  the pointer over the orb and, while the line is open, over the line.
- Click the orb: the line opens ready to type (like Ctrl+Alt+K) and stays until sent or Esc.
  Click the line: it takes the keyboard. Hovering the orb still only peeks.
- Esc closes the line and clears what was typed.

## "Make a song" builds the whole song in Session View

- "make a song", "make a dark techno song", `/song dark techno`: a new sketch, then the whole song
  as scenes below what's already in the set, top to bottom in song order: intro, verse,
  chorus/drop, breakdown, chorus/drop, outro. Each is named like "3 drop · 16 bars"; parts that
  sit a section out get no clip. "turn it into a song" does the same for the current sketch.
- Live's API has no clip or scene follow actions (checked: Live 12 Lite's Clip has none), so
  Lookout plays the song through itself (`producer::play_song`). It fires the first scene from
  the top, then each next one two beats before its boundary, so the 1-bar launch quantize starts
  it on the bar, and stops the clips at the end. It reads Live's position and tempo about every 2
  s and counts on in between, so Live's one reply port stays free. "play the song" plays it
  again; "stop" or stopping Live ends it.
- The old timeline layout is still there: "put it on the timeline", `/arrange`, `/timeline`.
- Checked in Live: 6 scenes built; the drums track went intro → verse at beat ~32 as planned.
- Live 12 Lite holds 16 scenes and ignores requests for more (no error). A song goes into empty
  scenes or Lookout's own (earlier songs, named "3 drop · 16 bars", and the sketch's sections),
  preferring a run in a row; new scenes only while Live allows. If there's no room it says how
  many scenes are free. Your own scenes are never touched. New scenes are waited for before
  use: using one too soon was Live's "Index out of range".
- Each section is composed, not a loop variation: its own progression (chorus VI VII i i in
  minor / IV V I I in major, breakdown iv VI iv V / vi IV vi V, outro ending on the home chord),
  written out at full length, ending in a fill or build into the next section. Parts that sit a
  section out get only the fill (the breakdown gets its drum build into the drop).
- The sky is the noise source (`producer::sky_spin`): every body's position to a millionth of a
  degree, plus the Moon's phase, folds into the seed of each new sketch or song, so the same
  words make a different piece each time. Near full moon it's a touch busier, near new moon a
  touch darker. Key, tempo and style still come from the words.
- `LOOKOUT_OSC_DEBUG=1` logs every message sent to Live and any error reply (stderr).
- "Make a song" (and "turn it into a song", "/song", "/arrange") lands on the **Arrangement
  timeline** by default: the sections are written as scenes (kept for jamming), then laid end to
  end on the Lookout tracks' timeline, Live switches to Arrangement View and plays from bar 1.
  Say "…in session view" (or `/song session`) for the scene-by-scene version.
- **Automation** (`src/automation.rs`, AbletonOSC `/live/clip/automate`): each track's knobs get
  a role by name (bright: cutoff/tone, space: reverb/delay/dry-wet, grit: drive/saturation,
  motion: LFO/chorus depth), and each role a curve per section, written inside the clip so it
  travels onto the timeline. Intro opens up, outro closes down, the breakdown sits dark and
  rises into the drop, the chorus is brighter and grittier, lead/chords throw echoes at phrase
  ends, loops just breathe. Curves move around the preset's own setting; resonance, volume,
  pitch and macros are left alone. Needs the updated AbletonOSC patch.
- **Memory** (`src/memory.rs`): Lookout learns from session to session in one plain file,
  `~/.lookout-studio/memory.jsonl` (a JSON line per memory, readable and editable; override the
  path with `LOOKOUT_MEMORY`). Kinds: `note` (said outright, or from an agent), `episode` (what
  was made), `pref` (a lesson from a change you made). Recall ranks like Generative Agents:
  BM25 relevance + recency (0.995/hour) + importance (1–10). No embeddings, no server, offline.
  - Lessons: a change you make to a style about twice ("make it darker" on lofi, a sound swap)
    is applied to the next sketch or song in that style and said ("from what I've learned: a
    shade darker"). Words always win over habits; lessons fade with a 60-day half-life. With no
    style named, the style you make most becomes the default (after about three).
  - Say: "remember …", "forget …", "what have you learned", "what do you remember about …"
    (`/remember`, `/forget`, `/memory`).
  - MCP: `memory_recall` (empty query = summary; call it at session start), `memory_remember`,
    `memory_forget`.
  - Act mode gets the top 5 relevant memories in its prompt, only when the model endpoint is on
    this PC. Tests use a temp file, never the real memory.

## Music theory (`src/harmony.rs`)

Rules, no model. Every take composes its harmony from these, and plain words change it:

- **Progressions** are composed from what chords do (home, away, pull); the modes circle home through
  their own chord. Genre progressions are still used about half the time, and genres built on a
  vamp keep it.
- **Extensions** by level: triads, sevenths, ninths, elevenths/thirteenths, only where the scale has
  room. "richer chords", "simpler chords".
- **Substitutions**, in every section: secondary dominant, tritone sub, borrowed chord, sus chord, ii-V.
  "add a tritone sub", "no borrowed chords", "reharmonize it" (same tune, new chords).
- **Cadences**: own pull, plagal, ii-V-I, back door, tritone, suspended, deceptive. "plagal cadence".
- **Bass and voicing**: "use slash chords" lets the bass take a third where it then moves by step;
  chords over a bass leave out the root. The top voice moves least.
- **Tune**: follows each chord's own scale, reaches its resting note by step, never leaps more than an
  octave. "make the melody ache" adds leaning notes.
- **Key changes**: "add a key change"; the bar before plays the new key's fifth chord.
- **Your chords**: "use ii V I", "i VI III VII", "change the chords to Am F C E7" are played as written,
  in every section (the outro may still come home).
- **Questions**: "what is a tritone sub" is answered with the chords in the open song's key.

`cargo test takes_to_read -- --ignored --nocapture` prints fresh takes: chords, chorus and tune.

## Club production (`src/bass.rs`, `src/flip.rs`)

Rules, no model, like the rest.

- **Bass lines** are two bars long, a phrase and its answer: sequenced (EBM), galloping (psy),
  offbeat and rolling (trance), skippy and warping (garage), donk, reese, wobble, acid, sliding 808,
  question and answer (neuro), log drum, stabs, rumble, and one spread evenly over an odd count. They
  follow each chord and its scale, turn around every fourth bar, and each take moves a few accents.
  "a rolling bass line", "make the bass wobble", "another bass line", "explain the bass".
- **Genres** added: speed garage, future garage, bass house, donk, UK bass, brostep, deep dubstep, nu
  skool breaks; uplifting, progressive, tech and hard trance; old school EBM, futurepop, aggrotech,
  electro industrial, new beat. Each has its own beats, forms, chords and bass lines.
- **Heavy styles** (`src/heavy.rs`): metal, thrash, grindcore, mathcore ("math metal"), djent, death, black,
  doom, sludge and groove metal, metalcore, powerviolence, crust and hardcore punk, noise rock. Each is a band:
  one riff that guitar, bass and kick play together, under a beat with its own feel (skank, double kick,
  blast, bomb blast, D-beat, half-time, slow). The riff and the feel change with the section, breakdowns
  keep the whole band and drop to half-time. The guitar is fuzz (Heavy Tube into Basic Heavy Guitar Amp, gain
  all the way up); the bass growls over a clean sub that ducks for the kick; the kick is a deep 808 tuned to the
  song's root (its own Lookout kick track), a main hit and two quiet ghosts wherever there is room. Most
  sections change time signature (7/8 7/8 7/8 11/8, 5/4 3/4 5/4 3/4...): the bars of a phrase add up to four of
  4/4, so Live's own display stays in 4/4. Grindcore songs are over in 15 to 110 seconds. Rules, no
  recordings. `cargo test heavy_to_read -- --ignored --nocapture` prints them as grids.
- **Drop tricks** (touches): fake drop, stripped drop, half-time switch, bass and chords trading places,
  gated chords, bass switch-up, octave dive, triplet fill.
- **Sample flipping**: a loop from Live's library (or yours: "flip my choir recording", if it's in Live's
  User Library) goes on its own `Lookout sample` track. Lookout finds where the syllables and
  notes start (also in a voice that never stops) and has Simpler cut there, listens to the pieces, takes two runs of four and four strong hits, and plays them as a hook: chopped, in
  phrases, gated, stuttered, as an instrument, or as replies. The verse only hears answers, the build
  speeds up on one chop, the drop gets all of it. A slice with one clear pitch is tuned to the chord
  under it by automating Simpler's Transpose; the rest move with the sample's key, read from the
  file's name or heard. Without a name and without a sure key, they stay at their own pitch.
  "flip a vocal sample", "flip it again", "reverse the sample", "pitch the sample up", "gate the sample",
  "another sample", "no sample". Compressed AIFF-C loops can't be listened to.
- **Sub**: a club bass whose sound has no bottom gets a sine under it on its own `Lookout sub` track. In a
  dance song it only plays in the drops, and the sections around them are played softer.
- **Levels**: Live's sounds are up to 30 dB apart, so each is brought to its part's level with the gain of
  its Channel EQ, from what `sounds.json` measured (loops: from the file). The faders stay yours.
- **Swing** in club music delays the 16ths between the offbeats, never the offbeats.
- `/live/simpler/slice` takes two more arguments (warp mode, backwards), so the AbletonOSC addition has to
  be the current one for reversed samples.

`TAKE="uk garage" cargo test flip::tests::takes_to_read -- --ignored --nocapture` prints takes as grids.
`LOOPS=<Core Library/Samples/Loops/Tonal> cargo test hears_the_loops -- --ignored --nocapture` compares
the key it hears with the key each loop is labelled with.

## Audio devices (`src/audio.rs`)

- Each device's kind comes from its name (speakers, headphones, interface, Bluetooth, screen, virtual
  cable). Windows' own choice is used, unless it is a virtual cable and there is a real device.
- **Live without a working output** says it plays while its clock stands still. Lookout checks that after
  starting a sketch or song, before a mix check and when learning sounds, and names the output to pick.
  It can't pick it for you: Live has no remote control for that setting.
- **Where Live plays**: when Windows' output is silent, every output is listened to at once and the one
  with sound is remembered until it goes away. `LOOKOUT_DAW_OUT` still overrides it.
- The listening (`--input`) opens again within a few seconds when its device goes or Windows switches.

## Your own samples (`src/samples.rs`, `src/dig.rs`)

Put WAV or AIFF files in `Music/Lookout Samples` (or point `LOOKOUT_SAMPLES` at a folder) and say
"scan my samples". The originals are never changed, and nothing leaves the computer.

- **What each one is**: its name and folders say so for most. The rest are recognized by ear, by a small
  network trained at every scan on the ones whose names do say. It only counts when it is sure (0.6). To
  measure it, hide each pack in turn: `cargo test --release how_well -- --ignored --nocapture` with
  `LOOKOUT_INDEX` set to the index (`~/.lookout-studio/samples.jsonl`).
- **Also heard**: length, loudness, pitch, key, how many beats a loop has and how well its hits sit on them.
- **Kits**: up to 16 hits, mostly from one drum set of a fitting kind of pack, written one after the other
  into one file whose slices fall on the drum keys (36 kick, 38 snare, 42 hat...).
- **Breaks**: turned faster or slower like a record to the song's tempo, cut in 16ths, then chopped by
  their own kicks and snares.
- **Loops and voices** are flipped like Live's own, in a key close to the song's.
- **Hits as instruments**: tones and basses tuned by their own pitch; a stab that is a whole chord plays
  each chord as one key, its root, when its major or minor is the song's.
- New songs use them on their own about 60% of the time on the drums, 70% on breaks and samples, less on
  the rest, and not the ones the last dozen takes used. "use my samples", "use my breaks", "my stabs",
  "another kit", "swap the break for my night break", "back to stock sounds".
- **Look around**: "what samples do I have", "find samples of rhodes", the MCP tool `samples`.
- The copies Live plays are in `Samples/Lookout` of the User Library. Sets refer to them, so they stay.
- `/live/simpler/own` (track, device, mode, semitones, cents, volume, cuts...) is new in the AbletonOSC addition.
- `/live/browser/load` takes a 1 after the name to put the sound in place of the instrument on the track (a sample would otherwise land inside a rack).
