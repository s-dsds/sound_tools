//! What the kit costs, as part of one core: `cargo run --release -p drummer --example drummer-cost`. The best of some rounds,
//! since other programs only ever make it slower.

use drummer_engine::keys::{key_of, Act};
use drummer_engine::{factory_patches, render, Engine, Note};
use plugin_kit::DenormalGuard;
use std::time::Instant;

const SR: f64 = 48_000.0;
const ROUNDS: usize = 8;

/// Two bars at 104 a minute; `busy` with ride, crashes and toms besides.
fn part(busy: bool) -> Vec<(f64, Act, f32)> {
    let step = 60.0 / 104.0 / 4.0;
    let mut all = Vec::new();
    for i in 0..32 {
        let t = i as f64 * step;
        if [0, 7, 10].contains(&(i % 16)) {
            all.push((t, Act::Kick, 0.9));
        }
        if [4, 12].contains(&(i % 16)) {
            all.push((t, Act::Snare, 0.9));
        }
        if [2, 6, 9, 15].contains(&(i % 16)) {
            all.push((t, Act::Snare, 0.25));
        }
        all.push((t, Act::Hat, 0.5));
        if busy {
            if i % 2 == 0 {
                all.push((t, Act::Ride, 0.7));
            } else {
                all.push((t, Act::Tom((i / 2 % 4) as u8), 0.7));
            }
            if i % 16 == 0 {
                all.push((t, Act::Crash((i / 16) as u8), 0.9));
            }
        }
    }
    all
}

fn play(e: &mut Engine, part: &[(f64, Act, f32)]) -> f64 {
    const BLOCK: usize = 256;
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    e.reset();
    let blocks = (4.6 * SR) as usize / BLOCK;
    let mut next = 0;
    let started = Instant::now();
    for b in 0..blocks {
        while part.get(next).is_some_and(|n| n.0 * SR <= (b * BLOCK) as f64) {
            e.note_on(Note { key: key_of(part[next].1), channel: 0, id: None }, part[next].2);
            next += 1;
        }
        e.process(&mut l, &mut r);
    }
    100.0 * started.elapsed().as_secs_f64() / ((blocks * BLOCK) as f64 / SR)
}

fn main() {
    let _guard = DenormalGuard::new();
    let one = |act: Act| vec![(0.0, act, 0.9)];
    let parts = [
        ("silence", vec![]),
        ("kick, snare, hats", part(false)),
        ("busy", part(true)),
        ("one kick", one(Act::Kick)),
        ("one snare", one(Act::Snare)),
        ("one crash", one(Act::Crash(0))),
        ("one ride", one(Act::Ride)),
    ];
    for patch in factory_patches() {
        let mut e = render::engine(&patch, SR);
        for (name, part) in &parts {
            let best = (0..ROUNDS).map(|_| play(&mut e, part)).fold(f64::MAX, f64::min);
            println!("{:<12} {name:<18} {best:>6.2} %", patch.name);
        }
    }
}
