//! Between the pool's record of a sample and the sound that is edited.

use hum_song::{LoopMode, Sample};
use sample_kit::SampleData;
use sample_ops::find::{zero_crossing, Side, Slope};
use sample_ops::{Channels, Loop, LoopKind, Marker, Marks, Sound};
use std::ops::Range;
use std::sync::Arc;

/// The sound with the loop and the slices of the record on it, so that they follow the edit.
pub fn to_sound(data: &SampleData, sample: &Sample) -> Sound {
    let kind = |mode| if mode == LoopMode::PingPong { LoopKind::PingPong } else { LoopKind::Forward };
    let loops = sample.looping.map(|l| Loop { start: l.start as usize, end: l.end as usize, kind: kind(l.mode) });
    let markers = sample.slices.iter().map(|at| Marker { frame: *at as usize, name: String::new() }).collect();
    let marks = Marks { loops: loops.into_iter().collect(), markers, root: f64::from(sample.root) };
    Sound { marks, ..Sound::new(data.channels().to_vec(), data.sample_rate()) }
}

/// The edited sound, and the record that goes with it: everything else is as in `like`.
pub fn from_sound(sound: Sound, like: &Sample) -> (Arc<SampleData>, Sample) {
    let frames = sound.frames();
    let (data, marks) = sound.into_sample();
    let mode = |kind| if kind == LoopKind::PingPong { LoopMode::PingPong } else { LoopMode::Forward };
    let looping = marks.loops.first().filter(|l| l.start < l.end.min(frames));
    let looping = looping.map(|l| hum_song::Loop { start: l.start as u64, end: l.end.min(frames) as u64, mode: mode(l.kind) });
    let sample = Sample {
        frames: frames as u64,
        rate: data.sample_rate().round() as u32,
        channels: data.channels().len() as u8,
        looping,
        slices: tidy_slices(marks.markers.iter().map(|m| m.frame), frames),
        ..like.clone()
    };
    (Arc::new(data), sample)
}

/// As the record wants them: in order, each once, inside the sound, and without the one at 0.
pub fn tidy_slices(cuts: impl IntoIterator<Item = usize>, frames: usize) -> Vec<u64> {
    let mut slices: Vec<u64> = cuts.into_iter().filter(|at| *at > 0 && *at < frames).map(|at| at as u64).collect();
    slices.sort_unstable();
    slices.dedup();
    slices
}

/// The slices as ranges; one without any slice points.
pub fn spans(slices: &[u64], frames: usize) -> Vec<Range<usize>> {
    let cuts: Vec<usize> = std::iter::once(0).chain(slices.iter().map(|at| *at as usize)).filter(|at| *at < frames).collect();
    sample_ops::slices::spans(0..frames, &cuts)
}

/// A part of a sound as one of its own, without marks: for looking closely at a place.
pub fn part(data: &SampleData, range: Range<usize>) -> Sound {
    let end = range.end.min(data.frames());
    let start = range.start.min(end);
    Sound::new(data.channels().iter().map(|c| c[start..end].to_vec()).collect(), data.sample_rate())
}

/// The zero crossing next to a frame. Looks near it first: a long sound need not be copied for this.
pub fn crossing(data: &SampleData, frame: usize, side: Side) -> Option<usize> {
    let frames = data.frames();
    let mut reach = 4096;
    loop {
        let window = frame.saturating_sub(reach)..frame.saturating_add(reach).min(frames);
        let sound = part(data, window.clone());
        let found = zero_crossing(&sound, Channels::ALL, frame.saturating_sub(window.start), side, Slope::Any);
        // At the very edge of the window the neighbours that decide are missing.
        let found = found.map(|at| at + window.start).filter(|at| *at > window.start || window.start == 0);
        if found.is_some() || (window.start == 0 && window.end == frames) {
            return found;
        }
        reach *= 8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::Song;

    fn record(frames: u64) -> Sample {
        let mut song = Song::new();
        let id = song.add_sample("Break", "break.wav", frames, 1000, 1).unwrap();
        let sample = song.sample_mut(id).unwrap();
        sample.slices = vec![100, 400];
        sample.looping = Some(hum_song::Loop { start: 200, end: 600, mode: LoopMode::PingPong });
        (sample.root, sample.cents) = (48, 12.0);
        sample.clone()
    }

    #[test]
    fn a_record_survives_the_way_to_the_editor_and_back() {
        let data = SampleData::new(vec![vec![0.5; 1000]], 1000.0);
        let (sound, sample) = from_sound(to_sound(&data, &record(1000)), &record(1000));
        assert_eq!(sample, record(1000));
        assert_eq!(sound.channels(), data.channels());
    }

    #[test]
    fn loop_and_slices_follow_what_is_deleted() {
        let data = SampleData::new(vec![vec![0.5; 1000]], 1000.0);
        let mut sound = to_sound(&data, &record(1000));
        sample_ops::edit::delete(&mut sound, 0..150);
        let (_, sample) = from_sound(sound, &record(1000));
        assert_eq!((sample.frames, &sample.slices[..]), (850, &[250][..]));
        assert_eq!(sample.looping.map(|l| (l.start, l.end)), Some((50, 450)));
    }

    #[test]
    fn slices_are_in_order_once_and_inside_and_the_first_is_not_listed() {
        assert_eq!(tidy_slices([400, 0, 100, 400, 1000, 2000], 1000), [100, 400]);
        assert_eq!(spans(&[100, 400], 1000), [0..100, 100..400, 400..1000]);
        assert_eq!(spans(&[], 1000), [0..1000]);
    }

    #[test]
    fn a_zero_crossing_is_found_near_and_far() {
        let wave = (0..100_000).map(|i| if i < 60_000 { 0.5 } else { -0.5 }).collect();
        let data = SampleData::new(vec![wave], 1000.0);
        assert_eq!(crossing(&data, 100, Side::After), Some(60_000));
        assert_eq!(crossing(&data, 99_000, Side::Before), Some(60_000));
        assert_eq!(crossing(&data, 60_003, Side::Around), Some(60_000));
        assert_eq!(crossing(&data, 60_000, Side::After), None);
    }
}
