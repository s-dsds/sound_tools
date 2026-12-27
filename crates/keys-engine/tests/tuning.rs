//! Pitch and ringing across the keyboards.

mod common;
use common::*;
use keys_engine::render::engine;

const RANGES: [(f32, &str, u8, u8); 3] = [(TINE, "tine", 28, 100), (REED, "reed", 33, 96), (STRINGS, "strings", 29, 88)];

#[test]
fn every_instrument_is_in_tune_over_its_whole_range() {
    let mut worst: f64 = 0.0;
    for (model, name, low, high) in RANGES {
        for key in (low..=high).step_by(5) {
            let x = play(&bare(model), &[(0.0, Do::On(key, 0.35))], 1.4);
            let f = hz(f64::from(key));
            let off = cents(frequency(&x, f, 0.35, (16.0 / f).clamp(0.4, 0.9)), f);
            worst = worst.max(off.abs());
            assert!(off.abs() < 3.0, "{name} {key}: {off:+.2} cents");
        }
    }
    println!("worst: {worst:.2} cents");
}

#[test]
fn it_is_the_same_pitch_at_other_sample_rates() {
    for rate in [44_100.0, 96_000.0] {
        for (model, name, ..) in RANGES {
            let mut e = engine(&bare(model), rate);
            let x = play_in(&mut e, &[(0, Do::On(57, 0.4))], rate as usize, &[512])[0].clone();
            // Measured as if it were at 48 kHz.
            let f = 220.0 * SR / rate;
            let off = cents(frequency(&x, f, 0.3, 0.4), f);
            assert!(off.abs() < 3.0, "{name} at {rate}: {off:+.2} cents");
        }
    }
}

#[test]
fn an_old_keyboard_is_only_a_little_out() {
    let old = bare(TINE).with("keys_age", 1.0);
    let off: Vec<f64> = (50..62)
        .map(|key| {
            let f = hz(f64::from(key));
            cents(frequency(&play(&old, &[(0.0, Do::On(key, 0.4))], 1.2), f, 0.3, 0.4), f)
        })
        .collect();
    assert!(off.iter().all(|o| o.abs() < 5.0), "{off:.1?}");
    assert!(off.iter().any(|o| o.abs() > 1.0), "but not perfect either: {off:.1?}");
}

#[test]
fn wheel_tuning_and_expression_bend_the_pitch_by_what_they_say() {
    for (model, name, ..) in RANGES {
        for (events, semitones) in [
            (vec![(0.0, Do::On(57, 0.4)), (0.1, Do::Bend(1.0))], 2.0),
            (vec![(0.0, Do::Set("master_tune", -3.5)), (0.0, Do::On(57, 0.4))], -3.5),
            (vec![(0.0, Do::On(57, 0.4)), (0.1, Do::Tuning(Some(57), 7.25))], 7.25),
            (vec![(0.0, Do::On(57, 0.4)), (0.1, Do::Tuning(Some(58), 7.25))], 0.0),
        ] {
            let x = play(&bare(model), &events, 1.4);
            let f = hz(57.0 + semitones);
            let off = cents(frequency(&x, f, 0.5, 0.5), f);
            assert!(off.abs() < 3.0, "{name} {semitones}: {off:+.2} cents");
        }
    }
}

/// Seconds the note itself takes to lose 60 dB, struck softly, where the pickups are nearly linear.
fn rings(model: f32, key: u8, extra: &[(&str, f32)]) -> f64 {
    let patch = extra.iter().fold(bare(model).with("tine_bar", 0.0), |p, (k, v)| p.with(k, *v));
    let x = play(&patch, &[(0.0, Do::On(key, 0.1))], 2.2);
    t60(&x, hz(f64::from(key)), 0.4, 1.8, 0.3)
}

#[test]
fn low_keys_ring_for_long_and_high_ones_die_away() {
    // Bass 10 s and more, two octaves over middle C a few: the order that is written of these
    // instruments. The reeds are shorter than the tines everywhere, the strings shorter still up there.
    for (model, name, low, middle, high) in
        [(TINE, "tine", 9.0..22.0, 5.0..9.0, 2.0..4.5), (REED, "reed", 6.0..13.0, 3.5..6.0, 1.4..3.0), (STRINGS, "strings", 4.5..9.0, 2.5..4.5, 1.2..2.5)]
    {
        let (a, b, c) = (rings(model, 36, &[]), rings(model, 60, &[]), rings(model, 84, &[]));
        println!("{name}: {a:.1} {b:.1} {c:.1} s");
        assert!(low.contains(&a) && middle.contains(&b) && high.contains(&c), "{name}: {a:.1} {b:.1} {c:.1} s");
        assert!(a > b && b > c);
    }
    let ratio = rings(TINE, 60, &[("keys_decay", 0.5)]) / rings(TINE, 60, &[]);
    assert!((ratio - 0.5).abs() < 0.05, "Decay scales it: {ratio}");
}
