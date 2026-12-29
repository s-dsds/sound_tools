//! The shaper: fronts and tails of hits, whatever their level, and nothing where nothing is struck.

mod common;
use common::*;
use std::f64::consts::TAU;
use strip_engine::params::*;
use strip_engine::Settings;

fn set(values: &[(usize, f32)]) -> Settings {
    values.iter().fold(Settings::off().with(SHAPE_ON, 1.0), |s, &(i, v)| s.with(i, v))
}

/// A kick every half second: five milliseconds of knock in front of a body that falls by 20 dB in 128 ms.
fn kick(level: f64) -> Vec<f32> {
    (0..72_000)
        .map(|i| {
            let t = (i % 24_000) as f64 / SR;
            let front = if t < 0.005 { 0.5 * (TAU * 1800.0 * t).sin() } else { 0.0 };
            (amp(level) * ((-18.0 * t).exp() * (TAU * 55.0 * t).sin() * 0.6 + front)) as f32
        })
        .collect()
}

/// Change of the level between two times (in seconds) after the last kick, dB.
fn change(y: &[f32], x: &[f32], from: f64, to: f64) -> f64 {
    let part = 48_000 + (from * SR) as usize..48_000 + (to * SR) as usize;
    db(rms(&y[part.clone()])) - db(rms(&x[part]))
}

/// Seconds until the envelope of the last kick is 20 dB under its body.
fn t20(y: &[f32]) -> f64 {
    let y = &y[48_000..];
    let top = peak(&y[960..2400]);
    let last = y.iter().rposition(|v| f64::from(v.abs()) > 0.1 * top).unwrap();
    last as f64 / SR
}

#[test]
fn attack_lifts_the_front_of_a_kick_and_leaves_its_body() {
    let x = same(kick(-6.0));
    for (attack, low, high) in [(9.0, 6.0, 10.0), (-9.0, -10.0, -5.0)] {
        let y = run(&set(&[(SHAPE_ATTACK, attack)]), &x, None);
        let (front, body) = (change(&y[0], &x[0], 0.0, 0.008), change(&y[0], &x[0], 0.06, 0.2));
        println!("attack {attack}: front {front:.1} dB, body {body:.2} dB");
        assert!((low..=high).contains(&front), "{front:.2}");
        assert!(body.abs() < 1.0, "{body:.2}");
    }
}

#[test]
fn sustain_shortens_and_lengthens_what_rings_after_a_kick() {
    let x = same(kick(-6.0));
    let dry = t20(&x[0]);
    let short = t20(&run(&set(&[(SHAPE_SUSTAIN, -12.0)]), &x, None)[0]);
    let long = t20(&run(&set(&[(SHAPE_SUSTAIN, 9.0)]), &x, None)[0]);
    println!("20 dB down after {:.0} ms, {:.0} and {:.0}", 1000.0 * dry, 1000.0 * short, 1000.0 * long);
    assert!(short < 0.7 * dry && long > 1.15 * dry);
    let front = change(&run(&set(&[(SHAPE_SUSTAIN, -12.0)]), &x, None)[0], &x[0], 0.0, 0.008);
    assert!(front.abs() < 0.3, "the front stays: {front:.2}");
}

#[test]
fn a_soft_hit_is_shaped_as_a_loud_one() {
    let s = set(&[(SHAPE_ATTACK, 9.0), (SHAPE_SUSTAIN, -9.0)]);
    let [loud, soft] = [-6.0, -26.0].map(|level| run(&s, &same(kick(level)), None)[0].clone());
    for (from, to) in [(0.0, 0.008), (0.01, 0.05), (0.06, 0.2)] {
        let part = 48_000 + (from * SR) as usize..48_000 + (to * SR) as usize;
        let off = db(rms(&loud[part.clone()])) - db(rms(&soft[part])) - 20.0;
        assert!(off.abs() < 0.5, "{from} to {to} s: {off:.2} dB apart");
    }
}

#[test]
fn a_steady_sound_is_left_alone() {
    let s = set(&[(SHAPE_ATTACK, 12.0), (SHAPE_SUSTAIN, -18.0)]);
    let sounds = [30.0, 41.0, 55.0, 110.0, 1000.0, 9000.0].map(|f| (format!("{f} Hz"), sine(f, -12.0, 96_000)));
    let mut rng = Rng(5);
    let white = (0..96_000).map(|_| 0.2 * rng.next() as f32).collect();
    for (name, x) in sounds.into_iter().chain([("white".into(), white), ("pink".into(), pink(96_000, -18.0, 3))]) {
        let x = same(x);
        let y = run(&s, &x, None);
        // The first moment is a front.
        let off = db(rms(&y[0][24_000..])) - db(rms(&x[0][24_000..24_000 + y[0].len() - 24_000]));
        println!("{name}: {off:+.3} dB");
        assert!(off.abs() < 0.2, "{name}: {off:.3}");
    }
}

#[test]
fn what_lies_under_shape_from_keeps_its_level() {
    // A steady low note under ticks: only the ticks are shaped.
    let low = sine(50.0, -10.0, 72_000);
    let tick = |i: usize| (0.2 * (-((i % 12_000) as f64) / 480.0).exp() * (TAU * 6000.0 * i as f64 / SR).sin()) as f32;
    let x = same(low.iter().enumerate().map(|(i, v)| v + tick(i)).collect());
    let at = |from: f32| run(&set(&[(SHAPE_ATTACK, 9.0), (SHAPE_FROM, from)]), &x, None);
    let y = at(1500.0);
    let still = tone(&y[0][12_000..60_000], 50.0) / tone(&x[0][12_000..60_000], 50.0);
    assert!(db(still).abs() < 0.1, "{:.2}", db(still));
    let highs = |y: &[f32]| rms(&(1..y.len()).map(|i| y[i] - y[i - 1]).collect::<Vec<_>>()[12_000..60_000]);
    let more = db(highs(&y[0])) - db(highs(&x[0]));
    assert!(more > 4.0, "the ticks: {more:.1} dB");
    // And with nothing to do it is the input, wherever it is split.
    let late = run(&set(&[(SHAPE_FROM, 900.0)]), &x, None);
    assert_eq!(difference(&late[0], &x[0]), 0.0);
}

#[test]
fn switched_on_in_the_middle_of_a_note_it_does_not_take_that_for_a_hit() {
    let x = same(sine(110.0, -12.0, 48_000));
    let mut strip = strip_engine::Strip::new(SR);
    let mut out = x.clone();
    let [l, r] = &mut out;
    strip.set(&Settings::off());
    strip.process(&mut l[..20_000], &mut r[..20_000], None);
    strip.set(&set(&[(SHAPE_ATTACK, 12.0), (SHAPE_SUSTAIN, 12.0)]));
    strip.process(&mut l[20_000..], &mut r[20_000..], None);
    let late = strip.latency();
    let off = difference(&out[0][late..], &x[0]);
    assert!(off < 1e-3, "{off}");
}

#[test]
fn it_does_the_same_at_every_sample_rate() {
    let s = set(&[(SHAPE_ATTACK, 9.0), (SHAPE_SUSTAIN, -9.0), (SHAPE_FROM, 200.0)]);
    let [a, b, c] = [44_100.0, 48_000.0, 96_000.0].map(|rate: f64| {
        let hit = |i: usize| (i as f64 / rate) % 0.25;
        let x: Vec<f32> = (0..rate as usize).map(|i| (0.5 * (-20.0 * hit(i)).exp() * (TAU * 400.0 * hit(i)).sin()) as f32).collect();
        let mut strip = strip_engine::Strip::new(rate);
        let late = strip.latency();
        let y = run_with(&mut strip, &s, &same(x), None, 256);
        [0.0, 0.05, 0.12].map(|at| {
            let part = late + ((0.5 + at) * rate) as usize..late + ((0.53 + at) * rate) as usize;
            db(rms(&y[0][part]))
        })
    });
    println!("{a:.2?} {b:.2?} {c:.2?}");
    for i in 0..3 {
        assert!((a[i] - b[i]).abs() < 0.2 && (c[i] - b[i]).abs() < 0.2);
    }
}
