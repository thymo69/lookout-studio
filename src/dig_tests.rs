use super::*;
use crate::producer::parse_request;

/// A library made up on the spot: files are real, names are invented.
fn library(tag: &str) -> Vec<Item> {
    let dir = std::env::temp_dir().join(format!("lookout-dig-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut out: Vec<Item> = Vec::new();
    let mut add = |pack: &str, name: &str, kind: &str, tag: &str, secs: f32, hz: f32, f: &dyn Fn(&mut Item)| {
        let n = out.len() as u64 + 1;
        let file = dir.join(format!("{pack}-{name}.wav"));
        let mut w = hound::WavWriter::create(&file, hound::WavSpec { channels: 1, sample_rate: 22050, bits_per_sample: 16, sample_format: hound::SampleFormat::Int }).unwrap();
        for i in 0..(secs * 22050.0) as usize {
            let t = i as f32 / 22050.0;
            w.write_sample(((t * hz * std::f32::consts::TAU).sin() * (-3.0 * t / secs).exp() * 12000.0) as i16).unwrap();
        }
        w.finalize().unwrap();
        let mut it = Item { path: file.to_string_lossy().replace('\\', "/"), kind: kind.into(), sure: 1.0, secs, tags: vec![tag.into()], print: n * 0x0101_0101, ..Default::default() };
        f(&mut it);
        out.push(it);
    };
    for (pack, tag) in [("Hard", "hardstyle"), ("Room", "acoustic")] {
        for (k, hz) in [("kick", 60.0), ("snare", 300.0), ("hat", 7000.0), ("openhat", 6000.0), ("tom", 100.0), ("tom", 160.0), ("cymbal", 5000.0)] {
            add(pack, &format!("{k}{hz}"), k, tag, 0.3, hz, &|i| i.pitch = Some(crate::live::hz_to_midi(hz)));
        }
    }
    for (name, bpm) in [("Slow Break", 90.0), ("Night Break", 160.0)] {
        add("Jungle", name, "drumloop", "jungle", 8.0 * 60.0 / bpm, 200.0, &|i| (i.beats, i.grid) = (Some(8.0), 0.9));
    }
    add("Jungle", "Tone", "stab", "jungle", 0.5, 440.0, &|i| i.pitch = Some(69.0));
    add("Jungle", "Chord", "stab", "jungle", 0.5, 440.0, &|i| (i.key, i.triad) = (Some((9, Some(true))), 0.9));
    out
}

#[test]
fn a_kit_is_whole_and_stays_the_same() {
    // the temporary folder's own path is not a pack: make the folders the sets are found by
    let mut lib = library("kit");
    let real: Vec<String> = lib.iter().map(|i| i.path.clone()).collect();
    lib.iter_mut().for_each(|i| i.path = format!("{}/{}", if i.path.contains("Hard-") { "Hard" } else if i.path.contains("Room-") { "Room" } else { "Jungle" }, i.name().to_string() + ".wav"));
    let spec = parse_request("a gabber beat at 170");
    for n in 0..20 {
        let l = kit_label(&lib, &spec, "gabber", &[], &mut Rand(n)).unwrap();
        assert!(l.starts_with("Kit Hard x"), "{l}: gabber gets the hard kicks");
        let id = id_in(&l).unwrap().to_string();
        let (a, b) = (kit(&lib, &id).unwrap(), kit(&lib, &id).unwrap());
        assert_eq!(a.iter().map(|i| i.map(|i| i.print)).collect::<Vec<_>>(), b.iter().map(|i| i.map(|i| i.print)).collect::<Vec<_>>());
        assert_eq!(a[0].unwrap().kind, "kick");
        assert_eq!(a[2].unwrap().kind, "snare");
        assert_eq!(a[6].unwrap().kind, "hat");
        assert_eq!(a[10].unwrap().kind, "openhat");
        assert!(a[5].unwrap().pitch <= a[7].unwrap().pitch, "toms go up");
    }
    assert!(kit_label(&lib, &spec, "swing jazz", &[], &mut Rand(3)).unwrap().starts_with("Kit Room"));
    // the file: every pad where its key is
    lib.iter_mut().zip(real).for_each(|(i, p)| i.path = p);
    let starts = pad_starts();
    assert_eq!((starts.len(), starts[0], starts[1]), (16, 0, 35280));
}

#[test]
fn a_break_is_turned_to_the_tempo() {
    let lib = library("break");
    let mut spec = parse_request("jungle at 170");
    spec.bpm = 170.0;
    let mut seen = BTreeSet::new();
    for n in 0..30 {
        let l = pick_from(&lib, &spec, "break", &[], &[], &mut Rand(n)).unwrap();
        assert_eq!(tempo_in(&l), Some(170.0));
        // eight beats at 170, whatever it was; 90 counts as 180
        let x = bake(&lib, &l).unwrap();
        let beats = x.len() as f32 / SR * 170.0 / 60.0;
        assert!((beats - beats.round()).abs() < 0.01 && beats as usize >= 7, "{l}: {beats}");
        seen.insert(plain(&l));
    }
    assert_eq!(seen.len(), 2, "{seen:?}");
    // the one just used isn't used again
    let l = pick_from(&lib, &spec, "break", &[], &[], &mut Rand(1)).unwrap();
    assert!((0..20).all(|n| pick_from(&lib, &spec, "break", &[], &[l.clone()], &mut Rand(n)).unwrap() != l));
}

#[test]
fn hits_are_tuned_and_chords_get_one_key() {
    let lib = library("tune");
    let by = |n: &str| lib.iter().find(|i| i.path.ends_with(n)).unwrap();
    assert_eq!(tuning(by("Tone.wav")), -900.0);
    assert_eq!(tuning(by("Chord.wav")), 300.0); // up to C
    // A minor over an E, then F major: one key each, the root
    let note = |pitch, start| Note { pitch, start, dur: 1.0, vel: 90 };
    let k = one_key(&[note(64, 0.0), note(69, 0.01), note(72, 0.0), note(65, 4.0), note(69, 4.0), note(72, 4.0)]);
    assert_eq!(k.iter().map(|n| (n.pitch % 12, n.start.round())).collect::<Vec<_>>(), [(9, 0.0), (5, 4.0)]);
}

#[test]
fn takes_use_them_unless_told_not_to() {
    let lib = library("roll");
    let used = |words: &str| (0..40u64).filter(|n| {
        let mut spec = parse_request(words);
        let mut r = Rand(*n);
        spec.seed = r.next();
        crate::theory::roll_music(&mut spec, words, String::new(), None, &Default::default(), &[], &mut r);
        roll_from(&lib, &mut spec, words, &Default::default(), &[]);
        spec.roll.as_ref().unwrap().sounds.get("break").is_some_and(|s| s.starts_with("mine:"))
    }).count();
    assert!(used("jungle at 165") >= 30);
    assert_eq!(used("jungle at 165 with my breaks"), 40);
    assert_eq!(used("jungle at 165, stock sounds"), 0);
}

#[test]
fn stock_sounds_go_where_they_are_asked() {
    let left = |words: &str| {
        let mut s = Session::new(parse_request("jungle"), 0);
        for p in ["drums", "bass", "sample"] {
            s.sounds.insert(p.into(), "mine:Thing x1a2b3c4d".into());
        }
        direct(&mut s, words);
        s.sounds.into_keys().collect::<Vec<_>>()
    };
    assert_eq!(left("stock sounds on the drums"), ["bass", "sample"]);
    assert!(left("back to stock sounds").is_empty());
    assert!(left("none of my samples, please").is_empty());
}

#[test]
fn ids_are_for_lookout_not_for_people() {
    assert_eq!(clean("drums: Kit Funk x1a2b3c4d, next x marks x12"), "drums: Kit Funk, next x marks x12");
    assert_eq!(plain("Night Break at 172 x1a2b3c4d"), "Night Break at 172");
    assert_eq!(at_tempo("Night Break at 172 x1a2b3c4d", 168.0), "Night Break at 168 x1a2b3c4d");
    assert_eq!(at_tempo("Look at Me x1a2b3c4d", 168.0), "Look at Me x1a2b3c4d");
    assert!(ours("Deep Bass x0a1b2c3d Am") && !ours("Break Funky 102 bpm"));
}

/// Takes from a real library: what each genre reaches for, and that every copy can be made.
/// `LOOKOUT_INDEX=… LOOKOUT_SAMPLES=… cargo test --release from_the_real -- --ignored --nocapture`
#[test]
#[ignore]
fn from_the_real_library() {
    let lib = samples::known();
    for words in ["jungle", "a uk garage beat", "a house beat", "a boom bap beat", "a trap beat", "a jazz beat", "a gabber beat", "a chiptune beat", "a rock beat", "dark techno", "an ambient piece"] {
        let (mut had, mut used): (BTreeMap<&str, Vec<String>>, Vec<String>) = Default::default();
        for n in 0..12u64 {
            let mut spec = parse_request(words);
            let mut r = Rand(n * 77 + 5);
            spec.seed = r.next();
            let gn = crate::lingo::genre(words).map(|g| g.names[0]);
            crate::theory::roll_music(&mut spec, words, String::new(), gn, &Default::default(), &[], &mut r);
            for p in PARTS.iter().filter(|p| **p != "break" || spec.breaks) {
                let Some(s) = pick_from(&lib, &spec, p, &['v', 'k', 's'], &used, &mut r) else { continue };
                let x = bake(&lib, &s).unwrap_or_else(|e| panic!("{s}: {e}"));
                assert!(peak(&x) > 0.001 && x.iter().flatten().all(|v| v.is_finite()), "{s}");
                used.push(s.clone());
                had.entry(p).or_default().push(plain(&s));
            }
        }
        println!("{words}");
        for (p, v) in had {
            println!("  {p}: {} takes, {} different: {}", v.len(), v.iter().collect::<BTreeSet<_>>().len(), v.iter().take(5).cloned().collect::<Vec<_>>().join(" | "));
        }
    }
    // do the kits' hits sit where the keys expect them, and do breaks have kicks and snares?
    let spec = parse_request("jungle at 170");
    let (mut kicks, mut snares, mut breaks) = (0, 0, 0);
    for n in 0..60 {
        let l = pick_from(&lib, &spec, "break", &[], &[], &mut Rand(n)).unwrap();
        let x: Vec<f32> = bake(&lib, &l).unwrap().iter().map(|s| (s[0] + s[1]) / 2.0).collect();
        let step = 15.0 / tempo_in(&l).unwrap() * SR;
        let starts: Vec<usize> = (0..(x.len() as f32 / step).round() as usize).map(|n| (n as f32 * step) as usize).collect();
        let roles = crate::breaks::classify(&crate::breaks::measure(&x, SR, &starts));
        let c = |r| roles.iter().filter(|x| **x == r).count();
        kicks += (c(crate::breaks::Role::Kick) > 0) as usize;
        snares += (c(crate::breaks::Role::Snare) > 0) as usize;
        breaks += (roles.first() == Some(&crate::breaks::Role::Kick)) as usize;
    }
    println!("of 60 breaks: {kicks} with kicks, {snares} with snares, {breaks} start on a kick");
}

/// `LOOKOUT_INDEX=… cargo test --release basses_from_the_real -- --ignored --nocapture`
#[test]
#[ignore]
fn basses_from_the_real_library() {
    let lib = samples::known();
    let mut spec = parse_request("jungle");
    crate::theory::roll_music(&mut spec, "jungle", String::new(), None, &Default::default(), &[], &mut Rand(3));
    for kind in [crate::bass::REESE, crate::bass::ROLLING] {
        spec.roll.as_mut().unwrap().bass = kind;
        let v: std::collections::BTreeSet<String> = (0..60).filter_map(|n| pick_from(&lib, &spec, "bass", &[], &[], &mut Rand(n * 91 + 1))).map(|s| plain(&s)).collect();
        println!("{}: {v:?}", crate::bass::name(kind));
        assert!(!v.is_empty() && !v.iter().any(|s| s.to_lowercase().contains("stab")));
    }
}

#[test]
fn a_bass_is_low_and_one_note() {
    let dir = std::env::temp_dir().join(format!("lookout-deep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let make = |name: &str, hz: &dyn Fn(f32) -> f32| {
        let file = dir.join(format!("{name}.wav"));
        let mut w = hound::WavWriter::create(&file, hound::WavSpec { channels: 1, sample_rate: 44100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int }).unwrap();
        let mut at = 0.0f32;
        for i in 0..66150 {
            at += hz(i as f32 / 44100.0) / 44100.0;
            w.write_sample(((at * std::f32::consts::TAU).sin() * 12000.0) as i16).unwrap();
        }
        w.finalize().unwrap();
        Item { path: file.to_string_lossy().replace('\\', "/"), kind: "bass".into(), secs: 1.5, ..Default::default() }
    };
    assert!(deep(&make("sub", &|_| 55.0)));
    // tuned by its pitch, even when its overtones look like a chord
    let odd = Item { kind: "bass".into(), pitch: Some(39.4), key: Some((3, Some(false))), triad: 0.72, ..Default::default() };
    assert!((tuning(&odd) - 2060.0).abs() < 1.0);
    assert!(!deep(&make("stab", &|_| 440.0)));
    assert!(!deep(&make("phrase", &|t| if t < 0.7 { 55.0 } else { 73.4 })));
}

#[test]
fn the_part_decides_between_a_sample_and_a_synth() {
    let roll = |words: &str| {
        let mut spec = parse_request(words);
        crate::theory::roll_music(&mut spec, words, String::new(), None, &Default::default(), &[], &mut Rand(3));
        spec
    };
    let mut spec = roll("jungle");
    let lean = |spec: &mut Spec, line: u8| {
        spec.roll.as_mut().unwrap().bass = line;
        leaning(spec, "bass").0
    };
    assert!(lean(&mut spec, crate::bass::REESE) < 0.25, "a long note has to move");
    assert!(lean(&mut spec, crate::bass::OFFBEAT) > 0.6, "a short one can be a hit");
    assert_eq!(leaning(&spec, "chords").0, 0.0, "jungle holds its chords");
    // stabs: one shape can be a recording, several can't
    let mut spec = roll("house");
    let r = spec.roll.as_mut().unwrap();
    (r.color, r.sevenths, r.pace, r.comp, r.cadence, r.to) = (0, false, 0, 0, 0, 0);
    let (one, two) = if r.mode.minor() { ("i i i i", "i bVI iv bVII") } else { ("I I I I", "I vi IV ii") };
    r.prog = one.into();
    let same = leaning(&spec, "chords").0;
    spec.roll.as_mut().unwrap().prog = two.into();
    assert!(same > leaning(&spec, "chords").0 + 0.15);
    // and it says so
    let r = spec.roll.as_mut().unwrap();
    r.bass = crate::bass::OFFBEAT;
    r.sounds.insert("bass".into(), "mine:Thing x1a2b3c4d".into());
    assert!(whys(&spec).unwrap().contains("a sample for the bass (short notes"));
}

/// What each genre ends up with: `LOOKOUT_INDEX=… cargo test --release who_plays_what -- --ignored --nocapture`
#[test]
#[ignore]
fn who_plays_what() {
    let t0 = std::time::Instant::now();
    let parts = ["drums", "break", "sample", "bass", "chords", "lead"];
    for words in ["jungle", "a uk garage song", "a house song", "hardstyle", "a boom bap beat", "a trap beat", "dubstep", "dark techno", "a synthwave song", "a pop song", "a jazz song", "ambient"] {
        let gn = crate::lingo::genre(words).map(|g| g.names[0]);
        let (mut mine, mut of): (BTreeMap<&str, usize>, BTreeMap<&str, usize>) = Default::default();
        let mut basses = BTreeSet::new();
        for n in 0..20u64 {
            let mut spec = parse_request(words);
            let mut r = Rand(n * 77 + 5);
            spec.seed = r.next();
            crate::theory::roll_music(&mut spec, words, String::new(), gn, &Default::default(), &[], &mut r);
            let roll = spec.roll.as_ref().unwrap();
            for p in parts.iter().filter(|p| **p != "break" || spec.breaks) {
                let Some(s) = roll.sounds.get(*p) else { continue };
                *of.entry(p).or_default() += 1;
                *mine.entry(p).or_default() += s.starts_with("mine:") as usize;
                if *p == "bass" {
                    basses.insert(format!("{}: {}{}", crate::bass::name(roll.bass), if s.starts_with("mine:") { "*" } else { "" }, plain(s)));
                }
            }
        }
        println!("{words}: {}", parts.iter().filter_map(|p| Some(format!("{p} {}/{}", mine.get(p)?, of[p]))).collect::<Vec<_>>().join(", "));
        println!("    {}", basses.into_iter().take(7).collect::<Vec<_>>().join(" | "));
    }
    println!("{:?} for 240 takes", t0.elapsed());
}

#[test]
fn a_ringing_hat_stays_under_the_kick() {
    let lib = library("balance");
    let mut lib: Vec<Item> = lib.into_iter().filter(|i| i.path.contains("Hard-")).collect();
    // one folder, one drum set
    let dir = std::env::temp_dir().join(format!("lookout-balance-{}", std::process::id())).join("Hard");
    std::fs::create_dir_all(&dir).unwrap();
    for i in lib.iter_mut() {
        let to = dir.join(format!("{}.wav", i.name().rsplit('-').next().unwrap()));
        std::fs::copy(&i.path, &to).unwrap();
        i.path = to.to_string_lossy().replace('\\', "/");
    }
    let spec = parse_request("a gabber beat at 170");
    let x = bake(&lib, &kit_label(&lib, &spec, "gabber", &[], &mut Rand(1)).unwrap()).unwrap();
    let starts = pad_starts();
    let pad = |n: usize| &x[starts[n]..starts[n + 1]];
    let db = |v: f32| 20.0 * v.log10();
    assert!(db(heard(pad(6))) < -27.5 && db(heard(pad(10))) < -27.5, "hats {} {}", db(heard(pad(6))), db(heard(pad(10))));
    assert!(db(loudest(pad(0))) > -12.0, "the kick is as it was");
}
