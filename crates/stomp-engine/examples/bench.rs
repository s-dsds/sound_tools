//! How much of a core one kick takes, tail and all.

use std::time::Instant;
use stomp_engine::presets::factory;
use stomp_engine::render::engine;
use stomp_engine::Note;

fn main() {
    const SECONDS: usize = 10;
    for rate in [48_000.0, 96_000.0] {
        for name in ["Hardstyle Long", "Tail Bass"] {
            let patch = &factory().iter().find(|p| p.patch.name == name).unwrap().patch;
            let mut e = engine(patch, rate);
            e.note_on(Note { key: 31, channel: 0, id: None }, 1.0);
            let (mut l, mut r) = ([0.0; 480], [0.0; 480]);
            let start = Instant::now();
            for _ in 0..SECONDS * rate as usize / 480 {
                e.process(&mut l, &mut r);
            }
            println!("{name} at {rate}: {:.1} % of a core", 100.0 * start.elapsed().as_secs_f64() / SECONDS as f64);
        }
    }
}
