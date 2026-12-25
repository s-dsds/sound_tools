//! Chance that is not: the same place always gives the same number.

/// SplitMix64's finaliser.
const fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A die for one place (a step of the song, a stroke of the hand) and one take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dice(u64);

impl Dice {
    pub const fn new(seed: u32, place: i64) -> Self {
        Self(mix(mix(seed as u64 ^ 0x243F_6A88_85A3_08D3) ^ place as u64))
    }
    /// 0..1, for the question `what`; each question has its own answer.
    pub fn unit(self, what: u32) -> f32 {
        // 24 bits: all a f32 below 1 can hold.
        (mix(self.0 ^ u64::from(what)) >> 40) as f32 / (1u32 << 24) as f32
    }
    /// -1..1, mostly near 0, as people miss.
    pub fn miss(self, what: u32) -> f32 {
        let h = Self(mix(self.0 ^ u64::from(what)));
        h.unit(1) + h.unit(2) - 1.0
    }
    /// Whether something happens that does so `chance` (0..=1) of the time.
    pub fn happens(self, what: u32, chance: f32) -> bool {
        self.unit(what) < chance
    }
    pub fn below(self, what: u32, n: usize) -> usize {
        ((self.unit(what) * n as f32) as usize).min(n.saturating_sub(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dice_are_fair_and_never_forget() {
        let n = 20_000;
        let throws: Vec<f32> = (0..n).map(|k| Dice::new(3, k - 100).unit(7)).collect();
        let mean = throws.iter().sum::<f32>() / n as f32;
        assert!((mean - 0.5).abs() < 0.01 && throws.iter().all(|x| (0.0..1.0).contains(x)), "{mean}");
        assert_eq!(throws[500], Dice::new(3, 400).unit(7));
        assert_ne!(throws[500], Dice::new(4, 400).unit(7));
        assert_ne!(throws[500], Dice::new(3, 400).unit(8));
        let misses: Vec<f32> = (0..n).map(|k| Dice::new(3, k).miss(7)).collect();
        assert!(misses.iter().sum::<f32>().abs() / (n as f32) < 0.01 && misses.iter().all(|x| x.abs() <= 1.0));
    }
}
