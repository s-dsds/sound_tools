//! Finding places in a sound: zero crossings, loop ends, silences; and making a loop seamless.

use crate::{from_db, mixed, share, Channels, Sound};
use std::ops::Range;

/// On which side of a frame to look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Before the frame, not at it: pressing the key again goes on.
    Before,
    After,
    /// The nearest, or the frame itself.
    Around,
}

/// Which way the wave crosses zero. Cutting always at the same one keeps a wave going up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Slope {
    #[default]
    Any,
    Rising,
    Falling,
}

/// The nearest place to cut without a click: a frame before which the mix of the channels has the other
/// sign (or from which on it leaves a silence).
pub fn zero_crossing(sound: &Sound, channels: Channels, frame: usize, side: Side, slope: Slope) -> Option<usize> {
    let view = sound.view(sound.all(), channels);
    let frames = sound.frames();
    if view.is_empty() {
        return None;
    }
    let crosses = |i: usize| {
        let (a, b) = (mixed(&view, i - 1), mixed(&view, i));
        let from_silence = a == 0.0 && b > 0.0 && (i < 2 || mixed(&view, i - 2) == 0.0);
        let rising = (a < 0.0 && b >= 0.0) || from_silence;
        let falling = a >= 0.0 && b < 0.0;
        match slope {
            Slope::Any => rising || falling,
            Slope::Rising => rising,
            Slope::Falling => falling,
        }
    };
    let before = || (1..frame.min(frames)).rev().find(|&i| crosses(i));
    let after = |from: usize| (from.max(1)..frames).find(|&i| crosses(i));
    match side {
        Side::Before => before(),
        Side::After => after(frame.saturating_add(1)),
        Side::Around => {
            let frame = frame.min(frames);
            let silent = |i: usize| view.iter().all(|c| c[i] == 0.0);
            if frame > 0 && frame < frames && (crosses(frame) || (silent(frame - 1) && silent(frame))) {
                return Some(frame);
            }
            // Outwards on both sides at once, not to run through a long recording for a near one.
            (1..=frames).find_map(|d| {
                let low = frame.checked_sub(d).filter(|&i| i >= 1 && crosses(i));
                low.or_else(|| Some(frame + d).filter(|&i| i < frames && crosses(i)))
            })
        }
    }
}

/// A possible end of a loop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopEnd {
    /// The first frame after the loop.
    pub end: usize,
    /// How badly the wave goes on from there at the loop's start: 0 is a perfect match, 1 none.
    pub error: f64,
}

/// Seconds compared on each side of the seam.
const SEAM: f64 = 0.015;
/// Points compared in the first pass.
const ROUGH: usize = 128;

/// Looks for the ends within `reach` frames of `near` at which a loop beginning at `start` closes best,
/// by comparing the wave around the end with the wave around the start. Up to `count` of them, the best
/// first; of equally good ones the nearest to `near` first. A loop from frame 0 needs some sound after its
/// end to compare.
pub fn loop_ends(sound: &Sound, start: usize, near: usize, reach: usize, count: usize) -> Vec<LoopEnd> {
    let frames = sound.frames();
    let seam = ((SEAM * sound.sample_rate) as usize).max(2);
    let view = sound.view(sound.all(), Channels::ALL);
    let places = near.saturating_sub(reach).max(start + 1)..near.saturating_add(reach).saturating_add(1).min(frames + 1);
    if start >= frames || places.is_empty() || count == 0 {
        return Vec::new();
    }
    let left = seam.min(start);
    // The share of the energy on both sides that does not match, or None with too little to compare.
    let error = |end: usize, step: usize| {
        let right = seam.min(frames - end);
        if left + right < (seam / 2).min(frames / 4).max(1) {
            return None;
        }
        let (mut differ, mut power) = (0.0f64, 0.0f64);
        for c in &view {
            let (a, b) = (&c[start - left..start + right], &c[end - left..end + right]);
            for (a, b) in a.iter().step_by(step).zip(b.iter().step_by(step)) {
                differ += f64::from(a - b).powi(2);
                power += f64::from(a * a + b * b);
            }
        }
        // A match of nothing with nothing is a match.
        Some(if power > 0.0 { (differ / power).min(1.0) } else { 0.0 })
    };
    let step = (2 * seam / ROUGH).max(1);
    let mut rough = vec![f64::INFINITY; places.len()];
    let work = |at: usize, block: &mut [f64]| {
        for (i, e) in block.iter_mut().enumerate() {
            *e = error(places.start + at + i, step).unwrap_or(f64::INFINITY);
        }
    };
    // Never cancelled: it is always told to go on.
    let _ = share::fill(&mut rough, 4096, &work, &|_| true);

    let far = |end: usize| 1e-3 * end.abs_diff(near) as f64 / reach.max(1) as f64;
    let rank = |l: &LoopEnd| l.error + far(l.end);
    let mut ends: Vec<LoopEnd> = (0..rough.len())
        .filter(|&i| rough[i].is_finite() && (i == 0 || rough[i] <= rough[i - 1]) && rough.get(i + 1).map_or(true, |n| rough[i] <= *n))
        .map(|i| LoopEnd { end: places.start + i, error: rough[i] })
        .collect();
    ends.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
    ends.truncate(8 * count.max(4));
    // The best few again, with every point compared.
    for l in &mut ends {
        let close = l.end.saturating_sub(step).max(places.start)..(l.end + step + 1).min(places.end);
        let exact = close.filter_map(|end| error(end, 1).map(|error| LoopEnd { end, error }));
        if let Some(best) = exact.min_by(|a, b| rank(a).total_cmp(&rank(b))) {
            *l = best;
        }
    }
    ends.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
    let mut kept: Vec<LoopEnd> = Vec::new();
    for l in ends {
        if kept.len() < count && kept.iter().all(|k| k.end.abs_diff(l.end) > step.max(4)) {
            kept.push(l);
        }
    }
    kept
}

/// Makes the loop `range` seamless: its last frames fade into the ones that lead up to its start, so
/// that jumping back goes on without a step. At most `frames`, and no more than there are before the
/// start or in the loop. Returns how many were faded; 0 means the loop starts too early for it.
pub fn crossfade_loop(sound: &mut Sound, range: Range<usize>, frames: usize) -> usize {
    let range = sound.clamp(range);
    let n = frames.min(range.start).min(range.len());
    let (from, to) = (range.start - n, range.end - n);
    // Alike waves add up, unlike ones only in power: how alike they are says how much to make up for.
    let (mut both, mut a2, mut b2) = (0.0f64, 0.0f64, 0.0f64);
    for c in &sound.channels {
        for (a, b) in c[to..range.end].iter().zip(&c[from..range.start]) {
            both += f64::from(a * b);
            a2 += f64::from(a * a);
            b2 += f64::from(b * b);
        }
    }
    let alike = if a2 > 0.0 && b2 > 0.0 { (both / (a2 * b2).sqrt()).clamp(0.0, 1.0) } else { 1.0 };
    for c in &mut sound.channels {
        for i in 0..n {
            // The last frame is the one before the start itself.
            let t = (i + 1) as f64 / n as f64;
            let power = ((1.0 - t).powi(2) + t * t + 2.0 * alike * t * (1.0 - t)).sqrt();
            c[to + i] = ((f64::from(c[to + i]) * (1.0 - t) + f64::from(c[from + i]) * t) / power) as f32;
        }
    }
    n
}

/// The regions of the range where every channel stays at or below `db` for `shortest` frames or more.
pub fn silences(sound: &Sound, range: Range<usize>, db: f64, shortest: usize) -> Vec<Range<usize>> {
    let range = sound.clamp(range);
    let level = from_db(db) as f32;
    let view = sound.view(range.clone(), Channels::ALL);
    let mut found = Vec::new();
    let mut start = 0;
    for i in 0..=range.len() {
        if i == range.len() || view.iter().any(|c| c[i].abs() > level) {
            if i - start >= shortest.max(1) {
                found.push(range.start + start..range.start + i);
            }
            start = i + 1;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals::*;

    #[test]
    fn zero_crossings_are_found_on_the_side_and_slope_asked_for() {
        // Period 100, a little off phase: rises through zero at 100 k + 1, falls at 100 k + 51.
        let s = mono((0..1000).map(|i| ((i as f64 - 0.5) / 100.0 * std::f64::consts::TAU).sin() as f32).collect());
        let at = |frame, side, slope| zero_crossing(&s, Channels::ALL, frame, side, slope);
        assert_eq!(at(230, Side::Before, Slope::Any), Some(201));
        assert_eq!(at(230, Side::After, Slope::Any), Some(251));
        assert_eq!(at(230, Side::Around, Slope::Any), Some(251));
        assert_eq!(at(210, Side::Around, Slope::Any), Some(201));
        assert_eq!(at(230, Side::After, Slope::Rising), Some(301));
        assert_eq!(at(230, Side::Before, Slope::Falling), Some(151));
        assert_eq!(at(201, Side::Around, Slope::Any), Some(201));
        // From a crossing, on to the next one.
        assert_eq!(at(201, Side::Before, Slope::Any), Some(151));
        assert_eq!(at(201, Side::After, Slope::Any), Some(251));
        // Around the ends.
        assert_eq!(at(0, Side::Before, Slope::Any), None);
        assert_eq!(at(0, Side::After, Slope::Rising), Some(1));
        assert_eq!(at(5000, Side::Before, Slope::Any), Some(951));
        assert_eq!(at(5000, Side::Around, Slope::Any), Some(951));
        assert_eq!(at(999, Side::After, Slope::Any), None);
    }

    #[test]
    fn silence_is_a_good_place_to_cut_and_so_is_its_end() {
        let mut x = vec![0.0; 100];
        x.extend(vec![0.5; 100]);
        let s = Sound::new(vec![x.clone(), x], SR);
        assert_eq!(zero_crossing(&s, Channels::ALL, 40, Side::Around, Slope::Any), Some(40));
        assert_eq!(zero_crossing(&s, Channels::ALL, 40, Side::After, Slope::Any), Some(100));
        assert_eq!(zero_crossing(&s, Channels::only(7), 40, Side::Around, Slope::Any), None);
        assert_eq!(zero_crossing(&mono(vec![]), Channels::ALL, 4, Side::Around, Slope::Any), None);
    }

    #[test]
    fn the_loop_finder_finds_the_period() {
        // A wave with overtones of exactly 147 frames.
        let wave = |i: usize| {
            let p = std::f64::consts::TAU * i as f64 / 147.0;
            (0.5 * p.sin() + 0.3 * (2.0 * p + 1.0).sin() + 0.1 * (5.0 * p).cos()) as f32
        };
        let s = Sound::new(vec![(0..20_000).map(wave).collect(), (0..20_000).map(|i| wave(i + 40)).collect()], SR);
        for start in [0, 3, 5000] {
            let ends = loop_ends(&s, start, start + 160, 100, 3);
            assert_eq!(ends[0].end, start + 147, "from {start}: {ends:?}");
            assert!(ends[0].error < 1e-6);
            // Among whole numbers of periods, the nearest to where the end was.
            assert_eq!(loop_ends(&s, start, start + 1480, 1000, 1)[0].end, start + 1470);
        }
        let ends = loop_ends(&s, 5000, 5735, 300, 5);
        let mut found: Vec<usize> = ends.iter().map(|e| e.end - 5000).collect();
        found.sort_unstable();
        assert_eq!(found, [441, 588, 735, 882, 1029]);
    }

    #[test]
    fn the_loop_finder_survives_the_edges() {
        let s = mono(music(1, 3000));
        assert!(loop_ends(&s, 3000, 100, 100, 1).is_empty());
        assert!(loop_ends(&s, 500, 100, 100, 1).is_empty());
        assert!(loop_ends(&s, 0, 3000, 0, 1).is_empty(), "nothing to compare");
        assert!(loop_ends(&s, 100, 3000, 50, 2).iter().all(|e| e.end <= 3000 && e.end > 100));
        loop_ends(&s, 0, usize::MAX, usize::MAX, 4);
        loop_ends(&mono(vec![]), 0, 0, 10, 1);
        loop_ends(&mono(vec![0.1; 5]), 1, 3, 10, 1);
    }

    #[test]
    fn a_crossfaded_loop_does_not_click() {
        let x = music(3, 20_000);
        let mut s = Sound::new(vec![x.clone(), sine(333.0, 0.4, 20_000)], SR);
        assert_eq!(crossfade_loop(&mut s, 5000..15_000, 1000), 1000);
        for (c, was) in s.channels.iter().zip([&x, &sine(333.0, 0.4, 20_000)]) {
            // The seam is as it was before the start: the frame before it, then the start.
            assert_eq!(c[14_999], was[4999]);
            assert_eq!((&c[..14_000], &c[15_000..]), (&was[..14_000], &was[15_000..]));
            let largest = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(largest(&c[13_990..15_000]) < 1.3 * largest(was));
            let level = rms(&c[14_000..15_000]) / rms(&was[14_000..15_000]);
            assert!((0.6..1.6).contains(&level), "{level}");
        }
        let mut s = mono(x);
        assert_eq!(crossfade_loop(&mut s, 30..15_000, 1000), 30);
        assert_eq!(crossfade_loop(&mut s, 0..15_000, 1000), 0);
        assert_eq!(crossfade_loop(&mut s, 900..910, 1000), 10);
        assert_eq!(crossfade_loop(&mut s, 900..900, 1000), 0);
    }

    #[test]
    fn regions_of_silence_are_listed_when_long_enough() {
        let mut x = vec![0.0f32; 1000];
        for i in [100, 105, 400, 999] {
            x[i] = 0.5;
        }
        let quiet = Sound::new(vec![x, vec![0.001; 1000]], SR);
        assert_eq!(silences(&quiet, 0..1000, -50.0, 50), [0..100, 106..400, 401..999]);
        assert_eq!(silences(&quiet, 0..1000, -50.0, 1).len(), 4);
        assert_eq!(silences(&quiet, 90..410, -50.0, 9), [90..100, 106..400, 401..410]);
        assert_eq!(silences(&quiet, 0..1000, -70.0, 1), []);
        assert_eq!(silences(&quiet, 7..7, -50.0, 1), []);
    }
}
