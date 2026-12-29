//! How long a second of sound takes, for each kind: at rest, wandering, and while everything moves.

#[path = "../tests/common/mod.rs"]
mod common;
use common::*;
use space_engine::params::*;
use space_engine::Space;
use std::time::Instant;

fn main() {
    let seconds = 10;
    let x = pink(seconds * 48_000, -20.0, 1);
    for kind in 0..4 {
        for (name, movement, moves) in [("still", 0.0, false), ("wandering", 0.3, false), ("moved", 0.3, true)] {
            let (mut l, mut r) = (x.clone(), x.clone());
            let mut space = Space::new(SR);
            let s = open(kind, 2.0).with(MOVEMENT, movement);
            let start = Instant::now();
            for (i, (l, r)) in l.chunks_mut(256).zip(r.chunks_mut(256)).enumerate() {
                space.set(&if moves { s.with(DECAY, 1.0 + (i % 200) as f32 * 0.01).with(SIZE, (i / 40 % 2) as f32) } else { s });
                space.process(l, r);
            }
            println!("{:8} {name:10} {:.2} ms for a second", KINDS[kind], start.elapsed().as_secs_f64() * 1000.0 / seconds as f64);
        }
    }
}
