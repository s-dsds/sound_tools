//! One hand over six strings: order, timing, and keys that do not come together.

use super::*;

/// The strikes of one stroke: string and milliseconds from the first.
fn stroke(p: &Stage, from: u64) -> Vec<(u8, f64)> {
    let s = p.strikes_from(from);
    s.iter().map(|k| (k.1, (k.0 - s[0].0) as f64 / RATE * 1000.0)).collect()
}

#[test]
fn down_goes_from_the_low_strings_to_the_high_ones_and_up_comes_back_lighter() {
    let values = [("play_style", 1.0), ("chord_strings", 4.0), ("chord_direction", 0.0), ("chord_strum", 20.0), ("play_neck", 0.0)];
    let mut p = Stage::with(Kind::Offbeat, &values);
    let e = [40, 47, 52, 56, 59, 64];
    p.chord(&e).seconds(0.5).let_go(&e).seconds(0.5);
    let up = p.now;
    p.chord(&e).seconds(0.5).let_go(&e).seconds(0.5);
    let down: Vec<_> = stroke(&p, 0).into_iter().take_while(|s| s.1 < 400.0).collect();
    assert_eq!(down.iter().map(|s| s.0).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5]);
    assert!(down.windows(2).all(|w| w[1].1 > w[0].1), "{down:?}");
    // The arm speeds up on its way.
    assert!(down[1].1 - down[0].1 > 1.2 * (down[5].1 - down[4].1), "{down:?}");
    let across = down[5].1;
    assert!((20.0..60.0).contains(&across), "Strum Time, a little slower for the Strum style: {across}");
    let back = stroke(&p, up);
    assert!(back.windows(2).all(|w| w[1].0 < w[0].0), "{back:?}");
    assert!((3..6).contains(&back.len()), "it leaves the lowest strings alone: {back:?}");
    let sum = |s: &[(u64, u8, Strike)]| s.iter().map(|k| k.2.strength).sum::<f32>() / s.len() as f32;
    let all = p.strikes();
    assert!(sum(&all[6..]) < 0.9 * sum(&all[..6]) && all[6].2.up && !all[0].2.up);
}

#[test]
fn a_harder_stroke_is_faster_and_strum_time_scales_it() {
    let across = |velocity: f32, strum: f32| {
        let mut p = Stage::with(Kind::Wacka, &[("chord_strum", strum), ("chord_keys", 1.0)]);
        p.on(52, velocity).seconds(0.2);
        stroke(&p, 0).last().unwrap().1
    };
    assert!(across(1.0, 20.0) < 0.85 * across(0.4, 20.0));
    assert!(across(0.8, 40.0) > 1.8 * across(0.8, 20.0));
}

#[test]
fn keys_that_do_not_come_together_make_one_stroke() {
    for kind in [Kind::Offbeat, Kind::Wacka] {
        for style in ["strum", "slide", "harmonic", if kind == Kind::Wacka { "stab" } else { "chop" }] {
            for keys in [[57, 60, 64, 67], [55, 59, 62, 65], [53, 57, 60, 76], [64, 60, 57, 52]] {
                let mut p = Stage::with(kind, &[("play_style", f32::from(super::style(kind, style)))]);
                let mut together = Stage::with(kind, &[("play_style", f32::from(super::style(kind, style)))]);
                together.chord(&keys).seconds(0.06);
                for (i, k) in keys.iter().enumerate() {
                    p.on(*k, 0.78).until(ms(7.0) * (i as u64 + 1));
                }
                let first = p.notes()[0].0;
                assert_eq!(first, 0, "the first key does not wait for the others");
                p.until(ms(60.0));
                let mut hits = [0; MAX_STRINGS];
                p.strikes().iter().for_each(|s| hits[s.1 as usize] += 1);
                assert!(hits.iter().all(|h| *h <= 1), "{kind:?} {style} {keys:?}: no string twice: {hits:?}");
                let classes = |s: &Stage| s.sounding().iter().fold(0u16, |m, k| m | 1 << (k % 12));
                assert_eq!(classes(&p), classes(&together), "{kind:?} {style} {keys:?}: {:?}", p.sounding());
                assert_eq!(p.p.seen.strokes, 1);
                p.let_go(&keys).seconds(1.0).assert_silent("rolled in");
            }
        }
    }
}

#[test]
fn keys_that_come_later_are_another_stroke() {
    let mut p = Stage::with(Kind::Offbeat, &[("play_style", 1.0)]);
    p.chord(&[57, 60]).seconds(0.2).on(64, 0.78).seconds(0.2);
    assert_eq!(p.p.seen.strokes, 2);
    assert_eq!(p.sounding(), [57, 60, 64]);
}

#[test]
fn a_chord_change_with_overlap_ends_on_the_new_chord() {
    let mut p = Stage::with(Kind::Offbeat, &[("play_style", 1.0)]);
    p.chord(&[57, 60, 64]).seconds(0.5);
    for k in [55, 59, 62] {
        p.on(k, 0.78).seconds(0.006);
    }
    p.seconds(0.05).let_go(&[57, 60, 64]).seconds(0.3);
    let classes = p.sounding().iter().fold(0u16, |m, k| m | 1 << (k % 12));
    assert_eq!(classes, 1 << 7 | 1 << 11 | 1 << 2, "G: {:?}", p.sounding());
    assert_eq!(p.p.seen.strokes, 2);
    p.let_go(&[55, 59, 62]).seconds(0.5).assert_silent("changed");
}

#[test]
fn strings_outside_the_chord_only_click() {
    let mut p = Stage::with(Kind::Wacka, &[("chord_strings", 4.0), ("chord_keys", 1.0)]);
    p.on(52, 0.8).seconds(0.02);
    let sounding = p.sounding().len();
    let strikes = p.strikes();
    assert_eq!(strikes.len(), 6, "a stab goes over all of the set");
    assert!(sounding < 6);
    let loud = strikes.iter().map(|s| s.2.strength).fold(0.0, f32::max);
    assert!(strikes.iter().filter(|s| s.2.strength < 0.6 * loud).count() >= 6 - sounding);
}

#[test]
fn a_chop_is_as_long_as_chop_length_and_a_strum_as_long_as_its_keys() {
    let length = |style: f32, chop: f32| {
        let mut p = Stage::with(Kind::Offbeat, &[("play_style", style), ("hand_length", chop), ("chord_keys", 1.0)]);
        p.on(57, 0.78).seconds(1.0);
        p.out.iter().filter(|(t, a)| *t > 0 && matches!(a, Action::Damp { .. })).map(|e| e.0 as f64 / RATE * 1000.0).fold(1000.0, f64::min)
    };
    assert!((length(0.0, 60.0) - 60.0).abs() < 1.0);
    assert!((length(0.0, 200.0) - 200.0).abs() < 1.0);
    assert!(length(1.0, 60.0) > 900.0);
}

#[test]
fn a_double_is_a_scratch_and_the_chord_a_sixteenth_later() {
    let mut p = Stage::with(Kind::Offbeat, &[("play_style", 3.0), ("chord_keys", 1.0)]);
    p.bpm = 140.0;
    p.until(1000).on(57, 0.78).seconds(0.5);
    let dead = p.strikes()[0];
    let chop = p.notes()[0];
    let sixteenth = 60.0 / 140.0 / 4.0 * RATE;
    assert_eq!(dead.0, 1000);
    assert!((chop.0 as f64 - 1000.0 - sixteenth).abs() < 2.0, "{} {sixteenth}", chop.0);
    assert!(!dead.2.up && p.strikes().last().unwrap().2.up, "chk down, a up");
}

#[test]
fn a_rake_falls_into_its_note() {
    // On a bass from the high strings down, on a guitar from the low ones up.
    let mut p = Stage::with(Kind::Upright, &[("play_style", 9.0)]);
    p.on(33, 0.78).seconds(0.3);
    assert_eq!(p.strikes().iter().map(|s| s.1).collect::<Vec<_>>(), [3, 2, 1]);
    let mut p = Stage::with(Kind::Wacka, &[("play_style", 9.0)]);
    p.on(69, 0.78).seconds(0.3);
    let strings: Vec<_> = p.strikes().iter().map(|s| s.1).collect();
    assert!(strings.len() >= 4 && strings.windows(2).all(|w| w[0] < w[1]), "{strings:?}");
    assert_eq!(p.keys(), [69]);
}

#[test]
fn slides_hammers_and_bends_arrive_at_the_note_of_the_key() {
    for (kind, style) in [
        (Kind::Upright, "slide"), (Kind::Roots, "slide"), (Kind::Roots, "hammer"), (Kind::Offbeat, "slide"), (Kind::Wacka, "slide"),
        (Kind::Wacka, "hammer"),
    ] {
        for key in kind.range().0..=kind.range().1 {
            let mut p = Stage::with(kind, &[("play_style", f32::from(super::style(kind, style)))]);
            p.on(key, 0.78).seconds(0.4);
            assert_eq!(p.sounding(), [key], "{kind:?} {style}");
            assert!(p.keys()[0] <= key && p.keys()[0] + 3 >= key);
            p.off(key).seconds(1.0).assert_silent(style);
        }
    }
    let mut p = Stage::with(Kind::Wacka, &[("play_style", 7.0)]);
    p.on(64, 0.78).seconds(0.4);
    assert_eq!(p.keys(), [62], "struck a tone lower");
    let pushed = p.out.iter().find_map(|(_, a)| if let Action::Push { semitones, .. } = a { Some(*semitones) } else { None });
    assert_eq!(pushed, Some(1.75), "and not quite pushed home");
}

#[test]
fn a_tremolo_goes_on_in_time_until_the_key_comes_up() {
    let mut p = Stage::with(Kind::Offbeat, &[("play_style", 10.0), ("chord_keys", 1.0)]);
    p.on(57, 0.78).seconds(2.0).off(57);
    let end = p.now;
    let first: Vec<_> = p.strikes().windows(2).filter(|w| w[1].0 - w[0].0 > ms(20.0) || w[0].2.up != w[1].2.up).map(|w| w[1]).collect();
    // At 120 a sixteenth of a triplet is 83 ms, which is nearest to what a wrist likes.
    assert!((22..=25).contains(&first.len()), "{}", first.len());
    assert!(first.windows(2).all(|w| w[0].2.up != w[1].2.up), "down and up");
    p.seconds(1.0);
    assert!(p.strikes_from(end + 1).is_empty());
    p.assert_silent("tremolo");
}

#[test]
fn a_shake_rocks_the_whole_shape_and_comes_back() {
    let mut p = Stage::with(Kind::Wacka, &[("play_style", 8.0), ("chord_keys", 1.0)]);
    p.on(57, 0.78).seconds(1.0);
    let moves = p.moves();
    let (up, down): (Vec<_>, Vec<_>) = moves.windows(2).filter(|w| w[0].0 != w[1].0).map(|w| w[1]).enumerate().partition(|m| m.0 % 2 == 1);
    assert!(up.len() >= 3 && down.len() >= 3);
    assert!(moves.iter().all(|m| matches!(m.2, Landing::Slide(_))));
    p.off(57).seconds(0.5).assert_silent("shaken");
}

#[test]
fn live_strokes_go_up_and_down_with_the_beat() {
    // By beat: down on eighths, up on the sixteenths between them, wherever the song is.
    let mut p = Stage::with(Kind::Wacka, &[("chord_keys", 1.0), ("chord_direction", 1.0)]);
    p.song = Some(16.0);
    let mut ways = Vec::new();
    for (i, late) in [0.0, 0.02, -0.03, 0.02, 0.0].into_iter().enumerate() {
        let beat = 1.0 + [0.0, 0.25, 0.5, 0.75, 1.5][i] + late;
        p.beats(beat).on(57, 0.78);
        let from = p.now;
        p.beats(beat + 0.1).off(57);
        ways.push(p.strikes_from(from)[0].2.up);
    }
    assert_eq!(ways, [false, true, false, true, false]);
}

#[test]
fn the_foot_does_what_motion_says() {
    let feet = |motion: f32, more: &[(&str, f32)]| {
        let values = [&[("wah_on", 1.0), ("wah_motion", motion), ("chord_keys", 1.0), ("chord_direction", 0.0)], more].concat();
        let mut p = Stage::with(Kind::Wacka, &values);
        p.song = Some(0.0);
        p.seconds(0.1);
        let from = p.out.len();
        for _ in 0..4 {
            p.on(57, 0.78).seconds(0.2).off(57).seconds(0.05);
        }
        let foot = |(t, a): &(u64, Action)| if let Action::Foot { to, .. } = a { Some((*t, *to)) } else { None };
        p.out[from..].iter().filter_map(foot).collect::<Vec<_>>()
    };
    assert!(feet(0.0, &[]).is_empty(), "Pedal: only the knob moves it");
    let touch = feet(1.0, &[]);
    assert_eq!(touch.len(), 8, "Touch: open and close with every stroke");
    assert!(touch[0].1 > touch[1].1 + 0.1);
    let mut beat = feet(2.0, &[]);
    beat.dedup_by_key(|f| f.1);
    assert!(beat.len() >= 3, "Beat: to and fro {beat:?}");
    let strokes = feet(3.0, &[]);
    assert_eq!(strokes.iter().map(|f| f.1 > 0.5).collect::<Vec<_>>(), [false, true, false, true], "Strokes: down heel, up toe");
    assert!(feet(3.0, &[("wah_on", 0.0)]).is_empty());
}

#[test]
fn the_foot_does_not_miss_the_first_stroke_nor_one_under_a_moving_wheel() {
    let feet = |p: &Stage| -> Vec<f32> {
        p.out.iter().filter_map(|(_, a)| if let Action::Foot { to, .. } = a { Some(*to) } else { None }).collect()
    };
    let mut p = Stage::with(Kind::Wacka, &[("wah_on", 1.0), ("wah_motion", 1.0), ("wah_pedal", 0.3), ("play_wheel", 2.0)]);
    p.on(57, 0.9).seconds(0.02);
    let first = feet(&p);
    assert!(first.len() == 2 && first[0] > first[1] + 0.2, "opens and closes: {first:?}");
    // The wheel is turned while the pedal comes back: it does so, and then goes where the wheel is.
    p.p.mod_wheel(0.5);
    p.seconds(0.1);
    assert_eq!(feet(&p).len(), 2);
    p.seconds(0.5);
    let all = feet(&p);
    assert!(all.len() == 3 && all[2] > first[1], "{all:?}");
}

#[test]
fn two_more_keys_at_once_move_a_finger_only_once() {
    // The second key sends a finger to another fret, the third at the same moment somewhere else:
    // it goes there from where it is, not from where the second key wanted it.
    let mut p = Stage::with(Kind::Offbeat, &[("chord_keys", 2.0), ("chord_key", 7.0), ("play_neck", 8.0), ("play_style", 1.0)]);
    p.on(54, 0.78).until(300).on(73, 0.78).on(47, 0.78).seconds(0.2);
    for s in 0..MAX_STRINGS as u8 {
        let moves = p.out.iter().filter(|(t, a)| *t >= 300 && a.string() == Some(s) && matches!(a, Action::Stop { .. })).count();
        assert!(moves <= 1, "string {s}: {:?}", p.out);
    }
    let mut together = Stage::with(Kind::Offbeat, &[("chord_keys", 2.0), ("chord_key", 7.0), ("play_neck", 8.0), ("play_style", 1.0)]);
    together.on(47, 0.78).seconds(0.2);
    let classes = |p: &Stage| p.sounding().iter().fold(0u16, |m, k| m | 1 << (k % 12));
    assert_eq!(classes(&p), classes(&together), "the last key is the chord");
    p.let_go(&[54, 73, 47]).seconds(0.5).assert_silent("moved once");
}

#[test]
fn a_chord_rolled_in_over_a_pattern_leaves_no_string_behind() {
    // The hand has passed a string that belongs to the first keys when the last one takes it out of
    // the chord. Nobody strikes it again, so somebody has to stop it.
    for strum in [8.0, 25.0, 55.0] {
        for (first, second) in [([64, 42], 74), ([57, 60], 50), ([52, 59], 76), ([60, 64], 45)] {
            let mut p = Stage::with(Kind::Offbeat, &[("play_style", 5.0), ("chord_strum", strum), ("play_right_keys", 0.0)]);
            p.chord(&first).until(120).on(second, 0.78).seconds(0.5);
            assert!((0..MAX_STRINGS).all(|s| !p.p.hands.sings(s) || p.p.grasp.shape.fret(s).is_some()), "{first:?} {second}");
            p.let_go(&first).off(second).seconds(0.5).assert_silent("rolled in");
        }
    }
}

#[test]
fn a_scratch_is_over_before_its_chord_however_slow_the_strum() {
    // One hand: it cannot come up while it is still on its way down.
    for strum in [8.0, 60.0, 200.0] {
        let double = f32::from(style(Kind::Offbeat, "double"));
        let mut p = Stage::with(Kind::Offbeat, &[("play_style", double), ("chord_strum", strum)]);
        p.on(57, 0.05).on(60, 0.05).on(64, 0.05).seconds(0.6);
        let strikes = p.strikes();
        let down = strikes.iter().filter(|k| !k.2.up).map(|k| k.0).max().unwrap();
        let up = strikes.iter().filter(|k| k.2.up).map(|k| k.0).min().unwrap();
        assert!(down < up, "strum {strum}: down until {down}, up from {up}");
    }
}

#[test]
fn a_bend_whose_keys_come_one_by_one_is_bent_as_one() {
    let bend = f32::from(style(Kind::Wacka, "bend"));
    let mut bent = 0;
    for gap in [0.0, 0.004, 0.009] {
        for keys in [[57, 60, 64, 69], [69, 64, 60, 57], [60, 69, 57, 64], [67, 64, 60, 57]] {
            let mut p = Stage::with(Kind::Wacka, &[("play_style", bend)]);
            for k in keys {
                p.on(k, 0.78).seconds(gap);
            }
            p.seconds(0.4);
            let shape = p.p.grasp.shape;
            assert!(shape.count() >= 3);
            // By a semitone, or not at all where there is no fret left below.
            let by = if shape.position() > 1 { 1.0 } else { 0.0 };
            for (s, fret) in shape.played() {
                let w = &p.p.hands.courses[s].wire;
                assert_eq!((w.fret, w.pushed), (f32::from(fret) - by, 0.875 * by), "{keys:?} {gap}: string {s} of {shape:?}");
                bent += by as usize;
            }
        }
    }
    assert!(bent > 20);
}

#[test]
fn a_scratch_goes_over_all_strings_though_the_keys_come_one_by_one() {
    let double = f32::from(style(Kind::Offbeat, "double"));
    let mut p = Stage::with(Kind::Offbeat, &[("play_style", double)]);
    for k in [57, 60, 64] {
        p.on(k, 0.78).seconds(0.007);
    }
    p.seconds(0.3);
    let mut down: Vec<_> = p.strikes().iter().filter(|k| !k.2.up).map(|k| k.1).collect();
    down.sort_unstable();
    down.dedup();
    assert_eq!(down, [2, 3, 4, 5]);
}

#[test]
fn a_chuck_is_the_whole_arm() {
    for keys in [&[57][..], &[57, 60, 64]] {
        let mut p = Stage::with(Kind::Wacka, &[("play_style", f32::from(style(Kind::Wacka, "chuck")))]);
        p.chord(keys).seconds(0.3);
        assert_eq!(p.strikes().iter().map(|k| k.1).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5], "{keys:?}");
    }
}

#[test]
fn a_scratch_is_one_stroke_however_many_keys_come_after_each_other() {
    for (kind, name) in [(Kind::Offbeat, "scratch"), (Kind::Wacka, "scratch"), (Kind::Wacka, "chuck")] {
        for gap in [0.0, 0.003, 0.009] {
            let mut p = Stage::with(kind, &[("play_style", f32::from(style(kind, name)))]);
            for k in [57, 60, 64] {
                p.on(k, 0.78).seconds(gap);
            }
            p.seconds(0.3);
            let mut strings: Vec<_> = p.strikes().iter().map(|k| k.1).collect();
            let all = strings.len();
            strings.dedup();
            assert!(all == strings.len() && all >= 4 && strings.is_sorted(), "{kind:?} {name} {gap}: {strings:?}");
        }
    }
}

#[test]
fn the_arm_meets_no_two_strings_the_same_way() {
    let e = [40, 47, 52, 56, 59, 64];
    let mut p = Stage::with(Kind::Offbeat, &[("play_style", 1.0), ("chord_strings", 4.0), ("chord_direction", 2.0), ("play_neck", 0.0)]);
    p.chord(&e).seconds(0.2);
    let all: Vec<Strike> = p.strikes().iter().map(|s| s.2).collect();
    assert_eq!(all.len(), 6);
    let (first, last) = (all[0], all[5]);
    assert!(first.strength > 1.2 * last.strength && first.hardness > last.hardness + 0.05 && first.snap > last.snap, "{all:?}");
    assert!(all[1..].iter().all(|s| s.strength < first.strength), "the first string is caught hardest: {all:?}");
    assert!(all.windows(2).all(|w| w[1].place < w[0].place * 0.97), "across the strings towards the bridge: {all:?}");
    // One string by itself is met in the middle of all that.
    let mut p = Stage::with(Kind::Offbeat, &[("play_style", 1.0)]);
    p.on(57, 0.78).seconds(0.2);
    let one = p.strikes()[0].2;
    assert!(last.strength < one.strength && one.strength < first.strength, "{one:?}");
}

#[test]
fn the_display_knows_the_last_strokes_and_the_times_of_their_strings() {
    let seen = |p: &Stage| {
        let mut t = Telemetry::default();
        p.p.show(&mut t);
        t
    };
    let mut p = Stage::with(Kind::Offbeat, &[("chord_direction", 2.0), ("chord_strum", 20.0), ("play_touch", 1.0)]);
    assert_eq!((seen(&p).hits, seen(&p).strum), ([None; 8], [None; MAX_STRINGS]));
    p.chord(&[57, 60, 64, 69]).seconds(0.1);
    let t = seen(&p);
    let times: Vec<f32> = t.strum.iter().flatten().copied().collect();
    let struck = stroke(&p, 0);
    assert_eq!(times.len(), struck.len());
    assert!(times.iter().zip(&struck).all(|(t, s)| (f64::from(*t) * 1000.0 - s.1).abs() < 0.1), "{times:?} {struck:?}");
    p.let_go(&[57, 60, 64, 69]).seconds(0.4);
    for i in 0..9 {
        p.on(57, if i == 8 { 0.1 } else { 0.5 }).seconds(0.1).off(57).seconds(0.1);
    }
    let hits: Vec<_> = seen(&p).hits.into_iter().flatten().collect();
    assert_eq!(hits.len(), 8);
    assert_eq!((hits[0].velocity, hits[0].style), (0.1, style(Kind::Offbeat, "scratch")), "what the touch made of it");
    assert_eq!((hits[1].velocity, hits[1].style), (0.5, style(Kind::Offbeat, "chop")));
    assert!(hits.iter().enumerate().all(|(i, h)| (h.age - 0.2 * (i as f32 + 1.0)).abs() < 0.01), "{hits:?}");
}
