//! How much of a core each warp takes: `cargo run --release -p wavetable --example wavetable-bench`

use std::time::Instant;
use wavetable::*;

fn main() {
    const RATE: f64 = 96_000.0;
    let table = factory(&std::env::args().nth(1).unwrap_or("saw_square".into())).expect("a table key");
    let blocks = 6000;
    let modulator: Vec<f32> = (0..64).map(|i| (i as f32 / 64.0 * std::f32::consts::TAU).sin()).collect();
    println!("9 copies at 96 kHz, position and warp moving: % of one core now (with phase FM), and % of a 4 GHz core");
    for warp in Warp::ALL {
        let mut best = [f64::MAX; 2];
        let mut now = [0.0; 2];
        for (with_fm, best) in best.iter_mut().enumerate() {
            for _ in 0..5 {
                let mut osc = Osc::new(RATE);
                let mut target = OscTarget {
                    hz: 43.65, pos: 0.0, warp, warp_amount: 0.5, fm_mode: FmMode::Phase, fm: 0.0,
                    unison: 9, detune: 0.3, spread: 0.7, gain: [0.5; 2],
                };
                osc.start(&target, 0.0, 0.0, 1);
                let (mut l, mut r, mut m) = ([0.0f32; 64], [0.0f32; 64], [0.0f32; 64]);
                let clock = Instant::now();
                for b in 0..blocks {
                    let x = b as f32 / blocks as f32;
                    target.pos = x;
                    target.warp_amount = 0.2 + 0.6 * x;
                    target.fm = 0.5 * with_fm as f32;
                    osc.render(&table, &target, (with_fm == 1).then_some(&modulator), [&mut l, &mut r], &mut m);
                }
                std::hint::black_box((l, r, m));
                let share = clock.elapsed().as_secs_f64() / (blocks as f64 * 64.0 / RATE);
                *best = best.min(share * gigahertz() / 4.0);
                now[with_fm] = share * 100.0;
            }
        }
        println!("{:>10}  {:5.2}  ({:5.2})    {:5.2}  ({:5.2})", format!("{warp:?}"), now[0], now[1], best[0] * 100.0, best[1] * 100.0);
    }
}

/// The clock right now: laptops throttle, which would make the numbers meaningless. A chain of
/// multiplications and xors takes four cycles each on every recent x86 core.
fn gigahertz() -> f64 {
    let clock = Instant::now();
    let mut x = std::hint::black_box(3u64);
    for _ in 0..200_000 {
        x = x.wrapping_mul(x ^ 5);
    }
    std::hint::black_box(x);
    CHAIN * 200_000.0 / clock.elapsed().as_nanos() as f64
}

/// Cycles per round of the loop above.
const CHAIN: f64 = 4.0;
