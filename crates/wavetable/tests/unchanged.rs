//! The tables there were stay as they are, to the last bit (see bass-fx/tests/unchanged.rs).
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use wavetable::{factory, factory_tables};

#[test]
fn every_table_there_was_is_the_same_and_in_its_place() {
    let sum = |key: &str| {
        let table = factory(key).unwrap();
        let mut bits = Vec::new();
        for at in 0..=20 {
            let mut wave = [0.0f32; 512];
            table.draw(at as f32 / 20.0, &mut wave);
            bits.extend(wave.iter().flat_map(|x| x.to_bits().to_le_bytes()));
        }
        bits.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3))
    };
    let now = factory_tables().iter().map(|t| format!("{:016x} {} {}", sum(t.key), t.key, t.name));
    if std::env::var("UNCHANGED").is_ok_and(|v| v == "print") {
        now.for_each(|line| println!("\n{line}"));
        return;
    }
    let was: Vec<&str> = include_str!("unchanged.txt").lines().collect();
    assert!(was.len() >= 40);
    assert_eq!(now.take(was.len()).collect::<Vec<_>>(), was);
}
