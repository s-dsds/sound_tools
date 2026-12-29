//! Prints what every kind measures, beside noise that dies away evenly.

#[path = "../tests/common/mod.rs"]
mod common;
use common::*;
use space_engine::params::*;
use space_engine::picture;

fn main() {
    let only: f64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(SR);
    let row = |name: &str, h: &Stereo| {
        let ed: Vec<String> = [0.02, 0.03, 0.04, 0.05, 0.08, 0.12].iter().map(|t| format!("{:.2}", density(&h[0], *t, only))).collect();
        let (most, spread) = tones(&h[0], 0.3, only);
        let a = (0.1 * only) as usize;
        println!("{name:8} density {}  tone {most:.1} spread {spread:.2}  l/r {:.3}", ed.join(" "), correlation(&h[0][a..], &h[1][a..]));
    };
    for seed in 1..5 {
        let mut rng = Rng(seed);
        let fall = |i: usize| 10f64.powf(-3.0 * i as f64 / only / 1.8);
        let h = [0, 1].map(|_| (0..(2.0 * only) as usize).map(|i| (rng.bell() * fall(i)) as f32).collect::<Vec<_>>());
        row("noise", &h);
    }
    for (kind, decay) in [(0, 0.6), (1, 1.4), (2, 1.8), (3, 2.4), (0, 0.35), (3, 6.0), (2, 1.0)] {
        for movement in [0.0, 0.3] {
            let s = open(kind, decay).with(MOVEMENT, movement);
            let h = click(only, &s, 1.2 * f64::from(decay) + 1.2);
            row(KINDS[kind], &h);
            print!("         {decay} s:");
            let answer = Answers::new(&[h.clone()], only);
            for hz in [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0] {
                let (got, want) = (decay_time(&answer, hz), picture::seconds(&s, hz));
                print!("  {hz}: {got:.2}/{want:.2} {:+.0}%", 100.0 * (got / want - 1.0));
            }
            println!();
            if movement == 0.0 {
                print!("         level by 10 ms, dB:");
                for i in 0..24 {
                    let part = |ch: usize| rms(&h[ch][(i as f64 * 0.01 * only) as usize..((i + 1) as f64 * 0.01 * only) as usize]);
                    let even = 60.0 * (i as f64 + 0.5) * 0.01 / f64::from(decay);
                    print!(" {:.0}", db((part(0).powi(2) + part(1).powi(2)).sqrt()) + even);
                }
                println!("  (the decay taken out)");
            }
        }
    }
    println!("loudness of the wet sound with pink noise at -20 dB:");
    for kind in 0..4 {
        print!("  {:8}", KINDS[kind]);
        for decay in [0.15, 0.35, 0.6, 1.2, 2.4, 5.0, 12.0] {
            let s = open(kind, decay).with(LOW_CUT, 80.0);
            let n = ((2.0 * f64::from(decay) + 4.0) * only) as usize;
            let y = run_at(only, &s, [pink(n, -20.0, 1), pink(n, -20.0, 2)]);
            print!(" {decay}: {:.1}", db((0.5 * (rms(&y[0][n / 2..]).powi(2) + rms(&y[1][n / 2..]).powi(2))).sqrt()));
        }
        println!();
    }
    let s = space_engine::presets::find("Gated Snare (Send)").unwrap().settings();
    let h = click(only, &s, 0.5);
    print!("gate, by 10 ms:");
    (0..32).for_each(|i| print!(" {:.0}", db(rms(&h[0][(i as f64 * 0.01 * only) as usize..((i + 1) as f64 * 0.01 * only) as usize]))));
    println!();
}
