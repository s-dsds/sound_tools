//! How much of a core at 3 GHz each factory sound takes with all sixteen voices sounding. The
//! clock is measured along the way, and only the quickest blocks count: a hot laptop runs at a
//! fraction of its clock, and a busy one does something else in between.
//!
//!     glass-bench [part of a name]

use glass_engine::render::engine;
use glass_engine::{presets, Note};
use std::time::Instant;

/// The time `work` takes when nothing gets in its way: the quickest tenth of `times` runs, in seconds.
fn quickest(times: usize, mut work: impl FnMut()) -> f64 {
    let mut took: Vec<f64> = (0..times)
        .map(|_| {
            let start = Instant::now();
            work();
            start.elapsed().as_secs_f64()
        })
        .collect();
    took.sort_by(f64::total_cmp);
    took[times / 10]
}

/// Cycles of this core in a second.
fn clock() -> f64 {
    const ROUNDS: u64 = 100_000;
    let seconds = quickest(50, || {
        let mut x = std::hint::black_box(3u64);
        for i in 0..ROUNDS {
            // Every product waits for the one before it, three cycles each, and one to mix in the count:
            // with a sum there the compiler would work out several rounds at once.
            x = (x ^ i).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
        std::hint::black_box(x);
    });
    4.0 * ROUNDS as f64 / seconds
}

fn main() {
    let part = std::env::args().nth(1).unwrap_or_default();
    let mut rows: Vec<(f64, String)> = presets::factory()
        .iter()
        .filter(|p| p.patch.name.contains(&part))
        .map(|p| {
            let mut patch = p.patch.clone();
            for n in 1..=6 {
                patch = patch.with(&format!("op{n}_break"), 1.0).with(&format!("op{n}_sustain"), 1.0);
            }
            let mut e = engine(&patch, 48_000.0);
            for key in 0..16 {
                e.note_on(Note { key: 40 + 2 * key, channel: 0, id: None }, 1.0);
            }
            let (mut l, mut r) = ([0.0f32; 256], [0.0f32; 256]);
            let before = clock();
            let block = quickest(200, || e.process(&mut l, &mut r));
            let share = block / (256.0 / 48_000.0) * 100.0 * 0.5 * (before + clock()) / 3e9;
            (share, p.patch.name.clone())
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (percent, name) in rows {
        println!("{percent:>6.2} %  {name}");
    }
}
