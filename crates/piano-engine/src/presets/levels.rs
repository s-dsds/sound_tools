//! Volumes in dB, measured. Printed by `cargo run --release -p piano-engine --example piano-levels`.

pub(super) const LEVELS: &[(&str, f32)] = &[
    ("Upright Dry", -2.2),
    ("Dance Hall Upright", 1.2),
    ("Soft Felt", 6.8),
    ("Studio Grand", -2.3),
    ("Bright Evening Grand", -4.6),
];
