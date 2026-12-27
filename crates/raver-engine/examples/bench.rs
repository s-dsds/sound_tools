//! How much of one core each factory sound takes with all sixteen voices, and with its phrase.

use raver_engine::render::engine;
use raver_engine::{presets, Note};
use std::time::Instant;

fn main() {
    let mut rows: Vec<(f64, String)> = presets::factory()
        .iter()
        .map(|p| {
            let mut patch = p.patch.clone();
            patch = patch.pick("mode", "Poly").with("env1_sustain", 1.0);
            let mut e = engine(&patch, 48_000.0);
            for key in 0..16 {
                e.note_on(Note { key: 40 + 2 * key, channel: 0, id: None }, 1.0);
            }
            let (mut l, mut r) = ([0.0f32; 256], [0.0f32; 256]);
            let start = Instant::now();
            for _ in 0..375 {
                e.process(&mut l, &mut r);
            }
            (start.elapsed().as_secs_f64() / 2.0 * 100.0, p.patch.name.clone())
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (percent, name) in rows {
        println!("{percent:>6.2} %  {name}");
    }
}
