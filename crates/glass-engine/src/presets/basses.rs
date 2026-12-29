//! Basses for one note at a time.

use super::phrases::BASS;
use super::{new, Preset};

pub fn all() -> Vec<Preset> {
    vec![
        new("Plucked Bass", "Two forks")
            // The finger: two operators that let go at once, on the key and over it.
            .heard(1, 1.0, 0.0, 0.35)
            .bends(2, 1.0, 2.8, 0.45)
            .bends(3, 2.0, 2.0, 0.5)
            // The string goes on under it.
            .heard(4, 1.0, -4.0, 0.3)
            .bends(5, 1.0, 0.8, 0.45)
            .bends(6, 5.0, 0.9, 0.6)
            .falls(&[1], (2.0, 2600.0, 0.35, 6000.0, 0.0, 110.0))
            .falls(&[2], (1.0, 700.0, 0.2, 3500.0, 0.0, 110.0))
            .falls(&[3], (1.0, 600.0, 0.0, 600.0, 0.0, 90.0))
            .falls(&[4, 5], (3.0, 4500.0, 0.0, 4500.0, 0.0, 110.0))
            .falls(&[6], (1.0, 200.0, 0.0, 200.0, 0.0, 60.0))
            .each(&[1, 2, 3, 4, 5], "rate", 0.3)
            .plays(BASS),
        new("Round Bass", "Two pairs, two sines")
            .heard(1, 1.0, 0.0, 0.3)
            .bends(2, 1.0, 1.6, 0.4)
            .heard(3, 2.0, -17.0, 0.5)
            .bends(4, 1.0, 1.0, 0.45)
            .falls(&[1], (4.0, 5000.0, 0.6, 9000.0, 0.45, 120.0))
            .falls(&[2], (4.0, 1800.0, 0.5, 9000.0, 0.35, 120.0))
            .falls(&[3, 4], (3.0, 900.0, 0.3, 5000.0, 0.2, 100.0))
            .each(&[1, 2, 3, 4], "rate", 0.2)
            .plays(BASS),
    ]
}
