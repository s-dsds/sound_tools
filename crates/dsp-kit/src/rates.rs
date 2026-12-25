//! Lengths of notes, for everything that follows the tempo.

/// Synced lengths, slowest first.
pub const RATE_LABELS: [&str; 21] = [
    "8 bars", "4 bars", "2 bars", "1/1", "1/2.", "1/1T", "1/2", "1/4.", "1/2T", "1/4", "1/8.", "1/4T", "1/8", "1/16.", "1/8T",
    "1/16", "1/32.", "1/16T", "1/32", "1/32T", "1/64",
];
/// The same in beats (quarter notes).
pub const RATE_BEATS: [f64; 21] = [
    32.0, 16.0, 8.0, 4.0, 3.0, 8.0 / 3.0, 2.0, 1.5, 4.0 / 3.0, 1.0, 0.75, 2.0 / 3.0, 0.5, 0.375, 1.0 / 3.0, 0.25, 0.1875,
    1.0 / 6.0, 0.125, 1.0 / 12.0, 0.0625,
];
pub const RATE_1_4: usize = 9;
pub const RATE_1_8: usize = 12;
pub const RATE_1_16: usize = 15;
