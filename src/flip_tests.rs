use super::*;
use crate::producer::{parse_as, sketch};

fn take(text: &str, style: Style, seed: u64) -> Spec {
    let mut s = parse_as("8 bars", style, None);
    s.seed = seed;
    let mut r = Rand(seed);
    crate::theory::roll_music(&mut s, text, String::new(), None, &BTreeMap::new(), &[], &mut r);
    s
}

fn session(text: &str, style: Style) -> Session {
    let mut s: Session = serde_json::from_value(serde_json::json!({ "spec": serde_json::to_value(take(text, style, 5)).unwrap(), "slot": 0 })).unwrap();
    s.sections = vec![(0, "main".into())];
    s
}

#[test]
fn keys_are_read_from_names() {
    for (n, k) in [
        ("Chugged Arp Fmin 130 bpm", Some((5, Some(true)))),
        ("Electric Guitar Funky Wah G# Minor 115 bpm", Some((8, Some(true)))),
        ("Rhodes Dust BbMaj 115 bpm", Some((10, Some(false)))),
        ("Mority Dm 140 bpm", Some((2, Some(true)))),
        ("Guitar Loop Abmin 160 bpm", Some((8, Some(true)))),
        ("Synth Chords Cmin11 122 bpm", Some((0, Some(true)))),
        ("Beefy Chop F#", Some((6, None))),
        ("Vocal Patience Main", None),
        ("Dirty Herbie Chords 73 bpm", None),
        ("Atmos Dark Monkey", None),
    ] {
        assert_eq!(key_in(n), k, "{n}");
    }
}

#[test]
fn a_flip_is_a_hook_that_comes_back() {
    for seed in 0..60 {
        let mut s = take("flip a vocal sample", Style::House, seed);
        assert!(sample(&s).is_some());
        for way in 0..WAYS.len() as u8 {
            s.roll.as_mut().unwrap().flip = way;
            s.bars = 16;
            let v = play(&s, "drop");
            let bar = |a: f32| v.iter().filter(|n| n.start >= a - 0.01 && n.start < a + 7.9).map(|n| (n.pitch, ((n.start - a) * 8.0).round() as i32)).collect::<Vec<_>>();
            // (the second time it stops short, to leave a hole)
            let open = |v: Vec<(u8, i32)>| v.into_iter().filter(|x| x.1 < 52).collect::<Vec<_>>();
            assert_eq!(open(bar(0.0)), open(bar(8.0)), "{}: the hook repeats", WAYS[way as usize].name);
            assert!(bar(0.0).len() >= 4, "{}", WAYS[way as usize].name);
            assert!(v.windows(2).all(|w| w[0].start + w[0].dur <= w[1].start + 0.01), "one chop at a time");
            assert!(v.iter().all(|n| n.start + n.dur <= 64.01 && n.dur <= 1.01));
            // the verse only answers, so the drop has more of it
            assert!(play(&s, "verse").len() < v.len());
            assert!(!play(&s, "verse").iter().any(|n| n.start < 7.9));
        }
    }
}

#[test]
fn chops_land_on_the_chord() {
    let s = take("flip a vocal sample", Style::House, 3);
    // sixteen slices singing C sharp, in C sharp minor
    let h = Heard { slices: vec![Slice { level: 0.2, attack: 3.0, pitch: Some(61.0), beats: 0.0 }; 16], key: Some((1, Some(true))), db: None };
    let chops = pick(&h, 1);
    assert!(chops.iter().all(|c| *c < 16));
    let chord = |_: f32| vec![9u8, 0, 4];
    let notes = play(&s, "drop");
    let (played, moves) = tune(&notes, &h, &chops, &s, &chord);
    assert_eq!(played.len(), notes.len());
    assert!(played.iter().all(|n| (36..52).contains(&n.pitch)));
    assert!(moves.iter().all(|m| [9, 0, 4].contains(&((61 + m.1).rem_euclid(12)))), "{moves:?}");
    assert_eq!(moves[0].0, 0.0);
    assert!(moves.iter().all(|m| m.1.abs() <= 14), "{moves:?}");
    // drums keep their own pitch
    let d = Heard { slices: vec![Slice { level: 0.2, attack: 3.0, pitch: None, beats: 0.0 }; 16], key: None, db: None };
    let flat: Vec<Note> = notes.iter().map(|n| Note { pitch: 36 + (n.pitch - 36) % 12, ..*n }).collect();
    let mut s = s;
    s.roll.as_mut().unwrap().repitch = 0;
    assert_eq!(tune(&flat, &d, &chops, &s, &chord).1, vec![(0.0, 0)]);
}

#[test]
fn a_run_starts_where_something_happens() {
    let mut slices = vec![Slice { level: 0.001, attack: 1.0, pitch: None, beats: 0.0 }; 40];
    for i in [10, 11, 12, 13, 24, 25, 26, 27, 28] {
        slices[i] = Slice { level: 0.3, attack: 4.0, pitch: Some(60.0), beats: 0.0 };
    }
    for seed in 0..30 {
        let p = pick(&Heard { slices: slices.clone(), key: None, db: None }, seed);
        assert_eq!([p[1] - p[0], p[2] - p[0], p[3] - p[0]], [1, 2, 3]);
    }
    // one slice, or none, still gives twelve that exist
    assert_eq!(pick(&Heard { slices: vec![Slice::default()], key: None, db: None }, 1), [0; 12]);
    assert_eq!(pick(&Heard::default(), 1), [0; 12]);
}

#[test]
fn words_flip_it() {
    let mut s = session("no samples", Style::House);
    assert!(sample(&s.spec).is_none());
    assert!(direct(&mut s, "stutter the chords").0.is_empty());
    assert!(direct(&mut s, "flip the chords").0.is_empty());
    assert_eq!(direct(&mut s, "no sample").0, ["there's no sample in it"]);
    let (did, rest) = direct(&mut s, "add vocal chops and make it darker");
    assert!(did[0].starts_with("sample: ") && kind_of(&did[0][8..]) == Some('v'), "{did:?}");
    assert_eq!(rest.as_deref(), Some("make it darker"));
    let was = (s.spec.roll.clone().unwrap().flip, s.spec.roll.clone().unwrap().flip_seed);
    assert!(direct(&mut s, "flip it again").0[0].starts_with("a new flip of"));
    let r = s.spec.roll.clone().unwrap();
    assert!(r.flip != was.0 && r.flip_seed != was.1);
    let back = r.reverse;
    let did = direct(&mut s, if back { "play the sample forwards" } else { "reverse the sample" }).0;
    assert!(did[0].contains(if back { "forwards" } else { "backwards" }), "{did:?}");
    assert_eq!(direct(&mut s, if back { "play the sample forwards" } else { "reverse the sample" }).0, ["the sample is that way already"]);
    let old = sample(&s.spec).unwrap().to_string();
    direct(&mut s, "try another sample");
    assert_ne!(sample(&s.spec).unwrap(), old);
    assert!(direct(&mut s, "flip a guitar loop").0[0].starts_with("sample: "));
    assert_eq!(kind_of(bare(sample(&s.spec).unwrap())), Some('g'));
    direct(&mut s, "flip the chugged arp");
    assert_eq!(sample(&s.spec), Some("samples:Chugged Arp Fmin 130 bpm"));
    assert_eq!(direct(&mut s, "flip my choir recording").0[0], "sample: choir recording");
    assert_eq!(s.sounds["sample"], "user_library:choir recording");
    // the mix has its own words, and so do places in the song
    assert!(direct(&mut s, "turn the sample up").0.is_empty());
    assert!(direct(&mut s, "sample louder").0.is_empty());
    assert!(direct(&mut s, "no sample in the verse").0.is_empty());
    assert!(wants("speed garage with vocal chops in the drop") && !wants("drop the sample") && !wants("no samples please"));
    assert_eq!(direct(&mut s, "lose the sample").0, ["the sample is out"]);
    assert!(sample(&s.spec).is_none() && !s.sounds.contains_key("sample"));
}

#[test]
fn a_sample_goes_where_its_told_and_a_break_is_chopped_again() {
    let mut s = session("no samples", Style::House);
    let did = crate::producer::revise(&mut s, "vocal chops in the drop");
    assert!(did.iter().any(|d| d.starts_with("only in the drop")), "{did:?}");
    let plan = crate::producer::song_plan(&s.spec);
    for sec in &plan {
        assert_eq!(crate::shape::playing(sec, &s.spec).iter().any(|p| p == "sample"), sec.kind == "drop", "{}", sec.kind);
    }
    let sections = plan.len();
    let did = crate::producer::revise(&mut s, "add the sample to the breakdown");
    assert!(did[0].contains("breakdown") && !did[0].starts_with("new"), "{did:?}");
    let plan = crate::producer::song_plan(&s.spec);
    assert_eq!(plan.len(), sections);
    assert!(plan.iter().filter(|x| x.kind == "breakdown").all(|x| x.only.iter().any(|p| p == "sample")));
    let mut j = session("no samples", Style::Jungle);
    j.spec.breaks = true;
    let seed = j.spec.seed;
    assert_eq!(crate::producer::revise(&mut j, "chop the break differently"), ["the break, chopped another way"]);
    assert!(j.spec.seed == seed && sample(&j.spec).is_none(), "the rest of the song stays");
}

#[test]
fn a_new_song_puts_the_sample_where_its_told() {
    let sky = crate::sky::now();
    let where_in = |q: &str| {
        let s = crate::studio::compose(q, true, &sky, &[]).spec;
        assert!(sample(&s).is_some(), "{q}");
        crate::producer::song_plan(&s).iter().map(|x| (x.kind.clone(), crate::shape::playing(x, &s).iter().any(|p| p == "sample"))).collect::<Vec<_>>()
    };
    let v = where_in("make a speed garage song with vocal chops in the drop");
    assert!(v.iter().any(|x| x.1) && v.iter().all(|x| x.1 == (x.0 == "drop")), "{v:?}");
    let v = where_in("make a speed garage song with vocal chops and a big drop");
    assert!(v.iter().any(|x| x.1 && x.0 != "drop"), "{v:?}");
}

#[test]
fn bass_genres_go_by_their_own_names() {
    for (w, g) in [
        ("a speed garage track", "speed garage"), ("ukg", "uk garage"), ("post-dubstep", "future garage"), ("uplifting trance", "uplifting trance"), ("trance", "trance"),
        ("dark electro", "electro industrial"), ("old school EBM", "old school ebm"), ("riddim", "brostep"), ("bass house", "bass house"), ("new beat", "new beat"),
    ] {
        assert_eq!(crate::lingo::genre(w).map(|x| x.names[0]), Some(g), "{w}");
    }
    assert_eq!(crate::producer::parse_request("make an ebm track").style, Style::Ebm);
    assert_ne!(crate::producer::parse_request("a riddim for a dancehall singer").style, Style::Trap);
}

#[test]
fn it_cuts_where_the_notes_change() {
    // one unbroken voice that changes note at 0.5, 0.9 and 1.6 s
    let sr = 44100.0f32;
    let mut phase = 0.0f32;
    let x: Vec<f32> = (0..(sr * 2.4) as usize)
        .map(|i| {
            let t = i as f32 / sr;
            phase += if t < 0.5 { 220.0 } else if t < 0.9 { 293.7 } else if t < 1.6 { 246.9 } else { 329.6 } / sr;
            (1..6).map(|h| (phase * h as f32 * 6.2832).sin() / h as f32).sum::<f32>() * 0.2
        })
        .collect();
    let got = onsets(&x, sr);
    for want in [0.5f32, 0.9, 1.6] {
        assert!(got.iter().any(|g| (*g as f32 / sr - want).abs() < 0.05), "{want}: {got:?}");
    }
    assert!(got.len() <= 5, "{got:?}");
}

#[test]
fn a_vocal_sample_is_not_always_the_same_one() {
    let sky = crate::sky::now();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for _ in 0..60 {
        let s = crate::studio::compose("make a uk garage beat with a vocal sample, 8 bars", false, &sky, &[]).spec;
        *seen.entry(sample(&s).unwrap().to_string()).or_default() += 1;
    }
    assert!(seen.len() >= 7 && seen.values().all(|n| *n <= 20), "{seen:?}");
}

/// How well the listening names the keys that Live's own loops are labelled with.
#[test]
#[ignore]
fn hears_the_loops() {
    let root = std::env::var("LOOPS").unwrap();
    let mut files = Vec::new();
    for d in ["Vocal", "Synth", "Keys", "Guitar"] {
        files.extend(std::fs::read_dir(format!("{root}/{d}")).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "wav" || e == "aif")));
    }
    let (mut right, mut near, mut all) = (0, 0, 0);
    for f in files {
        let name = f.file_stem().unwrap().to_string_lossy().to_string();
        let Ok((x, sr)) = crate::breaks::read_audio(&f) else { println!("unreadable {name}"); continue };
        let bpm = name.split_whitespace().rev().nth(1).and_then(|b| b.parse::<f32>().ok()).unwrap_or(120.0);
        let step = (sr * 30.0 / bpm) as usize;
        let starts: Vec<usize> = (0..x.len() / step).map(|i| i * step).collect();
        let t = std::time::Instant::now();
        let h = hear("?", &x, sr, &starts, 8.0);
        let took = t.elapsed().as_millis();
        let clear = h.slices.iter().filter(|s| s.pitch.is_some()).count();
        let want = key_in(&name);
        if let (Some(w), Some(k)) = (want, h.key) {
            all += 1;
            // a loop labelled with a letter only is right if that's the home note
            right += i32::from(k.0 == w.0 && (w.1.is_none() || w.1 == k.1));
            let same = |k: (u8, Option<bool>)| if k.1 == Some(true) { (k.0 + 3) % 12 } else { k.0 };
            near += i32::from(k.0 == w.0 || w.1.is_some() && same(k) == same(w));
        }
        println!("{name}: {} slices, {clear} pitched, heard {:?}, labelled {want:?}, picks {:?}, {took} ms", h.slices.len(), h.key, pick(&h, 1));
    }
    println!("{right} exact, {near} same notes or same home, of {all} it was sure of");
}

/// Takes to read.
#[test]
#[ignore]
fn takes_to_read() {
    let words = std::env::var("TAKE").unwrap_or("uk garage".into());
    for seed in 0..4u64 {
        let mut s = crate::producer::parse_request(&words);
        let mut r = Rand(seed * 77 + 1);
        s.seed = r.next();
        let g = crate::lingo::genre(&words).map(|g| g.names[0]);
        crate::theory::roll_music(&mut s, &words, String::new(), g, &BTreeMap::new(), &[], &mut r);
        println!("\n{}", crate::theory::describe(&s));
        s.bars = 4;
        s.energy = 0;
        let mut sk = sketch(&s);
        sk.parts.push(crate::producer::Part { name: "sample", notes: play(&s, "drop") });
        for p in sk.parts.iter().filter(|p| ["drums", "bass", "sample"].contains(&p.name)) {
            let mut keys: Vec<u8> = p.notes.iter().map(|n| n.pitch).collect();
            keys.sort();
            keys.dedup();
            for k in keys.into_iter().rev() {
                let mut row = vec!['.'; 64];
                for n in p.notes.iter().filter(|n| n.pitch == k) {
                    let a = ((n.start * 4.0 + 0.1) as usize).min(63);
                    row[a] = 'X';
                    ((a + 1)..((n.start + n.dur) * 4.0 - 0.1).ceil() as usize).filter(|i| *i < 64).for_each(|i| row[i] = '=');
                }
                println!("{:>6} {k:>3} {}", p.name, row.chunks(16).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("|"));
            }
        }
    }
}
