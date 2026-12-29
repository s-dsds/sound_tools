//! What the effect costs: percent of one core at 48 kHz, for each preset.
//!
//! `cargo run --release -p finish-engine --example finish-bench`

use finish_engine::{presets, Finish};
use std::time::Instant;

fn main() {
    let mut seed = 1u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1 << 23) as f32 * 0.4 - 0.4
    };
    let x: Vec<f32> = (0..480_000).map(|_| noise()).collect();
    for p in presets() {
        let mut finish = Finish::new(48_000.0);
        finish.set(&p.settings());
        let (mut l, mut r) = (x.clone(), x.clone());
        let begun = Instant::now();
        l.chunks_mut(256).zip(r.chunks_mut(256)).for_each(|(l, r)| finish.process(l, r));
        println!("{:20} {:5.2} %", p.name, begun.elapsed().as_secs_f64() * 10.0);
    }
}
