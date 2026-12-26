//! Notes on a string that somebody pointed at.

use super::*;
use fingering::on_string;

/// One note at a time from every key, on a guitar too.
fn single(kind: Kind, more: &[(&str, f32)]) -> Stage {
    let single: &[(&str, f32)] = if kind.is_guitar() { &[("chord_keys", 3.0)] } else { &[] };
    Stage::with(kind, &[single, more].concat())
}

/// The string and the key of every stroke.
fn struck(p: &Stage) -> Vec<(u8, u8)> {
    p.strikes().iter().zip(p.keys()).map(|(strike, key)| (strike.1, key)).collect()
}

fn at(p: &mut Stage, key: u8, string: u8) -> &mut Stage {
    p.p.note_on_string(key, 0.78, string);
    p
}

#[test]
fn a_note_is_on_the_string_that_is_pointed_at_wherever_it_can_be() {
    for kind in Kind::INSTRUMENTS {
        let (low, high) = kind.range();
        let mut free = 0;
        for key in low..=high {
            for string in 0..kind.tuning().len() as u8 {
                let mut p = single(kind, &[]);
                at(&mut p, key, string).seconds(0.1);
                let is = struck(&p);
                if on_string(kind, string, key).is_some() {
                    assert_eq!(is, [(string, key)], "{kind:?}");
                    let mut p = single(kind, &[]);
                    free += usize::from(struck(p.on(key, 0.78).seconds(0.1)) != is);
                } else {
                    let mut p = single(kind, &[]);
                    assert_eq!(is, struck(p.on(key, 0.78).seconds(0.1)), "{kind:?} {key}: {string} does not have it");
                }
                p.off(key).seconds(1.0);
                p.assert_silent("pointed at");
            }
        }
        assert!(free > 20, "{kind:?}: left alone the hand would have gone to another string {free} times");
    }
}

#[test]
fn two_keys_of_a_guitar_as_played_are_a_chord_and_one_is_where_it_is_pointed_at() {
    for kind in [Kind::Offbeat, Kind::Wacka] {
        // The strings of the set are the high ones: the wish goes over them.
        let mut p = Stage::with(kind, &[("chord_keys", 0.0), ("play_style", 1.0)]);
        assert_eq!(p.p.s.keys, KeyMode::AsPlayed);
        at(&mut p, 50, 0).seconds(0.2).off(50).seconds(0.5);
        assert_eq!(struck(&p), [(0, 50)], "{kind:?}");
        let mut chords = [0, 1].map(|pointed| {
            let mut p = Stage::with(kind, &[("chord_keys", 0.0), ("play_style", 1.0)]);
            p.on(57, 0.78);
            if pointed == 1 { at(&mut p, 64, 1) } else { p.on(64, 0.78) }.seconds(0.2);
            (p.sounding(), p.let_go(&[57, 64]).seconds(0.5).out.len())
        });
        chords.iter_mut().for_each(|c| c.0.sort());
        assert_eq!(chords[0], chords[1], "{kind:?}");
        assert_eq!(chords[0].0, [57, 64]);
    }
}

#[test]
fn a_line_hammers_on_the_string_it_is_on_and_strikes_another() {
    let mut p = single(Kind::Roots, &[("play_legato", 1.0)]);
    at(&mut p, 40, 0).seconds(0.3);
    at(&mut p, 42, 0).seconds(0.3);
    assert_eq!((struck(&p), p.sounding()), (vec![(0, 40)], vec![42]), "a hammer");
    at(&mut p, 43, 1).seconds(0.3);
    assert_eq!((struck(&p), p.sounding()), (vec![(0, 40), (1, 43)], vec![43]), "struck, and the string it left is quiet");
    // The next one is free again: near the hand, and that is on the string that rings.
    p.on(45, 0.78).seconds(0.3);
    assert_eq!((struck(&p).len(), p.sounding()), (2, vec![45]));
    p.let_go(&[40, 42, 43, 45]).seconds(0.5);
    p.assert_silent("a line");
}

#[test]
fn a_string_that_another_key_holds_goes_over_to_the_new_one() {
    let mut p = Stage::with(Kind::Upright, &[("bass_voices", 1.0)]);
    at(&mut p, 33, 1).seconds(0.2);
    at(&mut p, 45, 2).seconds(0.2);
    assert_eq!(p.sounding(), [33, 45]);
    at(&mut p, 36, 1).seconds(0.2);
    assert_eq!(p.sounding(), [36, 45], "the other string rings on");
    // Its first key has nothing to say any more.
    p.off(33).seconds(0.2);
    assert_eq!(p.sounding(), [36, 45]);
    p.off(36).seconds(0.2);
    assert_eq!(p.sounding(), [45]);
    p.off(45).seconds(0.5);
    p.assert_silent("several");
}

#[test]
fn where_a_key_means_a_chord_a_pattern_or_no_note_the_wish_says_nothing() {
    let same = |values: &[(&str, f32)], kind: Kind, key: u8, pattern: Option<Groove>| {
        let play = |string: Option<u8>| {
            let mut p = Stage::with(kind, values);
            if let Some(g) = pattern {
                p.p.set_grooves(&[g; GROOVES]);
            }
            match string {
                Some(s) => p.p.note_on_string(key, 0.78, s),
                None => p.p.note_on(key, 0.78),
            }
            p.seconds(0.7).off(key).seconds(0.7);
            p.out
        };
        let without = play(None);
        for string in [0, 1, 3, 5, 6, 200, 255] {
            assert_eq!(format!("{:?}", play(Some(string))), format!("{without:?}"), "{kind:?} {key} on {string}");
        }
        without.len()
    };
    for kind in [Kind::Offbeat, Kind::Wacka] {
        assert!(same(&[("chord_keys", 1.0)], kind, 57, None) > 0);
        // A stroke of the right hand, a style, and what is no key at all.
        for key in [RIGHT_KEY, kind.style_key(), 0, 127, 128, 255] {
            same(&[], kind, key, None);
        }
    }
    let kind = Kind::Roots;
    let g = pattern(kind, Grid::Sixteenth, "finger . . finger . . finger .");
    assert!(same(&[("groove_on", 1.0)], kind, 33, Some(g)) > 0);
}
