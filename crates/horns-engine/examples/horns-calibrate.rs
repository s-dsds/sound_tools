//! Measures how far every note of the instruments lies from its key, and how loud it is, and
//! writes `src/tuning_table.rs` (the three first ones) or `src/tuning_clean.rs` (the clean brass and
//! the open saxophones). To be run again after any change to the models:
//!
//! `cargo run --release -p horns-engine --example horns-calibrate -- first crates/horns-engine/src/tuning_table.rs`
//! `cargo run --release -p horns-engine --example horns-calibrate -- clean crates/horns-engine/src/tuning_clean.rs`
//!
//! Without a file it only prints what it found. The mean levels it prints belong into
//! `speaks_db` of the instruments. The first table belongs to old songs: leave it as it is.

use horns_engine::horn::{hz, Horn};
use horns_engine::instrument::{self, Instrument, Make};
use horns_engine::measure::{cents, db, pitch, rms};
use horns_engine::params::{SAX, TROMBONE, TRUMPET};
use horns_engine::tuning::{BREATHS, RATE};
use std::fmt::Write;

/// A steady note: what comes out after it has settled, or None if there is no clear pitch.
fn note(what: &'static Instrument, blown: f64, key: f64, breath: f64) -> Option<(f64, f64)> {
    let mut horn = Horn::new(what, RATE);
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
fn tune(what: &'static Instrument, key: u8, breath: f64, guess: f64) -> Option<(f64, f64)> {
    let mut off = guess;
    let mut level = 0.0;
    for _ in 0..4 {
        let (found, loud) = note(what, f64::from(key) - 0.01 * off, f64::from(key), breath)?;
        off += found;
        level = loud;
        if found.abs() < 0.05 {
            break;
        }
    }
    Some((off, level))
}

/// The table of one instrument, as Rust.
fn table(name: &str, what: &'static Instrument) -> String {
    let mut last = [0.0; BREATHS];
    let mut rows = Vec::new();
    for key in what.low..=what.high {
        let found: [Option<(f64, f64)>; BREATHS] =
            std::array::from_fn(|i| tune(what, key, i as f64 / (BREATHS - 1) as f64, last[i]).filter(|f| rows.is_empty() || (f.0 - last[i]).abs() < 60.0));
        for (last, found) in last.iter_mut().zip(&found) {
            // Where a note does not speak, or on another resonance, its neighbour's value serves.
            *last = found.map_or(*last, |f| f.0);
        }
        let level = found.map(|f| f.map_or(f64::NAN, |f| f.1));
        println!("{:14} {key}: {last:6.1?} ct  {level:5.1?} dB{}", name, if level.iter().any(|l| l.is_nan()) { "  <<<" } else { "" });
        rows.push((last, level));
    }
    let mean = |i: usize| {
        let good: Vec<f64> = rows.iter().map(|r| r.1[i]).filter(|v| v.is_finite()).collect();
        good.iter().sum::<f64>() / good.len().max(1) as f64
    };
    println!("{} mean level by breath: {:.1?}", name, [0, 1, 2, 3, 4].map(mean));
    let mut out = String::new();
    writeln!(out, "pub static {name}: [Row; {}] = [", rows.len()).unwrap();
    for (row, loud) in &rows {
        let level = if loud[3].is_finite() { loud[3] - mean(3) } else { 0.0 };
        let r: Vec<String> = row.iter().map(|v| format!("{v:.1}")).collect();
        writeln!(out, "    Row([{}], {level:.1}),", r.join(", ")).unwrap();
    }
    out + "];\n"
}

fn main() {
    let mut args = std::env::args().skip(1);
    let clean = Make { clean: true, ..Make::default() };
    let sax = |size: usize| instrument::made(SAX, Make { open: true, size, ..clean });
    let all = match args.next().as_deref() {
        Some("first") => vec![("TRUMPET", instrument::of(TRUMPET)), ("TROMBONE", instrument::of(TROMBONE)), ("SAX", instrument::of(SAX))],
        Some("clean") => vec![
            ("TRUMPET_CLEAN", instrument::made(TRUMPET, clean)),
            ("TROMBONE_CLEAN", instrument::made(TROMBONE, clean)),
            ("TENOR_OPEN", sax(0)),
            ("ALTO_OPEN", sax(1)),
            ("BARITONE_OPEN", sax(2)),
        ],
        _ => panic!("horns-calibrate first|clean [FILE]"),
    };
    let tables: Vec<_> = all.into_iter().map(|(name, what)| std::thread::spawn(move || table(name, what))).collect();
    let tables: String = tables.into_iter().map(|t| t.join().expect("a table")).collect();
    if let Some(file) = args.next() {
        std::fs::write(&file, format!("// Written by examples/horns-calibrate.rs.\n{tables}")).expect("the table can be written");
    }
}
