//! What the effect knows about time and keys: repeat lengths and the key layout.

/// Repeat lengths the effect knows, longest first: (label, length in beats; a beat is a quarter
/// note).
pub const DIVISIONS: [(&str, f64); 21] = [
    ("2/1", 8.0),
    ("1/1", 4.0),
    ("1/2D", 3.0),
    ("1/2", 2.0),
    ("1/4D", 1.5),
    ("1/2T", 4.0 / 3.0),
    ("1/4", 1.0),
    ("1/8D", 0.75),
    ("1/4T", 2.0 / 3.0),
    ("1/8", 0.5),
    ("1/16D", 0.375),
    ("1/8T", 1.0 / 3.0),
    ("1/16", 0.25),
    ("1/32D", 0.1875),
    ("1/16T", 1.0 / 6.0),
    ("1/32", 0.125),
    ("1/32T", 1.0 / 12.0),
    ("1/64", 0.0625),
    ("1/64T", 1.0 / 24.0),
    ("1/128", 0.03125),
    ("1/256", 0.015625),
];

/// "Refresh" choices: grab new audio every N repeats; 0 = never.
pub const REFRESH: [u32; 9] = [0, 1, 2, 3, 4, 6, 8, 12, 16];

/// "Snap" choices in beats; 0 = off.
pub const SNAPS: [(&str, f64); 7] =
    [("Off", 0.0), ("1/32", 0.125), ("1/16", 0.25), ("1/8", 0.5), ("1/4", 1.0), ("1/2", 2.0), ("1 bar", 4.0)];

/// Number of rate keys.
pub const RATE_KEYS: usize = 12;

/// The modifier keys, in key order from [`Layout::mod_base`].
pub const MODIFIERS: [&str; 6] = ["Reverse", "Half speed", "Double speed", "Fresh", "Chop", "Brake"];

/// Indices into [`MODIFIERS`].
pub const REVERSE: usize = 0;
pub const HALF_SPEED: usize = 1;
pub const DOUBLE_SPEED: usize = 2;
pub const FRESH: usize = 3;
pub const CHOP: usize = 4;
pub const BRAKE: usize = 5;

/// Which keys do what. Small and `Copy`, so it is handed to the audio thread by value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// First of the 6 modifier keys (in [`MODIFIERS`] order). Default 24 (C1).
    pub mod_base: u8,
    /// First of the [`RATE_KEYS`] rate keys. Default 36 (C2).
    pub rate_base: u8,
    /// Division index (into [`DIVISIONS`]) of each rate key.
    pub rates: [u8; RATE_KEYS],
    /// Keys from here up are tone keys: the repeat period is one cycle of the key's pitch
    /// (A4 = 440 Hz at key 69), so the repeats buzz at that note. Default 48 (C3).
    pub tone_base: u8,
}

impl Default for Layout {
    fn default() -> Self {
        // 1/1, 1/2, 1/2T, 1/4, 1/4T, 1/8, 1/8T, 1/16, 1/16T, 1/32, 1/32T, 1/64
        Self { mod_base: 24, rate_base: 36, rates: [1, 3, 5, 6, 8, 9, 11, 12, 14, 15, 16, 17], tone_base: 48 }
    }
}

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Index into [`MODIFIERS`].
    Modifier(usize),
    /// Repeats at this division (index into [`DIVISIONS`]).
    Rate(usize),
    /// Repeats at the key's pitch period.
    Tone,
}

impl Layout {
    /// The role of `key`, if any. Where zones overlap, modifiers win over rates, and rates over
    /// tones. Keys above 127 have no role.
    pub fn role(&self, key: u8) -> Option<Role> {
        if key > 127 {
            return None;
        }
        let index = |base: u8, len: usize| key.checked_sub(base).map(usize::from).filter(|&i| i < len);
        if let Some(i) = index(self.mod_base, MODIFIERS.len()) {
            return Some(Role::Modifier(i));
        }
        if let Some(i) = index(self.rate_base, RATE_KEYS) {
            return Some(Role::Rate(usize::from(self.rates[i]).min(DIVISIONS.len() - 1)));
        }
        (key >= self.tone_base).then_some(Role::Tone)
    }
}

/// Frequency in Hz of MIDI key `key` (A4 = 440 Hz at key 69).
pub fn key_hz(key: u8) -> f64 {
    440.0 * ((f64::from(key) - 69.0) / 12.0).exp2()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_are_ordered_and_labelled() {
        assert!(DIVISIONS.windows(2).all(|w| w[0].1 > w[1].1), "longest first");
        assert!(SNAPS.windows(2).all(|w| w[0].1 < w[1].1));
        let labels: Vec<&str> = Layout::default().rates.iter().map(|&d| DIVISIONS[usize::from(d)].0).collect();
        assert_eq!(labels, ["1/1", "1/2", "1/2T", "1/4", "1/4T", "1/8", "1/8T", "1/16", "1/16T", "1/32", "1/32T", "1/64"]);
        assert_eq!(MODIFIERS[REVERSE], "Reverse");
        assert_eq!(MODIFIERS[BRAKE], "Brake");
    }

    #[test]
    fn default_layout_roles() {
        let layout = Layout::default();
        assert_eq!(layout.role(23), None);
        assert_eq!(layout.role(24), Some(Role::Modifier(0)));
        assert_eq!(layout.role(29), Some(Role::Modifier(5)));
        assert_eq!(layout.role(30), None, "between the modifiers and the rates");
        assert_eq!(layout.role(36), Some(Role::Rate(1)));
        assert_eq!(layout.role(47), Some(Role::Rate(17)));
        assert_eq!(layout.role(48), Some(Role::Tone));
        assert_eq!(layout.role(127), Some(Role::Tone));
        assert_eq!(layout.role(128), None);
        assert_eq!(layout.role(255), None);
    }

    #[test]
    fn overlapping_zones_prefer_modifiers_then_rates_then_tones() {
        let layout = Layout { mod_base: 40, rate_base: 36, tone_base: 0, rates: [99; RATE_KEYS] };
        assert_eq!(layout.role(35), Some(Role::Tone));
        assert_eq!(layout.role(36), Some(Role::Rate(DIVISIONS.len() - 1)), "out-of-range divisions are clamped");
        assert_eq!(layout.role(40), Some(Role::Modifier(0)));
        assert_eq!(layout.role(45), Some(Role::Modifier(5)));
        assert_eq!(layout.role(46), Some(Role::Rate(DIVISIONS.len() - 1)));
        assert_eq!(layout.role(48), Some(Role::Tone));
    }

    #[test]
    fn key_frequencies() {
        assert_eq!(key_hz(69), 440.0);
        assert!((key_hz(60) - 261.6256).abs() < 1e-3);
        assert_eq!(key_hz(81), 880.0);
    }
}
