//! The bell that moves by itself: by its range when its band is loud, not at all when it is not.

mod common;
use common::*;
use strip_engine::params::*;
use strip_engine::Settings;

fn set(values: &[(usize, f32)]) -> Settings {
    values.iter().fold(Settings::off().with(TAMER_ON, 1.0), |s, &(i, v)| s.with(i, v))
}

fn sum(a: &[f32], b: &[f32]) -> Stereo {
    same(a.iter().zip(b).map(|(a, b)| a + b).collect())
}

/// Change of the tone at `freq` once everything has settled, dB.
fn change(y: &Stereo, x: &Stereo, freq: f64) -> f64 {
    let part = 24_000..48_000;
    db(tone(&y[0][part.clone()], freq)) - db(tone(&x[0][part], freq))
}

#[test]
fn a_loud_band_goes_down_by_the_range_and_two_octaves_away_nothing_happens() {
    let x = sum(&sine(3200.0, -10.0, 60_000), &sine(800.0, -10.0, 60_000));
    for range in [-6.0, -12.0, 6.0] {
        let y = run(&set(&[(TAMER_RANGE, range)]), &x, None);
        let (here, away) = (change(&y, &x, 3200.0), change(&y, &x, 800.0));
        println!("range {range}: {here:.2} dB, two octaves away {away:.2}");
        assert!((here - f64::from(range)).abs() < 0.5, "{here:.2}");
        assert!(away.abs() < if range == -12.0 { 0.6 } else { 0.3 }, "{away:.2}");
    }
}

#[test]
fn a_little_over_the_threshold_it_goes_a_little() {
    let x = same(sine(3200.0, -26.0, 60_000));
    let here = change(&run(&set(&[(TAMER_RANGE, -12.0)]), &x, None), &x, 3200.0);
    assert!((here + 3.0).abs() < 0.3, "three quarters of 4 dB: {here:.2}");
}

#[test]
fn a_quiet_band_passes_untouched_to_the_last_bit() {
    let x = sum(&sine(3200.0, -40.0, 60_000), &sine(60.0, -6.0, 60_000));
    let y = run(&set(&[]), &x, None);
    assert_eq!(difference(&y[0], &x[0]), 0.0);
}

#[test]
fn it_takes_its_times_down_and_back() {
    // Loud for a quarter of a second, then 25 dB softer.
    let x: Vec<f32> = sine(3200.0, -6.0, 48_000).iter().enumerate().map(|(i, v)| if (12_000..24_000).contains(&i) { *v } else { v * 0.056 }).collect();
    let y = run(&set(&[(TAMER_RANGE, -12.0), (TAMER_ATTACK, 20.0), (TAMER_RELEASE, 200.0)]), &same(x.clone()), None);
    let at = |ms: usize| {
        let part = ms * 48..ms * 48 + 480;
        db(rms(&y[0][part.clone()])) - db(rms(&x[part]))
    };
    println!("{:?}", [252, 270, 330, 502, 600, 800].map(|ms| format!("{:.1}", at(ms))));
    assert!(at(252) > -6.0 && at(330) < -11.0, "down in 20 ms");
    assert!(at(510) < -10.0 && at(700) > -6.0 && at(700) < -2.0, "back in 200 ms: {:.1}", at(700));
}

#[test]
fn it_works_without_the_equaliser_and_follows_it_behind_the_compressor() {
    let x = same(sine(3200.0, -10.0, 60_000));
    let first = set(&[(COMP_ON, 1.0), (THRESHOLD, -30.0), (RATIO, 4.0), (KNEE, 0.0), (TAMER_THRESHOLD, -24.0), (TAMER_RANGE, -12.0)]);
    let before = change(&run(&first, &x, None), &x, 3200.0);
    let after = change(&run(&first.with(ORDER, 1.0), &x, None), &x, 3200.0);
    // Compressed by 15 dB it is at -25: nothing is left to tame.
    assert!((after + 15.0).abs() < 0.5, "{after:.1}");
    assert!(before < -14.0 && (before - after).abs() > 0.5, "{before:.1}");
}
