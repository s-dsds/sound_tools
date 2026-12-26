//! An echo whose loop is held, and wet devices that keep the dry sound to themselves.

mod common;
use amp_kit::Device;
use common::*;

const SR: f64 = 48_000.0;
const STEP: usize = 32;
const ECHOES: [&str; 3] = ["tape_echo", "three_heads", "buckets"];
const WET: [&str; 6] = ["tape_echo", "three_heads", "buckets", "spring", "room", "plate"];

fn device(key: &str, knobs: &[(&str, f32)]) -> Device {
    let mut d = Device::new(key, SR).unwrap();
    knobs.iter().for_each(|(key, v)| turn(&mut d, key, *v));
    d
}

/// Turns the knob if there is one.
fn turn(d: &mut Device, key: &str, v: f32) {
    if let Some(k) = d.spec().knobs.iter().position(|k| k.key == key) {
        d.turn(k, v);
    }
}

/// Runs `x` on both sides through it; `at` is called with the seconds before every step.
fn run(d: &mut Device, x: &[f32], mut at: impl FnMut(f64, &mut Device)) -> [Vec<f32>; 2] {
    let (mut l, mut r) = (x.to_vec(), x.to_vec());
    for (i, (l, r)) in l.chunks_mut(STEP).zip(r.chunks_mut(STEP)).enumerate() {
        at((i * STEP) as f64 / SR, d);
        d.process(l, r);
    }
    [l, r]
}

/// `seconds` of something, and silence up to `whole`.
fn then_silence(mut x: Vec<f32>, seconds: f64, whole: f64) -> Vec<f32> {
    x.truncate((seconds * SR) as usize);
    x.resize((whole * SR) as usize, 0.0);
    x
}

fn noise(level: f32, seconds: f64) -> Vec<f32> {
    let mut rng = Rng(7);
    (0..(seconds * SR) as usize).map(|_| level * rng.noise()).collect()
}

fn part(x: &[f32], from: f64, to: f64) -> &[f32] {
    &x[(from * SR) as usize..(to * SR) as usize]
}

/// How bright it is: the loudness of the steps between samples against that of the samples.
fn bright(x: &[f32]) -> f64 {
    let steps: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
    db(rms(&steps) / rms(x))
}

#[test]
fn a_held_echo_neither_grows_nor_fades_nor_darkens_in_two_minutes() {
    for key in ECHOES {
        let chops: Vec<f32> = chop(SR, 12_000).repeat(4);
        for (feedback, x) in [(0.2, chops), (0.95, noise(0.5, 1.0)), (0.5, noise(3.0, 1.0)), (0.7, sine(60.0, 0.5, SR, 48_000))] {
            let mut d = device(key, &[("time", 99.0), ("free", 380.0), ("feedback", feedback), ("wear", 0.6), ("mix", 1.0)]);
            let x = then_silence(x, 1.0, 122.0);
            let [l, _] = run(&mut d, &x, |t, d| d.hold(t >= 1.0));
            // Whole rounds, long after the last piece from before the hold has gone by.
            let round = if key == "three_heads" { 3.0 * 0.38 } else { 0.38 };
            let of = |from: f64| part(&l, from, from + 8.0 * round);
            let (first, last) = (of(4.0), of(110.0));
            assert!(db(rms(first)) > -45.0, "{key}: {:.1}", db(rms(first)));
            assert!((db(rms(last)) - db(rms(first))).abs() < 0.4, "{key}: {:.2} and {:.2} dB", db(rms(first)), db(rms(last)));
            assert!((bright(last) - bright(first)).abs() < 0.4, "{key}: {:.2} and {:.2}", bright(first), bright(last));
        }
    }
}

#[test]
fn nothing_new_gets_into_a_held_echo() {
    for key in ECHOES {
        let knobs = [("feedback", 0.6), ("mix", 1.0), ("wear", 0.3)];
        let play = |after: f32| {
            let mut x = then_silence(chop(SR, 48_000), 1.0, 6.0);
            let from = (1.5 * SR) as usize;
            x[from..].iter_mut().zip(noise(after, 5.0)).for_each(|(x, n)| *x += n);
            // The springs of the box hear the dry sound too, and the ducker listens as well.
            let mut d = device(key, &[&knobs[..], &[("spring", 0.0), ("duck", 0.0)]].concat());
            run(&mut d, &x, |t, d| d.hold(t >= 1.2))
        };
        assert!(play(0.0) == play(0.5), "{key}");
    }
}

#[test]
fn a_loop_closes_and_opens_without_a_click_and_ends_when_it_is_let_go() {
    for key in ECHOES {
        let mut d = device(key, &[("time", 99.0), ("free", 200.0), ("feedback", 0.5), ("wear", 0.0), ("mix", 1.0)]);
        // A tone that goes on: whatever is not smooth sticks out far above it.
        let x = then_silence(sine(220.0, 0.4, SR, 10 * 48_000), 6.0, 14.0);
        let [l, _] = run(&mut d, &x, |t, d| d.hold((2.0..5.0).contains(&t)));
        let bend = |x: &[f32]| x.windows(3).map(|w| (w[0] - 2.0 * w[1] + w[2]).abs()).fold(0.0, f32::max);
        let usual = bend(part(&l, 1.0, 2.0));
        for (from, to) in [(1.99, 3.5), (3.5, 5.0), (4.99, 5.9)] {
            assert!(bend(part(&l, from, to)) < 6.0 * usual, "{key} {from}: {} against {usual}", bend(part(&l, from, to)));
        }
        assert!(db(rms(part(&l, 13.0, 13.9))) < db(rms(part(&l, 5.0, 6.0))) - 50.0, "{key}");
    }
}

#[test]
fn an_echo_that_is_held_from_the_start_stays_empty() {
    for key in ECHOES {
        let mut d = device(key, &[("mix", 1.0), ("spring", 0.0)]);
        d.hold(true);
        let [l, r] = run(&mut d, &then_silence(noise(0.8, 2.0), 2.0, 4.0), |_, _| {});
        assert!(l.iter().chain(&r).all(|v| *v == 0.0), "{key}");
        assert!(d.idle(), "{key}");
    }
}

#[test]
fn a_wet_device_alone_lets_nothing_dry_through() {
    for key in WET {
        // The first thing that comes out after a click is the click itself, or it is a while of nothing.
        let first = |alone: bool| {
            let mut d = device(key, &[("mix", 0.4)]);
            d.alone(alone);
            let mut x = vec![0.0; 9600];
            x[4800] = 0.8;
            let [l, _] = run(&mut d, &x, |_, _| {});
            peak(&l[4796..4808])
        };
        assert!(first(false) > 0.75, "{key}: {}", first(false));
        assert!(first(true) < 0.004, "{key}: {}", first(true));

        let mut d = device(key, &[("mix", 0.3)]);
        let x = sine(110.0, 0.5, SR, 96_000);
        let [l, _] = run(&mut d, &x, |t, d| d.alone((1.0..1.5).contains(&t)));
        let step = l[9600..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(step < 0.04, "{key} clicks: {step}");
    }
}
