//! The kits songs already use, to the last bit: whatever is added to the drums and to Pads must not move
//! them.

use pads_engine::{kits, Controls, Engine};
use std::sync::Arc;

const KITS: [&str; 6] = ["Dry Seventies", "One Drop", "Break Room", "Walking Brushes", "Two-Tone", "Synthetic"];

/// Every pad of these kits with their own rooms and buses, and with none, as one number.
fn all() -> u64 {
    let mut sum = 0xcbf2_9ce4_8422_2325u64;
    for name in KITS {
        let ready = kits::kit_named(name).unwrap();
        for dressed in [true, false] {
            let mut e = Engine::new(48_000.0, 256);
            e.controls = if dressed { ready.bus.on(Controls::default()) } else { Controls::default() };
            drop(e.set_kit(Arc::new(ready.kit.clone())));
            for block in 0..700 {
                if block % 35 == 0 {
                    let k = block / 35;
                    e.note_on(k % 16, [1.0, 0.55, 0.8][k % 3]);
                    e.note_on((k * 5 + 6) % 16, 0.7);
                }
                e.process(256);
                let (l, r) = e.bus(0);
                for x in l.iter().chain(r) {
                    sum = (sum ^ u64::from(x.to_bits())).wrapping_mul(0x100_0000_01b3);
                }
            }
        }
    }
    sum
}

/// Sines and powers come from the system, so the number holds on the machine it was taken on:
/// `cargo test --release -p pads-engine --test unchanged -- --ignored`.
#[test]
#[ignore]
fn every_kit_is_what_it_was_before_the_club_drums() {
    assert_eq!(all(), 13_896_107_024_484_765_671);
}
