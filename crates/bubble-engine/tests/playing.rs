//! Playing both organs: the combo's tones, envelopes, expressions, many keys, any block size.

mod common;

use bubble_engine::combo;
use bubble_engine::params::*;
use bubble_engine::{Engine, Patch};
use common::*;

#[test]
fn each_tab_of_the_combo_plays_its_footages() {
    // As flute, where little but the first harmonic of each rank is left.
    let ranks: [(&str, &[i32]); 4] = [("8000", &[-12]), ("0800", &[0]), ("0080", &[12]), ("0008", &[19, 24, 28, 36])];
    for (tabs, semitones) in ranks {
        let x = held(&combo(tabs).with(REED, 0.0), 60, 0.8);
        for up in semitones {
            let hz = combo::frequency(combo::tone_of(60, *up));
            assert!(tone(&x, hz) > 0.12 * rms(&x), "{tabs}: {up}");
        }
        let under = 261.63 * (f64::from(semitones[0] - 12) / 12.0).exp2();
        assert!(tone(&x, under) < 1e-3 * rms(&x), "{tabs}: nothing under it");
    }
}

#[test]
fn the_reed_is_much_brighter_than_the_flute_and_neither_folds_back() {
    let bright = |reed: f32, key: u8| {
        let x = held(&combo("0800").with(REED, reed), key, 0.5);
        let f = combo::frequency(combo::tone_of(key, 0));
        let highs: f64 = (4..12).map(|n| tone(&x, f * f64::from(n)).powi(2)).sum::<f64>().sqrt();
        // Halfway between harmonics there is nothing, unless something folded.
        let between = (1..20).map(|n| tone(&x, f * (f64::from(n) + 0.5))).fold(0.0, f64::max);
        (db(highs / tone(&x, f)), db(between / rms(&x)))
    };
    let (flute, reed) = (bright(0.0, 57), bright(1.0, 57));
    assert!(reed.0 > flute.0 + 20.0, "{} {}", reed.0, flute.0);
    for key in [57, 81, 96] {
        assert!(bright(1.0, key).1 < -55.0, "key {key}: {}", bright(1.0, key).1);
    }
}

#[test]
fn octaves_of_the_combo_stay_locked_while_its_notes_drift() {
    let patch = combo("0800").with(REED, 0.0).with(COMBO_DRIFT, 1.0);
    let cents = |key: u8| {
        let hz = combo::frequency(combo::tone_of(key, 0));
        let s = sway(&held(&patch, key, 1.0), hz);
        s.iter().sum::<f64>() / s.len() as f64
    };
    let (c4, c5, c_sharp) = (cents(60), cents(72), cents(61));
    assert!((c4 - c5).abs() < 0.15, "{c4} {c5}");
    assert!((c4 - c_sharp).abs() > 3.0, "{c4} {c_sharp}");
}

#[test]
fn the_vibrato_of_the_combo_goes_as_far_and_as_fast_as_it_is_set() {
    let patch = combo("0800").with(REED, 0.0).with(COMBO_VIB, 1.0).with(COMBO_DEPTH, 30.0).with(COMBO_RATE, 6.0);
    let s = sway(&held(&patch, 72, 2.0), 523.251);
    let most = s.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let ups = s.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f64 / (s.len() as f64 / 200.0);
    assert!((most - 30.0).abs() < 2.0, "{most} cents");
    assert!((ups - 6.0).abs() < 0.6, "{ups} times a second");
}

#[test]
fn the_envelope_shapes_a_note_as_the_knobs_say() {
    let patch = plain("008000000").with(ATTACK, 200.0).with(DECAY, 300.0).with(SUSTAIN, 0.5).with(RELEASE, 400.0);
    let mut e = engine(&patch);
    e.note_on(60, 1.0);
    let levels = |x: Vec<f32>| x.chunks_exact(480).map(rms).collect::<Vec<f64>>();
    let on = levels(run(&mut e, 1.5));
    let full = on.iter().fold(0.0f64, |m, v| m.max(*v));
    assert!((on[10] / full - 0.52).abs() < 0.08, "half way up in half the attack: {}", on[10] / full);
    assert!((on[140] / full - 0.5).abs() < 0.04, "held: {}", on[140] / full);
    e.note_off(60);
    let off = levels(run(&mut e, 1.0));
    assert!((db(off[41] / off[1]) + 20.0).abs() < 1.0, "a tenth after the release time: {}", db(off[41] / off[1]));
}

#[test]
fn an_organ_does_not_care_how_hard_a_key_is_struck_unless_told_to() {
    let level = |amount: f32, velocity: f32| {
        let mut e = engine(&plain("888000000").with(VELOCITY, amount));
        e.note_on(60, velocity);
        run(&mut e, 0.1);
        rms(&run(&mut e, 0.3))
    };
    assert!((db(level(0.0, 0.2) / level(0.0, 1.0))).abs() < 0.05);
    assert!(db(level(1.0, 0.2) / level(1.0, 1.0)) < -12.0);
}

#[test]
fn a_note_can_have_a_volume_and_a_tuning_of_its_own() {
    let mut e = engine(&plain("008000000"));
    e.note_on(60, 1.0);
    e.note_on(67, 1.0);
    run(&mut e, 0.2);
    let before = run(&mut e, 0.5);
    e.note_volume(60, 0.5);
    e.note_tuning(67, 2.0);
    run(&mut e, 0.1);
    let x = run(&mut e, 0.5);
    let (c, g, a) = (261.63, 392.0, 440.0);
    assert!((db(tone(&x, c) / tone(&before, c)) + 6.0).abs() < 0.4, "the C is half as loud");
    assert!(tone(&x, g) < 0.01 * tone(&before, g), "the G has gone");
    assert!((db(tone(&x, a) / tone(&before, g))).abs() < 0.4, "to the A");
    // The next note on the key starts as written.
    e.note_off(67);
    run(&mut e, 0.1);
    e.note_on(67, 1.0);
    run(&mut e, 0.1);
    assert!(tone(&run(&mut e, 0.5), g) > 0.9 * tone(&before, g));
}

#[test]
fn tuning_and_the_pitch_wheel_change_the_speed_of_everything() {
    for patch in [plain("008000000"), combo("0800").with(REED, 0.0)] {
        let mut e = engine(&patch.clone().with(TUNE, -1.0).with(BEND, 3.0));
        e.note_on(69, 1.0);
        run(&mut e, 0.1);
        assert!((pitch(&run(&mut e, 0.5), 415.3) - 415.3).abs() < 0.5);
        e.pitch_bend(1.0);
        run(&mut e, 0.1);
        assert!((pitch(&run(&mut e, 0.5), 493.9) - 493.9).abs() < 0.5);
    }
}

#[test]
fn ten_fingers_on_every_drawbar_stay_clean_and_every_key_at_once_stays_under_full_scale() {
    let loud = Patch::default().bars("888888888").with(ROTARY_SPEED, 2.0).with(DRIVE, 0.5);
    for (name, patch) in [("wheels", plain("888888888")), ("combo", combo("8888")), ("all of it", loud)] {
        let mut e = engine(&patch);
        for key in [36, 43, 48, 52, 55, 60, 64, 67, 72, 76] {
            e.note_on(key, 1.0);
        }
        let top = both(&mut e, 2.0).iter().map(|x| peak(x)).fold(0.0, f32::max);
        // The output is straight up to 0.75.
        assert!((0.2..0.75).contains(&top), "{name}, ten fingers: {top}");
        (36..=96).for_each(|key| e.note_on(key, 1.0));
        let x = both(&mut e, 2.0);
        let top = x.iter().map(|x| peak(x)).fold(0.0, f32::max);
        assert!((0.2..1.0).contains(&top), "{name}, sixty-one keys: {top}");
        let over = x[0].iter().filter(|v| v.abs() > 0.75).count() as f64 / x[0].len() as f64;
        assert!(over < 0.01, "{name}, and hardly ever near it: {over}");
        // All of them sound: the lowest and the highest wheel are there.
        for key in 36..=96 {
            e.note_off(key);
        }
        run(&mut e, 1.0);
        assert!(peak(&run(&mut e, 0.2)) < 1e-4, "and all of them end");
    }
}

/// Something of everything, with events between the points of the grid.
fn played(patch: &Patch, block: usize) -> [Vec<f32>; 2] {
    let mut e = Engine::new(SR);
    e.values = patch.values;
    let mut out = [Vec::new(), Vec::new()];
    let mut at = 0;
    let events: [(usize, fn(&mut Engine)); 11] = [
        (0, |e| e.note_on(48, 0.4)),
        (37, |e| e.note_on(60, 0.9)),
        (5003, |e| e.values[ROTARY_SPEED] = 2.0),
        (7777, |e| e.note_tuning(60, 0.37)),
        (9001, |e| e.note_volume(48, 0.3)),
        (12_345, |e| e.note_off(48)),
        (13_000, |e| e.values[MODEL] = 1.0 - e.values[MODEL]),
        (15_555, |e| e.note_on(64, 1.0)),
        (17_001, |e| e.pitch_bend(0.7)),
        (19_999, |e| e.choke(60)),
        (24_000, |e| e.all_notes_off()),
    ];
    for (when, event) in events.into_iter().chain([(60_000, (|_| {}) as fn(&mut Engine))]) {
        while at < when {
            let n = block.min(when - at);
            let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
            e.process(&mut l, &mut r);
            out[0].extend(l);
            out[1].extend(r);
            at += n;
        }
        event(&mut e);
    }
    out
}

#[test]
fn the_size_of_the_blocks_changes_nothing() {
    let patches = [
        Patch::default().bars("888402008").with(PERC_ON, 1.0).with(VIBRATO, 6.0).with(LEAK, 0.6).with(DRIVE, 0.6).with(CLICK, 1.0),
        Patch::default().with(MODEL, 1.0).with(COMBO_VIB, 1.0).with(ATTACK, 40.0).with(RELEASE, 90.0).with(LOW_CUT, 200.0).with(HIGH_CUT, 5000.0),
        Patch::default().with(PERC_ON, 1.0).with(PERC_EVERY, 1.0).with(SUSTAIN, 0.2).with(DECAY, 50.0),
    ];
    for patch in patches {
        let whole = played(&patch, 60_000);
        assert!(peak(&whole[0]) > 0.05);
        for block in [1, 7, 32, 480] {
            let parts = played(&patch, block);
            for side in 0..2 {
                let first = whole[side].iter().zip(&parts[side]).position(|(a, b)| a != b);
                assert_eq!(first, None, "blocks of {block}, side {side}");
            }
        }
    }
}

#[test]
fn the_other_organ_takes_over_held_keys_without_a_click() {
    let mut e = engine(&plain("008000000").with(TAB_8, 8.0).with(TAB_4, 0.0).with(TAB_MIX, 0.0).with(REED, 0.0));
    e.note_on(60, 1.0);
    run(&mut e, 0.3);
    e.values[MODEL] = 1.0;
    let x = run(&mut e, 0.4);
    let steepest = |x: &[f32]| x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(peak(&x[9600..]) > 0.05, "it plays on");
    assert!(steepest(&x[..4800]) < 1.8 * steepest(&x[9600..]), "{} {}", steepest(&x[..4800]), steepest(&x[9600..]));
}

#[test]
fn after_a_reset_the_same_notes_give_the_same_samples() {
    let mut e = engine(&Patch::default().with(CLICK, 1.0));
    let mut play = || {
        e.reset();
        e.note_on(50, 0.5);
        e.note_on(57, 0.5);
        run(&mut e, 0.3)
    };
    assert_eq!(play(), play());
}

#[test]
fn it_falls_silent_when_nothing_plays_and_at_any_sample_rate() {
    for sr in [8000.0, 22_050.0, 44_100.0, 96_000.0, 192_000.0] {
        let mut e = Engine::new(sr);
        e.values[VIBRATO] = 3.0;
        e.note_on(69, 1.0);
        let x = run(&mut e, 0.5);
        assert!(x.iter().all(|v| v.is_finite()) && (0.03..1.0).contains(&peak(&x)), "{sr}: {}", peak(&x));
        e.all_off();
        run(&mut e, 1.0);
        assert_eq!(peak(&run(&mut e, 0.2)), 0.0, "{sr}");
        assert!(!e.telemetry().sounding);
        e.note_on(69, 1.0);
        assert!(peak(&run(&mut e, 0.2)) > 0.03, "and wakes up again");
    }
}

#[test]
fn nonsense_from_outside_never_gets_out() {
    let mut e = Engine::new(f64::NAN);
    e.values = [f32::NAN; PARAMS];
    e.note_on(200, 1.0);
    e.note_on(60, f32::NAN);
    e.note_tuning(60, f32::INFINITY);
    e.note_volume(60, f32::NAN);
    e.note_tuning(61, 500.0);
    e.pitch_bend(f32::NAN);
    let x = run(&mut e, 0.2);
    assert!(x.iter().all(|v| v.is_finite()) && peak(&x) > 0.01);
}
