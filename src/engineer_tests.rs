use super::*;
use crate::producer::{sketch, HAT, KICK, SNARE};

fn sess(style: &str) -> Session {
    let mut r = Rand(11);
    let mut spec = producer::parse_request(style);
    crate::theory::roll_music(&mut spec, "", String::new(), None, &Default::default(), &[], &mut r);
    spec.lead = true;
    let mut s = Session::new(spec, 0);
    if let Some(r) = s.spec.roll.as_mut() {
        r.touches.clear();
    }
    s
}

fn with(mut s: Session, t: &str) -> Spec {
    s.spec.roll.as_mut().unwrap().touches = vec![t.into()];
    s.spec.bars = 8;
    s.spec.lead = true;
    s.spec
}

fn played(spec: &Spec, kind: &str) -> (Vec<Part>, Vec<Part>) {
    let was = sketch(spec).parts;
    let mut now = was.clone();
    play(spec, kind, &mut now);
    (was, now)
}

fn part<'a>(v: &'a [Part], n: &str) -> &'a [Note] {
    v.iter().find(|p| p.name == n).map(|p| p.notes.as_slice()).unwrap_or(&[])
}

#[test]
fn every_channel_has_a_job() {
    for st in Style::ALL {
        // only one of them gets the bottom
        let (d, b) = (plan(st, "drums"), plan(st, "bass"));
        assert!((d.low > 0.0) != (b.low > 0.0), "{st:?}");
        assert!(b.mono && !b.cut && !d.cut);
        for p in ["chords", "lead", "break"] {
            assert!(plan(st, p).cut && plan(st, p).low < 0.0, "{st:?} {p}");
        }
        for p in ALL {
            assert!(eq_knobs(&plan(st, p)).iter().all(|k| (0.0..=1.0).contains(&k.1)));
        }
    }
    // as read off Live's display
    assert!((width_knob(1.21) - 1.1).abs() < 0.001 && (width_knob(4.0) - 2.0).abs() < 0.001);
    // flat is the middle of the knob, as Live has it
    let flat = Strip { cut: false, low: 0.0, mid: 0.0, mid_hz: 1500.0, high: 0.0, mono: false, width: 1.0 };
    let k = eq_knobs(&flat);
    assert!((k[1].1 - 0.5).abs() < 0.01 && (k[3].1 - 0.611).abs() < 0.01, "{k:?}");
}

#[test]
fn engineers_words_move_the_strip() {
    let low = |s: &Session, p: &str| strip(s, p).low;
    let of = |w: &str| {
        let mut s = sess("make a house beat");
        let d = direct(&mut s, w);
        (s, d)
    };
    let base = sess("make a house beat");
    for w in ["it's muddy", "less muddy", "the mix sounds a bit murky", "clean up the mix"] {
        let (s, d) = of(w);
        assert!(low(&s, "chords") < low(&base, "chords") && !d.0.is_empty(), "{w}: {d:?}");
    }
    assert!(strip(&of("the drums are shrill").0, "drums").high < strip(&base, "drums").high);
    assert_eq!(strip(&of("the drums are shrill").0, "lead"), strip(&base, "lead"), "only the part named");
    assert!(low(&of("way too boomy").0, "bass") < low(&of("a bit boomy").0, "bass"));
    assert!(strip(&of("make it wider").0, "chords").width > strip(&base, "chords").width);
    assert!(strip(&of("the chords are too wide").0, "chords").width < strip(&base, "chords").width);
    assert_eq!(strip(&of("make the bass wider").0, "bass"), strip(&base, "bass"), "wide lows are a mistake");
    let (s, _) = of("the kick and bass are fighting");
    assert!(s.pump > base.pump && low(&s, "bass") < low(&base, "bass"));
    assert!(strip(&of("i can't hear the melody").0, "lead").mid > strip(&base, "lead").mid);
    // the rest of a line goes on to the others
    assert_eq!(of("it's muddy and make it darker").1 .1.as_deref(), Some("make it darker"));
    assert_eq!(of("make it darker").1 .1.as_deref(), Some("make it darker"));
    // never past the end of the knob, and says so
    let mut s = sess("make a house beat");
    let said: Vec<String> = (0..12).flat_map(|_| direct(&mut s, "too muddy").0).collect();
    assert!(said.last().unwrap().contains("as far as it goes"), "{said:?}");
}

#[test]
fn a_take_has_a_few_touches_that_suit_it() {
    let mut seen = std::collections::BTreeSet::new();
    for i in 0..200u64 {
        for st in Style::ALL {
            let mut s = sess("make a house beat").spec;
            (s.style, s.seed) = (st, i * 7919);
            let t = roll(&s, "");
            assert!((2..=6).contains(&t.len()) || st == Style::Ambient && t.len() == 2, "{st:?} {t:?}");
            assert_eq!(t, roll(&s, ""), "the same take twice");
            seen.extend(t);
        }
    }
    assert_eq!(seen.len(), TOUCHES.len(), "one never comes up: {seen:?}");
}

#[test]
fn a_new_take_takes_the_touches_asked_for() {
    let s = sess("make a house beat").spec;
    let t = roll(&s, "a house beat with ghost notes and call and response");
    assert!(t.contains(&"ghosts".into()) && t.contains(&"answer".into()), "{t:?}");
    assert!(roll(&s, "a house beat, no tricks").is_empty());
}

#[test]
fn touches_do_what_they_say() {
    let house = || sess("make a house beat");
    let mut four = with(house(), "dropout");
    four.roll.as_mut().unwrap().genre.clear();
    four.roll.as_mut().unwrap().groove = 0; // four on the floor
    let (was, now) = played(&four, "chorus");
    let kicks = |v: &[Part]| part(v, "drums").iter().filter(|n| n.pitch == KICK && n.start >= 15.0 && n.start < 16.0).count();
    assert!(kicks(&was) > 0 && kicks(&now) == 0);
    assert!(part(&now, "bass").iter().all(|n| n.start + n.dur <= 15.01 || n.start >= 16.0));
    let (was, now) = played(&with(house(), "stop"), "verse");
    assert!(part(&now, "chords").iter().all(|n| n.start + n.dur <= 15.01 || n.start >= 15.98));
    assert_eq!(part(&was, "lead").len(), part(&now, "lead").len(), "the tune carries on");
    let (_, now) = played(&with(house(), "roll"), "verse");
    assert_eq!(part(&now, "drums").iter().filter(|n| n.pitch == HAT && n.start >= 15.0 && n.start < 16.0).count(), 8);
    let (was, now) = played(&with(sess("make a boom bap beat"), "ghosts"), "verse");
    let soft = |v: &[Part]| part(v, "drums").iter().filter(|n| n.pitch == SNARE && n.vel < 40).count();
    assert!(soft(&now) > soft(&was));
    let (was, now) = played(&with(house(), "octave"), "chorus");
    assert!(part(&now, "lead").len() > part(&was, "lead").len());
    let (was, now) = played(&with(house(), "octave"), "verse");
    assert_eq!(part(&now, "lead"), part(&was, "lead"), "kept for the peaks");
    let (_, now) = played(&with(house(), "late"), "verse");
    assert!(part(&now, "bass").iter().all(|n| n.start >= 7.98));
}

#[test]
fn touches_stay_playable() {
    for i in 0..60u64 {
        for t in TOUCHES {
            for (st, kind) in [("make a house beat", "chorus"), ("make a lofi beat", "verse"), ("make a jungle beat", "drop"), ("make an ambient piece", "breakdown"), ("make a trap beat", "main")] {
                let mut s = with(sess(st), t.name);
                s.seed = s.seed.wrapping_add(i);
                let scale: Vec<u8> = s.scale().iter().map(|x| (x + s.root) % 12).collect();
                let (was, now) = played(&s, kind);
                let odd = |v: &[Part]| part(v, "lead").iter().filter(|n| !scale.contains(&(n.pitch % 12))).map(|n| n.pitch % 12).collect::<std::collections::BTreeSet<_>>();
                assert!(odd(&now).is_subset(&odd(&was)), "{} leaves the key", t.name);
                for p in &now {
                    let mut n: Vec<&Note> = p.notes.iter().collect();
                    n.sort_by(|a, b| a.pitch.cmp(&b.pitch).then(a.start.total_cmp(&b.start)));
                    assert!(n.iter().all(|x| x.start >= 0.0 && x.start < 32.0 && x.dur > 0.0 && (1..=127).contains(&x.vel) && x.pitch < 128), "{} {}", t.name, p.name);
                    assert!(n.windows(2).all(|w| w[0].pitch != w[1].pitch || w[1].start - w[0].start > 0.02), "{} doubles a key", t.name);
                }
            }
        }
    }
}

#[test]
fn touches_come_and_go_by_name() {
    let mut s = sess("make a house beat");
    let t = |s: &Session| s.spec.roll.as_ref().unwrap().touches.clone();
    direct(&mut s, "add some ghost notes");
    assert_eq!(t(&s), ["ghosts"]);
    direct(&mut s, "lose the ghost notes");
    assert!(t(&s).is_empty());
    direct(&mut s, "give the lead a call and response");
    assert_eq!(t(&s), ["answer"]);
    direct(&mut s, "give it more creative flavor");
    assert_eq!(t(&s).len(), 3);
    direct(&mut s, "no tricks please");
    assert!(t(&s).is_empty());
    for w in ["make it darker", "the middle drags", "swap the piano for a pad", "more reverb on the chords", "make the ending huge", "undo", "hello", "a wide awake song about mud"] {
        if w != "a wide awake song about mud" {
            assert!(!is_mine(w, &s), "{w}");
        }
    }
}

#[test]
fn dry_parts_stay_dry_and_it_says_so() {
    let mut s = sess("make a house beat");
    s.nofx.insert("chords".into());
    let was = s.desk.clone();
    let d = direct(&mut s, "make it wider").0;
    assert!(d[0].contains("no effects") && s.desk == was, "{d:?}");
    assert!(explain(&s).contains("chords: left dry"));
}

#[test]
fn ghost_notes_are_no_picture() {
    assert!(crate::shape::picture("a dub techno song with ghost notes").is_none());
    assert!(crate::shape::picture("music for a ghost town").is_some());
}

#[test]
fn a_gate_has_something_to_cut_even_in_stabs() {
    let mut s = sess("make a house beat").spec;
    s.bars = 8;
    s.roll.as_mut().unwrap().touches = vec!["gate".into()];
    let stab = |t: f32| Note { pitch: 60, start: t, dur: 0.3, vel: 90 };
    let mut parts = vec![Part { name: "chords", notes: (0..32).map(|b| stab(b as f32 + 0.5)).collect() }];
    play(&s, "drop", &mut parts);
    let n = &parts[0].notes;
    assert!(n.len() > 60 && n.iter().all(|x| x.dur < 0.2), "{}", n.len());
    assert!(n.windows(2).all(|w| w[1].start - w[0].start > 0.2), "one line of 16ths");
}

#[test]
fn the_drop_tricks_do_what_they_say() {
    let mut s = sess("make a house beat").spec;
    s.bars = 8;
    let every = |p: u8, dur: f32| (0..32).map(|b| Note { pitch: p, start: b as f32, dur, vel: 90 }).collect::<Vec<_>>();
    let band = || vec![Part { name: "drums", notes: every(36, 0.2) }, Part { name: "bass", notes: every(36, 0.9) }, Part { name: "chords", notes: every(60, 0.9) }, Part { name: "lead", notes: every(72, 0.9) }];
    let mut with = |t: &str, kind: &str| {
        s.roll.as_mut().unwrap().touches = vec![t.into()];
        let mut p = band();
        play(&s, kind, &mut p);
        p
    };
    let quiet = |p: &Part, a: f32, b: f32| !p.notes.iter().any(|n| n.start + n.dur > a + 0.01 && n.start < b - 0.01);
    let p = with("fakeout", "drop");
    assert!(p[..3].iter().all(|x| quiet(x, 1.0, 4.0) && !quiet(x, 0.0, 1.0) && !quiet(x, 4.0, 5.0)) && !quiet(&p[3], 1.0, 4.0));
    let p = with("strip", "drop");
    assert!(quiet(&p[2], 0.0, 8.0) && !quiet(&p[1], 0.0, 8.0) && !quiet(&p[2], 8.0, 9.0));
    let p = with("trade", "drop");
    assert!((0..32).all(|b| !quiet(&p[1], b as f32, b as f32 + 1.0) || !quiet(&p[2], b as f32, b as f32 + 1.0)), "somebody always plays");
    assert!(quiet(&p[1], 6.0, 8.0) && quiet(&p[2], 2.0, 6.0));
    let p = with("halftime", "drop");
    assert_eq!(p[0].notes.iter().filter(|n| n.pitch == producer::KICK && (16.0..24.0).contains(&n.start)).count(), 4);
    let p = with("switch", "drop");
    assert!(p[1].notes.windows(2).all(|w| w[0].start <= w[1].start));
    // the verse is left alone
    assert!(with("fakeout", "verse").iter().zip(band()).all(|(a, b)| a.notes == b.notes));
}

#[test]
fn in_jungle_the_break_is_over_the_bass() {
    assert!(level(Style::Jungle, "break") > level(Style::Jungle, "bass") && level(Style::Jungle, "bass") > level(Style::Jungle, "sub"));
    // the balance of the rest stays
    assert_eq!(["drums", "bass", "sub", "chords"].map(|p| level(Style::House, p)), [-12.0, -11.0, -11.0, -12.0]);
}
