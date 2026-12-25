//! What a second of sound costs, in percent of one core at 48 kHz. The target of the design
//! (docs/design/growl.md): "heavy mono" under 6 %, silence about nothing.

use bass_engine::render::engine;
use bass_engine::{factory_patches, Patch, Source};
use std::hint::black_box;
use std::time::Instant;

const SR: f64 = 48_000.0;
const BLOCK: usize = 256;

/// Three oscillators with seven copies each, warped, two filters, six effects, some modulation.
fn heavy() -> Patch {
    let mut p = Patch::named("Heavy mono", "")
        .on(&["osc2", "osc3", "filter1", "filter2", "dist1", "squash", "hyper", "eq", "delay", "reverb"])
        .pick("filter2_kind", "Band 12")
        .route(Source::Wobble, "filter1_cutoff", 0.5)
        .route(Source::Lfo1, "osc1_pos", 0.5)
        .route(Source::Env2, "osc2_warp", 0.5);
    for i in 1..=3 {
        p.set(&format!("osc{i}_unison"), 7.0);
        p.set(&format!("osc{i}_warp_mode"), 1.0 + i as f32);
        p.set(&format!("osc{i}_warp"), 0.4);
    }
    p
}

fn cost(patch: &Patch, keys: &[u8], seconds: f64) -> f64 {
    let mut e = engine(patch, SR);
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    for &k in keys {
        e.note_on(k, 0.9);
    }
    // Past the attack and into warm caches.
    for _ in 0..50 {
        e.process(&mut l, &mut r);
    }
    // The best of many short stretches: other work on the machine only ever makes it slower.
    let blocks = (0.1 * SR) as usize / BLOCK;
    let mut best = f64::MAX;
    for _ in 0..(seconds * 10.0) as usize {
        let start = Instant::now();
        for _ in 0..blocks {
            e.process(black_box(&mut l), black_box(&mut r));
        }
        best = best.min(start.elapsed().as_secs_f64());
    }
    best / (blocks * BLOCK) as f64 * SR * 100.0
}

fn main() {
    let heavy = heavy();
    // `bass-bench heavy` for a profiler.
    if std::env::args().nth(1).as_deref() == Some("heavy") {
        println!("{:.2} %", cost(&heavy, &[29], 60.0));
        return;
    }
    println!("{:24} {:6.2} %", "Silence", cost(&heavy, &[], 20.0));
    println!("{:24} {:6.2} %", heavy.name, cost(&heavy, &[29], 10.0));
    let chord = heavy.clone().with("voice_mode", 2.0);
    println!("{:24} {:6.2} %", "Heavy, eight voices", cost(&chord, &[29, 32, 36, 41, 44, 48, 53, 56], 5.0));
    for fx in ["filter1", "filter2", "dist1", "squash", "hyper", "phaser", "fxfilter", "shifter", "eq", "delay", "reverb"] {
        println!("  init with {:12} {:6.2} %", fx, cost(&Patch::init().on(&[fx]), &[29], 5.0));
    }
    for p in factory_patches() {
        println!("{:24} {:6.2} %", p.name, cost(p, &[29], 10.0));
    }
}
