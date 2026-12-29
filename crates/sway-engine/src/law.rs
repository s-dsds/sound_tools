//! How loud the dry sound and what moves are, for every kind and mix.

use crate::params::*;
use crate::Settings;

/// Gains of the dry sound, and of what moves: `mid` on both sides, `side` left and, turned over, right. Only the voices of
/// chorus and ensemble have a `side`; the other kinds differ left and right by themselves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gains {
    pub dry: f64,
    pub mid: f64,
    pub side: f64,
}

/// What all voices together may take from the sum of both sides at a mix of a half: 1 - 0.5 is 6 dB.
const TAKEN: f64 = 0.5;
/// The part that is different left and right, for each voice at full width.
const APART: [f64; 2] = [0.4, 0.32];
/// Dry and moving at a half each: the notches go all the way down, the peaks 1.5 dB up.
const LEAST: f64 = 0.84;

pub fn gains(s: &Settings) -> Gains {
    let mix = s.get(MIX);
    match s.choice(KIND) {
        kind @ (CHORUS | ENSEMBLE) => {
            // Up to a half the dry sound stays whole and voices come to it. The width never touches the sum of both
            // sides: what it adds left is taken away right. From there on the dry sound goes, until the voices alone are
            // as loud as it was.
            let count = [4.0, 6.0][kind];
            let (part, only) = ((2.0 * mix).min(1.0), (2.0 * mix - 1.0).max(0.0));
            let alone = (0.5f64 / count).sqrt();
            let to = |from: f64| part * from + only * (alone - from);
            Gains { dry: 1.0 - only, mid: to(TAKEN / count), side: to(APART[kind]) * s.get(WIDTH) }
        }
        _ => {
            let dry = 1.0 - mix;
            let whole = dry.hypot(mix).max(LEAST);
            Gains { dry: dry / whole, mid: mix / whole * (1.0 - s.back() * s.back()).sqrt(), side: 0.0 }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_added_at_none_and_the_voices_alone_are_as_loud_as_the_sound() {
        for kind in 0..KINDS.len() {
            let s = Settings::default().with(KIND, kind as f32).with(WIDTH, 1.0);
            let g = gains(&s.with(MIX, 0.0));
            assert!(g.dry == 1.0 / 1.0f64.max(LEAST) && g.mid == 0.0 && g.side == 0.0, "{g:?}");
            let g = gains(&s.with(MIX, 1.0));
            let count = [4.0, 6.0, 1.0, 1.0, 1.0][kind];
            assert!(g.dry == 0.0 && (count * (g.mid * g.mid + g.side * g.side) - 1.0).abs() < 1e-12, "{g:?}");
        }
    }
}
