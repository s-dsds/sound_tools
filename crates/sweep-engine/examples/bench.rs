//! How much of a core one note takes: the best of many short pieces, so that other programs
//! count for little.

use std::time::Instant;
use sweep_engine::presets::factory;
use sweep_engine::render::engine;
use sweep_engine::Note;

fn main() {
    // `--set key=value` changes the sounds, to see what a part costs.
    let args: Vec<String> = std::env::args().collect();
    let sets: Vec<(&str, f32)> = args.iter().filter_map(|a| a.split_once('=')).filter_map(|(k, v)| Some((k, v.parse().ok()?))).collect();
    for rate in [48_000.0, 96_000.0] {
        for name in ["Noise Riser", "Saw Riser", "Impact"] {
            let patch = factory().iter().find(|p| p.patch.name == name).unwrap().patch.clone();
            let patch = sets.iter().fold(patch, |patch, (key, value)| patch.with(key, *value));
            let mut e = engine(&patch, rate);
            e.note_on(Note { key: 48, channel: 0, id: None }, 1.0);
            let (mut l, mut r) = ([0.0; 480], [0.0; 480]);
            let mut best = f64::MAX;
            // A hit is measured in its first half second, before it has died away.
            for _ in 0..if name == "Impact" { rate as usize / 960 } else { 1000 } {
                let start = Instant::now();
                e.process(&mut l, &mut r);
                best = best.min(start.elapsed().as_secs_f64());
            }
            println!("{name} at {rate}: {:.1} % of a core", 100.0 * best * rate / 480.0);
        }
    }
}
