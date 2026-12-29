//! Volumes in dB, measured. Printed by `cargo run --release -p glass-engine --example glass-levels`.

pub(super) const LEVELS: &[(&str, f32)] = &[
    ("Glass Piano", -2.1),
    ("Bell Tine Mix", -1.5),
    ("Soft Glass", -0.0),
    ("Ballad Glass", -0.1),
    ("Bright Evening Brass", -2.1),
    ("Soft Brass Pad", -3.6),
    ("Glass Pad", -2.3),
    ("Flute Line", 2.7),
    ("Chime", 2.8),
    ("Music Box", 7.0),
    ("Marimba", 10.0),
    ("Synth Harp", 3.3),
    ("Plucked Bass", 3.3),
    ("Round Bass", 6.4),
];
