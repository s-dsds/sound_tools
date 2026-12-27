//! Repairing by hand: redrawing what was damaged from what surrounds it, smoothing, the pencil.

use crate::{linear, Channels, Sound};
use std::ops::Range;

/// Gaps up to this length are bridged by a curve.
const CURVE: usize = 2;
/// Fewest and most neighbours each sample is predicted from.
const ORDER: Range<usize> = 64..128;
/// Least surroundings looked at on each side, in frames.
const AROUND: usize = 2048;

/// Redraws the range from what surrounds it: a click, a dropout, a bad splice goes. Up to two frames get
/// a cubic curve, more are predicted from both sides. In music the repair of a few frames cannot be told
/// from the original and one of a few milliseconds is close; steady tones hold for much longer, and
/// anything else fades towards silence in the middle. Does nothing if the range is the whole sound.
pub fn repair(sound: &mut Sound, range: Range<usize>, channels: Channels) {
    let range = sound.clamp(range);
    for (c, channel) in sound.channels.iter_mut().enumerate() {
        if channels.has(c) {
            redraw(channel, range.clone());
        }
    }
}

pub(crate) fn redraw(x: &mut [f32], range: Range<usize>) {
    if range.is_empty() || range.len() == x.len() {
        return;
    }
    if range.len() > CURVE {
        // Three weights per missing sample and two more, as the paper has it, within reason.
        let order = (3 * range.len() + 2).clamp(ORDER.start, ORDER.end);
        let around = AROUND.max(2 * range.len());
        let from = range.start.saturating_sub(around);
        let to = (range.end + around).min(x.len());
        let order = order.min((to - from - range.len()) / 3);
        let mut near: Vec<f64> = x[from..to].iter().map(|v| f64::from(*v)).collect();
        let gap = range.start - from..range.end - from;
        if order >= 2 && linear::fill_gap(&mut near, gap.clone(), order) {
            x[range].iter_mut().zip(&near[gap]).for_each(|(v, n)| *v = *n as f32);
            return;
        }
    }
    curve(x, range);
}

/// The cubic through the two samples on each side; through fewer near the ends of the sound.
fn curve(x: &mut [f32], range: Range<usize>) {
    let before = range.start.saturating_sub(2)..range.start;
    let after = range.end..(range.end + 2).min(x.len());
    let near: Vec<(f64, f64)> = before.chain(after).map(|i| (i as f64, f64::from(x[i]))).collect();
    // With one side only, its last sample is held: a curve would run away.
    let one_sided = range.start == 0 || range.end == x.len();
    let held = if range.start == 0 { near[0].1 } else { near[near.len() - 1].1 };
    for i in range {
        let value = if one_sided {
            held
        } else {
            near.iter()
                .map(|(a, v)| near.iter().filter(|(b, _)| b != a).fold(*v, |p, (b, _)| p * (i as f64 - b) / (a - b)))
                .sum()
        };
        x[i] = value as f32;
    }
}

/// Takes the roughness out of the range: each frame becomes the mean of about `width` frames around it.
/// The ends stay where they are, so no step appears.
pub fn smooth(sound: &mut Sound, range: Range<usize>, channels: Channels, width: usize) {
    for channel in sound.view_mut(range, channels) {
        // Twice, for a rounder kernel without the ripple of a plain mean.
        for _ in 0..2 {
            let len = channel.len();
            let mut sums = Vec::with_capacity(len + 1);
            let mut sum = 0.0f64;
            sums.push(0.0);
            for v in channel.iter() {
                sum += f64::from(*v);
                sums.push(sum);
            }
            for (i, v) in channel.iter_mut().enumerate() {
                let reach = (width / 2).min(i).min(len - 1 - i);
                if reach > 0 {
                    *v = ((sums[i + reach + 1] - sums[i - reach]) / (2 * reach + 1) as f64) as f32;
                }
            }
        }
    }
}

/// The pencil: draws straight lines through `path`, points of frame and value in the order they were
/// drawn (going back draws over). One point sets one frame. Returns the frames that were touched.
pub fn draw(sound: &mut Sound, channels: Channels, path: &[(usize, f32)]) -> Range<usize> {
    let frames = sound.frames();
    let path: Vec<(usize, f32)> = path.iter().copied().filter(|p| p.1.is_finite()).collect();
    let touched = match (path.iter().map(|p| p.0).min(), path.iter().map(|p| p.0).max()) {
        (Some(low), Some(high)) => sound.clamp(low..high.saturating_add(1)),
        _ => return 0..0,
    };
    for channel in sound.view_mut(0..frames, channels) {
        for (i, &(at, value)) in path.iter().enumerate() {
            let (from, first) = path[i.saturating_sub(1)];
            let (low, high) = (from.min(at), from.max(at).min(frames.saturating_sub(1)));
            for frame in low..=high {
                let way = if from == at { 1.0 } else { from.abs_diff(frame) as f64 / from.abs_diff(at) as f64 };
                if let Some(v) = channel.get_mut(frame) {
                    *v = (f64::from(first) + (f64::from(value) - f64::from(first)) * way) as f32;
                }
            }
        }
    }
    touched
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals::*;

    /// How far a repair of the range is from the original, as a share of the original's RMS there.
    fn miss(original: &[f32], range: Range<usize>) -> f64 {
        let mut s = Sound::new(vec![original.to_vec(); 2], SR);
        let mut noise = Noise(9);
        for v in s.view_mut(range.clone(), Channels::ALL).flatten() {
            *v = noise.next() as f32;
        }
        repair(&mut s, range.clone(), Channels::LEFT);
        assert!(off_by(&s.channels[1][range.clone()], &original[range.clone()]) > 0.01, "the other channel is left");
        let x = &s.channels[0];
        assert!(x[..range.start] == original[..range.start] && x[range.end..] == original[range.end..]);
        let error: Vec<f32> = x[range.clone()].iter().zip(&original[range]).map(|(a, b)| a - b).collect();
        rms(&error) / rms(original)
    }

    #[test]
    fn a_gap_in_a_sine_is_redrawn_almost_exactly() {
        for hz in [55.0, 440.0, 5000.0] {
            let x = sine(hz, 0.5, 20_000);
            for (range, most) in [(9000..9010, 1e-3), (9000..9100, 1e-3), (9000..9500, 0.02), (300..340, 0.01), (19_900..19_930, 0.01)] {
                let off = miss(&x, range.clone());
                assert!(off < most, "{hz} Hz over {range:?}: {off}");
            }
        }
    }

    #[test]
    fn a_gap_in_music_is_redrawn_to_within_a_small_error() {
        for seed in 1..6 {
            let x = music(seed, 20_000);
            for (range, most) in [(9000..9008, 0.03), (9000..9040, 0.2), (9000..9150, 0.4)] {
                let off = miss(&x, range.clone());
                assert!(off < most, "{seed} over {range:?}: {off}");
            }
        }
    }

    #[test]
    fn one_or_two_frames_get_a_curve() {
        let x = sine(1000.0, 0.5, 100);
        assert!(miss(&x, 50..51) < 0.01 && miss(&x, 50..52) < 0.01);
        // A straight line stays one.
        let mut s = mono(vec![0.0, 0.1, 9.0, 9.0, 0.4, 0.5]);
        repair(&mut s, 2..4, Channels::ALL);
        assert!(off_by(&s.channels[0], &[0.0, 0.1, 0.2, 0.3, 0.4, 0.5]) < 1e-6);
    }

    #[test]
    fn gaps_at_the_ends_and_in_tiny_sounds_are_no_trouble() {
        let x = sine(440.0, 0.5, 5000);
        for range in [0..1, 0..30, 4970..5000, 4999..5000] {
            let mut s = mono(x.clone());
            s.view_mut(range.clone(), Channels::ALL).for_each(|c| c.fill(7.0));
            repair(&mut s, range.clone(), Channels::ALL);
            assert!(s.channels[0][range.clone()].iter().all(|v| v.abs() < 0.8), "{range:?}: {:?}", &s.channels[0][range.clone()]);
        }
        for (n, range) in [(0, 0..0), (1, 0..1), (5, 0..5), (4, 1..3), (6, 1..5), (3, 0..2), (12, 4..9), (100, 40..40)] {
            let mut s = mono(vec![0.5; n]);
            repair(&mut s, range.clone(), Channels::ALL);
            assert!(s.channels[0].iter().all(|v| (v - 0.5).abs() < 1e-3), "{n} {range:?}: {:?}", s.channels[0]);
        }
        let mut s = mono(vec![0.0; 3000]);
        s.channels[0][1500..1510].fill(1.0);
        repair(&mut s, 1500..1510, Channels::ALL);
        assert_eq!(s.channels[0], [0.0; 3000]);
    }

    #[test]
    fn smoothing_takes_roughness_and_leaves_the_ends_and_the_shape() {
        let slow = sine(20.0, 0.5, 5000);
        let mut noise = Noise(4);
        let rough: Vec<f32> = slow.iter().map(|v| v + 0.1 * noise.next() as f32).collect();
        let mut s = mono(rough.clone());
        smooth(&mut s, 1000..4000, Channels::ALL, 40);
        let x = &s.channels[0];
        assert!(x[..=1000] == rough[..=1000] && x[3999..] == rough[3999..]);
        let left: Vec<f32> = x[1100..3900].iter().zip(&slow[1100..]).map(|(a, b)| a - b).collect();
        assert!(rms(&left) < 0.02, "{}", rms(&left));
        let before = s.clone();
        for range in [0..0, 5..6, 5..7] {
            smooth(&mut s, range, Channels::ALL, 100);
        }
        smooth(&mut s, 0..5000, Channels::ALL, 1);
        assert_eq!(s, before);
    }

    #[test]
    fn the_pencil_draws_lines_through_its_path() {
        let mut s = mono(vec![9.0; 10]);
        assert_eq!(draw(&mut s, Channels::ALL, &[(2, 0.0), (6, 1.0), (4, 0.5)]), 2..7);
        assert_eq!(s.channels[0], [9.0, 9.0, 0.0, 0.25, 0.5, 0.75, 1.0, 9.0, 9.0, 9.0]);
        assert_eq!(draw(&mut s, Channels::ALL, &[(9, 0.1)]), 9..10);
        assert_eq!(s.channels[0][9], 0.1);
        assert_eq!(draw(&mut s, Channels::ALL, &[(8, 0.0), (12, 0.4)]), 8..10);
        assert!((s.channels[0][9] - 0.1).abs() < 1e-6);
        assert_eq!(draw(&mut s, Channels::ALL, &[]), 0..0);
        assert_eq!(draw(&mut mono(vec![]), Channels::ALL, &[(1, 1.0)]), 0..0);
    }
}
