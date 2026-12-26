use super::*;
use crate::producer::{section_spec, sketch, Style};

/// Takes of a genre with everything rolled, as a request makes them.
fn takes(genre: &str, n: usize) -> Vec<Spec> {
    (0..n).map(|_| crate::studio::idea(&format!("a {genre} song"), &[]).0).collect()
}

fn notes<'a>(parts: &'a [Part], name: &str) -> &'a [Note] {
    parts.iter().find(|p| p.name == name).map(|p| &p.notes[..]).unwrap_or(&[])
}

#[test]
fn every_band_is_a_genre_and_changes_between_sections() {
    for b in BANDS {
        let g = crate::lingo::genre(b.name).unwrap_or_else(|| panic!("{}", b.name));
        assert_eq!((g.names[0], g.base), (b.name, Style::Industrial));
        let c = crate::genres::craft(b.name).unwrap();
        assert_eq!(c.bass, [3], "{}: the bass doubles the riff", b.name);
        assert!(c.beats.is_empty() || b.name == "metal", "{}: its drums come from here", b.name);
        // the chorus is never the verse again, nor is the breakdown
        assert!(b.verse.iter().all(|v| !b.chorus.contains(v) && !b.breakdown.contains(v)), "{}", b.name);
        assert!(b.steps.iter().any(|s| [1, 3, 6, 8, 13].contains(s)));
        for (_, f) in b.breakdown {
            assert!(matches!(f, Half | Slow), "{}", b.name);
        }
    }
}

#[test]
fn the_words_find_the_style() {
    for (words, name) in [
        ("make a grindcore song", "grindcore"), ("math metal please", "mathcore"), ("a thrash song", "thrash metal"), ("some mathcore", "mathcore"),
        ("a d-beat song", "crust punk"), ("heavy metal", "metal"), ("melodic hardcore", "hardcore punk"), ("a stoner rock jam", "doom metal"), ("post-hardcore", "noise rock"),
        ("happy hardcore", "happy hardcore"), ("math rock", "math rock"), ("a hardcore gabber track", "gabber"), ("punk rock", "punk"),
    ] {
        assert_eq!(crate::lingo::genre(words).map(|g| g.names[0]), Some(name), "{words}");
    }
}

#[test]
fn the_band_plays_as_one_and_inside_its_range() {
    for b in BANDS {
        for s in takes(b.name, 25) {
            for kind in ["intro", "verse", "chorus", "bridge", "breakdown", "solo", "outro"] {
                let (mut sec, out) = section_spec(&s, kind);
                sec.bars = 8;
                assert!(out.is_empty(), "{} {kind}: everyone plays", b.name);
                let sk = sketch(&sec);
                let (gtr, bass, drums) = (notes(&sk.parts, "chords"), notes(&sk.parts, "bass"), notes(&sk.parts, "drums"));
                assert!(!gtr.is_empty() && !bass.is_empty() && !drums.is_empty(), "{} {kind}", b.name);
                assert!(gtr.iter().all(|n| (40..=83).contains(&n.pitch)), "{} {kind}", b.name);
                assert!(bass.iter().all(|n| (28..=60).contains(&n.pitch)), "{} {kind}", b.name);
                assert!(notes(&sk.parts, "lead").iter().all(|n| (52..=95).contains(&n.pitch)), "{} {kind}", b.name);
                for p in &sk.parts {
                    assert!(p.notes.iter().all(|n| n.start >= 0.0 && n.start + n.dur <= 33.0 && n.vel > 0 && n.dur > 0.0), "{} {kind} {}", b.name, p.name);
                }
                // the bass hits with the guitar, every time
                assert!(bass.iter().all(|x| gtr.iter().any(|y| (x.start - y.start).abs() < 0.01)), "{} {kind}", b.name);
                // a snare in every bar, whatever its length
                assert!(bars(&sec, metres(&sec)).iter().all(|(at, n, _)| drums.iter().any(|x| x.pitch == SNARE && (*at..at + n).contains(&((x.start * 4.0).round() as usize)))), "{} {kind}", b.name);
                assert_eq!(!notes(&sk.parts, "lead").is_empty(), sec.lead, "{} {kind}", b.name);
            }
        }
    }
}

#[test]
fn a_riff_comes_back() {
    for b in BANDS {
        for (kind, _) in b.verse.iter().chain(b.chorus).chain(b.bridge).chain(b.breakdown) {
            for seed in 0..40 {
                let v = riff(b, *kind, false, FOUR, &mut Rand(seed));
                let bar = |i: usize| v.iter().filter(|x| x.at / 16 == i).map(|x| (x.at % 16, x.up)).collect::<Vec<_>>();
                assert!(v.iter().all(|x| x.at < PHRASE && x.len > 0), "{} {kind:?}", b.name);
                if *kind == Odd {
                    // it goes round against the four: no two neighbouring bars the same
                    assert!(bar(0) != bar(1), "{} {seed}", b.name);
                } else {
                    assert_eq!(bar(0), bar(2), "{} {kind:?} {seed}", b.name);
                }
            }
        }
    }
}

#[test]
fn blasts_blast_and_breakdowns_drop() {
    let per_bar = |s: &Spec, p: u8| { let mut s = s.clone(); s.bars = 8; notes(&sketch(&s).parts, "drums").iter().filter(|n| n.pitch == p && n.start < 12.0).count() as f32 / 3.0 };
    for s in takes("grindcore", 30) {
        let (verse, down) = (section_spec(&s, "verse").0, section_spec(&s, "breakdown").0);
        assert!(per_bar(&verse, SNARE) >= 4.0, "a fast snare: {}", per_bar(&verse, SNARE));
        assert!(per_bar(&down, SNARE) <= 1.5, "half time: {}", per_bar(&down, SNARE));
        let secs = s.form.iter().map(|x| x.bars).sum::<usize>() as f32 * 240.0 / s.bpm;
        assert!((15.0..=110.0).contains(&secs), "{secs} s");
    }
    // a band's songs have no drops or build-ups
    for b in BANDS {
        assert!(takes(b.name, 15).iter().all(|s| s.form.len() >= 3 && s.form.iter().all(|x| x.kind != "drop")), "{}", b.name);
    }
    for s in takes("doom metal", 20) {
        let secs = s.form.iter().map(|x| x.bars).sum::<usize>() as f32 * 240.0 / s.bpm;
        assert!(s.bpm < 80.0 && secs > 180.0, "{} BPM, {secs} s", s.bpm);
    }
}

#[test]
fn it_stops_dead_before_the_breakdown() {
    for s in takes("metalcore", 10) {
        let (bars, parts) = crate::producer::transition(&s, "chorus", "breakdown");
        assert_eq!(bars, 1);
        assert!(parts.iter().filter(|p| p.name != "kick").flat_map(|p| &p.notes).all(|n| n.start + n.dur <= 1.5));
        assert_eq!(parts.iter().map(|p| p.name).collect::<Vec<_>>(), ["drums", "kick", "bass", "chords", "lead"]);
        // elsewhere only the drums change
        assert_eq!(crate::producer::transition(&s, "verse", "chorus").1.iter().map(|p| p.name).collect::<Vec<_>>(), ["drums", "kick"]);
    }
}

#[test]
fn guitars_stay_guitars() {
    for b in BANDS {
        for s in takes(b.name, 20) {
            let r = s.roll.as_ref().unwrap();
            assert!(r.sounds["chords"].contains("Guitar"), "{}: {}", b.name, r.sounds["chords"]);
            assert!(r.touches.is_empty() && !r.wabi && !r.sounds.contains_key("sample"), "{}", b.name);
            assert!(crate::theory::describe(&s).contains("over"), "{}", crate::theory::describe(&s));
        }
    }
    // two takes aren't the same riff
    let sk: Vec<Vec<(u8, u32)>> = takes("thrash metal", 12).iter().map(|s| notes(&sketch(s).parts, "chords").iter().map(|n| (n.pitch, (n.start * 4.0) as u32)).collect()).collect();
    let mut one = sk.clone();
    one.sort();
    one.dedup();
    assert!(one.len() >= 11, "{} of 12", one.len());
}

#[test]
fn time_signatures_change_and_still_come_out_even() {
    assert!(METRES.iter().all(|m| m.iter().sum::<usize>() == PHRASE && m.iter().any(|n| n % 16 != 0)));
    let (mut odd, mut all) = (0, 0);
    for b in BANDS {
        for s in takes(b.name, 20) {
            for kind in ["verse", "chorus", "bridge", "breakdown"] {
                let mut sec = section_spec(&s, kind).0;
                sec.bars = 8;
                let m = metres(&sec);
                (odd, all) = (odd + (m != FOUR) as usize, all + 1);
                let bs = bars(&sec, m);
                assert_eq!(bs.iter().map(|x| x.1).sum::<usize>(), 128);
                // the guitar and a cymbal both land on every one
                let sk = sketch(&sec);
                let at = |name: &str, i: usize| notes(&sk.parts, name).iter().any(|n| (n.start * 4.0 - i as f32).abs() < 0.2 && (name == "chords" || [CRASH, RIDE, HAT, OPEN_HAT].contains(&n.pitch)));
                assert!(m == FOUR || bs.iter().filter(|x| x.0 + x.1 < 128).all(|x| at("chords", x.0) && at("drums", x.0)), "{} {kind} {m:?}", b.name);
            }
        }
    }
    assert!(odd * 100 > all * 55, "{odd} of {all} sections change time");
    assert_eq!(metre_words(&[14, 14, 14, 22]).as_deref(), Some("7/8 7/8 7/8 11/8"));
    assert_eq!(metre_words(FOUR), None);
}

#[test]
fn asked_for_a_solo_it_keeps_its_own_form() {
    for b in BANDS {
        for _ in 0..12 {
            let s = crate::studio::idea(&format!("a {} song with a solo", b.name), &[]).0;
            let f: Vec<&str> = s.form.iter().map(|x| x.kind.as_str()).collect();
            assert!(f.contains(&"solo") && !f.contains(&"drop"), "{}: {f:?}", b.name);
        }
    }
}

#[test]
fn the_kick_is_a_boom_and_its_ghosts() {
    for b in BANDS {
        for s in takes(b.name, 10) {
            for kind in ["verse", "breakdown"] {
                let mut sec = section_spec(&s, kind).0;
                sec.bars = 8;
                let sk = sketch(&sec);
                let k = notes(&sk.parts, "kick");
                let (main, ghost): (Vec<&Note>, Vec<&Note>) = k.iter().partition(|n| n.vel > 100);
                assert!(!main.is_empty() && !ghost.is_empty(), "{} {kind}: {} and {}", b.name, main.len(), ghost.len());
                assert!(ghost.iter().all(|n| n.dur < 0.2 && n.vel < 80) && k.iter().all(|n| (55..=73).contains(&n.pitch)));
                // one voice: no boom under the next
                assert!(k.windows(2).all(|w| w[0].start + w[0].dur <= w[1].start + 0.001), "{} {kind}", b.name);
                // the kit's kick clicks on every one
                assert!(k.iter().all(|n| notes(&sk.parts, "drums").iter().any(|d| d.pitch == KICK && (d.start - n.start).abs() < 0.01)), "{} {kind}", b.name);
            }
        }
    }
    assert!(!sketch(&takes("house", 1)[0]).parts.iter().any(|p| p.name == "kick"));
}

/// Print a take of each to read: `cargo test heavy_to_read -- --ignored --nocapture`.
#[test]
#[ignore]
fn heavy_to_read() {
    for b in BANDS {
        let s = takes(b.name, 1).remove(0);
        println!("\n{}", crate::theory::describe(&s));
        for kind in ["verse", "chorus", "breakdown"] {
            let (mut sec, _) = section_spec(&s, kind);
            sec.bars = 4;
            let sk = sketch(&sec);
            println!("  {kind} {:?} {:?}", plan(&sec).unwrap(), metre_words(metres(&sec)));
            for (name, pitch) in [("chords", 0u8), ("drums", KICK), ("drums", SNARE), ("drums", CRASH)] {
                let row: String = (0..64).map(|i| {
                    let at = i as f32 * 0.25;
                    let low = notes(&sk.parts, name).iter().filter(|n| (n.start - at).abs() < 0.05 && (pitch == 0 || n.pitch == pitch)).map(|n| n.pitch).min();
                    let c = low.map(|p| if pitch == 0 { char::from_digit((p - 40) as u32 % 36, 36).unwrap() } else { 'x' }).unwrap_or('.');
                    if i % 16 == 15 { format!("{c} ") } else { c.to_string() }
                }).collect();
                println!("    {:<6} {row}", if pitch == 0 { "guitar" } else if pitch == KICK { "kick" } else if pitch == SNARE { "snare" } else { "crash" });
            }
        }
    }
}
