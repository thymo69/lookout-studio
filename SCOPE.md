# Lookout Studio — moonshot scope

A fork of Lookout (the click-through overlay + small local agent) for people who make sound.
Drop it on any studio computer: it listens, shows what you play, turns it into notes for any DAW,
and has an agent that turns "make the chorus feel like it's underwater" into real studio moves.

Working name: **Lookout Studio** (rename later).

## North star

Everything people love in a DAW, written in Rust, faster, with a model-driven overlay on top of
*any* DAW (or none). Easy to learn, huge expressive ceiling. Unbreakably safe. Works offline.

## Pillars

| Pillar | What it means |
|---|---|
| Live ears | Audio in (mic, interface, or any app via loopback) → notes in near real time |
| Software-agnostic | Talks to every DAW through MIDI and through Lookout's computer use, never a plugin SDK lock-in |
| Agent for the particular | A local model turns artist language into studio actions: MIDI, parameter moves, DAW steps |
| Instant to learn | Voice + overlay; nothing to configure to get the first note out |
| Expressive ceiling | Scales, snap, transpose, harmony, takes, macros, per-DAW key maps, scripting |
| Unbreakable | Lookout's guardrails (no secrets typed, no unrequested apps, window lock, confirm risky) + never touch projects without an undo path |

## Lanes (how audio becomes notes)

| Lane | Source | Latency target | Engine |
|---|---|---|---|
| Live (mono) | voice, hum, bass, lead, horns | ≤ 25 ms | YIN pitch tracker in Rust, onset gate |
| Near-real-time (poly) | guitar, keys, full mixes | ~0.5–1 s | Basic Pitch ONNX in tract (from NoiseNerd), rolling 2 s window |
| Offline (song) | files, recordings | faster than real time | NoiseNerd: tempo, swing, key, drums, bass, melody, Demucs stems |

## Built on

- **Lookout**: overlay, Act mode (computer use), guard.rs, key-map JSON pattern, bench harness.
- **NoiseNerd** (same author): cpal capture incl. system loopback, key detection (Krumhansl), Basic Pitch in pure Rust, MIDI export, Demucs.

## Phases

1. **v0 — live notes** (this step): live mono lane, overlay with note / cents / key, virtual MIDI out, latency test.
2. **v1 — the musician's overlay**: tuner, key/scale, chord names (poly lane), scale snap + transpose, push-to-talk voice ("record", "save that take", "transpose up"), takes saved as .mid to drag into any DAW.
3. **v2 — the agent**: per-DAW key maps (like the game ones: Ableton, FL, Reaper, Bitwig), Act mode drives the DAW for "arm track 2 and record", agent ideas (bassline / harmony / chords for what you just played) sent as MIDI.
4. **v3 — the Rust DAW core**: tracks, clips, piano roll, sampler + synth, plugin hosting (CLAP/VST3), mixer, all controllable from the overlay and the agent. The overlay works with or without it.

## Not in scope (yet)

Cloud anything, accounts, telemetry, DRM. Mac/Linux come after Windows v1.

## Open questions

- Name.
- Virtual MIDI on Windows: Windows MIDI Services loopback (built into recent Windows 11, needs the service running) vs. loopMIDI (free, not open source). v0 sends to any port the user picks.

## v0 status (2026-12-17)

- `lookout-studio --studio [--input NAME] [--midi-out NAME] [--gate 0.01]`: overlay panel (note, cents meter, Hz, rolling key, level, input → MIDI port, latency).
- `--list-audio`, `--latency-test` (synthetic), `--loop-test` (plays into VB-Cable, listens on its output).
- Detector: YIN, 1024-sample window + 2048 fallback for bass; 10/10 synthetic notes, ~22 ms mid/high, ~45 ms for E2.
- Real device loop through VB-Cable: 8/8 notes, median 125 ms send→recognised (mostly the cable's and WASAPI shared-mode buffers), plus 6 spurious extra notes at note ends (to fix).
- MIDI: sends note on/off to a chosen port. This PC only has "Microsoft GS Wavetable Synth"; a loopback port (Windows MIDI Services or loopMIDI) is needed to reach a DAW.

## v1 progress (2026-12-17)
- Chord lane: Basic Pitch (from NoiseNerd, Apache-2.0) runs every 150 ms over the last 2 s; ~30 ms per run on CPU. Chords named from 19 shapes with slash bass; self-test 6/6 (`--chords-test`). The panel shows the chord, plus key and scale. Chord notes go out on MIDI channel 2, live notes on channel 1.
- MIDI into a DAW: Windows MIDI Services loopback pair "Lookout Studio Out" → "Lookout Studio In" (temporary, made with `midi loopback create`; it goes away when the MIDI service restarts unless saved). Verified with `--midi-monitor`.
- Live lane: octave-down ghost notes at note ends removed (8 played = 8 received).
- DAW + video app control: research in progress → daws/*.json, video/*.json, research/daw-control.md.

## Ableton Live 12 Lite test through the harness (2026-12-17)
Driven by `lookout_input` (keys and UIA-targeted clicks), checked on screenshots and UIA:

| Task | How | Result |
|---|---|---|
| Play | space | pass (transport green, position moving) |
| Stop | space | pass |
| Metronome on | click UIA "Metronome" | pass |
| Tempo 120 → 100 | click UIA "Tempo", type 100, Enter | pass |
| New MIDI track | ctrl+shift+t | pass (UIA: 3-MIDI appeared) |
| Undo | ctrl+z | pass (track gone) |

Live 12 exposes ~150 named UIA controls (transport, tempo, metronome, scale, track titles, browser), so DAW work there needs no vision model. Gap: `describe` doesn't read toggle states or slider values yet (Metronome on/off, Tempo = 100), so results were checked on screenshots.
