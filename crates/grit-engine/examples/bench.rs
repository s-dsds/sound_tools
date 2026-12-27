//! How much of one core each preset takes: cargo run --release -p grit-engine --example bench
use grit_engine::{factory_presets, Engine};
use std::time::Instant;

fn main() {
    const SR: f64 = 48_000.0;
    let sound: Vec<f32> = (0..SR as usize * 4).map(|n| (n as f32 * 0.01).sin() * 0.5 + (n as f32 * 0.37).sin() * 0.2).collect();
    for preset in factory_presets() {
        let mut engine = Engine::new(SR);
        engine.settings = preset.settings;
        let (mut l, mut r) = (sound.clone(), sound.clone());
        let begun = Instant::now();
        for (l, r) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            engine.process(l, r, 170.0);
        }
        println!("{:5.2} %  {}", 100.0 * begun.elapsed().as_secs_f64() * SR / sound.len() as f64, preset.name);
    }
}
