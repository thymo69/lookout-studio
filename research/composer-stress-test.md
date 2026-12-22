# Composer stress test: from "beat" to an exhibition brief

Eight requests, from one word up to a long exhibition brief, each sent through `studio_say`
(`lookout-studio --mcp`) into Ableton Live 12 Lite on a fresh default set. After each one the
harness read Live back: the tempo, the Lookout tracks and their instruments, the scene names,
and the clips on the Arrangement timeline. "Before" is the composer as of commit 908cdf5;
"after" is this change. Memory pointed at a scratch file, so nothing learned leaked between runs.
Each take is seeded from the sky, so chords and fills vary between runs. Forms, keys, tempos and
sounds don't.

## What changed

| Area | Before | After |
|---|---|---|
| One word | "beat" and "song" went to the chat model | "beat" makes a beat, "song" a song |
| Routing a long brief | "Compose … piece … anthem" wasn't a request to make something, so it was read as a **change to the last song** and rewrote it | "compose / craft / generate / come up with", "piece / anthem / composition / ballad / score…"; a long brief that names a style or key plus a song or its sections is always a new song |
| Form | always intro · verse · peak · breakdown · peak · outro | the form as written (≥3 section words, repeats kept), or the usual form with the named sections fitted in (bridge, pre-chorus, solo); "long / slow / short" intros and outros |
| Section kinds | intro, verse, chorus/drop, breakdown, outro | + pre-chorus (IV–V tension, filter winds up, builds into the chorus), bridge (new chords), solo |
| Length | ignored ("about 3 minutes" → 3:47) | sections stretched or squeezed to the target, four bars at a time |
| "X only" sections | ignored | "an intro of warm pads only", "a breakdown with just piano and strings" keep only those parts |
| Key change / fade | ignored | the last chorus and everything after it moves up a whole step (or a half step); "fades out" fades the last section's velocities |
| Progression | ignored | roman numerals ("ii-V-i", "I V vi IV") and chord names ("Am F C G") |
| Instruments | ignored in a new song | 45 wishes mapped to Live Lite sounds (Upright Bass, Ac Strings Orch, E-Piano Classic, LD Core Kit…), each on the right part; "no piano" respected |
| Mood | only "dark" | melancholic/sad → darker (minor without a key), hopeful/uplifting → brighter (major), energetic/triumphant → busier, dreamy/calm → sparser |
| Styles | 12; anything else silently became lofi | + **synthwave** (octave-pulse bass, string-machine pads, four on the floor with a big snare, retro lead); 28 other genres say "no reggae style yet: closest is hiphop" |
| Spelling | "A# minor", "F#5" in F minor | flat keys read with flats: "Bb minor", "Gb5", "Cm7b5 Fm7 Bbm7" |
| Report | what was built | also `understood: …` and `couldn't quite: …` |
| Small bugs | "breakdown" in the words added a breakbeat; leftover scenes from a longer earlier song kept their clips | fixed |

## The ladder

### L1 · "beat"
| | Before | After |
|---|---|---|
| Understood | not a studio request: went to chat | beat: lofi, A minor, 82 BPM |
| Reached Live | nothing | 8-bar loop in scene 1: drums, bass, chords, with automation |
| Time | 0 s | 11.5 s |

### L2 · "song"
| | Before | After |
|---|---|---|
| Understood | went to chat | song: lofi, A minor, 82 BPM, usual form |
| Reached Live | nothing | 6 scenes, 72 bars (3:30) on the timeline, 20 clips |
| Time | 0 s | 92.8 s |

### L3 · "make a song" / L4 · "make a house song" / L5 · "make a dark techno song in F minor at 128 bpm"
| | Before | After |
|---|---|---|
| Understood | right style, key, tempo | same, now stated up front (`understood: darktechno in F minor at 128 BPM`) |
| Form | intro 8 · verse 16 · chorus/drop 16 · breakdown 8 · chorus/drop 16 · outro 8 | unchanged (nothing else was asked) |
| Chords (L5) | `F5 F5 F#5 F5`, drop `C#5 D#5 F5 F5` | `F5 F5 Gb5 F5`, drop `Db5 Eb5 F5 F5` |
| Labels | "(no bass, break)" with no breakbeat in the song | "(no bass)" |
| Time | 93 / 84 / 95 s | 93 / 81 / 94 s |

### L6 · "write a dreamy pop song in E major at 100 bpm with a catchy lead melody and a long intro"
| | Before | After |
|---|---|---|
| Style / key / BPM | pop, E major, 100 ✔ | same ✔ |
| Mood "dreamy" | ignored | sparser (energy −1) |
| "long intro" | ignored: 8 bars | **16 bars** |
| Length | 72 bars, 2:52 | 80 bars, 3:12 |
| Time | 104.7 s | 103.2 s |

### L7 · detailed jazz-lofi brief
> Write a melancholic jazzy lofi song in Bb minor at 76 bpm, about 3 minutes, with rhodes, upright bass and brushed drums. Structure: intro, verse, chorus, verse, chorus, bridge, chorus, outro. Use a ii-V-i progression, add vinyl crackle, and end on a soft piano outro.

| | Before | After |
|---|---|---|
| Key | "A# minor" | **Bb minor** |
| Form | the usual 6 sections | **as written, 8 sections**: intro 4 · verse 12 · chorus 8 · verse 8 · chorus 8 · bridge 4 · chorus 8 · outro 4 |
| Length | 3:47 | **2:56** (aimed for 3:00) |
| Progression | style's `i iv VI v` | **ii-V-i**: verse `Cm7b5 Fm7 Bbm7 Bbm7`, chorus `Gbmaj7 Ab7 Bbm7`, bridge `Dbmaj7 Ab7 Ebm7 Fm7` |
| Instruments | Boom Bap Kit, Electric Bass Soft, E-Piano Rusty, Dusty Lead (the style's) | **Dry Session Kit, Upright Bass, E-Piano Classic (rhodes), Grand Piano lead** |
| Mood | ignored | darker |
| Said it couldn't | nothing | the V is minor (no borrowed chords yet); no brush kit in Lite, so an acoustic kit |
| Clips on the timeline | 20 | 27 |
| Time | 102.7 s | 133.9 s |

### L8 · the exhibition piece
> Compose a grand exhibition piece for a gallery opening that should leave the audience delighted: a cinematic, uplifting synthwave anthem in D major at 108 bpm, about four minutes long. Open with a slow atmospheric intro of warm pads only, then a verse with a pulsing bass and soft drums, a pre-chorus that builds tension, a soaring chorus with a big lead melody, a quiet breakdown with just piano and strings, a key change up for the final chorus, and an outro that fades out. Instruments: lush strings, a grand piano, a funky slap bassline and big gated drums. The mood is hopeful and nostalgic, ending triumphant.

| | Before | After |
|---|---|---|
| Routed as | **a change to the previous song** (L7): it turned that song into D-major lofi at 108 BPM and swapped its chords for Ambient Swells | **a new song** |
| Style | (lofi, kept from L7) | **synthwave** |
| Form | none: one 8-bar scene rebuilt | **intro 24 (pads only) · verse 20 · pre-chorus 8 · chorus 20 · breakdown 8 (piano + strings only) · chorus 20 in E major · outro 8 in E major, fading out** |
| Length | n/a | **108 bars = 4:00** (aimed for 4:00) |
| Key change | no | **up a whole step, D → E, for the last chorus and outro** |
| Chords | `Em7 A7 Dmaj7 Bm7` | verse `D Bm G A`, pre-chorus `G A Bm A`, chorus `G A D D`, last chorus `A B E E` |
| Instruments | the lofi set | **LD Core Kit, Electric Bass Raw, Ac Strings Orch (chords), Grand Piano (lead)** |
| Mood | ignored | brighter (hopeful), busier (triumphant) |
| Said it couldn't | nothing | no slap bass in Lite (Electric Bass Raw); gated reverb isn't a kit (LD Core Kit, hard snare); only two melodic parts, so no room for a separate pad |
| Time | 14.4 s (it only rebuilt one scene) | 121.1 s |

## Second round: no two takes alike

The rungs above came out structurally right but musically the same: one progression per style and
mode, one melody rhythm, one beat, one form, always the same key. `src/theory.rs` now rolls all of
that from fresh randomness on every take. The words still win.

| Choice | Before | Now |
|---|---|---|
| Harmony | one 4-chord loop per style, major or minor | 7 modes with 6 to 14 progressions each: borrowed chords, secondary dominants, ii-V, chromatic mediants. Sections use different ones |
| Chord speed | a chord a bar | a bar each, held two bars, two a bar, or speeding up |
| Cadences | none in particular | chorus, drop, outro and solo come home; verse, pre-chorus, bridge and breakdown end open |
| Melody | chord tones in two fixed rhythms | a motif, answered (repeat, sequence, inversion), highest near the section's end; sections raise, invert or stretch it |
| Beat | one pattern per style | the style's own plus 3 or 4 more, with ghost notes, three-against-four hats and fills that build (ambient has no extra ones) |
| Bass | one line per style | the style's line, pedal, walking, locked to the kick, or tresillo |
| Form | one | 7 or 8 per kind of style, rolled lengths, openings and endings |
| Key, tempo, sounds, chord and lead effects | fixed per style | rolled within the style |
| History | none | the last 60 takes are remembered (`takes.jsonl`, next to the memory file); one too close to them is rolled again |

Three takes of "make a house song" (offline):

| Take | Key and tempo | Chords | Form |
|---|---|---|---|
| 1 | G# minor, 129 | i bVI bVII i, held two bars | rondo: drop 12, verse 8, drop 12, bridge 8, drop 12, outro 8 |
| 2 | E harmonic minor, 122 | i iv V i | rondo: drop 12, verse 16, drop 12, bridge 12, drop 12, outro 8 |
| 3 | C# minor, 124 | i bVI bIII bVII | intro 16, verse 12, prechorus 8, drop 12, bridge 8, solo 8, outro 8 |

On L7 and L8 everything the brief spells out stays the same from take to take (form, length, key,
tempo, instruments, and L7's chords). The motif, groove, bass and voicing change, and so do L8's
chords.

This round ran **offline**: Live wasn't open, so the ladder composed all eight rungs three times
without sending them (`cargo test ladder_offline -- --ignored --nocapture`). Nothing here has been
played in Live or listened to. Tests check that 20 takes of a prompt differ, that strong beats
carry chord tones, that voices move smoothly and that sections end on their cadence.

Still open: chords written in the words use the key's own chord qualities; automation curves vary
only through the seed, as before; drum and bass effects stay the style's own.

## Third round: editing a song, and a wider palette

"It loops or takes ages after a song, and it can hardly edit one." Reproduced with a stand-in for
Live (`bench/fake-live.py`, which keeps tracks, clips and the timeline and answers at a fixed
speed), old build against new:

| Asked after a song | Before | Now |
|---|---|---|
| "make it darker" | 1 section of 6 rewritten, that scene fired and left looping, timeline out of date | every section and the timeline, no scene fired |
| "make the song busier" | a brand-new song in another style | the song made busier |
| "louder drums" | the verse built again | the mixer moves, no clip rewritten |
| "add a bridge" | a loose scene | a bridge in the song, before the outro |
| making the song | 37 s, 560 questions | 2.4 s, 433 questions (more sections) |

Causes: a change built only the verse and fired it; "make the song ..." was routed as a new song;
every question to Live first waited 50 ms or more for stale replies; each section loaded the
sidechain again; an earlier song's scene player kept running. The stand-in answers faster than
Live does, so its times compare the two builds; they aren't what Live will take.

"In A minor" was also read as "a min(ute)", which squeezed songs to about a minute and a half.

The palette: 43 more genres (over 90 in all), and for 76 of them `src/genres.rs` holds tempo
range, modes, progressions, drum patterns, bass movement, song shapes and swing. A request that
names nothing gets any style, usually with one of its genres; nothing falls back to lofi.

Wabi-sabi ("make a wabi-sabi song", "make it wabi sabi"): drifting time, uneven touch, missing
notes, drums that let go every eighth bar, worn tape on the chords and lead, endings that don't
close. Some takes roll it unasked, about one in eight outside dance styles.

Not verified: any of this in Live itself, or by ear.

## Still flattened (honest gaps)

| Wish | What happens | Why / next step |
|---|---|---|
| Per-section instruments ("piano" only in the breakdown) | one instrument per track for the whole song | Live tracks hold one instrument. Could be fixed with a second chords track or clip-level device switching |
| Per-section adjectives ("verse with soft drums", "soaring chorus") | only "X only / just X" and "long / short" are read per section | energy per section from adjectives is the obvious next step |
| Borrowed chords (major V in minor, bVII in major) | played with the key's own quality, and said so | needs chord quality per degree in `Spec.prog` |
| "vinyl crackle", "nostalgic", "cinematic" | not mapped (lofi already adds Some Dust) | an effects-wish table like the instrument one |
| Gated reverb, slap bass, brushes, saxophone | closest Lite sound, said out loud | Live Lite's library |
| Three or more melodic sounds | two melodic parts (chords, lead) | Live Lite's 8-track cap; a pad/texture track would fit within it |
| A short target with many sections | the squeeze can leave a 4-bar intro, bridge and outro (L7) | a minimum section length per kind |
| A one-word "beat" after a song | writes into scene 1, which can hold a song section | existing behaviour (the sketch's slot), not changed here |
| User-picked sounds stay | after the baseline L8 misroute, "Ambient Swells" stayed on the chords track for L1–L6 | by design: a sound that isn't one of the producer's own counts as the artist's choice |

## Timing

A song takes about 80–135 s, almost all of it OSC traffic: clips written note by note, sounds
loaded, knobs automated, then placed on the timeline. It grows with the number of sections (8
sections ≈ 134 s). A beat takes about 12 s.

## How to re-run

`python bench/composer-ladder.py all after` against a running Live with Lookout's AbletonOSC (a
scratch set: it writes songs into it and replaces `producer.json`, so back that up). It drives
`lookout-studio.exe --mcp` (set `LOOKOUT_EXE` to test another build) and writes
`bench/ladder-out/ladder-<tag>.json`. Unit tests for everything above: `src/brief.rs` (8),
`src/studio.rs` (routing), `src/automation.rs` (pre-chorus curves): `cargo test`.

Not verified: how the songs *sound*. These are structural checks of what reached Live, with no
listening test.
