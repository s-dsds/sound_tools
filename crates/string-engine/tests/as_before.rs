//! Every factory sound as a number, to compare two versions of the code on one machine:
//! `cargo test --release -p string-engine --test as_before -- --ignored --nocapture > before.txt`, and again after a
//! change. A list of such numbers kept in here would only say which machine it was written on.

mod common;
use common::*;
use string_engine::{factory_takes, render, Kind, RenderNote};

/// FNV-1a over the bits.
fn sum(sound: &[Vec<f32>; 2]) -> u64 {
    let bytes = sound.iter().flatten().flat_map(|v| v.to_bits().to_le_bytes());
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

#[test]
#[ignore = "prints"]
fn print_a_number_for_every_factory_sound() {
    let all: Vec<_> = Kind::INSTRUMENTS.into_iter().flat_map(factory_takes).flatten().collect();
    let lines: Vec<String> = std::thread::scope(|scope| {
        let work = |all: &[&string_engine::Patch]| all.iter().map(|p| line(p)).collect::<Vec<_>>();
        let parts: Vec<_> = all.chunks(all.len().div_ceil(4)).map(|part| scope.spawn(move || work(part))).collect();
        parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
    });
    lines.iter().for_each(|l| println!("{l}"));
}

/// A soft, a usual and a hard touch, every style, and the first pattern.
fn line(p: &string_engine::Patch) -> String {
    let (first, keys) = (p.kind.style_key(), keys(p.kind));
    let mut played = Vec::new();
    for i in 0..15u8 {
        let at = 0.5 * f64::from(i);
        if i >= 3 {
            played.push(RenderNote::new(at, 0.4, first + i - 3, 1.0));
        }
        let velocity = [0.15, 0.7, 1.0][usize::from(i % 3)];
        played.extend(keys.iter().map(|k| RenderNote::new(at + 0.02, 0.35, *k, velocity)));
    }
    let still = p.clone().with("groove_on", 0.0);
    let plays = p.clone().with("groove_on", 1.0);
    let by_hand = sum(&render(&still, SR, &played, 150.0, 3.3));
    let by_itself = sum(&render(&plays, SR, &notes(keys, 0.0, 4.0, 0.8), 120.0, 2.0));
    format!("AB {:?} {} {}: {by_hand:016x} {by_itself:016x}", p.kind, p.take, p.name)
}
