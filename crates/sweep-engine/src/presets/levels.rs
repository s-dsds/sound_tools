//! Volumes in dB, measured. Printed by `cargo run --release -p sweep-engine --example sweep-levels`.

pub(super) const LEVELS: &[(&str, f32)] = &[
    ("Noise Riser", -0.4),
    ("Saw Riser", -1.0),
    ("Siren Riser", -0.6),
    ("Rush Riser", -0.3),
    ("Dark Swell", -0.5),
    ("Short Lift", -0.5),
    ("Suck In", -0.1),
    ("Alarm", -0.8),
    ("Downlifter", -0.3),
    ("Long Fall", -0.4),
    ("Air Fall", -0.4),
    ("Impact", -2.0),
    ("Deep Impact", -4.5),
    ("Metal Impact", -0.2),
    ("Sub Drop", -3.9),
    ("Crash Wash", -1.8),
];
