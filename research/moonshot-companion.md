# Lookout as a musician's companion: roadmap

Written 2026-12-21. The aim: a bandmate that has taste, remembers yours, listens, and never
plays the same song twice. Everything local and free.

## Where it stands

It writes songs from words (modes, progressions, drum patterns, forms, over 90 genres), edits them in place and
avoids repeating recent takes. It listens back, learns from what you pick, explains the open song and
studies references (steps 1, 2, 6 and 7 below). Listening, measuring and explaining have run in Live itself.
Nobody has checked the music by ear.

## Done now: choosing instruments

`src/palette.rs` holds 791 of Live 12 Lite's sounds and kits (about 150 were in use before).
A sound is chosen by:

- the part's job (which families can play it) and whether the chords are held or stabbed
- played or electronic, following the genre's own instruments
- mood, energy, era, and wabi-sabi (worn sounds)
- the rest of the band: a melody over pads speaks, it isn't another pad
- what the last dozen takes used

The genre's signature sound still turns up about half the time. Played instruments get notes in
their real range and lengths a player could hold. Presets that play a whole chord from one key get
one key (they used to get full chords on top of chords).

"use surge xt for the lead" asks for a plugin; "use my felt piano for the chords" asks for a preset
saved in the User Library.

Limits: until "learn the sounds" has run, character is read from preset names, not sound. The ranges are general knowledge.
Plugins open on their default patch, since Live's browser does not list VST3 presets. The
way round is to save a favourite patch as an Instrument Rack in the User Library and ask for "my ...".

## Free instruments worth adding

Live 12 Lite takes VST2 and VST3 plugins. Versions and licences below were read from each GitHub
project on 2026-12-21 unless marked.

| Instrument | Good for | Licence |
|---|---|---|
| Surge XT 1.4.0 | almost any synth part; the first one to get | GPL-3.0 |
| Dexed 1.1.1 | FM: 80s electric pianos, bells, basses (loads DX7 patches) | GPL-3.0 |
| sfizz 1.2.3 + VSCO 2 Community Edition | real orchestra: strings, winds, brass | BSD-2-Clause + CC0 |
| Odin 2 2.4.2 | thick analog-style leads and pads | GPL-3.0 |
| Six Sines 1.2.1 | modern FM | MIT |
| Cardinal 26.02 | modular, generative textures | GPL-3.0 |
| Shortcircuit XT | sampler | MIT, still a beta |
| Vital | wavetables: future bass, dubstep, trance | basic version free, extra presets paid; source GPL-3.0, last pushed 2023 |

Not recommended: Spitfire LABS (reported retired on 2026-10-31, packs moved to Splice, account
needed). Not checked: terms for Decent Sampler, Pianobook, BBC SO Discover.

## Free Ableton Packs that list a Lite edition

From the "Free" filter on ableton.com/packs, requirements read from each page. All are older packs;
downloading needs an Ableton account.

| Pack | What | Needs | Size (MB) |
|---|---|---|---|
| Singularities | instruments built on single samples | Live 10 Lite | 110 |
| Vibrations | loops and samples | Live 10 Lite | 740 |
| Recording Hybrid Kit | a recorded acoustic kit | Live 9 Lite | 444 |
| Break Selection | vintage drum breaks | Live 9 Lite | 267 |
| Beat Selection | 410 drum loops | Live 9 Lite | 485 |
| Solid Sounds | loops and presets, many styles | Live 9 Lite | 295 |
| Mad Beatz (KJ Sawka) | drum and bass loops | Live 9 Lite | 452 |

The other three don't list Lite: 64 Pad Lab and DM ARP 2600 Drums need Intro, Stray Cats needs
Standard and Max for Live.

## The moonshot, in order

1. **Hear itself.** Record each part after it is written; measure loudness, brightness, masking
   between bass and kick, and silence. Fix what is off before saying "done". The same recording
   can measure all 791 sounds once, replacing guesses from names with facts.
   Done when: every sound has measured brightness, attack and length, and a muddy mix is caught.
   *Built* (`src/ears.rs`): after a song or a change it listens along without touching playback, moves a
   fader that is off (never one you moved), replaces a sound that stays silent, and warns about mud and
   clipping. "fix the mix" solos each part and also corrects the low end. "learn the sounds" plays each
   sound once and measures it: about 45 minutes for all, in as many goes as you like.
   Run on the real library 2026-12-21: all 790 sounds, none silent, 10 that play a chord from one key.
   With it, chords for "dark techno" average 940 Hz instead of 1430, for "bright pop" 1710 instead of 1250.
   *Left:* set the mud line against real mixes.
2. **Learn your taste.** Two versions, you pick one; thumbs up or down on a take or a sound. Weights in
   the palette move with it, kept in a local file you can read and reset.
   Done when: after 20 choices its picks beat the untrained ones in a blind test with you.
   *Built* (`src/taste.rs`): "give me two versions", "b", "pick b", "I love this", "I hate the bass",
   "what's my taste", "reset my taste". It guesses each choice first and reports how often it was right.
   With a simulated listener, 20 choices are enough to beat untrained picks. *Left:* the blind test with you.
3. **An arranger.** Up to four melodic parts (counter-melody, texture) inside Lite's 8 tracks, an instrument
   that changes per section, "make only the chorus darker".
4. **Play along.** Listen to you live, follow key and tempo, answer with bass or drums. The ears
   (pitch, key, chords) already exist.
5. **Start from your idea.** Hum or play eight bars and it builds the song around them, keeping
   your tune.
6. **Teach.** "Why does this chord work?", answered about the song that is open, with one thing to try.
   *Built* (`src/teach.rs`): chords, bass, melody, drums, scale, sounds and form, from rules, no model.
7. **Study references.** Point it at a song you like: it takes tempo, form, density and tone, not the tune.
   *Built* (`src/reference.rs`): "study C:\music\song.mp3", then "make a song like <its name>".
   *Left:* try it on real records; so far only made-up tracks.

Next: 3 (the arranger).
