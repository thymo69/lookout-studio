# Lookout Studio

A musician's overlay for Windows, written in Rust: a click-through mist overlay that hears what you play (live note and chord lanes, key, tempo), jams along over MIDI, and a producer agent that builds and changes songs in Ableton Live from plain words.

- **Listen:** live notes (YIN), chords (Basic Pitch), key, tempo, from a microphone, an interface or what an app plays (loopback).
- **Audio devices:** follows your speakers, headphones and microphones as they come and go, finds the output Live plays to, and says so when Live has no working one ("no sound", "what audio devices do I have").
- **Jam:** a bass that follows the song you're playing, out over MIDI (a Windows MIDI loopback it can set up itself).
- **Producer** (Ableton Live through AbletonOSC): sketches in 12 styles including industrial, EBM, jungle, darkwave, witch house and dark techno; plain-words changes ("darker", "swap the piano for a pad", "make a chorus"); chopped breakbeats with kick/snare detection; effects chains; whole-song arrangement with builds and fills; a mix check that listens to Live's output and fixes the balance.
- **Harness:** an MCP server (`--mcp`) so local agents can drive all of it.

See `HARNESS.md` for every command and tool, `SCOPE.md` for the plan, `abletonosc/` for the Live side.

## Models

Music needs no model. Chat, screen questions and Act mode do, and Lookout hosts one itself:

- "my models are in D:\models" once, then "what models do I have", "load the qwen 4b model", "unload the model" (or tray > Options > Model).
- The engine is llama.cpp's Windows build (`llama-server-impl.dll` and its neighbours), in `~/.lookout-studio/engine`, in `engine` next to the exe, or in a models folder. A model with its own engine in `bin` beside it uses that.
- It runs in a second copy of Lookout, on 127.0.0.1 with a random key, 64K context, and closes when Lookout does.
- Models that always think first (Muse Glimmer 1.5, for one) get a short think and room for it.
- When a model fits on the GPU but its vision part doesn't, the processor does the looking: 20 to 25 seconds a picture instead of 2 to 4.

"use claude" (or "use claude sonnet" / "haiku") switches to Claude, after a yes: your questions and a picture of the screen go to it, and it is billed to your Anthropic account. Sign in with `ant auth login`   # or set ANTHROPIC_API_KEY, ant CLI: https://platform.claude.com/docs/en/cli-sdks-libraries/cli/quickstart. "use the local model" switches back. Memories never leave the PC.

Other APIs in the OpenAI chat format go in `~/.lookout-studio/models.json`, with the name of the environment variable that holds the key:

```json
"apis": [{"name": "example", "endpoint": "https://api.example.com/v1/chat/completions", "model": "model-name", "key_env": "EXAMPLE_API_KEY"}]
```

## Build

```
cargo build --release
target/release/lookout-studio.exe --help
```

Windows 10/11. The producer needs Ableton Live with AbletonOSC plus `abletonosc/lookout-additions.patch`.

MIT licensed (see `LICENSE`); third-party material in `THIRD_PARTY.md`.
