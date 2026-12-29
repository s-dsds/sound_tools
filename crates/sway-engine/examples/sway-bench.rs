//! How long a second of sound takes, for each kind.

#[path = "../tests/common/mod.rs"]
mod common;
use common::*;
use std::time::Instant;
use sway_engine::params::KINDS;
use sway_engine::Sway;

fn main() {
    let seconds = 20;
    let x = pink(seconds * 48_000, -20.0, 1);
    for (kind, name) in KINDS.iter().enumerate() {
        let (mut l, mut r) = (x.clone(), x.clone());
        let mut sway = Sway::new(SR);
        sway.set(&open(kind));
        let start = Instant::now();
        l.chunks_mut(256).zip(r.chunks_mut(256)).for_each(|(l, r)| sway.process(l, r));
        println!("{name:8} {:.2} ms for a second", start.elapsed().as_secs_f64() * 1000.0 / seconds as f64);
    }
}
