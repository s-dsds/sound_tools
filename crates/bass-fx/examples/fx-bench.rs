//! What each unit costs, as a share of one core.
//! `cargo run --release -p bass-fx --example fx-bench`

mod common;
use bass_fx::*;
use std::time::Instant;

/// Runs a second of a saw through `step` in blocks, ten times; prints the best.
fn cost(name: &str, sr: f64, block: usize, mut step: impl FnMut(usize, &mut [f32], &mut [f32])) {
    let frames = (sr) as usize / block * block;
    let input = common::saw(43.65, 0.4, sr, frames);
    let mut best = f64::MAX;
    for _ in 0..10 {
        let (mut l, mut r) = (input.clone(), input.clone());
        let start = Instant::now();
        for (i, (l, r)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
            step(i, l, r);
        }
        best = best.min(start.elapsed().as_secs_f64());
        assert!(l.iter().chain(&r).all(|v| v.is_finite()));
    }
    println!("{name:24} {:6.3} %  ({:5.1} ns a frame)", 100.0 * best, best * 1e9 / frames as f64);
}

/// Something that never stands still, 0..=1.
fn moving(i: usize) -> f32 {
    0.5 + 0.5 * (i as f32 * 0.05).sin()
}

fn main() {
    println!("filters at 96 kHz, cutoff moving every 64 frames:");
    for &kind in FilterKind::ALL {
        let mut u = Filter::new(96_000.0);
        cost(&format!("{kind:?}"), 96_000.0, 64, |i, l, r| {
            u.set(&FilterSettings { kind, cutoff: 100.0 * 50f32.powf(moving(i)), reso: 0.7, drive: 0.3, morph: moving(i), ..Default::default() });
            u.process(l, r);
        });
    }
    println!("effects at 48 kHz:");
    let sr = 48_000.0;
    macro_rules! bench {
        ($name:expr, $unit:ident, $i:ident => $settings:expr) => {
            let mut u = $unit::new(sr);
            cost($name, sr, 32, |$i, l, r| {
                u.set(&$settings);
                u.process(l, r);
            });
        };
    }
    for &kind in DistKind::ALL {
        bench!(&format!("Dist {kind:?}"), Dist, i => DistSettings { kind, drive: moving(i), ..Default::default() });
    }
    bench!("Squash", Squash, i => SquashSettings { depth: moving(i), ..Default::default() });
    bench!("Hyper", Hyper, i => HyperSettings { mix: moving(i), ..Default::default() });
    for &kind in PhaserKind::ALL {
        bench!(&format!("Phaser {kind:?}"), Phaser, i => PhaserSettings { kind, center: 200.0 + 2000.0 * moving(i), ..Default::default() });
    }
    bench!("Shifter", Shifter, i => ShifterSettings { shift: 100.0 * moving(i), feedback: 0.3, ..Default::default() });
    bench!("Eq", Eq, i => EqSettings { low: 6.0, mid: 12.0 * moving(i), high: -4.0, ..Default::default() });
    bench!("Delay", Delay, i => DelaySettings { mix: moving(i), ..Default::default() });
    bench!("Reverb", Reverb, i => ReverbSettings { mix: moving(i), ..Default::default() });
    bench!("Output", Output, i => OutputSettings { clip: moving(i), ..Default::default() });
    let mut u = Split::new(sr);
    let mut low = [0.0f32; 32];
    cost("Split", sr, 32, |_, l, r| {
        u.set(&SplitSettings::default());
        u.process(l, r, &mut low);
    });
    let mut u = Down2::new();
    cost("Down2 (from 96 kHz)", 2.0 * sr, 64, |_, l, r| {
        let (mut a, mut b) = ([0.0f32; 32], [0.0f32; 32]);
        u.process([l, r], [&mut a, &mut b]);
        l[..32].copy_from_slice(&a);
        r[..32].copy_from_slice(&b);
    });
}
