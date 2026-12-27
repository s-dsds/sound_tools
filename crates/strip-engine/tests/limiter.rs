//! The limiter from outside: nothing gets over the ceiling, and the delay is what it says.

mod common;
use common::*;
use strip_engine::params::*;
use strip_engine::{Settings, Strip};

fn only(values: &[(usize, f32)]) -> Settings {
    values.iter().fold(Settings::off().with(LIMIT_ON, 1.0), |s, &(i, v)| s.with(i, v))
}

/// Signals made to get past a limiter.
fn nasty() -> Vec<(&'static str, Stereo)> {
    let n = 24_000;
    let square = |period: usize| -> Vec<f32> { (0..n).map(|i| if i / (period / 2) % 2 == 0 { 1.0 } else { -1.0 }).collect() };
    let mut rng = Rng(5);
    // Samples of a quarter-rate sine at 45 degrees, and one whose phase jumps.
    let between: Vec<f32> = (0..n).map(|i| if i / 2 % 2 == 0 { 1.0 } else { -1.0 }).collect();
    let jumps: Vec<f32> = (0..n).map(|i| if (i + i / 37) % 2 == 0 { 1.0 } else { -1.0 }).collect();
    let mut sudden = vec![0.0f32; n / 2];
    sudden.extend(sine(80.0, 6.0, n / 2));
    let mut click = vec![0.0f32; n];
    (0..n).step_by(4001).for_each(|i| click[i] = 4.0);
    let noise: Vec<f32> = (0..n).map(|_| (1.5 * rng.next()) as f32).collect();
    let bits: Vec<f32> = (0..n).map(|_| if rng.next() > 0.0 { 1.0 } else { -1.0 }).collect();
    let high = sine(18_700.0, 0.0, n);
    let ended = |x: Stereo| x.map(|mut c| { c.extend(vec![0.0; 1000]); c });
    let list = vec![
        ("a slow square", same(square(960))),
        ("a quick square", same(square(22))),
        ("peaks between the samples", same(between)),
        ("jumps of phase at the top", same(jumps)),
        ("a burst out of silence", same(sudden)),
        ("clicks", same(click)),
        ("noise", same(noise)),
        ("random signs", same(bits)),
        ("a high sine on one side", [high, vec![0.0; n]]),
    ];
    list.into_iter().map(|(name, x)| (name, ended(x))).collect()
}

/// Those with much of their power in the last kilohertz of the band. How high these get between their samples
/// is a matter of the filter that asks (an endless one finds no limit at all); a third of a dB is allowed.
const AT_THE_TOP: [&str; 4] = ["a quick square", "jumps of phase at the top", "noise", "random signs"];

#[test]
fn no_true_peak_gets_over_the_ceiling() {
    for (name, x) in nasty() {
        for (ceiling, drive, release) in [(-1.0, 0.0, 80.0), (-1.0, 12.0, 5.0), (-6.0, 3.0, 300.0)] {
            let s = only(&[(CEILING, ceiling), (LIMIT_DRIVE, drive), (LIMIT_RELEASE, release)]);
            let mut strip = Strip::new(SR);
            let y = run_with(&mut strip, &s, &x, None, 480);
            let top = db(true_peak(&y[0]).max(true_peak(&y[1])));
            println!("{name:28} ceiling {ceiling} drive {drive:4} release {release:5}: {:+.3}", top - f64::from(ceiling));
            let spare = if AT_THE_TOP.contains(&name) { 0.3 } else { 0.0 };
            assert!(top <= f64::from(ceiling) + spare, "{name}: {top:.3} over {ceiling}, drive {drive}");
        }
    }
}

#[test]
fn it_comes_close_to_the_ceiling_and_leaves_quiet_sounds_alone() {
    let s = only(&[(CEILING, -3.0), (LIMIT_DRIVE, 6.0)]);
    let y = run(&s, &same(sine(440.0, 0.0, 48_000)), None);
    let top = db(peak(&y[0][24_000..]));
    assert!(top > -3.2, "{top}");
    let quiet = same(sine(440.0, -12.0, 48_000));
    let y = run(&only(&[(CEILING, -3.0)]), &quiet, None);
    assert_eq!(difference(&y[0], &quiet[0]), 0.0, "under the ceiling nothing changes");
}

#[test]
fn an_impulse_comes_out_as_late_as_it_says_and_off_is_the_same_bit_by_bit() {
    for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for (name, s) in [("off", Settings::off()), ("as it is", Settings::default()), ("limiter", only(&[]))] {
            let mut strip = Strip::new(rate);
            let late = strip.latency();
            assert!((late as f64) < 0.006 * rate, "{late}");
            let mut x = silence(4000);
            x[0][1000] = 0.5;
            x[1][1003] = -0.25;
            let y = run_with(&mut strip, &s, &x, None, 333);
            assert_eq!((y[0][1000 + late], y[1][1003 + late]), (0.5, -0.25), "{name} at {rate}");
            assert_eq!(y[0].iter().filter(|v| **v != 0.0).count(), 1);
        }
    }
    // Every kind of number, the ones that round badly included.
    let mut rng = Rng(3);
    let odd: Vec<f32> = (0..9000).map(|i| (rng.next() * 10f64.powi(i % 60 - 40)) as f32).collect();
    let x = [odd.clone(), odd.iter().rev().copied().collect()];
    for s in [Settings::off(), Settings::default()] {
        let mut strip = Strip::new(SR);
        let late = strip.latency();
        let y = run_with(&mut strip, &s, &x, None, 97);
        for ch in 0..2 {
            let same = y[ch][late..].iter().zip(&x[ch]).all(|(y, x)| y.to_bits() == x.to_bits());
            assert!(same, "channel {ch}");
        }
    }
}

#[test]
fn every_section_is_in_step_with_the_dry_sound() {
    // Colour at next to no drive is the sound itself, 36 frames late like the untouched one.
    let x = same(pink(24_000, -50.0, 9));
    let y = run(&Settings::default().with(COLOUR_ON, 1.0).with(DRIVE, 0.0).with(SHAPE, 2.0), &x, None);
    // Below the band edge of the oversampler nothing is lost; pink noise has little above.
    let error: Vec<f32> = y[0][2000..].iter().zip(&x[0][2000..]).map(|(y, x)| y - x).collect();
    assert!(rms(&error) < 0.05 * rms(&x[0]), "{}", rms(&error) / rms(&x[0]));
}

/// Height at a whole number of hertz of exactly one second.
fn plain(y: &[f32], freq: f64) -> f64 {
    let turn = |i: usize| std::f64::consts::TAU * freq * i as f64 / SR;
    let (re, im) = y.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, y)| {
        (re + f64::from(*y) * turn(i).cos(), im + f64::from(*y) * turn(i).sin())
    });
    2.0 * re.hypot(im) / y.len() as f64
}

#[test]
fn three_decibels_of_reduction_are_clean_and_eight_bearable() {
    // A bass and a chord: what limiting adds at frequencies that are not there.
    let made = |drive: f32| {
        let n = 144_000;
        let mut x = vec![0.0f32; n];
        for (f, l) in [(55.0, -6.0), (440.0, -14.0), (554.0, -14.0), (659.0, -14.0)] {
            x.iter_mut().zip(sine(f, l, n)).for_each(|(x, s)| *x += s);
        }
        let top = peak(&x) as f32;
        x.iter_mut().for_each(|x| *x *= 0.891 / top);
        let y = run(&only(&[(LIMIT_DRIVE, drive), (LIMIT_RELEASE, 80.0)]), &same(x), None);
        // A second of whole hertz: what is left without the four tones is what was added.
        let y = &y[0][90_000..138_000];
        let wanted: f64 = [55.0, 440.0, 554.0, 659.0].iter().map(|f| plain(y, *f).powi(2)).sum();
        10.0 * ((2.0 * rms(y).powi(2) - wanted).max(1e-12) / wanted).log10()
    };
    let (three, eight) = (made(3.0), made(8.0));
    println!("added: {three:.1} dB at 3, {eight:.1} dB at 8");
    assert!(three < -36.0 && eight < -28.0, "{three:.1} {eight:.1}");
}
