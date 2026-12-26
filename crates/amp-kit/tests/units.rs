//! What must hold for every unit.

mod common;
use common::*;

/// Runs a unit over two channels in blocks of 64.
fn run(u: &mut dyn Unit, l: &mut [f32], r: &mut [f32]) {
    l.chunks_mut(64).zip(r.chunks_mut(64)).for_each(|(l, r)| u.process(l, r));
}

#[test]
fn nothing_blows_up_with_random_jumps_loud_input_and_any_sample_rate() {
    for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for (name, mut u) in all(sr) {
            let mut rng = Rng(0x1234_5678_9abc);
            for block in 0..700 {
                let mut dice = Rng(rng.0 ^ 0x55);
                u.set(&mut || {
                    // Often the very ends.
                    let v = dice.unit();
                    if v < 0.2 { 0.0 } else if v > 0.8 { 1.0 } else { v }
                });
                let loud = if block % 7 == 0 { 10.0 } else { 1.0 };
                let mut l: Vec<f32> = (0..64).map(|_| loud * rng.noise()).collect();
                let mut r: Vec<f32> = (0..64).map(|i| if (block + i) % 90 < 45 { loud } else { -loud }).collect();
                u.process(&mut l, &mut r);
                let p = peak(&l).max(peak(&r));
                assert!(p.is_finite() && p < 300.0, "{name} at {sr}: {p} in block {block}");
            }
        }
    }
}

#[test]
fn broken_input_and_settings_do_not_stick() {
    for (name, mut u) in all(48_000.0) {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX] {
            u.set(&mut || bad);
            let (mut l, mut r) = (vec![bad; 64], vec![0.3; 64]);
            r[7] = bad;
            u.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|v| v.is_finite()), "{name}: {bad} came through");
        }
        // Sane again: some seconds on, a normal sound comes out as it does from a new one.
        let (_, mut new) = all(48_000.0).into_iter().find(|(n, _)| *n == name).unwrap();
        let mut levels = [0.0, 0.0];
        for (level, u) in levels.iter_mut().zip([&mut u, &mut new]) {
            u.set(&mut || 0.5);
            let mut quiet = vec![0.0; 48_000 * 5];
            run(u.as_mut(), &mut quiet.clone(), &mut quiet);
            // Long enough for two turns of the slow sweeps, which need not stand at the same place.
            let mut l = sine(110.0, 0.25, 48_000.0, 48_000 * 5);
            let mut r = l.clone();
            run(u.as_mut(), &mut l, &mut r);
            *level = db(rms(&l[24_000..]));
        }
        assert!((levels[0] - levels[1]).abs() < 0.5, "{name}: {levels:?}");
    }
}

#[test]
fn silence_stays_silent_and_tails_end() {
    for (name, mut u) in all(48_000.0) {
        assert!(u.idle(), "{name} starts idle");
        u.set(&mut || 0.7);
        let (mut l, mut r) = (vec![0.0; 12_800], vec![0.0; 12_800]);
        run(u.as_mut(), &mut l, &mut r);
        assert!(l.iter().chain(&r).all(|v| *v == 0.0), "{name} makes a sound of its own");
        let mut l = pluck(55.0, 0.5, 48_000.0, 4800);
        let mut r = l.clone();
        run(u.as_mut(), &mut l, &mut r);
        assert!(!u.idle(), "{name} is busy while it sounds");
        let mut blocks = 0;
        while !u.idle() {
            (l, r) = (vec![0.0; 64], vec![0.0; 64]);
            u.process(&mut l, &mut r);
            blocks += 1;
            assert!(blocks < 750 * 60, "{name} never ends");
        }
        assert!(peak(&l).max(peak(&r)) < 3e-5, "{name}: idle at {}", peak(&l));
    }
}

#[test]
fn how_blocks_are_cut_changes_nothing() {
    for i in 0..UNITS {
        let ((name, mut whole), (_, mut cut)) = (one(i, 48_000.0), one(i, 48_000.0));
        whole.set(&mut || 0.6);
        cut.set(&mut || 0.6);
        // Starts with a silence, for those who rest.
        let mut l = vec![0.0; 1000];
        l.extend(pluck(98.0, 0.5, 48_000.0, 24_000));
        let mut r = sine(97.0, 0.4, 48_000.0, l.len());
        r[..1000].fill(0.0);
        let (mut l2, mut r2) = (l.clone(), r.clone());
        run(whole.as_mut(), &mut l, &mut r);
        let (mut at, mut rng) = (0, Rng(99));
        while at < l2.len() {
            let n = (1 + (rng.unit() * 100.0) as usize).min(l2.len() - at);
            cut.process(&mut l2[at..at + n], &mut r2[at..at + n]);
            at += n;
        }
        let worst = l.iter().zip(&l2).chain(r.iter().zip(&r2)).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(worst < 2e-6, "{name}: {worst}");
    }
}

#[test]
fn a_reset_unit_plays_like_a_new_one() {
    for i in 0..UNITS {
        let ((name, mut used), (_, mut fresh)) = (one(i, 48_000.0), one(i, 48_000.0));
        used.set(&mut || 0.9);
        let mut l = pluck(110.0, 0.9, 48_000.0, 6400);
        let mut r = l.clone();
        run(used.as_mut(), &mut l, &mut r);
        used.reset();
        let play = |u: &mut dyn Unit| {
            u.set(&mut || 0.4);
            let mut l = pluck(82.4, 0.5, 48_000.0, 12_800);
            let mut r = l.clone();
            run(u, &mut l, &mut r);
            (l, r)
        };
        assert!(play(used.as_mut()) == play(fresh.as_mut()), "{name} remembers");
    }
}

#[test]
fn gliding_settings_do_not_click() {
    let sr = 96_000.0;
    // The measure itself: a step of a twentieth of this sine is a click, the sine is not.
    let mut plain = sine(80.0, 0.05, sr, 9600);
    assert!(click(&plain) < 1e-4);
    plain[5000..].iter_mut().for_each(|v| *v += 0.0025);
    assert!(click(&plain) > 0.0012, "{}", click(&plain));
    for (name, mut u) in all(sr) {
        let mut l = sine(80.0, 0.05, sr, 96_000);
        let mut r = l.clone();
        for (i, (l, r)) in l.chunks_mut(64).zip(r.chunks_mut(64)).enumerate() {
            // From 0.2 to 0.6 and back, five times a second, as an LFO would.
            let v = 0.4 + 0.2 * (i as f32 * 64.0 / 96_000.0 * 5.0 * std::f32::consts::TAU).sin();
            u.set(&mut || v);
            u.process(l, r);
        }
        let click = click(&l[200..]);
        assert!(click < 0.002, "{name}: {click}");
    }
}

/// Bands of a sound, in dB, at a sample rate.
fn bands(i: usize, sr: f64) -> (String, Vec<f64>) {
    let (name, mut u) = one(i, sr);
    u.set(&mut || 0.5);
    let mut l = pluck(110.0, 0.4, sr, (0.5 * sr) as usize);
    let mut r = l.clone();
    if name.starts_with("cab") {
        // The left one is the amp, the right one the cable: the amp is late, as a real one.
        l.rotate_right(amp_kit::Amp::LATENCY as usize);
    }
    run(u.as_mut(), &mut l, &mut r);
    let edges = [80.0, 250.0, 700.0, 2000.0, 5000.0];
    (name, edges.windows(2).map(|w| band(&l, w[0], w[1], sr)).collect())
}

#[test]
fn everything_sounds_the_same_at_any_sample_rate() {
    for i in 0..UNITS {
        let (name, usual) = bands(i, 48_000.0);
        // No two rolls of tape waver alike.
        let allowed = if name == "echo" { 1.5 } else { 1.0 };
        let most = usual.iter().copied().fold(-200.0, f64::max);
        for sr in [44_100.0, 96_000.0] {
            let (_, other) = bands(i, sr);
            for (a, b) in usual.iter().zip(&other) {
                // Bands with next to nothing in them do not count.
                assert!((a - b).abs() < allowed || *a < most - 60.0, "{name} at {sr}: {usual:.1?} and {other:.1?}");
            }
        }
    }
}
