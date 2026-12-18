# Lookout Studio

A musician's overlay for Windows, written in Rust: a click-through mist overlay that hears what you play (live note and chord lanes, key, tempo), jams along over MIDI, and a producer agent that builds and changes songs in Ableton Live from plain words.

- **Listen:** live notes (YIN), chords (Basic Pitch), key, tempo, from a microphone, an interface or what an app plays (loopback).
- **Jam:** a bass that follows the song you're playing, out over MIDI (a Windows MIDI loopback it can set up itself).
- **Producer** (Ableton Live through AbletonOSC): sketches in 12 styles including industrial, EBM, jungle, darkwave, witch house and dark techno; plain-words changes ("darker", "swap the piano for a pad", "make a chorus"); chopped breakbeats with kick/snare detection; effects chains; whole-song arrangement with builds and fills; a mix check that listens to Live's output and fixes the balance.
- **Harness:** an MCP server (`--mcp`) so local agents can drive all of it.

See `HARNESS.md` for every command and tool, `SCOPE.md` for the plan, `abletonosc/` for the Live side.

## Build

```
cargo build --release
target/release/lookout-studio.exe --help
```

Windows 10/11. The producer needs Ableton Live with AbletonOSC plus `abletonosc/lookout-additions.patch`.

MIT licensed (see `LICENSE`); third-party material in `THIRD_PARTY.md`.
