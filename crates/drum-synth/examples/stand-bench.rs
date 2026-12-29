//! What the standing pieces cost, as part of one core: `cargo run --release -p drum-synth --example stand-bench`.

use drum_synth::stand::*;
use drum_synth::*;
use std::time::Instant;

const RATE: f64 = 48_000.0;

/// The best of some rounds of half a second.
fn best(mut round: impl FnMut()) -> f64 {
    (0..12).map(|_| { let t = Instant::now(); round(); t.elapsed().as_secs_f64() / 0.5 * 100.0 }).fold(f64::MAX, f64::min)
}

fn main() {
    let sounds = factory_sounds();
    let sound = |name: &str| sounds.iter().find(|s| s.0 == name).unwrap().1;
    let blocks = (0.5 * RATE) as usize / FRAMES;
    let hit = Hit { velocity: 1.0, vary: 0.5, seed: 1, tune: 0.0 };
    let wave: Vec<f32> = (0..blocks * FRAMES).map(|i| (i as f32 * 0.02).sin()).collect();
    for name in ["Seventies kick", "Seventies snare", "Open tom"] {
        let s = sound(name);
        let mut d = StandDrum::new(RATE, 1);
        let mut play = |struck: bool, newtons: f32| {
            best(|| {
                d.lay(&s);
                if struck {
                    d.strike(&s, &hit);
                }
                for b in 0..blocks {
                    let push = Push { top: std::array::from_fn(|i| newtons * wave[b * FRAMES + i]), wires: std::array::from_fn(|i| 1e-4 * newtons * wave[b * FRAMES + i]) };
                    d.control(newtons > 0.0);
                    let mut heard = Heard::SILENT;
                    d.run(FRAMES, &push, &mut heard);
                    std::hint::black_box(&heard);
                }
            })
        };
        let alone = play(true, 0.0);
        println!("{name}: struck {alone:.2} %, shaken {:.2} %", play(false, 0.3));
    }
    for name in ["Crash", "Ride"] {
        let s = sound(name);
        let mut c = StandCymbal::new(RATE);
        let cost = best(|| {
            c.strike(&s, &hit);
            for _ in 0..blocks {
                c.control();
                let mut heard = Heard::SILENT;
                c.run(FRAMES, &mut heard);
                std::hint::black_box(&heard);
            }
        });
        println!("{name}: {cost:.2} %");
    }
    let s = sound("Dry hat");
    for open in [0.0, 0.9] {
        let mut h = StandHat::new(RATE);
        h.foot(open, Pedal::EASY);
        let cost = best(|| {
            h.strike(&s, &hit);
            for _ in 0..blocks {
                h.control();
                let mut heard = Heard::SILENT;
                h.run(FRAMES, &mut heard);
                std::hint::black_box(&heard);
            }
        });
        println!("Hats open {open}: {cost:.2} %");
    }
}
