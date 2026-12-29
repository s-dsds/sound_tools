//! What it costs, as part of one core: `cargo run --release -p percussion --example percussion-cost`. The best of some rounds,
//! since other programs only ever make it slower.

use percussion_engine::keys::{key_of, Act, Touch, CONGA, KEYS, TUMBA};
use percussion_engine::{factory_patches, render, Engine, Note};
use plugin_kit::DenormalGuard;
use std::time::Instant;

const SR: f64 = 48_000.0;
const ROUNDS: usize = 12;

/// Two bars of sixteenths at 104 a minute.
fn part(congas: bool, shaker: bool, tambourine: bool) -> Vec<(f64, Act, f32)> {
    let step = 60.0 / 104.0 / 4.0;
    let hand = [Touch::Heel, Touch::Tip, Touch::Slap, Touch::Tip, Touch::Heel, Touch::Tip, Touch::Open, Touch::Open];
    let mut all = Vec::new();
    for i in 0..32 {
        let t = i as f64 * step;
        if congas {
            let drum = if i % 16 == 11 || i % 16 == 13 { TUMBA } else { CONGA };
            all.push((t, Act::Skin(drum, if drum == TUMBA { Touch::Open } else { hand[i % 8] }), 0.7));
        }
        if shaker {
            all.push((t, if i % 2 == 0 { Act::ShakerForward } else { Act::ShakerBack }, if i % 4 == 0 { 0.8 } else { 0.45 }));
        }
        if tambourine {
            all.push((t, if i % 2 == 0 { Act::TambourineShake } else { Act::TambourineBack }, 0.6));
        }
    }
    all
}

/// Percent of real time, and how many modes were awake on average.
fn play(e: &mut Engine, part: &[(f64, Act, f32)]) -> (f64, usize) {
    const BLOCK: usize = 256;
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    e.reset();
    let blocks = (4.6 * SR) as usize / BLOCK;
    let (mut next, mut modes) = (0, 0);
    let started = Instant::now();
    for b in 0..blocks {
        while part.get(next).is_some_and(|n| n.0 * SR <= (b * BLOCK) as f64) {
            e.note_on(Note { key: key_of(part[next].1), channel: 0, id: None }, part[next].2);
            next += 1;
        }
        e.process(&mut l, &mut r);
        modes += e.modes();
    }
    (100.0 * started.elapsed().as_secs_f64() / ((blocks * BLOCK) as f64 / SR), modes / blocks)
}

fn main() {
    let _guard = DenormalGuard::new();
    let everything: Vec<_> = (0..18).flat_map(|i| KEYS.iter().map(move |k| (f64::from(i) * 0.25, k.act, 0.9))).collect();
    let parts = [
        ("silence", vec![]),
        ("congas", part(true, false, false)),
        ("shaker", part(false, true, false)),
        ("congas, shaker", part(true, true, false)),
        ("and tambourine", part(true, true, true)),
        ("everything, 4 a second", everything),
    ];
    for (patch, room) in [("Funk Congas", true), ("Dry Close", false)] {
        let patch = factory_patches().into_iter().find(|p| p.name == patch).expect("it is there");
        let mut e = render::engine(&patch, SR);
        for (name, part) in &parts {
            let runs: Vec<_> = (0..ROUNDS).map(|_| play(&mut e, part)).collect();
            let best = runs.iter().map(|r| r.0).fold(f64::MAX, f64::min);
            println!("{:<12} {} {name:<24} {best:>6.2} %, {} modes", patch.name, if room { "with room   " } else { "without room" }, runs[0].1);
        }
    }
}
