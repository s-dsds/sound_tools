//! What a click leaves behind: dense from the start, dying away as set, without a tone that stands out.

mod common;
use common::*;
use space_engine::params::*;
use space_engine::picture::seconds;

/// Kinds with a decay that suits them.
const ALL: [(usize, f32); 4] = [(0, 0.6), (1, 1.4), (2, 1.8), (3, 2.4)];

#[test]
fn every_kind_is_dense_after_twenty_milliseconds() {
    for (sr, sizes) in [(44_100.0, &[0.5][..]), (48_000.0, &[0.0, 0.5, 1.0]), (96_000.0, &[0.5])] {
        for (kind, decay) in ALL.into_iter().chain([(0, 0.25), (0, 0.35), (2, 0.8)]) {
            for size in sizes {
                let h = click(sr, &open(kind, decay).with(SIZE, *size), 0.3);
                // What is built in before the hall answers does not count. Both sides are looked at together.
                let wait = if kind == 3 { 0.012 } else { 0.0 };
                for at in [0.02, 0.03, 0.05, 0.08, 0.12] {
                    let d = 0.5 * (density(&h[0], wait + at, sr) + density(&h[1], wait + at, sr));
                    // At 96 kHz the same reflections lie among twice as many frames.
                    let least = if sr > 50_000.0 { 0.8 } else { 0.85 };
                    assert!(d > least, "{} of {decay} s, size {size}, at {at} s, {sr} Hz: {d:.2}", KINDS[kind]);
                }
            }
        }
    }
}

#[test]
fn a_sound_on_one_side_soon_fills_both() {
    for (kind, decay) in ALL {
        let mut x = vec![0.0; 24_000];
        x[0] = 1.0;
        let h = run_at(SR, &open(kind, decay), [x, vec![0.0; 24_000]]);
        for ch in 0..2 {
            let d = density(&h[ch], 0.04, SR);
            assert!(d > 0.8, "{} side {ch}: {d:.2}", KINDS[kind]);
        }
        let part = |ch: usize, from: usize, to: usize| db(rms(&h[ch][from..to]));
        assert!(part(0, 0, 1920) > part(1, 0, 1920) + 1.0, "{}: it is heard where it is", KINDS[kind]);
        assert!((part(0, 9600, 24_000) - part(1, 9600, 24_000)).abs() < 1.5, "{}: the tail is everywhere", KINDS[kind]);
    }
}

/// Clicks on the left, on the right, on both sides and against each other, each with both answers.
fn answers(sr: f64, s: &space_engine::Settings, seconds: f64) -> Answers {
    let n = (seconds * sr) as usize;
    let one = |x: [f32; 2]| run_at(sr, s, x.map(|x| (0..n).map(|i| if i == 0 { x } else { 0.0 }).collect()));
    Answers::new(&[[1.0, 0.0], [0.0, 1.0], [0.7, 0.7], [0.7, -0.7]].map(one), sr)
}

#[test]
fn the_middle_dies_away_in_the_decay_that_is_set_and_the_rest_as_the_losses_say() {
    for (sr, movement) in [(48_000.0, 0.0), (48_000.0, 0.3), (44_100.0, 0.3), (96_000.0, 0.3)] {
        for (kind, decay) in ALL.into_iter().chain([(0, 0.35)]).filter(|(kind, _)| sr == SR || kind % 2 == 0) {
            let s = open(kind, decay).with(MOVEMENT, movement);
            let h = answers(sr, &s, 1.3 * f64::from(decay) + 0.3);
            for hz in [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0] {
                let (got, want) = (decay_time(&h, hz), seconds(&s, hz));
                let off = got / want - 1.0;
                // A very short tail has few swings to measure in one octave.
                let most = match (500.0..=2000.0).contains(&hz) {
                    true if decay > 0.5 => 0.05,
                    false if decay < 0.5 => 0.13,
                    _ => 0.1,
                };
                assert!(off.abs() < most, "{} {decay} s, {hz} Hz at {sr}: {got:.3} s, not {want:.3}", KINDS[kind]);
                if hz == 1000.0 {
                    let off = got / f64::from(decay) - 1.0;
                    assert!(off.abs() < 0.08, "{} {decay} s at {sr}: {got:.3}", KINDS[kind]);
                }
            }
        }
    }
}

#[test]
fn lows_and_highs_follow_their_own_knobs() {
    let base = open(2, 1.5).with(LOW_DECAY, 1.0).with(HIGH_DECAY, 1.0);
    let time = |s: &space_engine::Settings, hz: f64| {
        decay_time(&answers(SR, s, 3.0), hz)
    };
    // With all three the same every octave rings as long: reading between the frames costs nothing.
    for hz in [125.0, 1000.0, 8000.0] {
        assert!((time(&base, hz) / 1.5 - 1.0).abs() < 0.07, "{hz}: {}", time(&base, hz));
    }
    let s = base.with(LOW_DECAY, 0.4).with(LOW_AT, 400.0).with(HIGH_DECAY, 0.3).with(HIGH_AT, 3000.0);
    assert!(time(&s, 125.0) < 0.85 && time(&s, 8000.0) < 0.75, "{} {}", time(&s, 125.0), time(&s, 8000.0));
}

#[test]
fn no_tone_stands_out_of_a_tail_more_than_out_of_noise() {
    let noise: Vec<(f64, f64)> = (1..7)
        .map(|seed| {
            let mut rng = Rng(seed);
            tones(&(0..64_000).map(|i| (rng.bell() * 10f64.powf(-3.0 * f64::from(i) / SR / 1.8)) as f32).collect::<Vec<_>>(), 0.3, SR)
        })
        .collect();
    let most = noise.iter().map(|n| n.0).fold(0.0, f64::max);
    assert!((11.0..14.5).contains(&most), "{noise:?}");
    for (kind, decay) in ALL.into_iter().chain([(3, 6.0), (2, 1.0)]) {
        for movement in [0.0, 0.3] {
            for size in [0.0, 0.5, 1.0] {
                let h = click(SR, &open(kind, decay).with(MOVEMENT, movement).with(SIZE, size), 1.1);
                for h in &h {
                    let (tone, spread) = tones(h, 0.3, SR);
                    // The smallest size has fewer tones, further apart.
                    let (top, wide) = if size == 0.0 { (17.5, 6.5) } else { (16.5, 6.2) };
                    assert!(tone < top && spread < wide, "{} size {size} movement {movement}: {tone:.1} {spread:.2}", KINDS[kind]);
                }
            }
        }
    }
}

#[test]
fn nothing_comes_back_as_an_echo() {
    for (kind, decay) in ALL {
        let h = click(SR, &open(kind, decay), 0.8);
        for h in &h {
            // The decay taken out, so that every part weighs the same.
            let even = |i: usize| f64::from(h[i]) * 10f64.powf(3.0 * i as f64 / SR / f64::from(decay));
            let y: Vec<f64> = (2400..26_400).map(even).collect();
            let whole: f64 = y.iter().map(|y| y * y).sum();
            for lag in (240..7200).step_by(3) {
                let same: f64 = y.iter().zip(&y[lag..]).map(|(a, b)| a * b).sum();
                assert!(same.abs() / whole < 0.15, "{}: {:.2} after {:.1} ms", KINDS[kind], same / whole, lag as f64 / 48.0);
            }
            let start = peak(&h[..2400]);
            assert!(peak(&h[2400..]) < start * amp(3.0), "{}: a late blow", KINDS[kind]);
        }
    }
}

#[test]
fn left_and_right_have_nothing_in_common_and_width_brings_them_together() {
    for (kind, decay) in ALL {
        let h = click(SR, &open(kind, decay), 1.0);
        let c = correlation(&h[0][4800..], &h[1][4800..]);
        assert!(c.abs() < 0.1, "{}: {c:.3}", KINDS[kind]);
        let h = click(SR, &open(kind, decay).with(WIDTH, 0.0), 1.0);
        assert_eq!(h[0], h[1]);
    }
}

#[test]
fn every_kind_and_decay_is_about_as_loud_as_what_goes_in() {
    for (kind, name) in KINDS.iter().enumerate() {
        for decay in [0.15, 1.0, 5.0] {
            for size in [0.0, 1.0] {
                let s = open(kind, decay).with(LOW_CUT, 80.0).with(SIZE, size);
                let n = ((1.2 * decay + 3.0) * 48_000.0) as usize;
                let y = run_at(SR, &s, [pink(n, -20.0, 1), pink(n, -20.0, 2)]);
                let late = |y: &[f32]| rms(&y[y.len() / 2..]).powi(2);
                let level = db((0.5 * (late(&y[0]) + late(&y[1]))).sqrt());
                // The low cut takes the lowest octaves of the noise, about two decibels.
                assert!((level + 22.3).abs() < 1.0, "{name} {decay} s size {size}: {level:.1} dB");
            }
        }
    }
}
