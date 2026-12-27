//! Slices: where to cut, and cutting there. Cuts are frames in order; each slice runs from its cut to
//! the next.

use crate::find::{zero_crossing, Side, Slope};
use crate::{edit, Cancelled, Channels, Marker, Progress, Sound};
use sample_kit::onsets::Onsets;
use sample_kit::slice;
use std::ops::Range;

/// Finds every hit in the range once, for [`at_hits`] to choose from. Worth keeping while a sensitivity is
/// being turned.
pub fn find_hits(sound: &Sound, range: Range<usize>, progress: Progress) -> Result<Onsets, Cancelled> {
    let range = sound.clamp(range);
    let view = sound.view(range.clone(), Channels::ALL);
    let mut onsets = Onsets::find_while(&view, sound.sample_rate, progress).ok_or(Cancelled)?;
    onsets.hits.iter_mut().for_each(|h| h.frame += range.start);
    Ok(onsets)
}

/// Cuts at the hits that stand out enough for a `sensitivity` from 0 (the strongest only) to 1 (all of
/// them), in even steps; the first cut is the start of the range.
pub fn at_hits(hits: &Onsets, range: Range<usize>, sensitivity: f32) -> Vec<usize> {
    let mut cuts = hits.cuts(sensitivity);
    cuts.retain(|c| range.contains(c) && *c != range.start);
    cuts.insert(0, range.start);
    cuts
}

/// Cuts the range into `parts` slices of the same length, as far as whole frames allow.
pub fn at_grid(range: Range<usize>, parts: usize) -> Vec<usize> {
    slice::grid(range.len(), parts).into_iter().map(|c| c + range.start).collect()
}

/// Cuts every `beats` beats (a sixteenth is 0.25) at a tempo, from the start of the range on.
pub fn at_tempo(sound: &Sound, range: Range<usize>, bpm: f64, beats: f64) -> Vec<usize> {
    let range = sound.clamp(range);
    let step = beats * 60.0 / bpm * sound.sample_rate;
    if !(step >= 1.0) || !step.is_finite() {
        return vec![range.start];
    }
    // Each from the start, so that rounding does not add up.
    (0..).map(|k| range.start + (k as f64 * step).round() as usize).take_while(|c| *c < range.end || *c == range.start).collect()
}

/// Moves each cut but the first to the nearest zero crossing, if there is one within `reach` frames.
pub fn to_zero_crossings(sound: &Sound, cuts: &mut Vec<usize>, reach: usize) {
    for cut in cuts.iter_mut().skip(1) {
        if let Some(at) = zero_crossing(sound, Channels::ALL, *cut, Side::Around, Slope::Any) {
            if at.abs_diff(*cut) <= reach {
                *cut = at;
            }
        }
    }
    cuts.dedup();
}

/// Cuts the range into its slices, each a sound of its own. What lies before the first cut is left out.
pub fn cut_up(sound: &Sound, range: Range<usize>, cuts: &[usize]) -> Vec<Sound> {
    let range = sound.clamp(range);
    spans(range, cuts).into_iter().map(|span| edit::copy(sound, span)).collect()
}

/// The slices as ranges: from each cut to the next, the last to the end of the range.
pub fn spans(range: Range<usize>, cuts: &[usize]) -> Vec<Range<usize>> {
    let mut cuts: Vec<usize> = cuts.iter().copied().filter(|c| range.contains(c)).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let ends = cuts.iter().skip(1).copied().chain(std::iter::once(range.end));
    cuts.iter().copied().zip(ends).map(|(a, b)| a..b).collect()
}

/// Puts markers at the cuts, in place of the ones there were, named by number from 1. They are saved
/// with the file and follow later edits.
pub fn mark(sound: &mut Sound, cuts: &[usize]) {
    let marked = spans(sound.all(), cuts).into_iter().enumerate();
    sound.marks.markers = marked.map(|(i, span)| Marker { frame: span.start, name: (i + 1).to_string() }).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals::*;

    /// A second of hits, at these frames.
    const HITS: [usize; 4] = [6000, 15_000, 24_000, 33_000];

    fn hits() -> Sound {
        let mut noise = Noise(2);
        let mut x = vec![0.0f32; 44_100];
        for at in HITS {
            for (i, v) in x[at..].iter_mut().enumerate().take(6000) {
                *v = (0.8 * noise.next() * (-(i as f64) / 1200.0).exp()) as f32;
            }
        }
        Sound::new(vec![x.clone(), x], SR)
    }

    fn found(s: &Sound, range: Range<usize>) -> Onsets {
        find_hits(s, range, &|_| true).unwrap()
    }

    #[test]
    fn cuts_fall_just_before_the_hits_also_in_a_range() {
        let s = hits();
        let near = |cuts: &[usize], hits: &[usize]| cuts.iter().zip(hits).all(|(c, h)| c <= h && c + 150 >= *h) && cuts.len() == hits.len();
        let cuts = at_hits(&found(&s, s.all()), s.all(), 0.5);
        assert!(cuts[0] == 0 && near(&cuts[1..], &HITS), "{cuts:?}");
        let range = 10_000..30_000;
        let cuts = at_hits(&found(&s, range.clone()), range.clone(), 0.5);
        assert!(cuts[0] == 10_000 && near(&cuts[1..], &HITS[1..3]), "{cuts:?}");
        // The hits of the whole sound serve for any part of it.
        assert_eq!(at_hits(&found(&s, s.all()), range, 0.5), cuts);
        assert_eq!(at_hits(&Onsets::default(), 5..5, 1.0), [5]);
    }

    #[test]
    fn grids_and_tempos_give_even_cuts() {
        assert_eq!(at_grid(100..1100, 4), [100, 350, 600, 850]);
        let s = mono(vec![0.0; 88_200]);
        // Eighths at 120: every quarter of a second.
        let cuts = at_tempo(&s, s.all(), 120.0, 0.5);
        assert_eq!(cuts, [0, 11_025, 22_050, 33_075, 44_100, 55_125, 66_150, 77_175]);
        let cuts = at_tempo(&s, 1000..88_200, 174.0, 0.25);
        let step = 0.25 * 60.0 / 174.0 * SR;
        assert!(cuts.iter().enumerate().all(|(k, c)| (*c as f64 - 1000.0 - k as f64 * step).abs() <= 0.5));
        assert_eq!(cuts.len(), (87_200.0 / step).ceil() as usize);
        for (bpm, beats) in [(0.0, 1.0), (120.0, 0.0), (f64::NAN, 1.0), (-120.0, 1.0), (1e12, 1.0)] {
            assert_eq!(at_tempo(&s, 10..500, bpm, beats), [10]);
        }
        assert_eq!(at_tempo(&s, 10..10, 120.0, 1.0), [10]);
    }

    #[test]
    fn cuts_move_to_zero_crossings_within_reach() {
        let s = mono((0..1000).map(|i| ((i as f64 - 0.5) / 100.0 * std::f64::consts::TAU).sin() as f32).collect());
        let mut cuts = vec![30, 105, 220, 398, 402];
        to_zero_crossings(&s, &mut cuts, 10);
        assert_eq!(cuts, [30, 101, 220, 401]);
    }

    #[test]
    fn slices_laid_end_to_end_are_the_sound() {
        let s = Sound::new(vec![music(1, 1000), music(2, 1000)], SR);
        let slices = cut_up(&s, 0..1000, &[0, 400, 400, 999, 5000]);
        assert_eq!(slices.iter().map(Sound::frames).collect::<Vec<_>>(), [400, 599, 1]);
        let mut whole = Sound::new(vec![vec![], vec![]], SR);
        for slice in &slices {
            let end = whole.frames();
            edit::insert(&mut whole, end, slice);
        }
        assert_eq!(whole, s);
        assert_eq!(cut_up(&s, 100..300, &[200]).len(), 1);
        assert!(cut_up(&s, 0..1000, &[]).is_empty());
    }

    #[test]
    fn cuts_become_markers() {
        let mut s = mono(vec![0.0; 100]);
        mark(&mut s, &[50, 0, 70, 700]);
        let marks: Vec<_> = s.marks.markers.iter().map(|m| (m.frame, m.name.as_str())).collect();
        assert_eq!(marks, [(0, "1"), (50, "2"), (70, "3")]);
    }
}
