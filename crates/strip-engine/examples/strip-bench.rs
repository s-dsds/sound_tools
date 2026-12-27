//! What the strip costs: percent of one core at 48 kHz, for a few settings.
//!
//! `cargo run --release -p strip-engine --example strip-bench`

use std::time::Instant;
use strip_engine::{presets, Strip};

fn main() {
    let mut seed = 1u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1 << 23) as f32 * 0.4 - 0.4
    };
    let x: Vec<f32> = (0..480_000).map(|_| noise()).collect();
    for p in presets().iter().filter(|p| ["As It Is", "Glue", "Bass Mono Low End", "Bass Tube", "Loud Master", "Nothing but the Limiter"].contains(&p.name)) {
        let mut strip = Strip::new(48_000.0);
        strip.set(&p.settings());
        let (mut l, mut r) = (x.clone(), x.clone());
        let begun = Instant::now();
        l.chunks_mut(256).zip(r.chunks_mut(256)).for_each(|(l, r)| strip.process(l, r, None));
        println!("{:28} {:5.2} %", p.name, begun.elapsed().as_secs_f64() * 10.0);
    }
}
