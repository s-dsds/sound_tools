//! What must hold for every unit.

mod common;
use common::*;

#[test]
fn nothing_blows_up_with_random_jumps_loud_input_and_any_sample_rate() {
    for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for (name, mut u) in Unit::all(sr) {
            let mut rng = Rng(0x1234_5678_9abc);
            for block in 0..1500 {
                u.set(|| {
                    // Often the very ends.
                    let v = rng.unit();
                    if v < 0.2 { 0.0 } else if v > 0.8 { 1.0 } else { v }
                });
                let loud = if block % 7 == 0 { 10.0 } else { 1.0 };
                let mut l: Vec<f32> = (0..64).map(|_| rng.range(-loud, loud)).collect();
                let mut r: Vec<f32> = (0..64).map(|i| if (block + i) % 90 < 45 { loud } else { -loud }).collect();
                u.process(&mut l, &mut r);
                let p = peak(&l).max(peak(&r));
                assert!(p.is_finite() && p < 3000.0, "{name} at {sr}: {p} in block {block}");
            }
        }
    }
}

#[test]
fn broken_input_and_settings_do_not_stick() {
    for (name, mut u) in Unit::all(48_000.0) {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX] {
            u.set(|| bad);
            let (mut l, mut r) = (vec![bad; 64], vec![0.3; 64]);
            r[7] = bad;
            u.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|v| v.is_finite()), "{name}: {bad} came through");
        }
        // Sane again: four seconds on, a normal sound comes out at a normal level.
        for i in 0..3000 {
            u.set(|| 0.5);
            let on = i > 2500;
            let mut l = sine(110.0, if on { 0.25 } else { 0.0 }, 48_000.0, 64);
            let mut r = l.clone();
            u.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|v| v.is_finite()), "{name}");
            if i == 2900 {
                assert!(peak(&l) < 4.0, "{name}: {}", peak(&l));
            }
        }
    }
}

#[test]
fn silence_stays_silent_and_tails_end() {
    for (name, mut u) in Unit::all(48_000.0) {
        assert!(u.idle(), "{name} starts idle");
        u.set(|| 0.7);
        let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
        for _ in 0..200 {
            u.process(&mut l, &mut r);
        }
        assert!(l.iter().chain(&r).all(|v| *v == 0.0), "{name} makes a sound of its own");
        let mut tone = saw(55.0, 0.5, 48_000.0, 4800);
        let mut other = tone.clone();
        for (l, r) in tone.chunks_mut(64).zip(other.chunks_mut(64)) {
            u.process(l, r);
        }
        assert!(!u.idle(), "{name} is busy while it sounds");
        let mut blocks = 0;
        while !u.idle() {
            (l, r) = ([0.0; 64], [0.0; 64]);
            u.process(&mut l, &mut r);
            blocks += 1;
            assert!(blocks < 750 * 60, "{name} never ends");
        }
        assert!(peak(&l).max(peak(&r)) < 2e-5, "{name}: idle at {}", peak(&l));
    }
}

#[test]
fn full_resonance_lets_go_of_silence() {
    for (name, mut u) in Unit::all(96_000.0).into_iter().take(16) {
        u.set(|| 1.0);
        if let Unit::Filter(f, kind) = &mut u {
            f.set(&bass_fx::FilterSettings { kind: *kind, cutoff: 300.0, reso: 1.0, drive: 1.0, morph: 1.0, ..Default::default() });
        }
        let mut l = saw(55.0, 0.5, 96_000.0, 9600);
        let mut r = l.clone();
        for (l, r) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
            u.process(l, r);
        }
        let mut blocks = 0;
        while !u.idle() {
            u.process(&mut [0.0; 64], &mut [0.0; 64]);
            blocks += 1;
            assert!(blocks < 1500 * 15, "{name} sings on");
        }
    }
}

#[test]
fn how_blocks_are_cut_changes_nothing() {
    for (name, mut whole) in Unit::all(48_000.0) {
        let mut cut = Unit::all(48_000.0).into_iter().find(|(n, _)| *n == name).unwrap().1;
        whole.set(|| 0.6);
        cut.set(|| 0.6);
        let (mut l, mut r) = (saw(43.65, 0.5, 48_000.0, 19_200), sine(97.0, 0.4, 48_000.0, 19_200));
        let (mut l2, mut r2) = (l.clone(), r.clone());
        for (l, r) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
            whole.process(l, r);
        }
        let (mut at, mut rng) = (0, Rng(99));
        while at < l2.len() {
            let n = (1 + (rng.unit() * 100.0) as usize).min(l2.len() - at);
            cut.process(&mut l2[at..at + n], &mut r2[at..at + n]);
            at += n;
        }
        let worst = l.iter().zip(&l2).chain(r.iter().zip(&r2)).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(worst < 1e-6, "{name}: {worst}");
    }
}

#[test]
fn a_reset_unit_plays_like_a_new_one() {
    for (name, mut used) in Unit::all(48_000.0) {
        let mut fresh = Unit::all(48_000.0).into_iter().find(|(n, _)| *n == name).unwrap().1;
        used.set(|| 0.9);
        let mut noise = saw(110.0, 0.9, 48_000.0, 6400);
        let mut copy = noise.clone();
        used.process(&mut noise, &mut copy);
        used.reset();
        let run = |u: &mut Unit| {
            u.set(|| 0.4);
            let mut l = saw(43.65, 0.5, 48_000.0, 6400);
            let mut r = l.clone();
            for (l, r) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
                u.process(l, r);
            }
            (l, r)
        };
        assert!(run(&mut used) == run(&mut fresh), "{name} remembers");
    }
}

/// Energy in the top octave tells clicks from gliding.
fn top(x: &[f32]) -> f32 {
    // Sixth difference: next to nothing for a low sine, everything for a step.
    let mut d = x.to_vec();
    for _ in 0..6 {
        d = d.windows(2).map(|w| w[1] - w[0]).collect();
    }
    peak(&d[200..]) / 20.0
}

#[test]
fn gliding_settings_do_not_click() {
    let sr = 96_000.0;
    // The measure itself: a step of a twentieth of this sine is a click, the sine is not.
    let mut plain = sine(80.0, 0.05, sr, 9600);
    assert!(top(&plain) < 1e-4);
    plain[5000..].iter_mut().for_each(|v| *v += 0.0025);
    assert!(top(&plain) > 0.0012, "{}", top(&plain));
    for (name, mut u) in Unit::all(sr) {
        if name.contains("Bitcrush") || name.contains("Downsample") {
            continue; // Steps are what they are for.
        }
        let mut l = sine(80.0, 0.05, sr, 96_000);
        let mut r = l.clone();
        for (i, (l, r)) in l.chunks_mut(64).zip(r.chunks_mut(64)).enumerate() {
            // From 0.2 to 0.6 and back, five times a second, as an LFO would.
            let v = 0.4 + 0.2 * (i as f32 * 64.0 / 96_000.0 * 5.0 * std::f32::consts::TAU).sin();
            u.set(|| v);
            u.process(l, r);
        }
        let click = top(&l);
        assert!(click < 0.002, "{name}: {click}");
    }
}

#[test]
fn another_kind_fades_in_without_a_click() {
    use bass_fx::*;
    let sr = 96_000.0;
    let tone = sine(80.0, 0.3, sr, 9600);
    let half = |i: usize| i >= 75;
    let blocks = |l: &mut [f32], f: &mut dyn FnMut(usize, &mut [f32], &mut [f32])| {
        for (i, l) in l.chunks_mut(64).enumerate() {
            f(i, l, &mut [0.0; 64][..l.len()]);
        }
    };
    // Going straight from one to the other jumps by up to a tenth; faded, nothing is that sudden.
    for &a in FilterKind::ALL {
        for &b in FilterKind::ALL {
            let mut u = Filter::new(sr);
            let mut l = tone.clone();
            blocks(&mut l, &mut |i, l, r| {
                u.set(&FilterSettings { kind: if half(i) { b } else { a }, cutoff: 400.0, reso: 0.3, ..Default::default() });
                u.process(l, r);
            });
            let step = l[4000..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(step < 0.02, "{a:?} to {b:?}: {step}");
        }
    }
    for &a in PhaserKind::ALL {
        for &b in PhaserKind::ALL {
            let mut u = Phaser::new(sr);
            let mut l = tone.clone();
            blocks(&mut l, &mut |i, l, r| {
                u.set(&PhaserSettings { kind: if half(i) { b } else { a }, ..Default::default() });
                u.process(l, r);
            });
            let step = l[4000..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(step < 0.02, "{a:?} to {b:?}: {step}");
        }
    }
}
