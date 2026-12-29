//! The strings: where their partials are, how they fall, what the touch does to them.

mod common;
use common::*;
use piano_engine::keybed;
use piano_engine::render::engine;
use piano_engine::{factory_patches, Patch};

/// Where partial `n` of a key has to be.
fn partial(key: u8, size: f32, n: f64) -> f64 {
    let (key, size) = (f64::from(key), f64::from(size));
    let b = keybed::stiffness(key, size);
    n * keybed::hz(key, size) / (1.0 + b).sqrt() * (1.0 + b * n * n).sqrt()
}

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

#[test]
fn the_partials_are_stretched_as_stiff_strings_are_and_the_key_is_tuned_to_them() {
    let mut worst = 0.0f64;
    for size in [0.0, 1.0] {
        for (key, partials) in [(28u8, &[2.0, 6.0, 15.0, 30.0][..]), (45, &[1.0, 5.0, 12.0, 20.0]), (60, &[1.0, 2.0, 7.0, 12.0]), (76, &[1.0, 2.0, 5.0]), (90, &[1.0, 2.0])] {
            let x = hold(&bare(size), SR, key, 0.9, 0.7);
            for &n in partials {
                let want = partial(key, size, n);
                let off = cents(frequency(part(&x, 0.05, if key < 84 { 0.65 } else { 0.25 }), want, SR), want);
                worst = worst.max(off.abs());
                assert!(off.abs() < 1.0, "key {key}, partial {n}: {off:.2} cents from {want:.1} Hz");
            }
        }
    }
    println!("furthest off: {worst:.2} cents; partial 12 of middle C is {:.0} cents over a harmonic one", cents(partial(60, 0.0, 12.0), 12.0 * partial(60, 0.0, 1.0)));
    assert!(cents(partial(60, 0.0, 12.0), 12.0 * partial(60, 0.0, 1.0)) > 40.0);
}

#[test]
fn a_note_falls_fast_at_first_and_slowly_later() {
    for name in ["Upright Dry", "Studio Grand"] {
        for key in [48u8, 60, 67, 72] {
            let x = hold(&sound(name), SR, key, 0.7, 7.0);
            let f = partial(key, sound(name).values[0], 1.0);
            let at = |t: f64| db(tone(part(&x, t, t + 0.25), f, SR));
            let (first, later) = ((at(0.1) - at(0.9)) / 0.8, (at(4.0) - at(6.5)) / 2.5);
            println!("{name} {key}: partial 1 falls {first:.1} dB/s at first, {later:.1} later; as a whole {:.1} at .2 s, {:.1} at 2 s, {:.1} at 5 s",
                level(&x, 0.1, 0.3), level(&x, 1.9, 2.1), level(&x, 4.9, 5.1));
            let (first, later) = ((level(&x, 0.05, 0.25) - level(&x, 0.85, 1.05)) / 0.8, (level(&x, 4.0, 4.5) - level(&x, 6.0, 6.5)) / 2.0);
            assert!(first > 2.0 * later && later > 0.3, "{name} {key}: {first:.1} and {later:.1} dB/s");
        }
    }
}

#[test]
fn a_harder_blow_is_louder_and_brighter_and_only_the_felt_does_it() {
    for patch in factory_patches() {
        for key in [40u8, 60, 76] {
            let all: Vec<(f64, f64)> = [0.1f32, 0.2, 0.4, 0.6, 0.8, 1.0]
                .iter()
                .map(|v| {
                    let x = hold(&patch, SR, key, *v, 0.35);
                    (Spectrum::of(part(&x, 0.0, 0.1), SR).middle(), level(&x, 0.0, 0.3))
                })
                .collect();
            let opens = all[5].0 / all[1].0;
            println!("{} {key}: {} Hz; x{opens:.2}, {:.1} dB", patch.name, all.iter().map(|a| format!("{:.0}", a.0)).collect::<Vec<_>>().join(" "), all[5].1 - all[0].1);
            assert!(all.windows(2).all(|w| w[1].0 > w[0].0 * 0.98 && w[1].1 > w[0].1 + 1.0), "{} {key}: {all:.0?}", patch.name);
            // A hammer that is hard from the start has less to gain.
            let least = if key == 60 && patch.name == "Upright Dry" { 1.6 } else { 1.05 };
            assert!(opens > least, "{} {key}: x{opens:.2}", patch.name);
        }
    }
    // The same blow twice as loud by volume has the same spectrum: there is no filter that listens to the touch.
    let one = hold(&bare(0.0), SR, 60, 0.3, 0.3);
    let two = hold(&bare(0.0).with("volume", 6.0), SR, 60, 0.3, 0.3);
    assert!(one.iter().zip(&two).all(|(a, b)| (b - a * 10f32.powf(0.3)).abs() < 1e-6));
}

#[test]
fn soft_to_loud_is_about_36_db_and_none_without_dynamics() {
    let at = |patch: &Patch, v: f32| level(&hold(patch, SR, 60, v, 0.35), 0.0, 0.3);
    let upright = sound("Upright Dry");
    let range = at(&upright, 1.0) - at(&upright, 0.1);
    println!("from .1 to 1: {range:.1} dB");
    assert!((31.0..41.0).contains(&range), "{range:.1}");
    let flat = upright.with("dynamics", 0.0);
    assert!((at(&flat, 1.0) - at(&flat, 0.1)).abs() < 0.1);
}

#[test]
fn nothing_but_partials_and_a_little_wood_is_left_after_a_moment() {
    for (key, name) in [(48u8, "Upright Dry"), (60, "Upright Dry"), (60, "Studio Grand"), (76, "Bright Evening Grand")] {
        let patch = sound(name);
        let x = hold(&patch, SR, key, 0.8, 1.2);
        let s = Spectrum::of(part(&x, 0.25, 1.2), SR);
        let first = s.at(partial(key, patch.values[0], 1.0));
        let mut worst = (0.0, -200.0);
        for (i, v) in s.levels.iter().enumerate() {
            let hz = i as f64 * s.step;
            let n = (1..=80).map(|n| (hz - partial(key, patch.values[0], f64::from(n))).abs()).fold(f64::MAX, f64::min);
            if n > 14.0 && hz > 20.0 && db(*v) - first > worst.1 {
                worst = (hz, db(*v) - first);
            }
        }
        println!("{name} {key}: strongest stranger {:.1} dB at {:.0} Hz", worst.1, worst.0);
        assert!(worst.1 < -60.0, "{name} {key}: {:.1} dB at {:.0} Hz", worst.1, worst.0);
    }
}

#[test]
fn nothing_folds_back_in_the_top_octave() {
    for rate in [44_100.0, 48_000.0] {
        for key in [96u8, 101, 108] {
            let patch = bare(0.0);
            let x = hold(&patch, rate, key, 1.0, 0.6);
            let s = Spectrum::of(&x[(0.02 * rate) as usize..], rate);
            let mut worst = (0.0, -200.0);
            for (i, v) in s.levels.iter().enumerate() {
                let hz = i as f64 * s.step;
                let n = (1..=8).map(|n| (hz - partial(key, 0.0, f64::from(n))).abs()).fold(f64::MAX, f64::min);
                if n > 400.0 && db(*v) > worst.1 {
                    worst = (hz, db(*v));
                }
            }
            let loudest = s.most(1000.0, 6000.0);
            println!("{rate} {key}: strongest stranger {:.1} dB at {:.0} Hz", worst.1 - loudest, worst.0);
            assert!(worst.1 - loudest < -70.0, "{rate} {key}: {:.1} dB at {:.0} Hz", worst.1 - loudest, worst.0);
        }
    }
}

#[test]
fn it_is_the_same_piano_at_every_sample_rate() {
    let patch = sound("Upright Dry");
    let mut furthest = 0.0f64;
    for key in [36u8, 60, 84] {
        let of = |rate: f64| {
            let x = hold(&patch, rate, key, 0.8, 0.5);
            (1..=8).map(|n| db(tone(&x[(0.05 * rate) as usize..(0.45 * rate) as usize], partial(key, 0.0, f64::from(n)), rate))).collect::<Vec<_>>()
        };
        let at48 = of(SR);
        let top = at48.iter().copied().fold(f64::MIN, f64::max);
        for rate in [44_100.0, 96_000.0, 192_000.0] {
            for (n, (a, b)) in at48.iter().zip(of(rate)).enumerate() {
                if *a > top - 25.0 {
                    furthest = furthest.max((a - b).abs());
                    assert!((a - b).abs() < 2.5, "key {key}, partial {} at {rate}: {a:.1} and {b:.1} dB", n + 1);
                }
            }
        }
    }
    println!("furthest apart: {furthest:.2} dB");
}

#[test]
fn a_bar_piano_beats_and_a_tuned_one_does_not() {
    // How far the level of partial 3 comes up again on its way down.
    let waves = |cents: f32| {
        let x = hold(&bare(0.0).with("detune", cents), SR, 64, 0.8, 3.0);
        let f = partial(64, 0.0, 3.0);
        let at: Vec<f64> = (0..10).map(|i| db(tone(part(&x, 0.1 + 0.1 * f64::from(i), 0.2 + 0.1 * f64::from(i)), f, SR))).collect();
        at.windows(2).map(|w| (w[1] - w[0]).max(0.0)).sum::<f64>()
    };
    let (tuned, bar) = (waves(0.3), waves(4.0));
    println!("partial 3 comes up again by {tuned:.1} dB tuned, {bar:.1} dB in a bar");
    assert!(tuned < 3.0 && bar > 10.0);
}

#[test]
fn neighbouring_keys_are_about_as_loud() {
    for patch in [sound("Upright Dry"), sound("Studio Grand")] {
        let all: Vec<f64> = (28..=100u8).map(|key| level(&hold(&patch, SR, key, 0.7, 0.3), 0.0, 0.3)).collect();
        println!("{}: {all:.1?}", patch.name);
        assert!(all.windows(2).all(|w| (w[1] - w[0]).abs() < 5.0), "{all:.1?}");
        let (low, high) = all.iter().fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        assert!(high - low < 12.0, "{all:.1?}");
    }
}

#[test]
fn no_key_leaves_full_scale_however_hard_it_is_struck() {
    for patch in factory_patches() {
        let (mut most, mut at) = (0.0, 0);
        for key in (21..=108u8).step_by(3) {
            let mut e = engine(&patch, SR);
            e.note_on(note(key), 1.0);
            let [l, r] = run(&mut e, 14_400);
            let top = peak(&l).max(peak(&r));
            (most, at) = if top > most { (top, key) } else { (most, at) };
        }
        let mut e = engine(&patch, SR);
        [48, 55, 60, 64, 67, 72].iter().for_each(|key| e.note_on(note(*key), 0.8));
        let [l, r] = run(&mut e, 48_000);
        println!("{}: one key {:.1} dB at most (key {at}), six at .8 {:.1} dB", patch.name, db(f64::from(most)), db(f64::from(peak(&l).max(peak(&r)))));
        assert!(most < 0.95, "{}: {most} at key {at}", patch.name);
    }
}
