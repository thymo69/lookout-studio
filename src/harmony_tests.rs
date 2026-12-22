use super::*;
use crate::producer::{parse_as, revise, section_spec, sketch, song_plan, Style};
use crate::theory::{harmony, melody, numeral, roll_music};

fn take(style: Style, k: u64) -> Spec {
    let mut s = parse_as("8 bars", style, None);
    s.seed = k;
    s.root = (k % 12) as u8;
    s.lead = true;
    roll_music(&mut s, "", String::new(), None, &Default::default(), &[], &mut Rand(k));
    s.roll.as_mut().unwrap().wabi = false;
    s
}

fn song(prog: &str, mode: Mode, root: u8) -> Session {
    let mut s = take(Style::Pop, 4);
    (s.root, s.minor) = (root, mode.minor());
    let r = s.roll.as_mut().unwrap();
    (r.mode, r.prog, r.pace, r.sevenths, r.color, r.close, r.slash, r.lean, r.genre) = (mode, prog.into(), 0, false, 0, 0, false, false, String::new());
    r.moves.clear();
    let mut sess = Session::new(s, 0);
    sess.spec.form = song_plan(&sess.spec);
    sess.song = song_plan(&sess.spec).iter().enumerate().map(|(i, x)| (i, x.bars as f32 * 4.0)).collect();
    sess.spec.form.iter_mut().for_each(|s| s.lift = 0);
    sess
}

fn chord(n: &str, level: u8, mode: Mode) -> String {
    let mut s = song("I", mode, 0).spec;
    s.minor = mode.minor();
    spell_chord(n, &notes(n, 0, mode, level, false), &s).0
}

#[test]
fn chords_carry_what_the_scale_has_room_for() {
    for (n, level, mode, want) in [
        ("I", 1, Mode::Ionian, "Cmaj7"), ("ii", 2, Mode::Ionian, "Dm9"), ("V", 2, Mode::Ionian, "G9"), ("V", 3, Mode::Ionian, "G13"),
        // the third chord has no natural ninth in the key
        ("iii", 2, Mode::Ionian, "Em7"), ("I", 1, Mode::Mixolydian, "C7"), ("i", 2, Mode::Phrygian, "Cm7"), ("i", 3, Mode::Dorian, "Cm11"),
        // a dominant going to minor takes the flat ninth
        ("V", 2, Mode::HarmonicMinor, "G7b9"), ("V/vi", 2, Mode::Ionian, "E7b9"), ("V/IV", 2, Mode::Ionian, "C9"),
        ("ii°", 1, Mode::HarmonicMinor, "Dm7b5"), ("bII7", 0, Mode::Ionian, "Db7"), ("V7sus4", 2, Mode::Ionian, "G7sus4"), ("vii°", 1, Mode::HarmonicMinor, "Bdim7"), ("bVII", 2, Mode::Ionian, "Bb9"), ("bVII", 1, Mode::Mixolydian, "Bbmaj7"), ("iv", 1, Mode::Ionian, "Fm7"), ("I", 0, Mode::Ionian, "C"),
    ] {
        assert_eq!(chord(n, level, mode), want, "{n} at {level} in {}", mode.name());
    }
    assert_eq!(numeral("V7sus4"), Some((7, [0, 5, 7])));
    assert_eq!(read("bII7/vi").map(|x| x.semis), Some(10));
    assert!(read("hello").is_none() && read("I'm").is_none() && read("iV").is_none());
}

#[test]
fn names_are_spelled_by_the_key() {
    let c = song("I", Mode::Ionian, 0).spec;
    let (name, n) = spell_chord("V/vi", &notes("V/vi", 0, Mode::Ionian, 1, false), &c);
    assert_eq!((name.as_str(), n.join(" ").as_str()), ("E7", "E G# B D"));
    assert_eq!(spell_chord("iv", &[5, 8, 0], &c).1.join(" "), "F Ab C");
    let a = song("i", Mode::Aeolian, 9).spec;
    assert_eq!(spelled(8, &a), "G#");
    let f = song("i", Mode::Aeolian, 5).spec;
    assert_eq!(spell_chord("bVI", &notes("bVI", 5, Mode::Aeolian, 0, false), &f).1.join(" "), "Db F Ab");
    // a chord's name reads back as the chord
    for k in 0..200 {
        let s = take(Style::ALL[k as usize % 13], k);
        for b in harmony(&s).unwrap() {
            let name = producer::chord_name(&b.first);
            let mut back = producer::chord_pcs_from_name(&name).unwrap();
            let mut was = b.first.clone();
            back.sort();
            was.sort();
            assert_eq!(back, was, "{name}");
        }
    }
}

#[test]
fn the_scale_follows_the_chord() {
    let minor = Mode::Aeolian.scale();
    // G7 in C minor: B for B flat, and nothing else
    assert_eq!(over(minor, 0, &[7, 11, 2, 5]), [0, 2, 3, 5, 7, 8, 11]);
    // F minor in C major: A flat for A
    assert_eq!(over(Mode::Ionian.scale(), 0, &[5, 8, 0]), [0, 2, 4, 5, 7, 8, 11]);
    // D7 in C major: F sharp for F
    assert_eq!(over(Mode::Ionian.scale(), 0, &[2, 6, 9, 0]), [0, 2, 4, 6, 7, 9, 11]);
    // the tune never sits a semitone from the chord's third while the chord isn't in the key
    for k in 0..400 {
        let s = take(Style::ALL[k as usize % 13], k);
        for (bar, c) in harmony(&s).unwrap().iter().enumerate() {
            for (p, at, _) in melody(s.roll.as_ref().unwrap(), &s, bar, c) {
                let pcs = if at >= 2.0 { c.second.as_ref().unwrap_or(&c.first) } else { &c.first };
                let bent = over(s.scale(), s.root, pcs);
                assert!(pcs.contains(&(p % 12)) || bent.iter().any(|x| (x + s.root as i32 - p as i32).rem_euclid(12) == 0), "{p} over {pcs:?}");
            }
        }
    }
}

#[test]
fn composed_progressions_go_somewhere() {
    for m in Mode::ALL {
        let mut seen = std::collections::BTreeSet::new();
        for k in 0..300 {
            let p = compose(m, &mut Rand(k));
            let v: Vec<&str> = p.split(' ').collect();
            assert!([4, 8].contains(&v.len()) && v.iter().all(|n| read(n).is_some()), "{p}");
            assert!(v.contains(&m.home()), "{}: {p}", m.name());
            assert!(v.windows(2).all(|w| w[0] != w[1]), "{}: {p}", m.name());
            seen.insert(p);
        }
        assert!(seen.len() >= 12, "{}: {} progressions", m.name(), seen.len());
    }
}

#[test]
fn substitutions_are_the_real_thing() {
    let with = |p: &str, m: &str, mode| apply(&p.split(' ').map(String::from).collect::<Vec<_>>(), m, mode).map(|v| v.join(" "));
    assert_eq!(with("I V vi IV", "secondary", Mode::Ionian).as_deref(), Some("I V/vi vi IV"));
    assert_eq!(with("I IV ii V", "secondary", Mode::Ionian).as_deref(), Some("I V/ii ii V"));
    assert_eq!(with("ii V I vi", "tritone", Mode::Ionian).as_deref(), Some("ii bII7 I vi"));
    assert_eq!(with("I vi ii V", "tritone", Mode::Ionian).as_deref(), Some("I vi ii bII7"));
    assert_eq!(with("I V vi IV", "borrowed", Mode::Ionian).as_deref(), Some("I V vi iv"));
    assert_eq!(with("I IV vi V", "sus", Mode::Ionian).as_deref(), Some("I IV vi V7sus4"));
    assert_eq!(with("i bVI bIII bVII", "twofive", Mode::Aeolian).as_deref(), Some("i bVI ii° V"));
    // home, the first chord, is never taken away
    for m in Mode::ALL {
        for k in 0..100 {
            let p = compose(m, &mut Rand(k));
            for x in MOVES {
                if let Some(v) = with(&p, x.name, m) {
                    assert_eq!(v.split(' ').next(), p.split(' ').next(), "{} on {p}", x.name);
                    assert!(v.split(' ').all(|n| read(n).is_some()) && v.split(' ').count() == p.split(' ').count(), "{v}");
                }
            }
        }
    }
}

#[test]
fn inversions_make_the_bass_walk() {
    let mut s = song("I V vi IV", Mode::Ionian, 0).spec;
    s.bars = 4;
    s.roll.as_mut().unwrap().slash = true;
    let bass: Vec<u8> = harmony(&s).unwrap().iter().map(|b| b.bass).collect();
    assert_eq!(bass, [0, 11, 9, 5]);
    let sk = sketch(&s);
    assert_eq!(sk.chords[1], "G/B");
    let low = &sk.parts.iter().find(|p| p.name == "bass").unwrap().notes;
    assert!(low.iter().any(|n| n.start >= 4.0 && n.start < 5.0 && n.pitch % 12 == 11));
}

#[test]
fn every_way_home_gets_there() {
    for m in Mode::ALL {
        for close in 0..CLOSES.len() as u8 {
            let [_, last] = cadence(m, close, true);
            assert_eq!(read(last[0]).unwrap().semis == 0, close != 6, "{} {close}", m.name());
            let [_, open] = cadence(m, close, false);
            assert_eq!(read(open.last().unwrap()).unwrap().semis, read(m.pull()).unwrap().semis, "{} {close}", m.name());
        }
    }
}

#[test]
fn a_key_change_is_prepared() {
    let mut sess = song("I V vi IV", Mode::Ionian, 0);
    let did = revise(&mut sess, "add a key change");
    assert!(did.len() == 1 && did[0].contains("D major"), "{did:?}");
    let plan = song_plan(&sess.spec);
    assert!(plan.iter().any(|s| s.lift == 2) && plan[0].lift == 0);
    assert!(revise(&mut sess, "add a key change")[0].starts_with("it already changes key"));
    let (mut s, _) = section_spec(&sess.spec, "verse");
    s.roll.as_mut().unwrap().to = 2;
    let last = harmony(&s).unwrap().pop().unwrap();
    // A7 opens the door to D
    assert_eq!(last.second.unwrap()[..2], [9, 1]);
    assert_eq!(revise(&mut sess, "no key change"), ["one key all the way through"]);
    assert!(song_plan(&sess.spec).iter().all(|s| s.lift == 0));
}

#[test]
fn chords_in_words_are_played_as_written() {
    let s = song("I V vi IV", Mode::Ionian, 0).spec;
    let t = |q: &str, open: bool| typed(q, &s, open).map(|x| (x.0.join(" "), x.1, x.2));
    assert_eq!(t("a jazzy thing with ii7-V7-Imaj7", true), Some(("ii7 V7 Imaj7".into(), 0, false)));
    assert_eq!(t("use i v vi iv", false), Some(("I V vi IV".into(), 0, false)));
    assert_eq!(t("i VI III VII please", true), Some(("i bVI bIII bVII".into(), 0, true)));
    assert_eq!(t("I V/vi vi IV", false).unwrap().0, "I V/vi vi IV");
    assert_eq!(t("I/V/vi/IV", false).unwrap().0, "I V vi IV");
    assert_eq!(t("Dm7 G7 Cmaj7", true), Some(("ii7 V7 Imaj7".into(), 0, false)));
    assert_eq!(t("I want a song and I like it", true), None);
    let mut sess = song("I V vi IV", Mode::Ionian, 0);
    let did = revise(&mut sess, "change the chords to Am F C E7");
    assert!(did[0].contains("Am F C E7"), "{did:?}");
    assert!(sess.spec.minor && sess.spec.root == 9);
    // in every section, whatever its kind
    for kind in ["verse", "chorus", "bridge"] {
        let (mut x, _) = section_spec(&sess.spec, kind);
        x.bars = 4;
        x.roll.as_mut().unwrap().slash = false;
        x.roll.as_mut().unwrap().pace = 0;
        assert_eq!(sketch(&x).chords, ["Am", "F", "C", "E7"], "{kind}");
    }
}

#[test]
fn words_move_the_harmony() {
    let base = song("I V vi IV", Mode::Ionian, 0);
    let go = |q: &str| {
        let mut s = base.clone();
        let d = revise(&mut s, q);
        (d.join("; "), s.spec.roll.unwrap())
    };
    assert_eq!(go("jazzier chords").1.color, 1, "{}", go("jazzier chords").0);
    assert!(go("add a secondary dominant").0.contains("C E Am F"), "{}", go("add a secondary dominant").0);
    assert_eq!(go("add a borrowed chord").1.moves, ["borrowed"]);
    assert_eq!(go("use a plagal cadence").1.close, 1);
    assert!(go("use slash chords").1.slash && go("make the melody ache").1.lean);
    assert_ne!(go("reharmonize it").1.prog, base.spec.roll.as_ref().unwrap().prog);
    assert_eq!(go("reharmonize it").1.motif, base.spec.roll.as_ref().unwrap().motif);
    // two things at once, the second someone else's
    let (d, r) = go("jazzier chords and make it darker");
    assert!(r.color == 1 && d.contains("darker"), "{d}");
    let mut s = base.clone();
    revise(&mut s, "add a tritone sub");
    assert!(revise(&mut s, "add a tritone sub")[0].starts_with("already in it"));
    assert!(revise(&mut s, "no tritone sub")[0].starts_with("taken out"));
    assert!(s.spec.roll.as_ref().unwrap().moves.is_empty());
    // not ours
    for q in ["make it darker", "swap the chords for a pad", "louder drums", "the middle drags", "new chords in the chorus", "less reverb", "what are the chords"] {
        assert!(!is_mine(q, &base), "{q}");
    }
}

#[test]
fn the_tune_sings() {
    // mostly steps, and hardly ever a leap nobody could sing
    let (mut steps, mut leaps, mut n, mut worst) = (0, 0, 0, 0);
    for k in 0..390 {
        let s = take(Style::ALL[k as usize % 13], k);
        for kind in ["verse", "chorus"] {
            let (mut x, _) = section_spec(&s, kind);
            x.lead = true;
            let sk = sketch(&x);
            let v = &sk.parts.iter().find(|p| p.name == "lead").unwrap().notes;
            for w in v.windows(2) {
                let d = w[0].pitch.abs_diff(w[1].pitch);
                n += 1;
                steps += (d <= 2) as usize;
                leaps += (d > 9) as usize;
                worst = worst.max(d);
            }
        }
    }
    println!("{steps} steps, {leaps} leaps over a sixth, of {n}; widest {worst}");
    assert!(steps * 100 > n * 50 && leaps * 100 < n * 6 && worst <= 12, "{steps} steps, {leaps} leaps of {n}, widest {worst}");
}

#[test]
fn big_chords_fit_the_hand() {
    assert_eq!(hand(&[0, 4, 7, 11, 2], false), [4, 7, 11, 2]);
    assert_eq!(hand(&[0, 4, 7, 11, 2], true), [0, 4, 11, 2]);
    assert_eq!(hand(&[7, 11, 2, 5, 9, 4], false), [11, 5, 9, 4]);
    for k in 0..200 {
        let mut s = take(Style::Lofi, k);
        s.roll.as_mut().unwrap().color = 3;
        s.roll.as_mut().unwrap().sounds.clear();
        let sk = sketch(&s);
        let v = &sk.parts.iter().find(|p| p.name == "chords").unwrap().notes;
        assert!(v.iter().all(|n| (40..=90).contains(&n.pitch)) && !v.is_empty());
    }
}

/// Print some takes to read: `cargo test takes_to_read -- --ignored --nocapture`.
#[test]
#[ignore]
fn takes_to_read() {
    for g in ["deep house", "jazz", "gospel", "trap", "synthwave", "pop", "lofi", "punk", "techno", "r&b"] {
        println!("== {g}");
        for _ in 0..5 {
            let t = crate::studio::compose(&format!("a {g} song"), true, &crate::sky::now(), &[]);
            let r = t.spec.roll.as_ref().unwrap();
            println!("  {} {} | {} = {} | level {} close {} slash {} lean {} {:?}", spelled(t.spec.root, &t.spec), r.mode.name(), numerals(r).join(" "), named(&t.spec), level(r), r.close, r.slash, r.lean, r.moves);
            let (mut c, _) = section_spec(&t.spec, "chorus");
            c.bars = 8;
            println!("      chorus {}", sketch(&c).chords.join(" "));
            let lead: Vec<String> = sketch(&c).parts.iter().filter(|p| p.name == "lead").flat_map(|p| p.notes.iter().filter(|n| n.start < 16.0).map(|n| format!("{}{}", spelled(n.pitch % 12, &c), n.pitch / 12 - 1))).collect();
            println!("      tune {}", lead.join(" "));
        }
    }
}

#[test]
fn it_does_what_it_says() {
    // a substitution asked for with the song is in the song, whatever the dice said
    for k in 0..60 {
        for m in MOVES {
            let mut s = parse_as("8 bars", Style::Lofi, None);
            s.seed = k;
            roll_music(&mut s, &format!("with a {}", m.words[0]), String::new(), None, &Default::default(), &[], &mut Rand(k));
            let r = s.roll.as_ref().unwrap();
            assert!(r.moves.iter().any(|x| x == m.name) && numerals(r).join(" ") != r.prog, "{} on {} {}", m.name, r.mode.name(), r.prog);
        }
    }
    // chord names are exact
    let mut sess = song("I V vi IV", Mode::Ionian, 0);
    sess.spec.roll.as_mut().unwrap().color = 3;
    assert!(revise(&mut sess, "change the chords to Am F C E7")[0].contains("Am F C E7"));
    // no claim without a change
    let mut sess = song("i i i i", Mode::Aeolian, 9);
    for r in ["use slash chords"] {
        let was = sess.clone();
        let said = revise(&mut sess, r).join(" ");
        assert_eq!(said.contains("moves by step where"), under(&was.spec) != under(&sess.spec), "{said}");
    }
    revise(&mut sess, "plagal cadence");
    assert!(revise(&mut sess, "plagal cadence")[0].ends_with("already"));
    // new chords reach every section
    let mut sess = song("I V vi IV", Mode::Ionian, 0);
    let was = sess.spec.clone();
    revise(&mut sess, "reharmonize it");
    let n = ["chorus", "bridge", "breakdown", "prechorus"].iter().filter(|k| section_spec(&was, k).0.roll.unwrap().prog != section_spec(&sess.spec, k).0.roll.unwrap().prog).count();
    assert!(n >= 3, "{n}");
}
