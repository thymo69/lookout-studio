# AbletonOSC additions

Lookout's producer talks to Ableton Live through [AbletonOSC](https://github.com/ideoforms/AbletonOSC) (MIT). It needs a few commands AbletonOSC doesn't have; `lookout-additions.patch` adds them to `abletonosc/view.py`:

- `/live/browser/list [category, limit]`, `/live/browser/load [track, category, query]`: list and load instruments, drum kits, sounds, audio effects and samples from Live's browser (exact, then starts-with, then contains, then all words in any order).
- `/live/simpler/slice [track, device, division]`: put a Simpler holding a loop into warped Slicing mode; returns the slice count, loop length, file path, sample length, sample rate and each slice's start frame.
- `/live/arrangement/place [track, slot, beat]`, `/live/arrangement/clear [track]`, `/live/arrangement/clips [track]`: copy session clips onto the arrangement timeline, clear it, read it back.
- `/live/app/show ["Arranger" | "Session"]`.
- `/live/device/sidechain [track, device, source_track, threshold_db, ratio, attack_ms, release_ms, sc_lowpass_hz, name]`: key Live's Compressor from another track (a drum rack's kick chain when it has one, else after its effects), S/C on, its sidechain EQ a low-pass, and threshold, ratio, attack and release set in dB, x:1 and ms (found by searching each parameter's display). `source_track` -1 turns the sidechain off. `name` renames the device.

Every handler is wrapped so an error goes to `/live/error` instead of stopping AbletonOSC's loop.

## Install

1. Install AbletonOSC as its README says (Remote Scripts folder, then pick it as a Control Surface in Live's Preferences).
2. From the AbletonOSC folder: `git apply path/to/lookout-studio/abletonosc/lookout-additions.patch` (or `patch -p1 < ...`).
3. Recommended: make AbletonOSC listen only on this computer: in `abletonosc/osc_server.py`, bind to `127.0.0.1` instead of `0.0.0.0`.
4. Restart Live, or send `/live/api/reload`.
