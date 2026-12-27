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

/// Cents to blow a note lower so that it sounds right, from a first guess, and its loudness.
fn tune(who: usize, key: u8, breath: f64, guess: f64) -> Option<(f64, f64)> {
    let mut off = guess;
    let mut level = 0.0;
    for _ in 0..4 {
        let (found, loud) = note(who, f64::from(key) - 0.01 * off, f64::from(key), breath)?;
        off += found;
        level = loud;
        if found.abs() < 0.05 {
            break;
        }
    }
    Some((off, level))
}

/// The table of one instrument, as Rust.
fn table(who: usize) -> String {
    let what = instrument::of(who);
    let mut last = [0.0; BREATHS];
    let mut rows = Vec::new();
    for key in what.low..=what.high {
        let found: [Option<(f64, f64)>; BREATHS] =
            std::array::from_fn(|i| tune(who, key, i as f64 / (BREATHS - 1) as f64, last[i]).filter(|f| rows.is_empty() || (f.0 - last[i]).abs() < 60.0));
        for (last, found) in last.iter_mut().zip(&found) {
            // Where a note does not speak, or on another resonance, its neighbour's value serves.
            *last = found.map_or(*last, |f| f.0);
        }
        let level = found.map(|f| f.map_or(f64::NAN, |f| f.1));
        println!("{:9} {key}: {last:6.1?} ct  {level:5.1?} dB{}", PLAYER_NAMES[who], if level.iter().any(|l| l.is_nan()) { "  <<<" } else { "" });
        rows.push((last, level));
    }
    let mean = |i: usize| {
        let good: Vec<f64> = rows.iter().map(|r| r.1[i]).filter(|v| v.is_finite()).collect();
        good.iter().sum::<f64>() / good.len().max(1) as f64
    };
    println!("{} mean level by breath: {:.1?}", PLAYER_NAMES[who], [0, 1, 2, 3, 4].map(mean));
    let mut out = String::new();
    writeln!(out, "pub static {}: [Row; {}] = [", ["TRUMPET", "TROMBONE", "SAX"][who], rows.len()).unwrap();
    for (row, loud) in &rows {
        let level = if loud[3].is_finite() { loud[3] - mean(3) } else { 0.0 };
        let r: Vec<String> = row.iter().map(|v| format!("{v:.1}")).collect();
        writeln!(out, "    Row([{}], {level:.1}),", r.join(", ")).unwrap();
    }
    out + "];\n"
}

fn main() {
    let tables: Vec<_> = (0..PLAYERS).map(|who| std::thread::spawn(move || table(who))).collect();
    let tables: String = tables.into_iter().map(|t| t.join().expect("a table")).collect();
    if let Some(file) = std::env::args().nth(1) {
        std::fs::write(&file, format!("// Written by examples/horns-calibrate.rs.\n{tables}")).expect("the table can be written");
    }
}
