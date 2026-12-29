//! How far down the gain is when a hit begins, for every kick and snare of the kits, and what a listening band
//! picks out of a whole kit. Prints a table; plays nothing.

use drum_synth::Hit;
use duck_engine::params::*;
use duck_engine::{Duck, Settings, Song};

const SR: f64 = 48_000.0;

/// Gain of the low band over time, and the frames at which ducks began.
fn gains(s: &Settings, key: &[f32]) -> (Vec<f32>, Vec<usize>) {
    let mut duck = Duck::new(SR);
    duck.set(s);
    let (mut out, mut starts, mut count) = (Vec::new(), Vec::new(), 0);
    for (i, k) in key.iter().enumerate() {
        let (mut l, mut r) = ([0.0], [0.0]);
        duck.process(&mut l, &mut r, Some([&[*k], &[*k]]), &Song::default());
        let t = duck.telemetry();
        if t.ducks != count {
            (count, _) = (t.ducks, starts.push(i));
        }
        out.push(t.gains[0]);
    }
    (out, starts)
}

fn main() {
    let late = Duck::new(SR).latency();
    for kit in drum_synth::kits() {
        for (name, sound) in &kit.sounds {
            let low = name.contains("ick");
            if !low && !name.contains("nare") {
                continue;
            }
            for velocity in [1.0, 0.4] {
                let (hit, _) = drum_synth::render(sound, Hit { velocity, tune: 0.0, vary: 0.0, seed: 1 }, SR, 0.5);
                let peak = hit.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                let first = hit.iter().position(|v| v.abs() > 0.01 * peak).unwrap_or(0);
                let mut key = vec![0.0; 9600];
                key.extend_from_slice(&hit);
                let mut s = Settings::default();
                if !low {
                    s = s.with(LISTEN_LOW, 150.0).with(LISTEN_HIGH, 400.0);
                }
                let (g, starts) = gains(&s, &key);
                let at = |ms: f64| strip_engine::db(f64::from(g[(9600 + first + late) + (ms * 48.0) as usize]));
                println!(
                    "{:18} {name:18} v{velocity} peak {:6.1} dB  ducks {}  at the first sample {:7.1} dB, after 1 ms {:7.1}, 2 ms {:7.1}",
                    kit.name, strip_engine::db(f64::from(peak)), starts.len(), at(0.0), at(1.0), at(2.0),
                );
            }
        }
    }
    // A whole kit as the key: what else sets off a duck that is meant for the kick.
    for (high, threshold) in [(200.0, -36.0), (100.0, -36.0), (100.0, -24.0), (80.0, -18.0)] {
        for kit in drum_synth::kits() {
            let heard = kit.sounds.iter().filter(|(_, sound)| {
                let (hit, _) = drum_synth::render(sound, Hit { velocity: 1.0, tune: 0.0, vary: 0.0, seed: 1 }, SR, 0.5);
                let s = Settings::default().with(LISTEN_HIGH, high).with(THRESHOLD, threshold);
                !gains(&s, &hit).1.is_empty()
            });
            let names: Vec<_> = heard.map(|(name, _)| *name).collect();
            println!("up to {high} Hz, {threshold} dB, {}: {}", kit.name, names.join(", "));
        }
    }
}
