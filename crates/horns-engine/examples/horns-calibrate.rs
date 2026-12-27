//! Measures how far every note of the three instruments lies from its key, and how loud it is, and
//! writes `src/tuning_table.rs`. To be run again after any change to the models:
//!
//! `cargo run --release -p horns-engine --example horns-calibrate -- crates/horns-engine/src/tuning_table.rs`
//!
//! Without a file it only prints what it found.

use horns_engine::horn::{hz, Horn};
use horns_engine::instrument;
use horns_engine::measure::{cents, db, pitch, rms};
use horns_engine::params::{PLAYERS, PLAYER_NAMES};
use horns_engine::tuning::{BREATHS, RATE};
use std::fmt::Write;

/// A steady note: what comes out after it has settled, or None if there is no clear pitch.
fn note(who: usize, blown: f64, key: f64, breath: f64) -> Option<(f64, f64)> {
    let mut horn = Horn::new(instrument::of(who), RATE);
    horn.jump(blown, breath, 0.0);
    horn.aim(blown, breath, 1.0, 200);
    for i in 0..(0.35 * RATE) as usize {
        if i == 200 {
            horn.jump(blown, breath, 1.0);
        }
        horn.tick(0.0);
    }
    let x: Vec<f32> = (0..(0.3 * RATE) as usize).map(|_| horn.tick(0.0) as f32).collect();
    let level = db(rms(&x));
    pitch(&x, hz(key), RATE).filter(|_| level > -60.0).map(|f| (cents(hz(key), f), level))
}

fn main() {
    let mut out = String::from("// Written by examples/horns-calibrate.rs.\n");
    for who in 0..PLAYERS {
        let what = instrument::of(who);
        let mut rows = Vec::new();
        for key in what.low..=what.high {
            let mut row = [f64::NAN; BREATHS];
            let mut loud = [f64::NAN; BREATHS];
            for i in 0..BREATHS {
                let breath = i as f64 / (BREATHS - 1) as f64;
                let mut off = 0.0;
                for _ in 0..4 {
                    match note(who, f64::from(key) - 0.01 * off, f64::from(key), breath) {
                        Some((found, level)) => {
                            off += found;
                            (row[i], loud[i]) = (off, level);
                        }
                        None => {
                            row[i] = f64::NAN;
                            break;
                        }
                    }
                }
            }
            println!("{:9} {key}: {:6.1?} ct  {:5.1?} dB", PLAYER_NAMES[who], row, loud);
            rows.push((row, loud));
        }
        let mean = |i: usize| {
            let good: Vec<f64> = rows.iter().map(|r| r.1[i]).filter(|v| v.is_finite()).collect();
            good.iter().sum::<f64>() / good.len().max(1) as f64
        };
        println!("{} mean level by breath: {:.1?}", PLAYER_NAMES[who], [0, 1, 2, 3, 4].map(mean));
        let names = ["TRUMPET", "TROMBONE", "SAX"];
        writeln!(out, "pub static {}: [Row; {}] = [", names[who], rows.len()).unwrap();
        for (row, loud) in &rows {
            let r = row.map(|v| if v.is_finite() { v } else { 0.0 });
            let level = if loud[3].is_finite() { loud[3] - mean(3) } else { 0.0 };
            let r: Vec<String> = r.iter().map(|v| format!("{v:.1}")).collect();
            writeln!(out, "    Row([{}], {level:.1}),", r.join(", ")).unwrap();
        }
        out.push_str("];\n");
    }
    if let Some(file) = std::env::args().nth(1) {
        std::fs::write(&file, out).expect("the table can be written");
    }
}
