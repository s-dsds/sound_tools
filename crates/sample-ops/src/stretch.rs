//! Length without pitch, and pitch without length.
//!
//! Both methods lay pieces of the sound one after the other, taken closer together or further apart
//! than they are put down. The clean one looks for the place where each next piece continues the wave
//! of the last one best (W. Verhelst and M. Roelands, "An overlap-add technique based on waveform
//! similarity (WSOLA) for high quality time-scale modification of speech", ICASSP 1993). The cyclic one
//! takes pieces of one fixed length wherever they fall, like the samplers of old, which is what gives
//! that metallic flutter.

use crate::edit::{self, copy};
use crate::level::Curve;
use crate::rate::{self, dot, Edges};
use crate::{Cancelled, Progress, Sound};
use std::ops::Range;

/// What is stretched, which sets the length of the pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Material {
    /// Long pieces (40 ms): smooth on chords and bass, hits may double when stretched far.
    #[default]
    Music,
    /// 20 ms, for a single voice or instrument.
    Voice,
    /// 12 ms: hits stay sharp, low tones get rougher.
    Drums,
}

impl Material {
    /// Length of a piece and how far to look for a good place, in seconds.
    fn times(self) -> (f64, f64) {
        match self {
            Self::Music => (0.040, 0.015),
            Self::Voice => (0.020, 0.010),
            Self::Drums => (0.012, 0.006),
        }
    }
}

/// Shorter ranges than this are not cut into pieces but drawn out.
const SHORTEST: usize = 32;
/// The search first runs at about this rate, then again at the full one near the best place.
const COARSE_RATE: f64 = 11_025.0;

/// A piece: where it goes, counted from the start of the result, and where it comes from, counted from
/// the start of the range.
#[derive(Clone, Copy, Debug)]
struct Piece {
    to: usize,
    from: usize,
}

/// Makes the range `frames` long without changing its pitch. Loops and markers move along.
pub fn stretch(sound: &mut Sound, range: Range<usize>, frames: usize, material: Material, progress: Progress) -> Result<(), Cancelled> {
    let range = sound.clamp(range);
    if range.is_empty() || frames == range.len() {
        return Ok(());
    }
    if frames == 0 || range.len() < SHORTEST {
        redraw(sound, range, frames);
        return Ok(());
    }
    // What follows the range must be reached exactly; where nothing follows, the end is free.
    let joins = range.end < sound.frames();
    let pieces = plan(sound, &range, frames, material, joins, progress)?;
    lay(sound, range, frames, &pieces, usize::MAX);
    Ok(())
}

/// The old samplers' way: pieces of `cycle` frames, repeated or left out as needed, with a cross-fade of
/// `fade` frames between them (0 for hard edges). Short cycles buzz, long ones echo; 20 to 60 ms is
/// where most breakbeats were made.
pub fn stretch_cyclic(sound: &mut Sound, range: Range<usize>, frames: usize, cycle: usize, fade: usize) {
    let range = sound.clamp(range);
    if range.is_empty() || frames == 0 {
        redraw(sound, range, frames);
        return;
    }
    let cycle = cycle.clamp(1, range.len());
    let fade = fade.min(cycle);
    // The last place from which a piece, and the fade out of it, still has something to read.
    let last = (range.len() - cycle).saturating_sub(fade);
    let pieces: Vec<Piece> = (0..frames.div_ceil(cycle))
        .map(|k| {
            let to = k * cycle;
            let from = (to as f64 * range.len() as f64 / frames as f64).round() as usize;
            Piece { to, from: from.min(last) }
        })
        .collect();
    lay(sound, range, frames, &pieces, fade);
}

/// Changes the pitch by `semitones` and keeps the length: a stretch, then a change of speed back to the
/// old length.
pub fn shift_pitch(sound: &mut Sound, range: Range<usize>, semitones: f64, material: Material, progress: Progress) -> Result<(), Cancelled> {
    let range = sound.clamp(range);
    let by = 2f64.powf(semitones.clamp(-48.0, 48.0) / 12.0);
    let long = ((range.len() as f64 * by).round() as usize).max(1);
    if range.is_empty() || !by.is_finite() || long == range.len() {
        return Ok(());
    }
    let (before, marks) = (copy(sound, range.clone()), sound.marks.clone());
    stretch(sound, range.clone(), long, material, &|p| progress(p * 0.5))?;
    let now = range.start..range.start + long;
    let speed = long as f64 / range.len() as f64;
    let done = rate::convert_range(sound, now.clone(), range.len(), speed, Edges::Silence, &|p| progress(0.5 + p * 0.5));
    if done.is_err() {
        edit::replace(sound, now, &before);
    }
    sound.marks = marks;
    done
}

/// Draws a very short range out, or drops it.
fn redraw(sound: &mut Sound, range: Range<usize>, frames: usize) {
    let step = range.len().saturating_sub(1) as f64 / frames.saturating_sub(1).max(1) as f64;
    for channel in &mut sound.channels {
        let old = channel[range.clone()].to_vec();
        let at = |i: usize| {
            let place = i as f64 * step;
            let (a, b) = (old[place as usize], old[(place as usize + 1).min(old.len() - 1)]);
            a + (b - a) * place.fract() as f32
        };
        let new: Vec<f32> = if old.is_empty() { Vec::new() } else { (0..frames).map(at).collect() };
        channel.splice(range.clone(), new);
    }
    if !range.is_empty() {
        sound.marks.rescale(range, frames);
    }
}

/// Chooses the pieces of the clean stretch.
fn plan(
    sound: &Sound,
    range: &Range<usize>,
    frames: usize,
    material: Material,
    joins: bool,
    progress: Progress,
) -> Result<Vec<Piece>, Cancelled> {
    let len = range.len();
    let (piece, search) = material.times();
    let hop = ((piece * sound.sample_rate) as usize).clamp(8, len / 4);
    let search = ((search * sound.sample_rate) as usize).clamp(4, len / 4);
    // The mix that is compared; unequal weights, so that two sides out of phase do not cancel.
    let mut mix = vec![0.0f32; len];
    for (c, channel) in sound.channels.iter().enumerate() {
        let weight = 1.0 - 0.2 * (c % 4) as f32;
        mix.iter_mut().zip(&channel[range.clone()]).for_each(|(m, v)| *m += weight * v);
    }
    let coarse = ((sound.sample_rate / COARSE_RATE).round() as usize).clamp(1, hop / 4);
    let small: Vec<f32> = mix.chunks_exact(coarse).map(|c| c.iter().sum()).collect();

    let count = frames.div_ceil(hop).max(if joins { 2 } else { 1 });
    let start = |k: usize| (k as u128 * frames as u128 / count as u128) as usize;
    let mut pieces = vec![Piece { to: 0, from: 0 }];
    let last = len - 2 * hop;
    for k in 1..count {
        let to = start(k);
        let before = pieces[k - 1];
        // A piece is heard from its start to the end of the next one's fade: its middle is what should
        // be on time.
        let meant = ((to + hop) as f64 * len as f64 / frames as f64).round() as usize;
        let meant = meant.saturating_sub(hop);
        let from = if joins && k == count - 1 {
            len.saturating_sub(frames - to)
        } else {
            let goes_on = before.from + (to - before.to);
            let places = meant.saturating_sub(search).min(last)..=(meant + search).min(last);
            let near = best(&small, goes_on / coarse, places.start() / coarse..=places.end() / coarse, hop / coarse) * coarse;
            // The coarse search rounds both sides.
            let close = near.saturating_sub(coarse + 1).max(*places.start())..=(near + coarse + 1).min(*places.end());
            best(&mix, goes_on, close, hop)
        };
        pieces.push(Piece { to, from });
        if k % 256 == 0 && !progress(k as f64 / count as f64) {
            return Err(Cancelled);
        }
    }
    if !progress(1.0) {
        return Err(Cancelled);
    }
    Ok(pieces)
}

/// The place among `places` where `x` goes on most like it does at `goes_on`, over `len` samples: the
/// highest correlation, with the loudness of the place taken out.
fn best(x: &[f32], goes_on: usize, places: std::ops::RangeInclusive<usize>, len: usize) -> usize {
    let (low, high) = (*places.start(), *places.end());
    let len = len.min(x.len().saturating_sub(goes_on.max(high)));
    if len == 0 || low >= high {
        return low;
    }
    let like = &x[goes_on..goes_on + len];
    let square = |v: f32| f64::from(v) * f64::from(v);
    let mut power: f64 = x[low..low + len].iter().map(|v| square(*v)).sum();
    let mut found = (f64::NEG_INFINITY, low);
    for at in low..=high {
        let alike = f64::from(dot(like, &x[at..at + len]));
        let score = if power > 1e-12 { alike / power.sqrt() } else { 0.0 };
        // Of equals, the one that goes on where the last piece stopped.
        if score > found.0 || (score == found.0 && at.abs_diff(goes_on) < found.1.abs_diff(goes_on)) {
            found = (score, at);
        }
        if at < high {
            power = (power + square(x[at + len]) - square(x[at])).max(0.0);
        }
    }
    found.1
}

/// Puts the pieces down in the place of the range. Over the first `fade` frames of each piece (all of
/// them, if it is shorter) the one before fades out into it.
fn lay(sound: &mut Sound, range: Range<usize>, frames: usize, pieces: &[Piece], fade: usize) {
    let whole = range == sound.all();
    for channel in &mut sound.channels {
        let mut out = Vec::with_capacity(frames);
        for (k, piece) in pieces.iter().enumerate() {
            let end = pieces.get(k + 1).map_or(frames, |p| p.to);
            let len = end - piece.to;
            let new = channel[range.start + piece.from..].iter().copied().chain(std::iter::repeat(0.0)).take(len);
            let Some(before) = k.checked_sub(1).map(|b| pieces[b]) else {
                out.extend(new);
                continue;
            };
            let goes_on = range.start + before.from + (piece.to - before.to);
            let old = channel.get(goes_on..).unwrap_or_default().iter().copied().chain(std::iter::repeat(0.0));
            let fade = fade.min(len);
            // Never quite the old piece nor, inside the fade, quite the new one.
            let step = 1.0 / (fade + 1) as f64;
            out.extend(new.zip(old).enumerate().map(|(i, (new, old))| {
                if i >= fade || new == old {
                    new
                } else {
                    old + (new - old) * Curve::Smooth.at((i + 1) as f64 * step) as f32
                }
            }));
        }
        if whole {
            *channel = out;
        } else {
            channel.splice(range.clone(), out);
        }
    }
    sound.marks.rescale(range, frames);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals::*;
    use crate::Marker;

    const ALL: [Material; 3] = [Material::Music, Material::Voice, Material::Drums];

    #[test]
    fn a_stretched_tone_keeps_its_pitch_and_level_and_gets_the_length_asked_for() {
        for material in ALL {
            for frames in [20_000, 35_000, 45_678, 80_000, 160_001] {
                let mut s = Sound::new(vec![sine(440.0, 0.5, 40_000), sine(440.0, 0.25, 40_000)], SR);
                stretch(&mut s, 0..40_000, frames, material, &|_| true).unwrap();
                assert_eq!((s.frames(), s.channels[1].len()), (frames, frames));
                let x = &s.channels[0][2000..frames - 4000];
                let hz = pitch_near(x, 440.0, SR);
                assert!((hz - 440.0).abs() < 1.0, "{material:?} to {frames}: {hz} Hz");
                let level = rms(x) * 2f64.sqrt();
                assert!((level - 0.5).abs() < 0.01, "{material:?} to {frames}: {level}");
                // No clicks: no step larger than the tone's own.
                let largest = s.channels[0].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
                assert!(largest < 0.035, "{material:?} to {frames}: {largest}");
                assert!(off_by(&s.channels[1], &s.channels[0].iter().map(|v| v * 0.5).collect::<Vec<_>>()) < 1e-6);
            }
        }
    }

    #[test]
    fn a_stretched_chord_keeps_the_level_of_its_tones() {
        let tones = [110.0, 277.2, 440.0, 1318.5];
        let mut x = vec![0.0f32; 60_000];
        for hz in tones {
            x.iter_mut().zip(sine(hz, 0.2, 60_000)).for_each(|(x, v)| *x += v);
        }
        // How much of each tone is still that tone; the way of the old samplers for comparison.
        let kept = |s: &Sound| tones.map(|hz| tone_at(&s.channels[0][5000..85_000], hz, SR).0 / 0.2);
        let mut clean = mono(x);
        let mut rough = clean.clone();
        stretch(&mut clean, 0..60_000, 90_000, Material::Music, &|_| true).unwrap();
        stretch_cyclic(&mut rough, 0..60_000, 90_000, 1764, 400);
        let (clean, rough) = (kept(&clean), kept(&rough));
        assert!(clean.iter().all(|k| *k > 0.4) && clean.iter().sum::<f64>() > 3.0, "{clean:?}");
        assert!(rough.iter().sum::<f64>() < 2.0, "{rough:?}");
    }

    #[test]
    fn a_hit_lands_where_its_place_in_time_went() {
        let mut x = vec![0.0f32; 60_000];
        for (i, v) in x[30_000..].iter_mut().enumerate().take(3000) {
            *v = (0.9 * (i as f64 * 0.05).cos() * (-(i as f64) / 600.0).exp()) as f32;
        }
        let mut s = mono(x);
        s.marks.markers.push(Marker { frame: 30_000, name: String::new() });
        stretch(&mut s, 0..60_000, 90_000, Material::Drums, &|_| true).unwrap();
        let hit = s.channels[0].iter().position(|v| v.abs() > 0.3).unwrap();
        assert_eq!(s.marks.markers[0].frame, 45_000);
        assert!(hit.abs_diff(45_000) < 700, "at {hit}");
    }

    #[test]
    fn a_range_stretched_inside_a_sound_joins_without_a_step() {
        let x = sine(110.0, 0.5, 50_000);
        for (range, frames) in [(10_000..20_000, 15_000), (10_000..20_000, 7000), (0..5000, 9000), (10_000..12_000, 100), (45_000..50_000, 8000)] {
            for material in ALL {
                let mut s = mono(x.clone());
                stretch(&mut s, range.clone(), frames, material, &|_| true).unwrap();
                let y = &s.channels[0];
                assert_eq!(y.len(), 50_000 - range.len() + frames);
                assert!(y[..range.start] == x[..range.start] && y[range.start + frames..] == x[range.end..]);
                let largest = y.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
                assert!(largest < 0.05, "{range:?} to {frames}, {material:?}: {largest}");
            }
        }
    }

    #[test]
    fn the_cyclic_way_repeats_pieces_of_one_length() {
        let x: Vec<f32> = (0..1000).map(|i| i as f32).collect();
        let mut s = mono(x.clone());
        stretch_cyclic(&mut s, 0..1000, 2000, 100, 0);
        let y = &s.channels[0];
        assert_eq!(y.len(), 2000);
        // Piece k goes down at 100 k and comes from 50 k.
        assert_eq!((y[0], y[99], y[100], y[199], y[200], y[1050]), (0.0, 99.0, 50.0, 149.0, 100.0, 550.0));
        let mut s = mono(x.clone());
        stretch_cyclic(&mut s, 0..1000, 500, 100, 0);
        assert_eq!((s.frames(), s.channels[0][100], s.channels[0][499]), (500, 200.0, 899.0));
        // With a fade the edges are gone.
        let mut s = mono(x);
        stretch_cyclic(&mut s, 0..1000, 2000, 100, 20);
        let largest = s.channels[0].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(largest < 8.0 && s.frames() == 2000, "{largest}");
    }

    #[test]
    fn pitch_moves_and_the_length_stays() {
        for semitones in [7.0, -12.0, 0.31] {
            let mut s = mono(sine(440.0, 0.5, 40_000));
            shift_pitch(&mut s, 0..40_000, semitones, Material::Music, &|_| true).unwrap();
            assert_eq!(s.frames(), 40_000);
            let want = 440.0 * 2f64.powf(semitones / 12.0);
            let x = &s.channels[0][3000..36_000];
            let hz = pitch_near(x, want, SR);
            assert!((hz - want).abs() < want * 0.002, "{semitones}: {hz} for {want}");
            assert!((rms(x) * 2f64.sqrt() - 0.5).abs() < 0.01);
        }
        let before = mono(music(1, 30_000));
        for stop in [0.0, 0.7] {
            let mut s = before.clone();
            assert_eq!(shift_pitch(&mut s, 100..20_000, 5.0, Material::Music, &|p| p < stop), Err(Cancelled));
            assert_eq!(s, before);
        }
    }

    #[test]
    fn short_and_empty_ranges_come_out_as_long_as_asked() {
        for len in [0, 1, 2, 31, 32, 33, 100] {
            for frames in [0, 1, 2, 50, 1000] {
                for how in 0..4 {
                    let mut s = mono(vec![0.5; len + 20]);
                    match how {
                        3 => stretch_cyclic(&mut s, 10..10 + len, frames, 7, 3),
                        m => stretch(&mut s, 10..10 + len, frames, ALL[m], &|_| true).unwrap(),
                    }
                    assert_eq!(s.frames(), if len == 0 { 20 } else { 20 + frames }, "{len} to {frames}");
                    assert!(s.channels[0].iter().all(|v| (v - 0.5).abs() < 1e-6));
                    let mut s = mono(vec![0.5; len]);
                    stretch(&mut s, 0..len, frames, Material::Music, &|_| true).unwrap();
                    assert_eq!(s.frames(), if len == 0 { 0 } else { frames });
                }
            }
        }
    }
}
