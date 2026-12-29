//! How much of a core at 3 GHz each factory sound takes with ten and with sixteen keys held, and the pedal down. The
//! clock is measured along the way, and only the quickest blocks count: a hot laptop runs at a
//! fraction of its clock, and a busy one does something else in between.
//!
//!     piano-bench [part of a name]

use piano_engine::render::engine;
use piano_engine::{presets, Note};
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

/// Percent of a core at 3 GHz for this many keys, a moment after they were struck, and the partials that sound.
fn share(patch: &piano_engine::Patch, keys: u8) -> (f64, usize) {
    let mut e = engine(&patch.clone().with("pedal", 1.0), 48_000.0);
    for key in 0..keys {
        e.note_on(Note { key: 40 + 2 * key, channel: 0, id: None }, 1.0);
    }
    let (mut l, mut r) = ([0.0f32; 256], [0.0f32; 256]);
    // The hammers are off the strings.
    for _ in 0..8 {
        e.process(&mut l, &mut r);
    }
    let partials = e.partials();
    let before = clock();
    let block = quickest(200, || e.process(&mut l, &mut r));
    (block / (256.0 / 48_000.0) * 100.0 * 0.5 * (before + clock()) / 3e9, partials)
}

fn main() {
    let part = std::env::args().nth(1).unwrap_or_default();
    println!("{:<22} {:>18} {:>18}", "pedal down", "10 keys", "16 keys");
    for p in presets::factory().iter().filter(|p| p.patch.name.contains(&part)) {
        let text = [10, 16].map(|keys| {
            let (percent, partials) = share(&p.patch, keys);
            format!("{percent:.2} % for {partials}")
        });
        println!("{:<22} {:>18} {:>18}", p.patch.name, text[0], text[1]);
    }
}
