use super::*;
use crate::producer::{parse_as, Style};

/// A song as Lookout lays one out: intro 8, verse 16, drop 16, breakdown 8, drop 16, outro 8.
fn song() -> Session {
    let mut r = Rand(11);
    let mut spec = parse_as("house in A minor", Style::House, None);
    theory::roll_music(&mut spec, "", String::new(), None, &Default::default(), &[], &mut r);
    spec.form = [("intro", 8), ("verse", 16), ("drop", 16), ("breakdown", 8), ("drop", 16), ("outro", 8)].map(|(k, b)| Section { kind: k.into(), bars: b, ..Default::default() }).to_vec();
    let mut s = Session::new(spec, 0);
    s.song = s.spec.form.iter().enumerate().map(|(i, x)| (i, x.bars as f32 * 4.0)).collect();
    s
}

fn after(words: &str) -> (Session, Vec<String>) {
    let mut s = song();
    let did = producer::revise(&mut s, words);
    (s, did)
}

fn push(words: &str) -> Vec<i8> {
    let (s, did) = after(words);
    assert!(!did.is_empty(), "{words:?} did nothing");
    s.spec.form.iter().map(|x| x.push).collect()
}

#[test]
fn every_picture_names_genres_there_are() {
    for sc in SCENES {
        for g in sc.genres {
            assert!(crate::lingo::genre(g).is_some() || Style::parse(g).is_some_and(|s| s.name() == g.replace(' ', "")), "{g} ({:?})", sc.words[0]);
        }
        assert!(sc.genres.len() >= 4, "{:?} leaves no choice", sc.words[0]);
    }
}

#[test]
fn pictures_add_up() {
    let p = picture("something for a rainy night drive").unwrap();
    assert_eq!(p.seen, ["rainy", "night", "drive"]);
    assert!(p.dark > 0 && p.energy < 0 && p.minor == Some(true) && p.genres.len() >= 2, "{p:?}");
    let p = picture("music for a beach party").unwrap();
    assert!(p.dark < 0 && p.energy > 0, "{p:?}");
    assert_eq!(picture("late night vibes").unwrap().seen, ["late night"]);
    assert!(picture("something not sad").is_none());
    assert!(picture("four on the floor with a rimshot").is_none());
}

#[test]
fn loose_words_ask_for_new_music() {
    for q in ["something for a rainy night drive", "give me something sad", "make something weird", "surprise me", "i want something that feels like a sunrise", "music for a heist", "make me something", "sunset vibes", "something to study to", "let's make something dark and slow", "play me something nice", "write something for my grandma", "i need music for a boss fight", "late night city vibes"] {
        assert_eq!(wants_new(q, false), Some(true), "{q}");
    }
    assert_eq!(wants_new("give me something sad, just a loop", false), Some(false));
    for q in ["what is a good song for studying", "i want coffee", "something to eat", "who wrote moonlight sonata", "open the calculator", "i'm sad", "how do i make something sad", "write a poem about something", "is it going to rain tonight", "thanks"] {
        assert_eq!(wants_new(q, false), None, "{q}");
    }
    // about the open one, not a new one
    for q in ["make it feel like a sunrise", "more like a rainy night", "surprise me", "make it sad", "give the drop more energy", "add a breakbeat, it's missing something"] {
        assert_eq!(wants_new(q, true), None, "{q}");
    }
    assert_eq!(wants_new("make me something new for a rainy night", true), Some(true));
}

#[test]
fn places_in_the_song() {
    // (sections: 0 intro, 1 verse, 2 drop, 3 breakdown, 4 drop, 5 outro)
    let at = |w: &str| sections(&plain(w), &song().spec.form).map(|x| x.0);
    assert_eq!(at("make the ending bigger"), Some(vec![4, 5]));
    assert_eq!(at("the second drop needs more"), Some(vec![4]));
    assert_eq!(at("the last drop"), Some(vec![4]));
    assert_eq!(at("make the chorus bigger"), Some(vec![2, 4]), "a drop is this song's chorus");
    assert_eq!(at("the bridge is boring"), Some(vec![]));
    assert_eq!(at("start quieter"), Some(vec![0]));
    assert_eq!(at("the middle drags"), Some(vec![2, 3]));
    assert_eq!(at("drop the bass"), None);
    assert_eq!(at("make it darker"), None);
}

#[test]
fn sections_move_on_their_own() {
    assert_eq!(push("make the drops bigger"), [0, 0, 2, 0, 2, 0]);
    assert_eq!(push("the second drop should hit way harder"), [0, 0, 0, 0, 3, 0]);
    assert_eq!(push("the verse is too busy"), [0, -2, 0, 0, 0, 0]);
    assert_eq!(push("make the verse a bit calmer"), [0, -1, 0, 0, 0, 0]);
    assert_eq!(push("the breakdown isn't quiet enough"), [0, 0, 0, -2, 0, 0]);
    assert_eq!(push("it doesn't hit"), [0, 0, 2, 0, 2, 0]);
    // and "it" is what the clause before was about
    let (s, d) = after("the verse drags, make it darker");
    assert!(s.spec.form[1].bars < 16 && s.spec.form[1].dark > 0 && s.spec.dark == song().spec.dark, "{d:?}");
}

#[test]
fn shapes() {
    let p = push("make it a slow burn");
    assert!(p[..5].windows(2).all(|w| w[0] <= w[1]) && p[0] == -2 && p[4] == 2, "{p:?}");
    let (s, _) = after("start quiet and explode at the end");
    assert!(s.spec.form[0].push < 0 && s.spec.form[4].push == 3 && s.spec.form[5].push == 3);
    let p = push("it all sounds the same");
    assert!(p[2] > 0 && p[1] < 0);
    let (s, _) = after("get to the point");
    assert_eq!(s.spec.form[0].kind, "verse");
    let (s, _) = after("let it fade away at the end");
    assert!(s.spec.form[5].fade);
    let (s, d) = after("it's boring");
    assert!(s.spec.form[4].turn > 0 && s.spec.form[2].turn == 0, "{d:?}");
}

#[test]
fn lengths_and_sections_come_and_go() {
    let bars = |w: &str| after(w).0.spec.form.iter().map(|x| x.bars).collect::<Vec<_>>();
    assert!(bars("it drags").iter().sum::<usize>() < 72);
    assert!(bars("it's too long").iter().sum::<usize>() < 72);
    assert!(bars("it's too short").iter().sum::<usize>() > 72);
    assert_eq!(bars("the intro is too long")[0], 4);
    assert!(bars("it ends too soon")[5] > 8);
    let kinds = |w: &str| after(w).0.spec.form.iter().map(|x| x.kind.clone()).collect::<Vec<_>>().join(" ");
    assert_eq!(kinds("cut the breakdown"), "intro verse drop drop outro");
    assert_eq!(kinds("start with the drop"), "drop verse drop breakdown drop outro");
    assert!(kinds("more tension").contains("prechorus drop outro"));
}

#[test]
fn who_plays_where() {
    let only = |w: &str, i: usize| after(w).0.spec.form[i].only.clone();
    assert_eq!(only("just chords and bass in the breakdown", 3), ["chords", "bass"]);
    let v = only("no drums in the verse", 1);
    assert!(!v.is_empty() && !v.contains(&"drums".to_string()), "{v:?}");
    let (s, d) = after("hold the drums back until the drop");
    assert!(s.spec.form[..2].iter().all(|x| !x.only.is_empty() && !x.only.contains(&"drums".to_string())) && s.spec.form[2].only.is_empty() && s.muted.is_empty(), "{d:?}");
    let mut s = song();
    s.spec.form.remove(0);
    s.spec.form.remove(0);
    let d = producer::revise(&mut s, "hold the drums back until the drop");
    assert!(!s.spec.form[0].only.contains(&"drums".to_string()) && s.spec.form[2].only.is_empty(), "opens on the drop: {d:?}");
    assert!(only("bring the drums into the breakdown", 3).contains(&"drums".to_string()));
    assert!(after("bring the break into the drop").0.spec.form[2].only.contains(&"break".to_string()));
    // without a place it's the whole song, as before
    assert!(after("no drums").0.muted.contains("drums"));
}

#[test]
fn complaints_ask_for_the_opposite() {
    let base = song().spec;
    let s = |w: &str| {
        let (s, d) = after(w);
        assert!(!d.is_empty(), "{w:?} did nothing");
        s
    };
    for w in ["it's too dark", "too gloomy", "less moody", "not so dark", "it isn't bright enough"] {
        assert!(s(w).spec.dark < base.dark, "{w}");
    }
    for w in ["it's too cheesy", "too happy", "it's not dark enough", "it should be sadder"] {
        assert!(s(w).spec.dark > base.dark, "{w}");
    }
    for w in ["too busy", "there's too much going on", "let it breathe", "tone it down", "strip it back", "it feels cluttered"] {
        assert!(s(w).spec.energy < base.energy, "{w}");
    }
    for w in ["it feels empty", "it needs more life", "kick it up a notch", "it's too sleepy", "i want it more intense"] {
        assert!(s(w).spec.energy > base.energy, "{w}");
    }
    assert!(s("it feels rushed").spec.bpm < base.bpm);
    assert!(s("too slow").spec.bpm > base.bpm);
    assert!(s("it's too robotic").spec.roll.unwrap().wabi);
    let vol = |w: &str, p: &str| s(w).mix.get(p).map(|m| m[0]).unwrap_or(0.0);
    assert!(vol("the bass is too loud", "bass") < 0.0);
    assert!(vol("i can't hear the lead", "lead") > 0.0);
    assert!(vol("could use more low end", "bass") > 0.0);
    assert!(vol("the lead is a bit much", "lead") < 0.0);
    let v = s("make the verse darker and quieter").spec;
    assert!(v.form[1].dark > 0 && v.form[1].push < 0 && v.dark == base.dark);
    let v = s("it's too loud and busy").spec;
    assert!(v.energy < base.energy);
    assert!(vol("the drums feel weak", "drums") > 0.0);
    assert!(s("the chords are boring").sounds.contains_key("chords"));
    assert!(s("it's missing something").spec != base);
}

#[test]
fn a_direction_toward_a_picture() {
    let (s, d) = after("make it feel like a rainy night");
    assert!(s.spec.dark > song().spec.dark && s.sounds.contains_key("chords"), "{d:?}");
}

#[test]
fn questions_and_other_talk_are_left_alone() {
    for w in ["why is the middle so long", "what is too dark", "is the bass too loud", "remind me to call mom, it's been too long", "my computer is too slow", "how do i make the drop bigger", "hello there", "the weather is nice", "thanks, that's lovely"] {
        let (s, d) = after(w);
        assert!(d.is_empty() && s.spec == song().spec, "{w}: {d:?}");
    }
}

#[test]
fn plain_changes_still_mean_what_they_did() {
    assert!(after("make it darker").1.iter().any(|d| d == "darker"));
    assert!(after("louder drums, more reverb on the lead").1.len() == 2);
    assert!(after("swap the piano for a pad").1[0].starts_with("chords → "));
    assert!(after("add a bridge").1[0].starts_with("new bridge"));
    assert!(after("the bridge is boring").1[0].starts_with("no bridge"));
}

#[test]
fn what_it_says_reaches_the_notes() {
    // each of these has to change what's written in the sections it names, and only those
    let was = song();
    for (w, at) in [("make the second drop bigger", vec![4]), ("the verse is boring", vec![1]), ("make the breakdown darker", vec![3]), ("no drums in the verse", vec![1])] {
        let (mut s, d) = after(w);
        s.song = was.song.clone();
        let edits = producer::song_edits(&was, &s).unwrap_or_else(|| panic!("{w}: laid out again"));
        let moved: Vec<usize> = (0..edits.len()).filter(|i| !edits[*i].is_empty()).collect();
        assert_eq!(moved, at, "{w}: {d:?}");
    }
}

#[test]
fn never_claims_a_change_it_did_not_make() {
    let mut s = song();
    for w in ["darker", "too busy", "too bright", "it's way too loud and busy"] {
        let w = format!("way {w}");
        for _ in 0..12 {
            let was = s.clone();
            let did = producer::revise(&mut s, &w);
            if s.spec == was.spec && s.mix == was.mix && s.sounds == was.sounds {
                assert!(did.iter().all(|d| d.contains("already")), "{w}: {did:?}");
            }
        }
    }
}

#[test]
fn parts_come_in_later_or_earlier() {
    let (s, d) = after("bring the drums in later");
    assert!(!s.spec.form[0].only.contains(&"drums".to_string()) && !s.spec.form[0].only.is_empty(), "{d:?}");
    let (s, d) = after("the bass should come in earlier");
    assert!(s.spec.form[0].only.contains(&"bass".to_string()), "{d:?}");
}

#[test]
fn a_place_is_not_a_new_section() {
    let (s, d) = after("make it groovier in the verse");
    assert!(s.sections == song().sections && s.spec.form[1].push > 0, "{d:?}");
}

#[test]
fn back_and_again() {
    assert!(asks_back("undo") && asks_back("nah, go back") && asks_back("It was better before!") && !asks_back("go back to the verse and make it darker"));
    assert!(asks_again("even more") && asks_again("keep going") && !asks_again("more drums"));
}
