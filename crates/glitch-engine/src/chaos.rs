//! Chaos: an auto-player that fires pads on a beat grid.
//!
//! Whether a step fires, which pad it fires and for how many steps all come from a hash of the
//! seed, the step number and the lane, and nothing else. So the same seed gives the same
//! glitches at the same song positions on every playback, however playback got there.

/// Independent players: lane 0 fires with the Chaos chance, lane 1 with its square.
pub(crate) const LANES: usize = 2;
/// Chance of a firing lasting at most 1, 2, 3 and 4 steps (50, 25, 15, 10 %).
const LENGTHS: [f64; 4] = [0.5, 0.75, 0.9, 1.0];

/// One firing: `pad` started on step `step`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Firing {
    pub pad: usize,
    pub step: i64,
}

/// What each lane plays on step `k`, given the Chaos amount (0..=1) and the pads it may fire
/// (bit i: pad i).
pub(crate) fn lanes(seed: u32, k: i64, chaos: f32, eligible: u32) -> [Option<Firing>; LANES] {
    let chance = f64::from(chaos);
    [lane(seed, k, 0, chance, eligible), lane(seed, k, 1, chance * chance, eligible)]
}

/// The most recent firing among steps `k - 3..=k` that still lasts on step `k`.
fn lane(seed: u32, k: i64, lane: u64, chance: f64, eligible: u32) -> Option<Firing> {
    if eligible == 0 || chance.is_nan() || chance <= 0.0 {
        return None;
    }
    (0..LENGTHS.len() as i64).find_map(|back| {
        let step = k.wrapping_sub(back);
        let fires = unit(hash(seed, step, lane, 0)) < chance;
        (fires && length(seed, step, lane) > back).then(|| Firing { pad: pick(seed, step, lane, eligible), step })
    })
}

/// How many steps a firing on `step` lasts, 1..=4.
fn length(seed: u32, step: i64, lane: u64) -> i64 {
    let u = unit(hash(seed, step, lane, 1));
    LENGTHS.iter().position(|&p| u < p).unwrap_or(LENGTHS.len() - 1) as i64 + 1
}

/// One of the `eligible` pads, each as likely.
fn pick(seed: u32, step: i64, lane: u64, eligible: u32) -> usize {
    let n = hash(seed, step, lane, 2) % u64::from(eligible.count_ones());
    let mut bits = eligible;
    for _ in 0..n {
        bits &= bits - 1;
    }
    bits.trailing_zeros() as usize
}

/// A well-mixed 64-bit number for (`seed`, `step`, `lane`, `what`).
fn hash(seed: u32, step: i64, lane: u64, what: u64) -> u64 {
    let h = mix(u64::from(seed) ^ 0x243F_6A88_85A3_08D3);
    let h = mix(h ^ step as u64);
    mix(h ^ (lane << 32 | what))
}

/// SplitMix64's finaliser.
fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 0..1.
fn unit(h: u64) -> f64 {
    (h >> 11) as f64 / (1u64 << 53) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: u32 = (1 << 24) - 1;

    #[test]
    fn the_same_step_always_plays_the_same_and_seeds_differ() {
        let run = |seed: u32| (-50..2000).map(|k| lanes(seed, k, 0.5, ALL)).collect::<Vec<_>>();
        assert_eq!(run(7), run(7));
        assert_ne!(run(7), run(8));
        // Evaluated in any order, a step gives the same answer.
        let forward = run(3);
        for (i, k) in (-50..2000).rev().enumerate() {
            assert_eq!(lanes(3, k, 0.5, ALL), forward[forward.len() - 1 - i]);
        }
    }

    #[test]
    fn nothing_fires_without_chance_or_pads() {
        for k in 0..1000 {
            assert_eq!(lanes(1, k, 0.0, ALL), [None, None]);
            assert_eq!(lanes(1, k, 1.0, 0), [None, None]);
            assert_eq!(lanes(1, k, f32::NAN, ALL), [None, None]);
        }
    }

    #[test]
    fn every_step_fires_at_full_chance() {
        for k in 0..1000 {
            for f in lanes(5, k, 1.0, ALL) {
                assert_eq!(f.map(|f| f.step), Some(k));
            }
        }
    }

    #[test]
    fn lengths_and_picks_have_the_designed_odds() {
        let n = 200_000;
        let mut lengths = [0usize; 4];
        let mut picks = [0usize; 24];
        for k in 0..n {
            lengths[length(9, k, 0) as usize - 1] += 1;
            picks[pick(9, k, 1, 0b1010_0000_0000_0000_0110_0001)] += 1;
        }
        for (got, want) in lengths.iter().zip([0.5, 0.25, 0.15, 0.1]) {
            assert!((*got as f64 / n as f64 - want).abs() < 0.01, "{lengths:?}");
        }
        for (pad, &count) in picks.iter().enumerate() {
            if [0, 5, 6, 21, 23].contains(&pad) {
                assert!((count as f64 / n as f64 - 0.2).abs() < 0.01, "{picks:?}");
            } else {
                assert_eq!(count, 0, "pad {pad} is not eligible");
            }
        }
    }

    #[test]
    fn a_firing_lasts_its_length_unless_a_newer_one_takes_over() {
        let (seed, chance) = (11, 0.3);
        for k in 0..5000i64 {
            let Some(f) = lane(seed, k, 0, chance, ALL) else { continue };
            assert!((k - 3..=k).contains(&f.step));
            assert!(length(seed, f.step, 0) > k - f.step, "step {k}");
            // Nothing newer fires that still lasts.
            for step in f.step + 1..=k {
                let lasts = unit(hash(seed, step, 0, 0)) < chance && length(seed, step, 0) > k - step;
                assert!(!lasts, "step {k}");
            }
        }
        // The share of steps a lane plays grows with the chance; lane 1 plays less.
        let share = |lane_index: usize, chaos: f32| {
            (0..20_000).filter(|&k| lanes(2, k, chaos, ALL)[lane_index].is_some()).count() as f64 / 20_000.0
        };
        assert!(share(0, 0.2) < share(0, 0.5) && share(0, 0.5) < share(0, 0.9));
        assert!(share(1, 0.5) < share(0, 0.5));
    }
}
