//! How much of a core at 3 GHz each factory sound takes with all sixteen voices sounding. The
//! clock is measured along the way: a hot or busy laptop runs at a fraction of its own.
//!
//!     raver-bench [part of a name]

use raver_engine::render::engine;
use raver_engine::{presets, Note};

/// Seconds this thread has computed, whatever else the machine did meanwhile.
fn spent() -> f64 {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").expect("needs the scheduler statistics of Linux");
    text.split(' ').next().and_then(|ns| ns.parse::<f64>().ok()).expect("nanoseconds first") * 1e-9
}

/// Cycles of this core in a second of [`spent`].
fn clock() -> f64 {
    const ROUNDS: u64 = 20_000_000;
    let start = spent();
    let mut x = std::hint::black_box(3u64);
    for i in 0..ROUNDS {
        // Every product waits for the one before it, three cycles each, and one for the sum.
        x = x.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(i);
    }
    std::hint::black_box(x);
    4.0 * ROUNDS as f64 / (spent() - start)
}

fn main() {
    let part = std::env::args().nth(1).unwrap_or_default();
    let mut rows: Vec<(f64, String)> = presets::factory()
        .iter()
        .filter(|p| p.patch.name.contains(&part))
        .map(|p| {
            let mut patch = p.patch.clone();
            patch = patch.pick("mode", "Poly").with("env1_sustain", 1.0);
            let mut e = engine(&patch, 48_000.0);
            for key in 0..16 {
                e.note_on(Note { key: 40 + 2 * key, channel: 0, id: None }, 1.0);
            }
            let (mut l, mut r) = ([0.0f32; 256], [0.0f32; 256]);
            let before = clock();
            let start = spent();
            for _ in 0..375 {
                e.process(&mut l, &mut r);
            }
            let share = (spent() - start) / 2.0 * 100.0 * 0.5 * (before + clock()) / 3e9;
            (share, p.patch.name.clone())
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (percent, name) in rows {
        println!("{percent:>6.2} %  {name}");
    }
}
