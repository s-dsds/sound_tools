//! Volumes in dB, measured. Printed by `cargo run --release -p stomp-engine --example stomp-levels`.

pub(super) const LEVELS: &[(&str, f32)] = &[
    ("Hardstyle Anthem", -2.5),
    ("Hardstyle Tok", -0.5),
    ("Hardstyle Long", -3.0),
    ("Raw Bite", -3.4),
    ("Raw Chopped", -2.2),
    ("Raw Metal", -3.8),
    ("Frenchcore Bounce", -3.1),
    ("Frenchcore Riser", -4.8),
    ("Frenchcore Faller", -2.3),
    ("Uptempo Snap", -2.7),
    ("Clean Club Kick", 1.1),
    ("Reverse Bass", 1.7),
    ("Tail Bass", -0.4),
    ("Sub Only", -0.4),
    ("Kick Lead", -2.2),
    ("Piep Tail", -8.2),
];
