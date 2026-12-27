//! The input filters, the equaliser and the stereo section, measured from outside.

mod common;
use common::*;
use strip_engine::eq::band_curve;
use strip_engine::input::edge_curves;
use strip_engine::params::*;
use strip_engine::Settings;

/// Level at `freq` of a quiet sine that went through, dB.
fn at(s: &Settings, freq: f64) -> f64 {
    let y = run(s, &same(sine(freq, -20.0, 48_000)), None);
    db(tone(&y[0][24_000..], freq)) + 20.0
}

#[test]
fn the_edge_filters_have_their_slopes_and_match_the_drawn_curve() {
    for (slope, freq, per_octave) in [(HP_SLOPE, HP_FREQ, -1.0f64), (LP_SLOPE, LP_FREQ, 1.0)] {
        for steep in [1.0, 2.0f32] {
            let s = Settings::default().with(slope, steep).with(freq, 1000.0);
            assert!((at(&s, 1000.0) + 3.01).abs() < 0.05, "3 dB down at its frequency: {}", at(&s, 1000.0));
            // Two and three octaves out, and far from the band's end.
            let low = s.with(freq, 1000.0 / if per_octave > 0.0 { 5.0 } else { 1.0 });
            let place = |octaves: f64| low.get(freq) * 2f64.powf(per_octave * octaves);
            let fall = at(&low, place(2.0)) - at(&low, place(3.0));
            assert!((fall - 12.0 * f64::from(steep)).abs() < 1.0, "{fall} dB in an octave");
            for (res, f) in [(0.0, 700.0), (0.6, 1000.0), (1.0, 1300.0)] {
                let s = s.with(RESONANCE, res);
                let want: f64 = edge_curves(&s, slope == HP_SLOPE).map(|c| c.db_at(f, SR)).sum();
                assert!((at(&s, f) - want).abs() < 0.05, "{} at {f}, not {want}", at(&s, f));
            }
        }
    }
}

#[test]
fn every_band_of_the_equaliser_does_what_its_curve_shows() {
    let s = [(LOW_GAIN, 6.0), (MID1_GAIN, -9.0), (MID2_GAIN, 5.0), (HIGH_GAIN, -4.0), (MID1_WIDTH, 0.7), (HIGH_FREQ, 7000.0)]
        .into_iter()
        .fold(Settings::default(), |s, (i, v)| s.with(i, v));
    for f in [30.0, 100.0, 400.0, 520.0, 1000.0, 2500.0, 7000.0, 15_000.0] {
        let want: f64 = (0..4).map(|b| band_curve(&s, b).db_at(f, SR)).sum();
        assert!((at(&s, f) - want).abs() < 0.05, "{f}: {} not {want}", at(&s, f));
    }
}

#[test]
fn a_mono_bass_is_the_same_on_both_sides_and_loses_nothing() {
    let s = Settings::default().with(MONO_ON, 1.0).with(MONO_FREQ, 120.0);
    let low = sine(50.0, -12.0, 96_000);
    let turned: Vec<f32> = low.iter().map(|x| -x).collect();
    let tail = |y: &Stereo| y.clone().map(|c| c[48_000..].to_vec());

    // What is mono already keeps its level at every frequency, and stays mono.
    for freq in [40.0, 100.0, 120.0, 200.0, 1000.0] {
        assert!(at(&s, freq).abs() < 0.01, "{freq}: {}", at(&s, freq));
    }
    let y = run(&s, &same(low.clone()), None);
    assert!(difference(&y[0], &y[1]) < 1e-6);

    // Sides that cancel each other: in the middle now, and as loud.
    let y = tail(&run(&s, &[low.clone(), turned], None));
    let side: Vec<f32> = y[0].iter().zip(&y[1]).map(|(l, r)| 0.5 * (l - r)).collect();
    assert!((db(tone(&y[0], 50.0)) + 12.0).abs() < 0.6, "{}", db(tone(&y[0], 50.0)));
    assert!(db(tone(&side, 50.0)) < -40.0, "{}", db(tone(&side, 50.0)));

    // One side only: the power is shared by both.
    let y = tail(&run(&s, &[low.clone(), vec![0.0; low.len()]], None));
    let power = 10.0 * (tone(&y[0], 50.0).powi(2) + tone(&y[1], 50.0).powi(2)).log10();
    assert!((power + 12.0).abs() < 2.0, "{power}");

    // Three octaves up the sides are left alone.
    let high = sine(1000.0, -12.0, 96_000);
    let y = tail(&run(&s, &[high.clone(), vec![0.0; high.len()]], None));
    assert!((db(tone(&y[0], 1000.0)) + 12.0).abs() < 0.1 && db(tone(&y[1], 1000.0)) < -40.0);
}

#[test]
fn width_and_balance_do_what_they_say() {
    let (l, r) = (sine(500.0, -12.0, 24_000), sine(800.0, -12.0, 24_000));
    let x = [l, r];
    let heights = |s: Settings| {
        let y = run(&s, &x, None);
        [tone(&y[0][9600..], 500.0), tone(&y[0][9600..], 800.0), tone(&y[1][9600..], 500.0), tone(&y[1][9600..], 800.0)].map(|v| v / amp(-12.0))
    };
    let close = |a: [f64; 4], b: [f64; 4]| assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.002), "{a:?}, not {b:?}");
    let s = Settings::default();
    close(heights(s.with(WIDTH, 0.0)), [0.5, 0.5, 0.5, 0.5]);
    close(heights(s.with(WIDTH, 2.0)), [1.5, 0.5, 0.5, 1.5]);
    close(heights(s.with(BALANCE, 0.25)), [0.75, 0.0, 0.0, 1.0]);
    close(heights(s.with(BALANCE, -1.0)), [1.0, 0.0, 0.0, 0.0]);
}

#[test]
fn gain_polarity_and_the_output_do_what_they_say() {
    let x = same(sine(300.0, -20.0, 4800));
    let y = run(&Settings::default().with(IN_GAIN, 6.0).with(IN_FLIP, 1.0).with(OUT_GAIN, -12.0), &x, None);
    for (y, x) in y[0].iter().zip(&x[0]) {
        assert!((f64::from(*y) + amp(-6.0) * f64::from(*x)).abs() < 1e-6);
    }
    let y = run(&Settings::default().with(OUT_GAIN, -60.0), &x, None);
    assert_eq!(peak(&y[0]), 0.0, "all the way down is silence");
}
