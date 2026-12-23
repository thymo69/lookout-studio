use super::*;

fn first(words: &str) -> Cue {
    cue(1, words, String::new(), &[])
}

fn fits(c: &Cue) {
    let f = &c.sess.spec.form;
    assert!((3..=SECTIONS).contains(&f.len()), "{}: {} sections", c.genre, f.len());
    let blend = blend_bars(c.sess.spec.bpm);
    assert!(f[0].kind == "intro" && f[f.len() - 1].kind == "outro" && f[0].bars == blend && f[f.len() - 1].bars == blend, "{f:?}");
    assert!(f.iter().all(|s| s.bars % 4 == 0 && s.bars > 0 && s.lift == 0), "{f:?}");
    assert!((45.0..480.0).contains(&c.secs()), "{} is {} s", c.genre, c.secs());
}

#[test]
fn a_set_flows() {
    let mut r = Rand(7);
    let mut last = first("a deep house song in A minor at 122 bpm");
    fits(&last);
    let mut heard = vec![last.genre.clone()];
    for n in 1..16 {
        let (w, _) = next_words(&last, &heard, n, false, &mut r);
        let c = cue(n as u32 + 1, &w, String::new(), &[&last]);
        fits(&c);
        let (a, b) = (&last.sess.spec, &c.sess.spec);
        assert!(keys_mix((a.root, a.minor), (b.root, b.minor)), "{} to {}: {w}", a.key_name(), b.key_name());
        assert!((0.9..1.12).contains(&(b.bpm / a.bpm)), "{} to {}: {w}", a.bpm, b.bpm);
        assert_ne!(c.genre, last.genre);
        heard.push(c.genre.clone());
        last = c;
    }
    let kinds: std::collections::BTreeSet<_> = heard.iter().collect();
    assert!(kinds.len() >= 6, "{heard:?}");
}

#[test]
fn buttons_do_what_they_say() {
    let c = first("a tech house song in F minor at 126 bpm");
    let t = |t| {
        let n = tweaked(&c, None, t, &[]);
        fits(&n);
        assert!(n.id == c.id && n.rev > c.rev);
        n
    };
    let (up, down) = (t(Tweak::MoreEnergy), t(Tweak::LessEnergy));
    assert!(up.sess.spec.bpm > c.sess.spec.bpm && down.sess.spec.bpm < c.sess.spec.bpm);
    assert!(up.sess.spec.energy >= down.sess.spec.energy);
    assert!(t(Tweak::Longer).secs() >= c.secs() && t(Tweak::Shorter).secs() < c.secs());
    assert!(t(Tweak::Darker).sess.spec.dark >= t(Tweak::Brighter).sess.spec.dark);
    let other = t(Tweak::Switch);
    assert_ne!(family(other.sess.spec.style), family(c.sess.spec.style));
    assert_eq!(t(Tweak::Again).genre, c.genre);
    // pressing a button many times never breaks the song's shape
    for (b, _) in Tweak::ALL {
        let mut x = c.clone();
        for _ in 0..6 {
            x = tweaked(&x, None, b, &[]);
            fits(&x);
        }
    }
}

#[test]
fn a_line_takes_words() {
    let c = first("a house song in A minor at 124 bpm");
    let new = reworded(&c, None, "uk garage").unwrap();
    assert_eq!(new.genre, "uk garage");
    fits(&new);
    let same = reworded(&c, None, "make it darker").unwrap();
    assert!(same.genre == c.genre && same.sess.spec.dark >= c.sess.spec.dark && same.rev > c.rev);
    fits(&same);
    assert!(reworded(&c, None, "qwerty zxcv").is_none());
    // a song you ask for lands in a key that mixes, unless you name one
    for _ in 0..8 {
        let a = asked_for(2, "a tech house track", Some(&c), &[]);
        assert!(keys_mix((9, true), (a.sess.spec.root, a.sess.spec.minor)), "{}", a.sess.spec.key_name());
    }
    assert_eq!(asked_for(3, "techno in D minor", Some(&c), &[]).sess.spec.root, 2);
}

#[test]
fn keys_that_mix() {
    let (am, c, em, dm, a, eb) = ((9, true), (0, false), (4, true), (2, true), (9, false), (3, true));
    assert!(keys_mix(am, am) && keys_mix(am, c) && keys_mix(am, em) && keys_mix(dm, am));
    assert!(!keys_mix(am, a) && !keys_mix(am, eb));
}

fn deck(beats: &[(&str, f32)]) -> Deck {
    let steps = beats.iter().enumerate().map(|(i, (k, b))| Step { slot: i, beats: *b, kind: k.to_string(), clips: vec![true; 4] }).collect();
    Deck { cue: first("a house song"), side: 0, tracks: vec![], steps, start: 100.0, step: 0, done: false }
}

#[test]
fn clips_launch_two_beats_early_and_a_skip_lands_on_the_phrase() {
    let song = [("intro", 64.0), ("verse", 64.0), ("drop", 64.0), ("outro", 64.0)];
    let mut d = deck(&song);
    assert_eq!(next_move(&d, 161.9), Move::Wait);
    assert_eq!(next_move(&d, 162.1), Move::Step(1));
    d.step = 3;
    assert_eq!(next_move(&d, 100.0 + 254.5), Move::End);
    // skipped nine beats into the verse: it ends at sixteen, and the outro is next
    let mut d = deck(&song);
    d.step = 1;
    cut(&mut d, 100.0 + 64.0 + 9.0);
    assert_eq!(d.steps.iter().map(|s| (s.kind.as_str(), s.beats)).collect::<Vec<_>>(), [("intro", 64.0), ("verse", 16.0), ("outro", 64.0)]);
    // too close to the line to make it: the next one
    let mut d = deck(&song);
    cut(&mut d, 100.0 + 15.0);
    assert_eq!(d.steps[0].beats, 32.0);
    // going round again repeats the drop
    let mut d = deck(&song);
    again(&mut d);
    assert_eq!(d.steps.iter().map(|s| s.slot).collect::<Vec<_>>(), [0, 1, 2, 2, 3]);
}

#[test]
fn the_mix_is_never_silent_and_never_has_two_basses() {
    for (clash, walks) in [(false, true), (true, true), (false, false), (true, false)] {
        for i in 0..=100 {
            let x = i as f32 / 100.0;
            let f = |p, c| fader(p, c, clash, walks, x);
            assert!(PARTS.iter().flat_map(|p| [f(p, true), f(p, false)]).all(|v| (0.0..=1.0).contains(&v)));
            assert!(["drums", "chords"].iter().any(|p| f(p, true).max(f(p, false)) > 0.3), "a hole at {x} {clash} {walks}");
            assert!(f("bass", true).min(f("bass", false)) < 0.3 && f("lead", true).min(f("lead", false)) < 0.1);
            if clash {
                assert!(f("chords", true).min(f("chords", false)) < 0.05, "chords rub at {x}");
            }
        }
        for p in PARTS {
            assert!(fader(p, false, clash, walks, 0.0) > 0.99 && fader(p, false, clash, walks, 1.0) < 0.01 && fader(p, true, clash, walks, 0.0) < 0.01 && fader(p, true, clash, walks, 1.0) > 0.99);
        }
    }
}

#[test]
fn words_for_the_endless_mix() {
    assert_eq!(words("enter endless", false), Some(Ask::Start(String::new())));
    assert_eq!(words("Endless producer mode", false), Some(Ask::Start(String::new())));
    assert_eq!(words("enter endless with some uk garage", false), Some(Ask::Start("some uk garage".into())));
    assert_eq!(words("leave endless", true), Some(Ask::Leave));
    assert_eq!(words("next song", true), Some(Ask::Skip));
    assert_eq!(words("next song", false), None);
    assert_eq!(words("a song about endless summer", false), None);
}

#[test]
fn every_note_starts_inside_its_clip_and_none_is_doubled() {
    let mut bad = Vec::new();
    for g in genres() {
        let c = first(&format!("a {} song", g.names[0]));
        let plan = c.sess.spec.form.clone();
        for (i, sec) in plan.iter().enumerate() {
            let beats = sec.bars as f32 * 4.0;
            for p in producer::finished(&producer::section_session(&c.sess, &plan, i, 0)).parts {
                let mut n = producer::in_clip(&p.notes, beats);
// nothing goes but doubles, and what starts past the end
                let lost: Vec<_> = p.notes.iter().filter(|x| x.start < beats - 0.001 && !n.iter().any(|y| y.pitch == x.pitch && (y.start - x.start.max(0.0)).abs() < 0.013)).collect();
                let past = p.notes.iter().filter(|x| x.start >= beats - 0.001).count();
                assert!(lost.is_empty() && past * 10 <= p.notes.len(), "{} {} {}: lost {lost:?}, {past} past the end", c.genre, sec.kind, p.name);
                n.sort_by(|a, b| a.pitch.cmp(&b.pitch).then(a.start.total_cmp(&b.start)));
                bad.extend(n.iter().filter(|x| !(0.0..beats).contains(&x.start)).map(|x| format!("{} {} {} outside at {}", c.genre, sec.kind, p.name, x.start)));
                bad.extend(n.windows(2).filter(|w| w[0].pitch == w[1].pitch && w[0].start + w[0].dur > w[1].start + 0.001).map(|w| format!("{} {} {} overlap {:?} {:?}", c.genre, sec.kind, p.name, w[0], w[1])));
            }
        }
    }
    assert!(bad.is_empty(), "{} bad:\n{}", bad.len(), bad[..bad.len().min(12)].join("\n"));
}

#[test]
fn the_writer_leaves_live_alone_before_a_launch() {
    let mut now = deck(&[("intro", 16.0), ("drop", 16.0), ("outro", 32.0)]);
    now.start = 0.0;
    let mut d = Desk { run: 1, ids: 0, queue: vec![], now: Some(now), next: Next::Idle, mix: None, beat: 0.0, seen: Instant::now(), bpm: 120.0, heard: vec![], note: String::new(), skip: false, ending: false, slots: vec![] };
    // the drop is launched at beat 14: seven seconds away, then one
    assert!((to_launch(&d) - 7.0).abs() < 0.1);
    d.set_clock(12.0, 120.0);
    assert!((to_launch(&d) - 1.0).abs() < 0.1);
    d.now = None;
    assert!(to_launch(&d) > 1e6);
}
