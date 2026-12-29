//! Volumes in dB, measured. Printed by `cargo run --release -p glass-engine --example glass-levels`.

pub(super) const LEVELS: &[(&str, f32)] = &[
    ("Glass Piano", -1.4),
    ("Bell Tine Mix", -0.9),
    ("Soft Glass", 0.6),
    ("Ballad Glass", 0.2),
    ("Bright Evening Brass", -2.8),
    ("Soft Brass Pad", -4.3),
    ("Glass Pad", -2.1),
    ("Flute Line", 2.7),
    ("Chime", 2.8),
    ("Music Box", 7.0),
    ("Marimba", 10.0),
    ("Synth Harp", 4.0),
    ("Plucked Bass", 3.1),
    ("Round Bass", 5.8),
];
