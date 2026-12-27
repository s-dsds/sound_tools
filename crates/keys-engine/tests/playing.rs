//! Keys down, keys up, pedal, blocks, everything at once.

mod common;
use common::*;
use keys_engine::render::engine;
use keys_engine::{factory_patches, Patch};

/// Level in dB of the 30 ms from `t` on.
fn level(x: &[f32], t: f64) -> f64 {
    db(rms(&x[at(t)..at(t + 0.03)]))
}

#[test]
fn a_released_key_is_damped_within_a_blink_and_not_at_once() {
    for (model, name) in [(TINE, "tine"), (REED, "reed"), (STRINGS, "strings")] {
        for key in [40, 60, 76] {
            let x = play(&bare(model), &[(0.0, Do::On(key, 0.7)), (0.5, Do::Off(key))], 1.4);
            let before = level(&x, 0.46);
            let (soon, later) = (before - level(&x, 0.515), before - level(&x, 0.9));
            println!("{name} {key}: {soon:.1} dB down after 15 ms, {later:.1} dB after 400 ms");
            assert!(soon < 24.0, "{name} {key} is cut off: {soon:.1}");
            assert!(later > 45.0, "{name} {key} hangs on: {later:.1}");
        }
    }
}

#[test]
fn a_string_let_go_sounds_once_more_lower_than_before() {
    // The whole string, yarn and all, is longer than the part that sounds while the key is down.
    for key in [40, 48, 55] {
        let patch = bare(STRINGS).with("strings_brilliant", 0.0).with("strings_treble", 0.0).with("strings_medium", 0.0);
        // Let go of after the note has nearly died: what is heard then is the letting go.
        let x = play(&patch.clone().with("keys_decay", 0.12), &[(0.0, Do::On(key, 0.8)), (0.8, Do::Off(key))], 1.4);
        let (before, after) = (level(&x, 0.76), level(&x, 0.802));
        println!("{key}: {before:.1} dB before, {after:.1} after");
        assert!(after > before + 6.0, "{key}: {before:.1} {after:.1}");
        let f = hz(f64::from(key));
        let piece = &x[at(0.805)..at(0.93)];
        let best = (50..115).map(|r| f64::from(r) / 100.0).max_by(|a, b| tone(piece, f * a).total_cmp(&tone(piece, f * b)));
        let best = best.unwrap_or(0.0);
        println!("sounds at {best:.2} of the note");
        assert!((0.55..0.93).contains(&best), "{key}: {best}");
        assert!(level(&x, 1.3) < after - 40.0, "and is put out");
        // Worn yarn takes longer.
        let worn = play(&patch.with("keys_decay", 0.12).with("keys_release", 4.0), &[(0.0, Do::On(key, 0.8)), (0.8, Do::Off(key))], 1.4);
        assert!(level(&worn, 1.0) > level(&x, 1.0) + 10.0);
    }
}

#[test]
fn the_pedal_holds_what_is_let_go_and_half_of_it_a_little() {
    for (model, name) in [(TINE, "tine"), (REED, "reed"), (STRINGS, "strings")] {
        let after = |pedal: f32| {
            level(&play(&bare(model), &[(0.0, Do::Pedal(pedal)), (0.0, Do::On(57, 0.6)), (0.3, Do::Off(57))], 1.0), 0.8)
        };
        assert!(after(1.0) > after(0.0) + 40.0, "{name}");
        if model != STRINGS {
            assert!(after(1.0) > after(0.6) + 2.0 && after(0.6) > after(0.0) + 6.0, "{name}: half {:.1}", after(0.6));
        }
        let events = [(0.0, Do::Pedal(1.0)), (0.0, Do::On(57, 0.6)), (0.3, Do::Off(57)), (0.6, Do::Pedal(0.0))];
        assert!(level(&play(&bare(model), &events, 1.4), 1.3) < after(1.0) - 40.0, "{name}: lifting it damps");
        // The parameter is the same pedal.
        let by_hand = play(&bare(model).with("keys_pedal", 1.0), &[(0.0, Do::On(57, 0.6)), (0.3, Do::Off(57))], 1.0);
        assert!((level(&by_hand, 0.8) - after(1.0)).abs() < 0.1, "{name}");
    }
}

#[test]
fn a_key_struck_again_goes_on_without_a_click() {
    // The same bar is struck while it swings: no voice is cut and no second one starts.
    let mut e = engine(&bare(TINE), SR);
    let events: Vec<(usize, Do)> = (0..8).map(|i| (at(0.1 * f64::from(i)), Do::On(60, 0.6))).collect();
    play_in(&mut e, &events, at(0.9), &[256]);
    assert_eq!(e.telemetry().voices, 1);
}

#[test]
fn key_noises_can_be_heard_and_switched_off() {
    for (model, name) in [(TINE, "tine"), (REED, "reed"), (STRINGS, "strings")] {
        // Hardly touched: what is left is mostly wood and felt.
        let early = |noise: f32| {
            let x = play(&bare(model).with("keys_noise", noise), &[(0.0, Do::On(40, 0.8))], 0.1);
            let quiet = play(&bare(model), &[(0.0, Do::On(40, 0.8))], 0.1);
            let apart: Vec<f32> = x.iter().zip(&quiet).map(|(a, b)| a - b).collect();
            db(f64::from(peak(&apart))) - db(f64::from(peak(&quiet)))
        };
        println!("{name}: {:.1} dB at 30 %, {:.1} dB at 100 %", early(0.3), early(1.0));
        assert!((-50.0..-15.0).contains(&early(0.3)) && early(1.0) > early(0.3) + 10.0, "{name}");
    }
}

#[test]
fn expressions_change_one_key_until_it_is_struck_again() {
    let run = |events: &[(f64, Do)]| play(&bare(TINE), events, 1.2);
    let plain = run(&[(0.0, Do::On(60, 0.6))]);
    let half = run(&[(0.0, Do::On(60, 0.6)), (0.2, Do::Gain(Some(60), 0.5))]);
    assert!((level(&plain, 0.5) - level(&half, 0.5) - 6.02).abs() < 0.1);
    let other = run(&[(0.0, Do::On(60, 0.6)), (0.2, Do::Gain(Some(61), 0.5))]);
    assert_eq!(other, plain);
    let all = run(&[(0.0, Do::On(60, 0.6)), (0.2, Do::Gain(None, 0.0))]);
    assert!(peak(&all[at(0.4)..]) < 1e-5);
    let again = run(&[(0.0, Do::On(60, 0.6)), (0.2, Do::Gain(Some(60), 0.0)), (0.6, Do::On(60, 0.6))]);
    assert!((level(&again, 0.8) - level(&plain, 0.2)).abs() < 2.0);
}

fn busy() -> Vec<(usize, Do)> {
    vec![
        (0, Do::On(40, 0.9)),
        (7, Do::On(64, 0.5)),
        (1000, Do::Set("tine_gap", 0.1)),
        (1300, Do::Off(40)),
        (3001, Do::Bend(0.7)),
        (3500, Do::On(64, 1.0)),
        (5003, Do::Set("amp_speaker", 2.0)),
        (6007, Do::Pedal(1.0)),
        (6500, Do::Off(64)),
        (7001, Do::Set("strings_pickup", 3.0)),
        (8000, Do::Tuning(None, -1.0)),
        (9011, Do::Set("trem_on", 1.0)),
        (12_000, Do::Pedal(0.0)),
        (13_000, Do::Choke(64)),
        (14_000, Do::On(50, 0.7)),
        (15_000, Do::AllOff),
        (15_100, Do::On(51, 0.7)),
    ]
}

#[test]
fn the_size_of_the_blocks_changes_nothing() {
    for model in [TINE, REED, STRINGS] {
        let patch = Patch::named("Busy", "").with("keys_model", model).with("keys_noise", 0.8);
        let whole = play_in(&mut engine(&patch, SR), &busy(), 24_000, &[24_000]);
        assert!(peak(&whole[0]) > 0.02);
        for blocks in [&[1usize][..], &[64], &[13, 480, 3, 1024]] {
            assert!(play_in(&mut engine(&patch, SR), &busy(), 24_000, blocks) == whole, "{model} in blocks of {blocks:?}");
        }
    }
}

#[test]
fn a_reset_engine_plays_as_a_new_one() {
    for model in [TINE, REED, STRINGS] {
        let patch = Patch::named("Busy", "").with("keys_model", model).with("amp_speaker", 1.0).with("trem_on", 1.0);
        let mut e = engine(&patch, SR);
        let first = play_in(&mut e, &busy()[..3], 9000, &[100]);
        play_in(&mut e, &busy(), 9000, &[77]);
        e.values = patch.values;
        e.reset();
        assert!(play_in(&mut e, &busy()[..3], 9000, &[100]) == first, "{model}");
    }
}

#[test]
fn all_keys_at_full_force_neither_clip_nor_run_away() {
    for patch in [Patch::init(), Patch::init().with("keys_model", REED), Patch::init().with("keys_model", STRINGS)] {
        for extra in [&[][..], &[("amp_drive", 1.0), ("tine_gap", 0.0), ("reed_gap", 0.0), ("keys_decay", 4.0), ("master_volume", 12.0)]] {
            let patch = extra.iter().fold(patch.clone(), |p, (k, v)| p.with(k, *v));
            let mut e = engine(&patch, SR);
            e.pedal(1.0);
            // More keys than there are voices, twice, then left to ring.
            let mut events: Vec<(usize, Do)> = (0..96).map(|i| (i * 300, Do::On((24 + i % 80) as u8, 1.0))).collect();
            events.push((60_000, Do::Pedal(0.0)));
            let out = play_in(&mut e, &events, 96_000, &[512]);
            for side in &out {
                assert!(side.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
            }
            assert!(e.telemetry().voices as usize <= keys_engine::engine::POLY);
            let (loud, late) = (rms(&out[0][20_000..28_000]), rms(&out[0][52_000..60_000]));
            assert!(late < 1.1 * loud, "it does not grow: {loud} {late}");
        }
    }
    // A full chord with both hands at the default volume stays under the ceiling, where nothing bends.
    for model in [TINE, REED, STRINGS] {
        let patch = Patch::init().with("keys_model", model);
        let events: Vec<(f64, Do)> = [36, 43, 52, 55, 60, 64, 67, 72].map(|k| (0.0, Do::On(k, 0.85))).to_vec();
        let p = peak(&play(&patch, &events, 1.0));
        println!("eight keys: {p:.2}");
        assert!((0.1..0.8).contains(&p), "{model}: {p}");
    }
}

#[test]
fn wild_values_do_no_harm() {
    let wild = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30, 0.0];
    for model in [TINE, REED, STRINGS] {
        let mut e = engine(&bare(model), SR);
        for (i, w) in wild.iter().enumerate() {
            e.note_on(255, *w);
            e.note_on(i as u8, 1.0);
            e.pitch_bend(*w);
            e.pedal(*w);
            e.note_gain(None, *w);
            e.note_tuning(None, *w);
            for v in e.values.iter_mut().skip(1) {
                *v = *w;
            }
            let (mut l, mut r) = (vec![0.0; 5000], vec![0.0; 5000]);
            e.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0), "{model} {w}");
        }
        e.values = bare(model).values;
        e.reset();
        e.note_on(60, 0.7);
        let (mut l, mut r) = (vec![0.0; 5000], vec![0.0; 5000]);
        e.process(&mut l, &mut r);
        assert!(peak(&l) > 0.005, "it plays again");
    }
}

#[test]
fn it_falls_asleep_when_everything_has_died_away() {
    for patch in factory_patches().iter().step_by(3) {
        let mut e = engine(patch, SR);
        play_in(&mut e, &[(0, Do::On(60, 0.8)), (9600, Do::Off(60))], at(6.0), &[512]);
        assert!(e.is_idle(), "{}", patch.name);
    }
}

#[test]
fn turning_a_knob_under_a_note_does_not_click() {
    // Above what a tine or a reed gives there, a click would stand out.
    let high = |x: &[f32]| {
        let mut y = x.to_vec();
        for _ in 0..4 {
            let mut low = y[0];
            for v in &mut y {
                low += 0.55 * (*v - low);
                *v -= low;
            }
        }
        f64::from(peak(&y[at(0.02)..]))
    };
    for (key, to) in [("tine_gap", 0.9), ("tine_height", -0.3), ("amp_on", 1.0), ("amp_bass", 12.0), ("trem_on", 1.0), ("master_volume", -6.0), ("amp_speaker", 1.0)] {
        let x = play(&bare(TINE), &[(0.0, Do::On(45, 0.4)), (0.5, Do::Set(key, to))], 0.8);
        let (before, after) = (high(&x[at(0.3)..at(0.5)]), high(&x[at(0.48)..]));
        assert!(after < 3.0 * before + 2e-4, "{key}: {before:.6} {after:.6}");
    }
}
