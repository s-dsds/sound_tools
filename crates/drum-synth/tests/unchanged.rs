//! The sounds songs already use, to the last bit: whatever is added to the models must not move them.

use drum_synth::*;

/// How many sounds there were when the number was taken; newer ones come after them.
const SOUNDS: usize = 83;

/// Every factory sound, soft and hard, varied and not, as one number.
fn all() -> u64 {
    let mut sum = 0xcbf2_9ce4_8422_2325u64;
    for rate in [44_100.0, 48_000.0] {
        for (i, (_, sound)) in factory_sounds().into_iter().take(SOUNDS).enumerate() {
            for (velocity, vary) in [(0.3, 0.5), (1.0, 0.0), (0.8, 1.0)] {
                let hit = Hit { velocity, vary, tune: 0.0, seed: 7 + i as u32 };
                let (left, right) = render(&sound, hit, rate, 1.2);
                for x in left.iter().chain(&right) {
                    sum = (sum ^ u64::from(x.to_bits())).wrapping_mul(0x100_0000_01b3);
                }
            }
        }
    }
    sum
}

/// Sines and powers come from the system, so the number holds on the machine it was taken on:
/// `cargo test --release -p drum-synth --test unchanged -- --ignored`.
#[test]
#[ignore]
fn every_factory_sound_is_what_it_was_before_the_standing_kit() {
    assert_eq!(all(), 4_152_271_225_173_357_192);
}
