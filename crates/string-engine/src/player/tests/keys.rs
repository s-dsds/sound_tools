//! Notes, styles, legato, the right hand's keys, and letting go.

use super::*;

const BASSES: [Kind; 2] = [Kind::Upright, Kind::Roots];

#[test]
fn every_style_sounds_when_a_key_goes_down_and_ends_after_it_comes_up() {
    for kind in Kind::INSTRUMENTS {
        for i in 0..STYLES as u8 {
            for velocity in [0.05, 0.5, 1.0] {
                let mut p = Stage::with(kind, &[("play_touch", 1.0)]);
                p.on(kind.style_key() + i, 0.5);
                some_keys(kind).iter().for_each(|k| p.p.note_on(*k, velocity));
                p.seconds(0.8);
                let name = kind.styles()[i as usize].name;
                let sound = |a: &Action| matches!(a, Action::Strike { .. } | Action::Bow { .. } | Action::Knock { .. });
                assert!(p.out.iter().any(|(_, a)| sound(a)), "{kind:?} {name} at {velocity}");
                p.let_go(some_keys(kind)).off(kind.style_key() + i).seconds(2.0);
                p.assert_silent(name);
            }
        }
    }
}

#[test]
fn a_note_begins_on_the_frame_its_key_goes_down_and_dies_when_it_comes_up() {
    for kind in Kind::INSTRUMENTS {
        let mut p = Stage::with(kind, &[("play_style", 1.0)]);
        let key = some_keys(kind)[0];
        p.until(1000).on(key, 0.78).until(30_000);
        assert_eq!(p.notes(), [(1000, key)]);
        assert_eq!(p.sounding(), [key]);
        p.off(key).seconds(0.5);
        let end = p.out.iter().rev().find(|(_, a)| matches!(a, Action::Damp { .. })).map(|e| e.0);
        assert_eq!(end, Some(30_000), "{kind:?}");
        p.assert_silent("released");
    }
}

#[test]
fn a_tap_is_still_a_note() {
    let mut p = Stage::exact(Kind::Roots);
    p.on(33, 0.78).until(1).off(33).seconds(0.5);
    let end = p.out.iter().find(|(_, a)| matches!(a, Action::Damp { .. })).unwrap().0;
    assert_eq!(end, ms(45.0));
    p.assert_silent("tapped");
    // On and off before anything happened at all.
    p.on(33, 0.78).off(33).seconds(0.5);
    assert_eq!(p.keys(), [33, 33]);
    p.assert_silent("tapped at once");
}

#[test]
fn overlapping_notes_hammer_pull_and_slide_and_go_back() {
    for kind in BASSES {
        let mut p = Stage::exact(kind);
        p.on(34, 0.78).seconds(0.3).on(36, 0.78).seconds(0.1);
        // A trill: the lower key stays down.
        p.off(36).seconds(0.1).on(36, 0.78).seconds(0.1).off(36).seconds(0.1);
        assert_eq!(p.keys(), [34], "{kind:?} strikes once");
        let kinds: Vec<_> = p.moves().iter().map(|m| (m.1, matches!(m.2, Landing::Hammer(_)))).collect();
        assert_eq!(kinds, [(36, true), (34, false), (36, true), (34, false)]);
        // Far away on the same string it slides.
        p.on(41, 0.78).seconds(0.3);
        assert!(matches!(p.moves().last(), Some((_, 41, Landing::Slide(_)))), "{kind:?} {:?}", p.moves());
        assert_eq!(p.sounding(), [41]);
        p.off(41).off(34).seconds(0.5);
        p.assert_silent("legato");
    }
}

#[test]
fn legato_goes_where_the_parameter_says() {
    let last = |legato: f32| {
        let mut p = Stage::with(Kind::Roots, &[("play_legato", legato)]);
        p.on(34, 0.78).seconds(0.3).on(36, 0.78).seconds(0.3);
        assert_eq!(p.sounding(), [36]);
        (p.keys().len(), p.moves().last().map(|m| m.2))
    };
    assert_eq!(last(0.0), (2, None), "off: struck again");
    assert!(matches!(last(1.0), (1, Some(Landing::Hammer(_)))));
    assert!(matches!(last(2.0), (1, Some(Landing::Slide(_)))));
}

#[test]
fn a_bass_plays_one_note_at_a_time_unless_told_otherwise() {
    let mut p = Stage::with(Kind::Upright, &[("play_legato", 0.0)]);
    p.on(33, 0.78).seconds(0.2).on(45, 0.78).seconds(0.2);
    assert_eq!(p.sounding(), [45]);
    let mut p = Stage::with(Kind::Upright, &[("bass_voices", 1.0)]);
    p.on(33, 0.78).seconds(0.2).on(45, 0.78).seconds(0.2);
    assert_eq!(p.sounding(), [33, 45], "a double stop");
    p.off(33).seconds(0.2);
    assert_eq!(p.sounding(), [45]);
    // More keys than strings: the hand does what it can.
    p.chord(&[40, 43, 47, 50, 52, 55]).seconds(0.2);
    assert!(p.sounding().len() <= 4);
    p.let_go(&[45, 40, 43, 47, 50, 52, 55]).seconds(0.5);
    p.assert_silent("several");
}

#[test]
fn a_line_on_a_guitar_goes_on_with_the_left_hand_alone() {
    let line = [("play_style", 1.0), ("play_legato", 3.0), ("play_neck", 5.0)];
    for kind in [Kind::Offbeat, Kind::Wacka] {
        let mut p = Stage::with(kind, &line);
        p.on(60, 0.78).seconds(0.25).on(62, 0.78).seconds(0.02).off(60).seconds(0.25);
        assert_eq!((p.keys(), p.sounding()), (vec![60], vec![62]), "{kind:?}");
        assert!(matches!(p.moves()[0], (_, 62, Landing::Hammer(_))));
        p.on(65, 0.78).on(69, 0.78).seconds(0.3);
        assert_eq!(p.sounding(), [65, 69], "two at once are a chord");
        p.let_go(&[62, 65, 69]).seconds(0.5);
        p.assert_silent("line");
    }
}

#[test]
fn a_chopped_line_strikes_each_note_alone_though_keys_overlap() {
    let mut p = Stage::with(Kind::Wacka, &[("play_legato", 1.0)]);
    for key in [57, 60, 62, 64] {
        p.on(key, 0.78).seconds(0.22).off(key - 3).off(key - 2);
    }
    assert_eq!(p.keys(), [57, 60, 62, 64]);
}

#[test]
fn style_keys_hold_latch_and_let_go() {
    let kind = Kind::Upright;
    let mut p = Stage::exact(kind);
    let bow = style_key(kind, "bow");
    let bowed = |p: &Stage| p.out.iter().filter(|(_, a)| matches!(a, Action::Bow { force, .. } if *force > 0.0)).count();
    p.on(bow, 0.5).on(36, 0.78).seconds(0.3).off(36).seconds(0.3);
    assert_eq!((bowed(&p), p.strikes().len()), (1, 0));
    p.off(bow).on(36, 0.78).seconds(0.3).off(36).seconds(0.3);
    assert_eq!((bowed(&p), p.strikes().len()), (1, 1), "back to the style of the knob");
    // Latched it stays until the next one, or until the knob moves.
    let mut p = Stage::with(kind, &[("play_latch", 1.0)]);
    p.on(bow, 0.5).off(bow).on(36, 0.78).seconds(0.2).off(36).seconds(0.2);
    assert_eq!((bowed(&p), p.strikes().len()), (1, 0));
    let patch = plain(kind).with("play_latch", 1.0).with("play_style", 2.0);
    p.p.set_values(&patch.values);
    p.on(36, 0.78).seconds(0.2).off(36).seconds(0.2);
    assert_eq!((bowed(&p), p.strikes().len()), (1, 1));
}

#[test]
fn a_soft_touch_ghosts_only_when_touch_is_on() {
    for (touch, dead) in [(0.0, false), (1.0, true)] {
        let mut p = Stage::with(Kind::Roots, &[("play_touch", touch)]);
        p.on(33, 0.1).seconds(0.02);
        assert_eq!(p.sounding().is_empty(), dead);
    }
}

#[test]
fn the_borders_of_ghosts_and_accents_can_be_moved() {
    let played = |velocity: f32, soft: f32, hard: f32| {
        let mut p = Stage::with(Kind::Upright, &[("play_touch", 1.0), ("play_soft", soft), ("play_hard", hard)]);
        p.on(36, velocity).seconds(0.1);
        let mut t = Telemetry::default();
        p.p.show(&mut t);
        Kind::Upright.styles()[t.style as usize].key
    };
    assert_eq!([0.2, 0.3, 0.9, 1.0].map(|v| played(v, 0.225, 0.94)), ["ghost", "finger", "finger", "dig"]);
    assert_eq!([0.2, 0.3, 0.9, 1.0].map(|v| played(v, 0.4, 0.8)), ["ghost", "ghost", "dig", "dig"]);
    assert_eq!([0.0, 0.3, 0.9, 1.0].map(|v| played(v, 0.0, 1.0)), ["finger"; 4]);
}

#[test]
fn the_top_of_a_high_chord_is_no_right_hand_key() {
    let strikes = |keys: &[u8], apart: f64| {
        let mut p = Stage::with(Kind::Offbeat, &[("play_style", 1.0), ("chord_direction", 2.0)]);
        for k in keys {
            p.on(*k, 0.78).seconds(apart);
        }
        p.seconds(0.15);
        let name = String::from_utf8_lossy(&p.p.chord()).trim_end_matches('\0').to_owned();
        let strokes = p.p.seen.strokes;
        p.let_go(keys).seconds(1.0).assert_silent("its keys are up");
        (name, strokes)
    };
    // A minor with its third above the 83 keys that notes have.
    assert_eq!(strikes(&[76, 81, 84], 0.0), ("Am/E".into(), 1));
    assert_eq!(strikes(&[76, 81, 84], 0.004), ("Am/E".into(), 1));
    // The same key a moment later, far over the chord, or one the chord has already: the right hand.
    assert_eq!(strikes(&[76, 81, 84], 0.02).1, 2);
    assert_eq!(strikes(&[57, 60, 64, 86], 0.0), ("Am".into(), 2));
    assert_eq!(strikes(&[72, 76, 79, 84], 0.0), ("C".into(), 2));
}

#[test]
fn a_key_can_be_asked_whether_it_is_a_note_before_it_goes_down() {
    for kind in Kind::INSTRUMENTS {
        let p = Stage::with(kind, &[]);
        let (low, high) = kind.range();
        let notes: Vec<u8> = (0..=127).filter(|key| p.p.is_note(*key)).collect();
        assert_eq!(notes, (low..=high).collect::<Vec<_>>(), "{kind:?}");
    }
    let mut p = Stage::with(Kind::Offbeat, &[]);
    p.on(76, 0.78).on(81, 0.78);
    assert!(p.p.is_note(84), "the top of the chord");
    assert!(!p.p.is_note(96) && !p.p.is_note(24), "far over it, and a style");
    p.seconds(0.05);
    assert!(!p.p.is_note(84), "too late for the chord");
}

#[test]
fn right_hand_keys_strike_what_the_left_hand_holds() {
    let kind = Kind::Roots;
    let mut p = Stage::with(kind, &[("play_neck", 5.0)]);
    // From the first right hand key on the left hand only fingers.
    p.on(84, 0.78).seconds(0.1).off(84).on(33, 0.78).seconds(0.1);
    assert_eq!(p.keys(), [] as [u8; 0], "a ghost, and a finger that goes down without a sound");
    for (key, note) in [(84, 33), (85, 32), (86, 40), (88, 45), (91, 31), (84, 33)] {
        p.on(key, 0.78).seconds(0.2);
        assert_eq!(p.sounding(), [note], "right hand key {key}");
        p.off(key).seconds(0.2);
        assert!(p.sounding().is_empty(), "and it ends with it");
    }
    // The left hand moves while the right one rings: it goes along.
    p.on(84, 0.78).seconds(0.2).on(35, 0.78).seconds(0.2);
    assert_eq!(p.sounding(), [35]);
    p.on(95, 0.78).seconds(0.1);
    assert!(p.sounding().is_empty(), "the B stops everything");
    p.let_go(&[84, 95, 33, 35]).seconds(0.5);
    p.assert_silent("right hand");
    // Two phrases later nobody plays with the right hand any more: the left one strikes again.
    let before = p.keys().len();
    p.on(33, 0.78).seconds(0.1).off(33).seconds(0.1).on(33, 0.78).seconds(0.1);
    assert!(p.keys().len() > before);
}

#[test]
fn right_hand_keys_strum_the_chord_that_is_held() {
    let mut p = Stage::with(Kind::Offbeat, &[("play_style", 1.0)]);
    p.on(88, 0.78).seconds(0.1);
    assert!(p.strikes().len() >= 3 && p.keys().is_empty(), "nothing held: chk");
    p.off(88).chord(&[57, 60, 64]).seconds(0.1);
    assert!(p.keys().is_empty(), "held without a sound");
    p.on(84, 0.78).seconds(0.1).off(84);
    let down = p.keys();
    assert_eq!(down, [57, 60, 64]);
    p.on(86, 0.78).seconds(0.1).off(86);
    assert_eq!(p.keys()[3..], [64, 60, 57], "up");
    p.on(90, 0.78).seconds(0.1).off(90).on(87, 0.78).seconds(0.1).off(87);
    let halves = &p.keys()[6..];
    assert!(halves.len() >= 2 && halves[0] == 64 && halves.contains(&57), "{halves:?}");
    assert!(!p.sounding().is_empty(), "a strum rings on while the left hand holds it");
    p.let_go(&[57, 60, 64]).seconds(0.5);
    p.assert_silent("strummed");
}

#[test]
fn every_right_hand_key_ends_with_its_key_and_the_chord() {
    for kind in Kind::INSTRUMENTS {
        for i in 0..RIGHT_KEYS as u8 {
            for right_first in [true, false] {
                let mut p = Stage::exact(kind);
                p.chord(some_keys(kind)).seconds(0.1).on(84 + i, 0.8).seconds(0.7);
                if right_first {
                    p.off(84 + i).seconds(0.1).let_go(some_keys(kind));
                } else {
                    p.let_go(some_keys(kind)).seconds(0.1).off(84 + i);
                }
                p.seconds(1.5).assert_silent(&format!("key {i}"));
            }
        }
    }
}

#[test]
fn right_hand_keys_do_nothing_when_off() {
    let mut p = Stage::with(Kind::Wacka, &[("play_right_keys", 0.0)]);
    p.on(84, 0.8).seconds(0.2);
    assert!(p.strikes().is_empty());
    p.off(84).seconds(0.1).assert_silent("off");
}

#[test]
fn letting_go_of_part_of_a_chord_leaves_the_rest() {
    let mut p = Stage::with(Kind::Offbeat, &[("play_style", 1.0)]);
    p.chord(&[57, 60, 64]).seconds(0.5).off(60).seconds(0.3);
    assert_eq!(p.sounding(), [57, 64]);
    // The keys of a chord never come up together: nothing may be struck or moved on the way.
    let strikes = p.strikes().len();
    p.off(57).seconds(0.02).off(64).seconds(0.5);
    assert_eq!((p.strikes().len(), p.moves().len()), (strikes, 0));
    p.assert_silent("let go");
}

#[test]
fn note_offs_come_in_any_order() {
    for kind in Kind::INSTRUMENTS {
        for style in 0..STYLES as u8 {
            let several = [("play_style", f32::from(style)), ("bass_voices", f32::from(style % 2))];
            let mut p = Stage::with(kind, &several[..if kind.is_guitar() { 1 } else { 2 }]);
            for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0], [2, 0, 1]] {
                let keys = [40, 47, 52];
                for k in keys {
                    p.on(k, 0.7).seconds(0.05);
                }
                for i in order {
                    p.off(keys[i]).seconds(0.03);
                }
                p.seconds(1.5).assert_silent(&format!("{order:?} style {style}"));
            }
        }
    }
}

#[test]
fn choking_and_stopping_are_immediate() {
    for kind in Kind::INSTRUMENTS {
        let mut p = Stage::with(kind, &[("play_style", 1.0)]);
        let keys = some_keys(kind);
        p.chord(keys).seconds(0.2);
        keys.iter().for_each(|k| p.p.choke(*k));
        p.until(p.now + 1);
        p.assert_silent("choked");
        p.chord(keys).seconds(0.2).p.all_off();
        p.until(p.now + 1);
        p.assert_silent("all off");
        p.chord(keys).seconds(0.2).p.all_notes_off();
        p.seconds(1.0).assert_silent("all notes off");
    }
}

#[test]
fn wheels_reach_the_strings() {
    let mut p = Stage::with(Kind::Upright, &[("play_bend", 2.0), ("play_wheel", 1.0), ("play_press", 3.0)]);
    p.on(36, 0.78).seconds(0.1);
    p.p.pitch_bend(-0.5);
    p.p.mod_wheel(1.0);
    p.p.pressure(0.5);
    let from = p.out.len();
    p.seconds(0.1);
    let new: Vec<_> = p.out[from..].iter().map(|e| e.1).collect();
    assert!(new.contains(&Action::Bend { semitones: -1.0 }), "{new:?}");
    assert!(new.iter().any(|a| matches!(a, Action::Vibrato { semitones, .. } if *semitones > 0.3)));
    assert!(new.iter().any(|a| matches!(a, Action::Palm { amount, .. } if *amount > 0.4)));
    // What belongs to the rig can be asked for.
    let mut p = Stage::with(Kind::Offbeat, &[("play_wheel", 6.0), ("play_press", 6.0)]);
    p.p.mod_wheel(0.7);
    p.p.pressure(0.7);
    assert_eq!((p.p.target(6), p.p.target(4)), (1.0, 0.0));
}

#[test]
fn the_display_is_told_what_is_played() {
    let mut p = Stage::with(Kind::Wacka, &[("chord_strings", 2.0), ("play_style", 1.0)]);
    let mut t = Telemetry::default();
    p.p.show(&mut t);
    assert_eq!((t.chord(), t.strokes), ("", 0));
    p.chord(&[52, 56, 62, 66]).seconds(0.2);
    p.p.show(&mut t);
    assert_eq!((t.chord(), t.strokes, t.style), ("E9", 1, 1));
    assert!(t.strings.iter().filter(|s| s.held).count() >= 3 && t.strings.iter().any(|s| s.hits > 0));
    assert!((0.0..1.0).contains(&t.place));
    p.let_go(&[52, 56, 62, 66]).seconds(0.5);
    p.p.show(&mut t);
    assert!(t.chord().is_empty() && t.strings.iter().all(|s| !s.held));
}

#[test]
fn a_stroke_too_short_to_ring_is_shown_too() {
    for kind in Kind::INSTRUMENTS {
        let mut t = Telemetry::default();
        let mut shows = |p: &Stage| {
            p.p.show(&mut t);
            t.style
        };
        let name = if kind.is_guitar() { "scratch" } else { "ghost" };
        let (short, short_key) = (style(kind, name), style_key(kind, name));
        let other = style(kind, "slide");
        let mut p = Stage::with(kind, &[]);
        let key = kind.tuning()[0] + 5;
        // Struck with its style key, which is up again at once: the pad stays lit for a moment.
        p.on(short_key, 0.8).on(key, 0.8).seconds(0.02);
        p.off(short_key).seconds(0.1);
        assert_eq!(shows(&p), short, "{kind:?}, 0.12 s after it");
        p.seconds(0.06);
        assert_eq!(shows(&p), 0, "{kind:?}: over, and the next key plays the style that is set");
        // Not for longer than until the next stroke.
        p.off(key).seconds(0.3);
        p.on(short_key, 0.8).on(key, 0.8).seconds(0.02);
        p.off(short_key).off(key).seconds(0.03);
        p.on(style_key(kind, "slide"), 0.8).on(key, 0.8).seconds(0.03);
        assert_eq!(shows(&p), other, "{kind:?}");
    }
}

#[test]
fn a_drop_dives_and_opens_the_echo_for_a_while() {
    let kind = Kind::Roots;
    for key in [28, 33, 40] {
        let mut p = Stage::with(kind, &[("play_style", f32::from(style(kind, "drop")))]);
        p.on(key, 0.8).seconds(2.0);
        let throws: Vec<_> = p.out.iter().filter(|(_, a)| matches!(a, Action::Throw { .. })).collect();
        assert_eq!(throws.len(), 2);
        assert!(p.moves().iter().any(|m| matches!(m.2, Landing::Slide(_)) && m.1 < key), "{key} goes down");
        p.off(key).seconds(0.1).assert_silent("dropped");
    }
}

#[test]
fn a_finger_called_away_before_it_lands_goes_on_from_where_it_is() {
    // Slide In strikes at the sixth fret, on the way to the ninth. The left hand moves to the
    // seventh before the slide has begun: that is up, not down.
    let mut p = Stage::with(Kind::Roots, &[("play_neck", 11.0), ("play_slide", 500.0)]);
    p.on(37, 0.78).seconds(0.2).on(92, 0.78).seconds(0.008);
    assert_eq!(p.p.hands.courses[0].wire.fret, 6.0);
    p.on(35, 0.78).seconds(0.2);
    assert_eq!(p.sounding(), [35]);
    assert!(p.moves().iter().all(|m| m.1 == 35), "it never was at the ninth: {:?}", p.moves());
    p.let_go(&[37, 35, 92]).seconds(0.5).assert_silent("called away");
    // The same with the hammer of a style: called back to the very fret it was struck at, it stays.
    for second in [35, 34, 33] {
        let mut p = Stage::with(Kind::Roots, &[]);
        let hammer = style_key(Kind::Roots, "hammer");
        p.on(hammer, 0.5).on(36, 0.78).off(hammer).seconds(0.03).on(second, 0.78).seconds(0.2);
        assert_eq!((p.keys(), p.sounding()), (vec![34], vec![second]));
        p.let_go(&[36, second]).seconds(0.5).assert_silent("hammer");
    }
}

#[test]
fn a_pluck_that_is_called_off_leaves_the_bow_known() {
    // The right hand strikes the bowed string a little later than the key (a rake comes first), and
    // something else takes the strings over before it does: the bow has to come off all the same.
    let mut p = Stage::with(Kind::Upright, &[]);
    p.on(style_key(Kind::Upright, "bow"), 0.5).on(34, 0.78).seconds(0.2);
    p.on(90, 0.78).seconds(0.01).on(92, 0.78).seconds(0.2);
    let bowed = p.out.iter().filter_map(|(_, a)| if let Action::Bow { force, .. } = a { Some(*force > 0.0) } else { None });
    assert_eq!(bowed.last(), Some(false));
    p.let_go(&[22, 34, 90, 92]).seconds(0.5).assert_silent("bow and pluck");
}

#[test]
fn a_wheel_that_moves_with_a_key_does_not_put_the_bow_back() {
    let mut p = Stage::with(Kind::Upright, &[("play_press", 3.0)]);
    p.on(style_key(Kind::Upright, "bow"), 0.5).on(52, 0.78).seconds(0.05);
    // The rake lifts the bow at this frame, and the pressure of the keys changes at the same one.
    p.p.pressure(0.7);
    p.on(90, 0.78).seconds(0.2);
    p.let_go(&[22, 52, 90]).seconds(0.5).assert_silent("bow, rake and wheel");
}

#[test]
fn a_roll_of_the_right_hand_goes_along_with_the_left() {
    for (kind, key) in [(Kind::Roots, 94), (Kind::Upright, 94), (Kind::Offbeat, 94), (Kind::Wacka, 94)] {
        let mut p = Stage::with(kind, &[("play_right_keys", 1.0)]);
        let (first, second): (&[u8], &[u8]) = if kind.is_guitar() { (&[57, 60, 64], &[55, 59, 62]) } else { (&[36], &[41]) };
        p.chord(first).seconds(0.2).on(key, 0.78).seconds(0.6);
        let moved = p.now;
        p.chord(second).let_go(first).seconds(0.6);
        let after: Vec<_> = p.notes().into_iter().filter(|n| n.0 > moved + ms(130.0)).map(|n| n.1 % 12).collect();
        assert!(after.len() >= 3 && after.iter().all(|n| second.iter().any(|k| k % 12 == *n)), "{kind:?} {after:?}");
        p.off(key).let_go(second).seconds(0.5).assert_silent("rolled");
    }
}

#[test]
fn a_shake_goes_along_with_the_left_hand_too() {
    // Struck by the right hand in the style of the left.
    let mut p = Stage::with(Kind::Wacka, &[("play_style", 8.0), ("play_neck", 9.0)]);
    p.chord(&[57, 60, 64]).seconds(0.2).on(84, 0.78).seconds(0.5).chord(&[64]).let_go(&[57, 60]).seconds(0.5);
    p.let_go(&[64, 84]).seconds(0.5).assert_silent("shaken");
}

#[test]
fn a_note_that_was_bent_goes_on_straight() {
    // To the next fret, and back to the one the finger never left: that is a bend let down.
    for next in [65, 62] {
        let mut p = Stage::with(Kind::Wacka, &[("play_style", f32::from(style(Kind::Wacka, "line")))]);
        let bend = style_key(Kind::Wacka, "bend");
        p.on(bend, 0.5).on(64, 0.78).seconds(0.3).off(bend).seconds(0.1).on(next, 0.78).off(64).seconds(0.2);
        assert_eq!(p.strikes().len(), 1, "it goes on");
        let (s, _) = p.p.line.unwrap();
        let w = &p.p.hands.courses[s as usize].wire;
        assert_eq!((Kind::Wacka.tuning()[s as usize] as f32 + w.fret, w.pushed), (f32::from(next), 0.0));
    }
}

#[test]
fn a_finger_put_right_right_away_is_not_heard() {
    // Keys of a chord 8 ms apart: the later it is noticed that a finger is wrong, the harder it lands.
    let mut p = Stage::with(Kind::Wacka, &[("play_style", 1.0)]);
    p.chord(&[52, 56, 62, 66]).seconds(0.3).let_go(&[52, 56, 62, 66]).seconds(0.3);
    let from = p.now;
    for k in [67, 64, 60, 57] {
        p.on(k, 0.78).seconds(0.008);
    }
    let forces: Vec<_> = p.out.iter().filter(|e| e.0 >= from).filter_map(|(_, a)| match a {
        Action::Stop { how: Landing::Hammer(f) | Landing::Pull(f), .. } => Some(*f),
        _ => None,
    }).collect();
    assert!(!forces.is_empty() && forces.iter().all(|f| *f < 0.3), "{forces:?}");
}

#[test]
fn a_tremolo_ends_when_the_line_goes_on_without_it() {
    let (tremolo, pluck) = (f32::from(style(Kind::Offbeat, "tremolo")), style_key(Kind::Offbeat, "pluck"));
    let mut p = Stage::with(Kind::Offbeat, &[("chord_keys", 3.0), ("play_legato", 1.0), ("play_style", tremolo)]);
    p.on(50, 0.78).seconds(0.5).on(pluck, 0.5).on(48, 0.78).seconds(0.3);
    let from = p.now;
    p.seconds(0.5);
    assert_eq!((p.sounding(), p.strikes_from(from).len()), (vec![48], 0));
}

#[test]
fn an_octave_does_not_stay_behind_when_its_root_goes_on() {
    let octave = f32::from(style(Kind::Roots, "octave"));
    let mut p = Stage::with(Kind::Roots, &[("play_style", octave), ("play_legato", 2.0), ("play_neck", 5.0)]);
    p.on(36, 0.78).seconds(0.4);
    assert_eq!(p.sounding(), [36, 48]);
    p.on(style_key(Kind::Roots, "finger"), 0.5).on(34, 0.78).seconds(0.4);
    assert_eq!((p.sounding(), p.keys()), (vec![34], vec![36, 48]), "it slid, and the other string is quiet");
}
