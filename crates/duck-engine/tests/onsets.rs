//! Hits in the key: found where they begin, each once, and all ducks alike.

mod common;
use common::*;
use duck_engine::params::*;
use duck_engine::Settings;
use std::f64::consts::TAU;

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

/// Three tones, how soft they are, and how often they ducked when only the low band was listened to.
const CHORDS: [([f64; 3], [(f64, u64); 2]); 6] = [
    ([41.2, 61.9, 82.7], [(1.0, 23), (2.0, 18)]),
    ([55.0, 65.6, 82.0], [(1.0, 19), (2.0, 8)]),
    ([43.65, 87.6, 131.4], [(1.0, 7), (2.0, 14)]),
    ([65.4, 98.0, 131.1], [(1.0, 4), (2.0, 8)]),
    ([73.4, 87.3, 110.0], [(1.0, 10), (2.0, 9)]),
    ([98.0, 123.5, 147.0], [(1.0, 1), (2.0, 1)]),
];

/// Twelve kicks of the drum machine, each sounding until the next begins.
fn roll(name: &str, bpm: f64, beats: f64) -> (Vec<f32>, Vec<usize>) {
    use stomp_engine::render::RenderNote;
    let presets = stomp_engine::presets::factory();
    let patch = &presets.iter().find(|p| p.patch.name == name).unwrap().patch;
    let at = |i: usize| 0.5 + i as f64 * beats;
    let note = |i| RenderNote { beat: at(i), beats: 0.95 * beats, key: 33, velocity: 1.0 };
    let notes: Vec<_> = (0..12).map(note).collect();
    let [left, _] = stomp_engine::render::render(patch, SR, &notes, bpm, at(12) * 60.0 / bpm + 0.6);
    (left, (0..12).map(|i| (at(i) * 60.0 / bpm * SR).round() as usize).collect())
}

fn ducks(key: &[f32], s: &Settings) -> u64 {
    let mut duck = duck_engine::Duck::new(SR);
    run_with(&mut duck, s, &same(vec![0.0; key.len()]), Some(key), None, SR, 512);
    u64::from(duck.telemetry().ducks)
}

#[test]
fn every_kick_of_a_roll_is_a_duck_though_the_tail_before_it_still_sounds() {
    for bpm in [140.0, 155.0, 170.0, 185.0, 200.0] {
        for (name, beats) in [("1/8", 0.5), ("1/16", 0.25), ("1/32", 0.125)] {
            let (key, at) = roll("Clean Club Kick", bpm, beats);
            let found = ducks(&key, &Settings::default());
            println!("{name} at {bpm}: {found} ducks");
            // Shorter than Wait: every second one.
            let apart = (at[1] - at[0]) as f64 / SR * 1000.0;
            assert_eq!(found, if apart > 40.0 { 12 } else { 6 }, "{name} at {bpm}, {apart:.1} ms apart");
        }
    }
}

#[test]
fn hats_over_the_tail_of_a_kick_are_no_kicks() {
    let mut key = vec![0.0; 72_000];
    // A long clean tail, and hats all over it.
    put(&mut key, 4000, &kick(0.0, 1.0, SR));
    (0..9).for_each(|i| put(&mut key, 4000 + 5000 * i, &hat(-9.0, i as u64, SR)));
    assert_eq!(ducks(&key, &Settings::default()), 1);
}

#[test]
fn a_held_low_chord_ducks_no_more_often_for_the_ear_that_hears_clicks() {
    // Overtones up to 4 kHz, each a so many times weaker one than the one before.
    for (keys, soft, before) in CHORDS.iter().flat_map(|(keys, each)| each.map(|(soft, n)| (keys, soft, n))) {
        let wave = |f: f64, t: f64| -> f64 {
            let tones = (1..).map(f64::from).take_while(|n| f * n < 4000.0);
            tones.map(|n| (TAU * f * n * t).sin() / n.powf(soft)).sum()
        };
        let chord = |t: f64| 0.2 * (t / 0.3).min(1.0) * keys.iter().map(|f| wave(*f, t)).sum::<f64>();
        let key: Vec<f32> = (0..144_000).map(|i| chord(f64::from(i) / SR) as f32).collect();
        let found = ducks(&key, &Settings::default());
        println!("{keys:?} {soft}: {found}, before {before}");
        assert!(found <= before, "{keys:?} {soft}: {found}, before {before}");
    }
}

#[test]
fn no_drum_of_any_kit_ducks_twice() {
    for kit in drum_synth::kits() {
        for (name, sound) in &kit.sounds {
            let hit = drum_synth::Hit { velocity: 1.0, tune: 0.0, vary: 0.0, seed: 3 };
            let (hit, _) = drum_synth::render(sound, hit, SR, 1.0);
            let mut key = vec![0.0; 48_000];
            put(&mut key, 3000, &hit[..hit.len().min(45_000)]);
            assert!(ducks(&key, &Settings::default()) <= 1, "{} {name}", kit.name);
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
