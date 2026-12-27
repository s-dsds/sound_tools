//! Every hit of a sound, with how much each stands out. [`crate::slice::transients`] answers for one
//! sensitivity at a time; here the search is done once, and a sensitivity only chooses among what
//! was found: turning it up adds hits and never takes one away, and lowers the bar steadily from the
//! strongest hit down to the faintest that can be told from noise.

use crate::slice::{attack_near, flux, FRAME, MEDIAN_FRAMES, MIN_GAP, OVERLAP, PEAK_FRAMES, PRE_ROLL};
use std::borrow::Cow;

/// Least rise over its surroundings, in dB, that counts as a hit at all.
const FAINTEST: f64 = 2.0;
/// The spectrum is looked at down to this far below its loudest bin, in dB.
const DEPTH: f64 = 80.0;
/// Hits this far below the loudest moment, in dB, do not count.
const QUIETEST: f64 = -60.0;
/// Above 1 the bar falls a little faster at first: a hit in the tail of a louder one rises less than
/// its loudness deserves, and should be there by the middle of the range.
const EASE: f64 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Onset {
    /// Just before the attack.
    pub frame: usize,
    /// How far the spectrum rises there over what is usual around it, in dB on average.
    pub strength: f64,
}

/// The hits of one sound, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Onsets {
    pub hits: Vec<Onset>,
}

impl Onsets {
    /// Finds the hits in the mix of `channels`. Of those closer together than 40 ms the one that
    /// stands out most counts; one in the first 40 ms is the start of the sound and not listed.
    pub fn find(channels: &[&[f32]], sample_rate: f64) -> Self {
        Self::find_while(channels, sample_rate, &|_| true).unwrap_or_default()
    }

    /// The same for a long sound: `go_on` is told the share done; None once it refuses.
    pub fn find_while(channels: &[&[f32]], sample_rate: f64, go_on: &dyn Fn(f64) -> bool) -> Option<Self> {
        let mono = mix(channels);
        let n = ((FRAME * sample_rate) as usize).next_power_of_two().clamp(256, 8192);
        let hop = n / OVERLAP;
        if mono.len() < n {
            return Some(Self::default());
        }
        let (score, energy) = flux(&mono, n, hop, DEPTH, go_on)?;
        let loudest = energy.iter().fold(0.0f64, |m, &v| m.max(v));
        if loudest <= 0.0 {
            return Some(Self::default());
        }
        let quietest = loudest * 10f64.powf(QUIETEST / 10.0);
        let pre_roll = (PRE_ROLL * sample_rate).round() as usize;
        let gap = (MIN_GAP * sample_rate).round() as usize;
        let mut found = Vec::new();
        let mut window: Vec<f64> = Vec::with_capacity(2 * MEDIAN_FRAMES + 1);
        let mut high: Vec<f32> = Vec::with_capacity(n + n / 2);
        for k in 1..score.len() {
            let near = k.saturating_sub(PEAK_FRAMES)..(k + PEAK_FRAMES + 1).min(score.len());
            if score[k] <= FAINTEST || near.clone().any(|j| score[j] > score[k] || (score[j] == score[k] && j < k)) {
                continue;
            }
            window.clear();
            window.extend_from_slice(&score[k.saturating_sub(MEDIAN_FRAMES)..(k + MEDIAN_FRAMES + 1).min(score.len())]);
            window.sort_by(f64::total_cmp);
            let strength = score[k] - window[window.len() / 2];
            if strength <= FAINTEST || energy[k].max(energy.get(k + 1).copied().unwrap_or(0.0)) < quietest {
                continue;
            }
            let frame = attack_near(&mono, &mut high, k * hop, n).saturating_sub(pre_roll);
            if frame >= gap {
                found.push(Onset { frame, strength });
            }
        }
        // The strongest first, so that what is kept does not depend on the sensitivity.
        found.sort_by(|a, b| b.strength.total_cmp(&a.strength).then(a.frame.cmp(&b.frame)));
        let mut hits: Vec<Onset> = Vec::new();
        for hit in found {
            let at = hits.partition_point(|h| h.frame < hit.frame);
            let clear = |other: Option<&Onset>| other.map_or(true, |o| o.frame.abs_diff(hit.frame) >= gap);
            if clear(hits.get(at)) && clear(at.checked_sub(1).and_then(|i| hits.get(i))) {
                hits.insert(at, hit);
            }
        }
        Some(Self { hits })
    }

    /// Where the slices begin at a `sensitivity` from 0 (only the strongest hits) to 1 (all of them).
    /// Always begins with 0, like [`crate::slice::transients`].
    pub fn cuts(&self, sensitivity: f32) -> Vec<usize> {
        let s = f64::from(if sensitivity.is_finite() { sensitivity.clamp(0.0, 1.0) } else { 0.5 });
        let strongest = self.hits.iter().fold(FAINTEST, |m, h| m.max(h.strength));
        let bar = FAINTEST + (strongest - FAINTEST) * (1.0 - s).powf(EASE);
        std::iter::once(0).chain(self.hits.iter().filter(|h| h.strength >= bar).map(|h| h.frame)).collect()
    }
}

/// The mix of the channels (the channel itself if there is one).
fn mix<'a>(channels: &[&'a [f32]]) -> Cow<'a, [f32]> {
    if let [only] = channels {
        return Cow::Borrowed(only);
    }
    let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
    let scale = 1.0 / channels.len().max(1) as f32;
    Cow::Owned((0..frames).map(|i| channels.iter().map(|c| c[i]).sum::<f32>() * scale).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 44_100.0;

    fn ms(t: f64) -> usize {
        (t * 1e-3 * SR).round() as usize
    }

    /// Noise bursts at the given times (ms) and levels (dB), over a floor of noise at `floor` dB.
    fn bursts(length: f64, hits: &[(f64, f64)], floor: f64) -> Vec<f32> {
        let mut seed = 7u64;
        let mut noise = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 40) as f64 / (1u64 << 23) as f64 - 1.0
        };
        let mut x: Vec<f32> = (0..ms(length)).map(|_| (noise() * 10f64.powf(floor / 20.0)) as f32).collect();
        for &(at, db) in hits {
            for (i, v) in x[ms(at)..].iter_mut().enumerate().take(ms(180.0)) {
                *v += (noise() * 10f64.powf(db / 20.0) * (-(i as f64) / (0.03 * SR)).exp()) as f32;
            }
        }
        x
    }

    #[test]
    fn all_the_hits_of_a_plain_loop_are_there_at_half_sensitivity() {
        let hits: Vec<(f64, f64)> = (1..12).map(|i| (i as f64 * 200.0, [0.0, -8.0, -3.0][i % 3])).collect();
        let x = bursts(2600.0, &hits, -70.0);
        let cuts = Onsets::find(&[&x], SR).cuts(0.5);
        assert_eq!(cuts[0], 0);
        assert_eq!(cuts.len(), hits.len() + 1, "{cuts:?}");
        for (cut, hit) in cuts[1..].iter().zip(&hits) {
            assert!(*cut <= ms(hit.0) && *cut + ms(3.0) >= ms(hit.0), "{cut} for {}", ms(hit.0));
        }
    }

    #[test]
    fn turning_the_sensitivity_up_adds_hits_evenly_and_takes_none_away() {
        // Twenty hits, each 2 dB quieter than another, in mixed order.
        let hits: Vec<(f64, f64)> = (0..20).map(|i| (200.0 + 200.0 * i as f64, -2.0 * ((i * 7) % 20) as f64)).collect();
        let x = bursts(4400.0, &hits, -75.0);
        let onsets = Onsets::find(&[&x], SR);
        let mut last: Vec<usize> = Vec::new();
        let mut counts = Vec::new();
        for step in 0..=10 {
            let cuts = onsets.cuts(step as f32 / 10.0);
            assert!(last.iter().all(|c| cuts.contains(c)), "a hit was lost at {step}");
            counts.push(cuts.len());
            last = cuts;
        }
        assert_eq!(counts[0], 2, "the start and the strongest");
        assert!(counts[10] >= 21, "{counts:?}");
        let most = counts[..9].windows(2).map(|w| w[1] - w[0]).max().unwrap();
        assert!(most <= 6, "one step of ten brings in {most} of 20: {counts:?}");
        assert!(counts[5] > 7 && counts[5] < counts[10], "the middle is neither end: {counts:?}");
    }

    #[test]
    fn of_two_hits_close_together_the_one_that_stands_out_counts() {
        let x = bursts(1000.0, &[(300.0, -60.0), (325.0, 0.0), (600.0, 0.0), (625.0, -10.0)], -70.0);
        let cuts = Onsets::find(&[&x, &x], SR).cuts(1.0);
        let near = |at: f64| cuts.iter().any(|&c| c <= ms(at) && c + ms(3.0) >= ms(at));
        assert!(near(325.0) && near(600.0) && !near(300.0) && !near(625.0), "{cuts:?}");
        assert!(cuts.windows(2).all(|w| w[1] - w[0] >= ms(40.0)));
    }

    #[test]
    fn a_long_search_tells_how_far_it_is_and_stops_when_told() {
        let x = bursts(20_000.0, &[(300.0, 0.0), (15_000.0, 0.0)], -70.0);
        let told = std::cell::Cell::new(0);
        let found = Onsets::find_while(&[&x], SR, &|p| {
            told.set(told.get() + 1);
            p > 0.0 && p <= 1.0
        });
        assert_eq!(found, Some(Onsets::find(&[&x], SR)));
        assert!(told.get() > 0 && found.unwrap().hits.len() >= 2);
        assert_eq!(Onsets::find_while(&[&x], SR, &|_| false), None);
    }

    #[test]
    fn silence_steady_tones_and_very_short_sounds_are_one_slice() {
        let tone: Vec<f32> = (0..50_000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        for x in [&[][..], &[0.3; 100], &[0.0; 50_000], &[0.3; 50_000], &tone] {
            assert_eq!(Onsets::find(&[x], SR).cuts(1.0), [0]);
        }
        assert_eq!(Onsets::find(&[], SR).cuts(f32::NAN), [0]);
    }
}
