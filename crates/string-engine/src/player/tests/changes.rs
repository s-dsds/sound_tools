//! Chords, modes and knobs that change while something goes on, and keys that mean more than one thing.

use super::*;

#[test]
fn a_root_under_a_low_inversion_is_the_root() {
    // The root below these does not exist on the neck. It used to become the lowest key there is.
    let g = pattern(Kind::Roots, Grid::Eighth, "finger");
    for kind in [Kind::Roots, Kind::Upright] {
        for (low, add) in (24..40u8).flat_map(|low| [[0u8, 5, 9], [0, 3, 8], [0, 5, 8], [0, 4, 9]].map(|add| (low, add))) {
            let mut p = Stage::new(&plain(kind).groove(0, g).with("groove_on", 1.0));
            p.song = Some(0.0);
            let keys = add.map(|a| low + a);
            p.chord(&keys).seconds(0.1);
            let root = p.p.grasp.chord.root;
            assert!(!p.keys().is_empty() && p.keys().iter().all(|k| k % 12 == root), "{kind:?} {keys:?}: {:?}, not {root}", p.keys());
        }
    }
}

#[test]
fn an_octave_is_two_notes() {
    for kind in [Kind::Wacka, Kind::Offbeat] {
        for keys in [[45, 57], [57, 45], [52, 64], [48, 60]] {
            let mut p = Stage::with(kind, &[("play_style", f32::from(style(kind, "strum")))]);
            let mut both = keys.to_vec();
            both.sort();
            assert_eq!(p.chord(&keys).seconds(0.3).sounding(), both, "{kind:?}");
            p.let_go(&keys).seconds(1.0).assert_silent("octave");
        }
        // Three of them are a chord of one note, all of it.
        let mut p = Stage::with(kind, &[("play_style", f32::from(style(kind, "strum")))]);
        let rings = p.chord(&[45, 57, 69]).seconds(0.3).sounding();
        assert!(rings.len() >= 2 && rings.iter().all(|k| k % 12 == 9), "{kind:?}: {rings:?}");
    }
}

#[test]
fn a_tremolo_goes_on_through_a_change_of_chords() {
    for (kind, first, second) in [(Kind::Wacka, &[57u8, 60, 64][..], &[55u8, 59, 62][..]), (Kind::Roots, &[36], &[41])] {
        for gap in [0.0, 0.005, 0.4] {
            let mut p = Stage::exact(kind);
            p.chord(first).seconds(0.2).on(94, 0.78).seconds(0.6).let_go(first).seconds(gap);
            let (silent, before) = (p.sounding(), p.now);
            assert!(gap < 0.1 || silent.is_empty(), "{kind:?}: {silent:?} ring with nothing held");
            p.chord(second).seconds(0.12);
            let first = p.strikes_from(before).first().map(|s| s.0);
            assert!(first.is_some_and(|t| t - before < ms(116.0)), "{kind:?}: it goes on at once after {gap} s: {first:?}");
            let from = p.now;
            p.seconds(1.0);
            let mut all = p.strikes_from(from);
            all.dedup_by(|b, a| b.0 - a.0 < ms(30.0));
            assert!(all.len() >= 8, "{kind:?} after {gap} s: {} strokes in a second", all.len());
            let classes = |k: &[u8]| k.iter().fold(0u16, |m, k| m | 1 << (k % 12));
            assert_eq!(classes(&p.sounding()) & !classes(second), 0, "{kind:?}: on the new chord");
            // Without a chord it rests, and with its own key up it is over.
            p.let_go(second).seconds(0.5);
            assert!(p.sounding().is_empty() && p.p.is_idle(), "{kind:?} waits");
            p.off(94).chord(second).seconds(1.0);
            assert!(p.strikes_from(p.now - ms(800.0)).is_empty(), "{kind:?}: the key is up");
            p.let_go(second).seconds(1.0).assert_silent("tremolo");
        }
    }
}

#[test]
fn a_strum_after_a_line_note_is_a_strum() {
    // One Finger and In Key: with the style key of Line up again, the next key means a chord.
    let kind = Kind::Wacka;
    for mode in [1.0, 2.0] {
        let mut p = Stage::with(kind, &[("play_style", 1.0), ("play_legato", 1.0), ("chord_keys", mode)]);
        p.on(style_key(kind, "line"), 0.5).on(57, 0.78).seconds(0.3).off(style_key(kind, "line")).seconds(0.05);
        let from = p.now;
        p.on(59, 0.78).seconds(0.02).off(57).seconds(0.3);
        assert!(p.strikes_from(from).len() >= 3 && p.sounding().len() >= 3, "mode {mode}: {:?}", p.sounding());
        // Two notes of a line are still one.
        let mut p = Stage::with(kind, &[("play_style", f32::from(style(kind, "line"))), ("play_legato", 1.0), ("chord_keys", mode)]);
        p.on(57, 0.78).seconds(0.3).on(59, 0.78).seconds(0.3);
        assert_eq!((p.keys().len(), p.sounding()), (1, vec![59]), "mode {mode}");
    }
}

#[test]
fn stopped_is_over_with_another_patch_or_when_the_keys_mean_something_else() {
    let g = pattern(Kind::Roots, Grid::Eighth, "finger");
    let patch = plain(Kind::Roots).groove(0, g).with("groove_on", 1.0).with("play_right_keys", 2.0);
    let stopped = || {
        let mut p = Stage::new(&patch);
        p.on(33, 0.78).seconds(0.6).on(95, 0.8).off(95).off(33).seconds(1.0);
        p
    };
    let plays = |p: &mut Stage| {
        let from = p.now;
        p.on(33, 0.78).seconds(1.0);
        p.strikes_from(from).len() >= 4
    };
    let mut p = stopped();
    assert!(!plays(&mut p), "stopped it is");
    let mut p = stopped();
    p.p.set_values(&patch.clone().with("hand_dig", 0.8).values);
    assert!(!plays(&mut p), "and a knob does not start it");
    // The keys play strokes now, and there would be no way to start it again.
    let mut p = stopped();
    p.p.set_values(&patch.clone().with("play_right_keys", 1.0).values);
    assert!(plays(&mut p));
    // Another patch brings patterns of its own; somebody who draws in one changes only that.
    let mut other = patch.clone();
    other.grooves[3] = pattern(Kind::Roots, Grid::Eighth, "finger ghost");
    let mut p = stopped();
    p.p.set_grooves(&other.grooves);
    assert!(!plays(&mut p));
    other.grooves[0] = pattern(Kind::Roots, Grid::Sixteenth, "finger . ghost");
    other.grooves[1] = pattern(Kind::Roots, Grid::Eighth, "ghost");
    let mut p = stopped();
    p.p.set_grooves(&other.grooves);
    assert!(plays(&mut p));
}

#[test]
fn the_key_that_stops_the_strings_stops_nothing_else() {
    for kind in Kind::INSTRUMENTS {
        let mut p = Stage::with(kind, &[("play_style", if kind.is_guitar() { 1.0 } else { 0.0 })]);
        p.chord(some_keys(kind)).seconds(0.5).on(95, 0.8).seconds(0.05);
        assert!(p.sounding().is_empty(), "{kind:?}");
        p.off(95).let_go(some_keys(kind)).seconds(0.3);
        let from = p.now;
        p.chord(some_keys(kind)).seconds(0.2);
        assert!(!p.strikes_from(from).is_empty() && !p.sounding().is_empty(), "{kind:?}: the next chord is struck");
    }
}

#[test]
fn the_wheels_hold_through_a_panic() {
    let kind = Kind::Upright;
    let mut p = Stage::with(kind, &[]);
    p.p.mod_wheel(1.0);
    p.on(45, 0.8).seconds(0.2);
    p.p.all_off();
    let from = p.now;
    p.seconds(0.1);
    let wide = |e: &&(u64, Action)| e.0 >= from && matches!(e.1, Action::Vibrato { semitones, .. } if semitones > 0.0);
    assert!(p.out.iter().any(|e| wide(&e)), "whoever stopped the strings has forgotten the vibrato, and is told again");
}

#[test]
fn a_new_bend_range_counts_at_once() {
    let mut p = Stage::with(Kind::Roots, &[("play_bend", 2.0)]);
    p.p.pitch_bend(1.0);
    p.on(33, 0.78).seconds(0.2);
    p.p.set_values(&plain(Kind::Roots).with("play_bend", 12.0).values);
    p.seconds(0.2);
    let bent = |a: &Action| if let Action::Bend { semitones } = a { Some(*semitones) } else { None };
    let bends: Vec<f32> = p.out.iter().filter_map(|(_, a)| bent(a)).collect();
    assert_eq!(bends, [2.0, 12.0]);
}
