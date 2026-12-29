//! Hits in the key: found where they begin, each once, and all ducks alike.

mod common;
use common::*;
use duck_engine::params::*;
use duck_engine::Settings;

/// One band, so that a constant shows the gain.
fn one() -> Settings {
    Settings::default().with(SPLIT_ON, 0.0)
}

#[test]
fn every_duck_has_the_same_shape_whatever_the_level_and_the_length_of_the_kick() {
    for sr in [44_100.0, 48_000.0, 96_000.0] {
        let s = one().with(LOW.depth, 40.0).with(LOW.back, 60.0);
        let curve = |level: f64, hold: f64| {
            let mut key = vec![0.0; (0.8 * sr) as usize];
            put(&mut key, 5000, &kick(level, hold, sr));
            gain_curve(&s, key.len(), Some(&key), None, sr)
        };
        let first = curve(0.0, 0.3);
        assert_eq!(beginnings(&first).len(), 1);
        for level in [0.0, -10.0, -20.0] {
            for hold in [0.03, 0.12, 0.3] {
                let g = curve(level, hold);
                let off = g.iter().zip(&first).fold(0.0f64, |m, (a, b)| m.max((db(*a) - db(*b)).abs()));
                let late = beginnings(&g)[0].abs_diff(beginnings(&first)[0]);
                println!("{sr} Hz, {level} dB, {hold} s: {off:.4} dB apart, {late} frames");
                assert!(off < 0.1 && late == 0, "{level} dB, {hold} s: {off} dB, {late} frames");
            }
        }
    }
}

#[test]
fn the_gain_is_down_when_the_kick_begins() {
    for sr in [44_100.0, 48_000.0, 96_000.0] {
        for level in [0.0, -10.0, -20.0] {
            let mut key = vec![0.0; 20_000];
            put(&mut key, 5000, &kick(level, 0.1, sr));
            let g = gain_curve(&one(), key.len(), Some(&key), None, sr);
            let ms = |t: f64| db(g[(5000.0 + 0.001 * t * sr) as usize]);
            println!("{sr} Hz, {level} dB: {:.1} dB at the first sample, 2 ms before {:.1}, 4 ms before {:.1}", ms(0.0), ms(-2.0), ms(-4.0));
            assert!(ms(0.0) <= -40.0, "{level} dB: {:.1}", ms(0.0));
            assert_eq!(ms(-4.0), 0.0, "not much earlier than it has to");
        }
    }
}

#[test]
fn sixteen_kicks_at_200_are_sixteen_ducks_also_with_hats_between() {
    for hats in [None, Some(-12.0)] {
        // Held 260 ms of 300: the next one comes 20 ms after the tail has gone.
        for hold in [0.08, 0.26] {
            let beat = 14_400;
            let mut key = vec![0.0; 17 * beat];
            for i in 0..16 {
                put(&mut key, 4000 + i * beat, &kick(0.0, hold, SR));
                if let Some(level) = hats {
                    (0..4).for_each(|k| put(&mut key, 4000 + i * beat + k * beat / 4, &hat(level, (4 * i + k) as u64, SR)));
                }
            }
            let g = gain_curve(&duck_engine::presets::find("Fast Kick Pump").unwrap().settings().with(SPLIT_ON, 0.0), key.len(), Some(&key), None, SR);
            let starts = beginnings(&g);
            let apart: Vec<_> = starts.windows(2).map(|w| w[1] - w[0]).collect();
            println!("hats {hats:?}, hold {hold}: {} ducks, apart {:?}..{:?}", starts.len(), apart.iter().min(), apart.iter().max());
            assert_eq!(starts.len(), 16);
            assert!(apart.iter().all(|d| d.abs_diff(beat) <= 14), "{apart:?}");
        }
    }
}

#[test]
fn hats_alone_a_held_bass_and_a_swell_are_no_kicks() {
    let mut hats = vec![0.0; 96_000];
    (0..16).for_each(|i| put(&mut hats, 6000 * i, &hat(-6.0, i as u64, SR)));
    // Begins slowly, then stands: a bass note with its overtones.
    let held = |f: f64| sine(f, -9.0, 96_000, SR);
    let bass: Vec<f32> = held(45.0).iter().zip(held(90.0)).enumerate().map(|(i, (a, b))| (a + b) * (i as f32 / 48_000.0).min(1.0).powi(2)).collect();
    for (name, key) in [("hats", hats), ("bass", bass)] {
        let g = gain_curve(&one(), key.len(), Some(&key), None, SR);
        assert_eq!(beginnings(&g), [0usize; 0], "{name}");
    }
}

#[test]
fn the_tails_of_the_real_drums_do_not_duck_again() {
    for kit in drum_synth::kits() {
        for (name, sound) in kit.sounds.iter().filter(|(name, _)| *name == "Kick") {
            for velocity in [1.0, 0.6] {
                let hit = drum_synth::Hit { velocity, tune: 0.0, vary: 0.0, seed: 3 };
                let (hit, _) = drum_synth::render(sound, hit, SR, 1.0);
                let mut key = vec![0.0; 60_000];
                put(&mut key, 5000, &hit);
                let g = gain_curve(&one(), key.len(), Some(&key), None, SR);
                assert_eq!(beginnings(&g).len(), 1, "{} {name} {velocity}", kit.name);
            }
        }
    }
}

#[test]
fn the_threshold_says_what_counts_and_wait_makes_deaf() {
    let mut key = vec![0.0; 60_000];
    put(&mut key, 5000, &kick(-20.0, 0.05, SR));
    let count = |s: Settings| beginnings(&gain_curve(&s, key.len(), Some(&key), None, SR)).len();
    assert_eq!((count(one().with(THRESHOLD, -30.0)), count(one().with(THRESHOLD, -10.0))), (1, 0));

    let mut key = vec![0.0; 60_000];
    (0..4).for_each(|i| put(&mut key, 5000 + 6000 * i, &kick(0.0, 0.03, SR)));
    let ducks = |wait: f32| {
        let mut duck = duck_engine::Duck::new(SR);
        run_with(&mut duck, &one().with(WAIT, wait), &same(vec![0.0; 60_000]), Some(&key), None, SR, 512);
        duck.telemetry().ducks
    };
    assert_eq!((ducks(80.0), ducks(200.0)), (4, 2));
}

#[test]
fn a_soft_hit_ducks_less_only_when_told_to() {
    let bottom = |level: f64, by: f32| {
        let mut key = vec![0.0; 20_000];
        put(&mut key, 5000, &kick(level, 0.05, SR));
        let g = gain_curve(&one().with(LOW.depth, 20.0).with(BY_LEVEL, by), key.len(), Some(&key), None, SR);
        db(g.iter().copied().fold(1.0, f64::min))
    };
    assert!((bottom(0.0, 0.0) + 20.0).abs() < 0.01 && (bottom(-20.0, 0.0) + 20.0).abs() < 0.01);
    let (loud, soft) = (bottom(0.0, 1.0), bottom(-20.0, 1.0));
    assert!(loud < -19.0 && soft > -12.0 && soft < -3.0, "{loud:.1} {soft:.1}");
}
