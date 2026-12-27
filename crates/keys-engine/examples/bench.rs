//! How much of one core the keyboards take: `keys-bench`.

use keys_engine::render::engine;
use keys_engine::Patch;
use std::time::Instant;

fn main() {
    for (kind, name) in keys_engine::params::keys::MODELS.iter().enumerate() {
        for notes in [1u8, 8, 32] {
            let mut e = engine(&Patch::init().with("keys_model", kind as f32).with("keys_pedal", 1.0), 48_000.0);
            for k in 0..notes {
                e.note_on(36 + k * 2, 0.9);
            }
            let (mut l, mut r) = (vec![0.0; 48_000], vec![0.0; 48_000]);
            let start = Instant::now();
            for (l, r) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
                e.process(l, r);
            }
            println!("{name}, {notes} notes: {:.2} % of a core", 100.0 * start.elapsed().as_secs_f64());
        }
    }
}
