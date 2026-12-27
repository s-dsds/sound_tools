//! Cutting and joining: copy, cut, paste, delete, crop, reverse, trim, mono and stereo.
//!
//! To undo any of these, keep [`copy`] of the range before and put it back with [`replace`].

use crate::rate::{self, Edges};
use crate::{from_db, Channels, Loop, Marks, Sound};
use std::borrow::Cow;
use std::ops::Range;

/// A copy of the range as a sound of its own, with the markers and loops inside it.
pub fn copy(sound: &Sound, range: Range<usize>) -> Sound {
    let range = sound.clamp(range);
    let channels = sound.channels.iter().map(|c| c[range.clone()].to_vec()).collect();
    Sound { marks: sound.marks.within(range), ..sound.like(channels) }
}

/// Takes the range out and returns it.
pub fn cut(sound: &mut Sound, range: Range<usize>) -> Sound {
    let piece = copy(sound, range.clone());
    delete(sound, range);
    piece
}

/// Takes the range out; what follows moves up.
pub fn delete(sound: &mut Sound, range: Range<usize>) {
    let range = sound.clamp(range);
    sound.marks.splice(range.start, range.len(), 0);
    for channel in &mut sound.channels {
        channel.drain(range.clone());
    }
}

/// Keeps the range and nothing else.
pub fn crop(sound: &mut Sound, range: Range<usize>) {
    let range = sound.clamp(range);
    sound.marks = sound.marks.within(range.clone());
    for channel in &mut sound.channels {
        channel.truncate(range.end);
        channel.drain(..range.start);
        channel.shrink_to_fit();
    }
}

/// A piece with the rate and number of channels of `sound`: resampled if the rates differ, a mono piece
/// put on every channel, a stereo one mixed for a mono sound. This is what pasting does to it.
pub fn fitted<'a>(piece: &'a Sound, sound: &Sound) -> Cow<'a, Sound> {
    let mut piece = Cow::Borrowed(piece);
    if piece.sample_rate != sound.sample_rate {
        let mut other = piece.into_owned();
        // Never cancelled: it is always told to go on.
        let _ = rate::resample(&mut other, sound.sample_rate, Edges::Silence, &|_| true);
        piece = Cow::Owned(other);
    }
    let (have, want) = (piece.channels.len(), sound.channels.len());
    if have != want && have > 0 && want > 0 {
        let mut other = piece.into_owned();
        if want == 1 || have == 1 {
            to_mono(&mut other, Mono::Mix);
        }
        let last = other.channels.len() - 1;
        while other.channels.len() < want {
            other.channels.push(other.channels[last].clone());
        }
        other.channels.truncate(want);
        piece = Cow::Owned(other);
    }
    piece
}

/// Pastes `piece` in before frame `at`; what follows moves down. Returns where the piece is now.
pub fn insert(sound: &mut Sound, at: usize, piece: &Sound) -> Range<usize> {
    replace(sound, at..at, piece)
}

/// Pastes `piece` over the range, whatever the two lengths. Returns where the piece is now.
pub fn replace(sound: &mut Sound, range: Range<usize>, piece: &Sound) -> Range<usize> {
    if sound.channels.is_empty() {
        // Pasting into nothing takes the piece as it is.
        *sound = piece.clone();
        return sound.all();
    }
    let range = sound.clamp(range);
    let piece = fitted(piece, sound);
    let frames = piece.frames();
    // A piece as long as what it replaces needs nothing moved.
    for (channel, new) in sound.channels.iter_mut().zip(&piece.channels) {
        if frames == range.len() {
            channel[range.clone()].copy_from_slice(new);
        } else {
            channel.splice(range.clone(), new.iter().copied());
        }
    }
    sound.marks.splice(range.start, range.len(), frames);
    sound.marks.add(range.start, &piece.marks);
    range.start..range.start + frames
}

/// Mixes `piece`, at `db`, into what is there from frame `at` on. The sound grows if the piece runs past
/// its end. Returns where the piece is now.
pub fn mix(sound: &mut Sound, at: usize, piece: &Sound, db: f64) -> Range<usize> {
    if sound.channels.is_empty() {
        sound.channels = vec![Vec::new(); piece.channels.len()];
        sound.sample_rate = piece.sample_rate;
    }
    let at = at.min(sound.frames());
    let piece = fitted(piece, sound);
    let end = at + piece.frames();
    let gain = from_db(db) as f32;
    for (channel, new) in sound.channels.iter_mut().zip(&piece.channels) {
        if channel.len() < end {
            channel.resize(end, 0.0);
        }
        channel[at..end].iter_mut().zip(new).for_each(|(v, n)| *v += n * gain);
    }
    at..end
}

/// Puts `frames` of silence in before frame `at`.
pub fn insert_silence(sound: &mut Sound, at: usize, frames: usize) {
    let at = at.min(sound.frames());
    sound.marks.splice(at, 0, frames);
    for channel in &mut sound.channels {
        channel.splice(at..at, std::iter::repeat_n(0.0, frames));
    }
}

/// Turns the range around. When all channels are turned, markers and loops inside turn with them.
pub fn reverse(sound: &mut Sound, range: Range<usize>, channels: Channels) {
    let range = sound.clamp(range);
    if (0..sound.channels.len()).all(|c| channels.has(c)) {
        sound.marks.reverse(range.clone());
    }
    sound.view_mut(range, channels).for_each(|c| c.reverse());
}

/// Takes away what is quieter than `db` at the start and the end, but leaves `margin` frames of it.
/// Returns the range that was kept, or None (and changes nothing) if all of it is that quiet.
pub fn trim_silence(sound: &mut Sound, db: f64, margin: usize) -> Option<Range<usize>> {
    let level = from_db(db) as f32;
    let loud = |i: &usize| sound.channels.iter().any(|c| c[*i].abs() > level);
    let first = sound.all().find(loud)?;
    let last = sound.all().rev().find(loud)?;
    let kept = first.saturating_sub(margin)..(last + 1).saturating_add(margin).min(sound.frames());
    if kept != sound.all() {
        crop(sound, kept.clone());
    }
    Some(kept)
}

/// What a stereo sound becomes in mono.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mono {
    Left,
    Right,
    /// The mean of all channels, which cannot clip.
    Mix,
}

/// Makes the sound mono. A mono sound stays as it is.
pub fn to_mono(sound: &mut Sound, how: Mono) {
    if sound.channels.len() < 2 {
        return;
    }
    match how {
        Mono::Left => {}
        Mono::Right => sound.channels.swap(0, 1),
        Mono::Mix => {
            let scale = 1.0 / sound.channels.len() as f32;
            let (first, others) = sound.channels.split_at_mut(1);
            for (i, v) in first[0].iter_mut().enumerate() {
                *v = (*v + others.iter().map(|c| c[i]).sum::<f32>()) * scale;
            }
        }
    }
    sound.channels.truncate(1);
}

/// Makes a mono sound stereo, the same on both sides. Others stay as they are.
pub fn to_stereo(sound: &mut Sound) {
    if let [only] = &sound.channels[..] {
        let copy = only.clone();
        sound.channels.push(copy);
    }
}

/// Swaps left and right in the range.
pub fn swap_channels(sound: &mut Sound, range: Range<usize>) {
    let range = sound.clamp(range);
    if let [left, right, ..] = &mut sound.channels[..] {
        left[range.clone()].swap_with_slice(&mut right[range]);
    }
}

/// Sets the loop the sound plays, in place of any others; None if nothing would be in it.
pub fn set_loop(sound: &mut Sound, wanted: Option<Loop>) {
    let frames = sound.frames();
    let kept = wanted.map(|l| Loop { end: l.end.min(frames), ..l }).filter(|l| l.start < l.end);
    sound.marks = Marks { loops: kept.into_iter().collect(), ..std::mem::take(&mut sound.marks) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals::*;
    use crate::{LoopKind, Marker};

    /// Left counts up from 0 and right down, with a marker every ten frames.
    fn count(n: usize) -> Sound {
        let mut s = Sound::new(vec![(0..n).map(|i| i as f32).collect(), (0..n).map(|i| -(i as f32)).collect()], SR);
        s.marks.markers = (0..n).step_by(10).map(|frame| Marker { frame, name: frame.to_string() }).collect();
        s
    }

    fn left(s: &Sound) -> Vec<usize> {
        assert!(s.channels[0].iter().zip(&s.channels[1]).all(|(l, r)| *l == -*r));
        s.channels[0].iter().map(|v| *v as usize).collect()
    }

    #[test]
    fn reversing_twice_gives_the_original() {
        let before = count(101);
        for range in [0..101, 0..1, 100..101, 13..57, 40..40, 90..500] {
            for channels in [Channels::ALL, Channels::RIGHT] {
                let mut s = before.clone();
                reverse(&mut s, range.clone(), channels);
                if range.len() > 1 {
                    assert_ne!(s, before);
                }
                reverse(&mut s, range.clone(), channels);
                assert_eq!(s, before, "{range:?}");
            }
        }
        let mut s = count(10);
        reverse(&mut s, 2..5, Channels::ALL);
        assert_eq!(left(&s), [0, 1, 4, 3, 2, 5, 6, 7, 8, 9]);
    }

    #[test]
    fn what_is_cut_and_pasted_back_is_as_it_was() {
        let before = count(50);
        for range in [0..50, 0..7, 43..50, 10..30, 20..20] {
            let mut s = before.clone();
            let piece = cut(&mut s, range.clone());
            assert_eq!((piece.frames(), s.frames()), (range.len(), 50 - range.len()));
            assert_eq!(insert(&mut s, range.start, &piece), range);
            assert_eq!(s, before, "{range:?}");
        }
        let mut s = before.clone();
        delete(&mut s, 5..25);
        assert_eq!(left(&s), (0..5).chain(25..50).collect::<Vec<_>>());
        let names: Vec<_> = s.marks.markers.iter().map(|m| (m.frame, m.name.as_str())).collect();
        assert_eq!(names, [(0, "0"), (10, "30"), (20, "40")]);
    }

    #[test]
    fn a_range_is_replaced_by_a_piece_of_any_length_and_can_be_put_back() {
        let before = count(20);
        for piece in [copy(&count(100), 90..93), copy(&count(100), 80..85), copy(&count(9), 0..0)] {
            let mut s = before.clone();
            let undo = copy(&s, 5..10);
            let now = replace(&mut s, 5..10, &piece);
            assert_eq!(now, 5..5 + piece.frames());
            assert_eq!(left(&s)[now.clone()], left(&piece));
            assert_eq!(left(&s)[now.end..], [10, 11, 12, 13, 14, 15, 16, 17, 18, 19]);
            replace(&mut s, now, &undo);
            assert_eq!(s.channels, before.channels);
        }
    }

    #[test]
    fn cropping_keeps_the_range_and_its_loop() {
        let mut s = count(100);
        set_loop(&mut s, Some(Loop { start: 30, end: 40, kind: LoopKind::Forward }));
        crop(&mut s, 25..45);
        assert_eq!(left(&s), (25..45).collect::<Vec<_>>());
        assert_eq!(s.marks.loops, [Loop { start: 5, end: 15, kind: LoopKind::Forward }]);
        assert_eq!(s.marks.markers.iter().map(|m| m.frame).collect::<Vec<_>>(), [5, 15]);
        crop(&mut s, 3..3);
        assert_eq!((s.frames(), s.channels.len(), s.marks.loops.len()), (0, 2, 0));
    }

    #[test]
    fn mixing_adds_and_grows_the_sound_when_needed() {
        let mut s = mono(vec![0.1; 4]);
        assert_eq!(mix(&mut s, 2, &mono(vec![0.5; 4]), -6.020_599_913), 2..6);
        assert!(off_by(&s.channels[0], &[0.1, 0.1, 0.35, 0.35, 0.25, 0.25]) < 1e-6);
        assert_eq!(mix(&mut s, 99, &mono(vec![0.5]), 0.0), 6..7);
    }

    #[test]
    fn a_piece_of_another_kind_is_made_to_fit() {
        let mut stereo = Sound::new(vec![vec![0.0; 4], vec![0.0; 4]], SR);
        insert(&mut stereo, 4, &mono(vec![0.5]));
        assert_eq!((stereo.channels[0][4], stereo.channels[1][4]), (0.5, 0.5));
        let mut one = mono(vec![0.0]);
        insert(&mut one, 0, &Sound::new(vec![vec![1.0], vec![0.5]], SR));
        assert_eq!(one.channels, [[0.75, 0.0]]);
        // Half the rate: twice as many frames, at the same pitch.
        let slow = Sound::new(vec![(0..5000).map(|i| (i as f64 * 0.2).sin() as f32).collect()], SR / 2.0);
        let mut s = mono(Vec::new());
        assert_eq!(insert(&mut s, 0, &slow), 0..10_000);
        assert!((pitch_near(&s.channels[0], 0.1 * SR / std::f64::consts::TAU, SR) - 0.1 * SR / std::f64::consts::TAU).abs() < 0.01);
        // Into nothing at all.
        let mut s = Sound::new(Vec::new(), SR);
        assert_eq!(insert(&mut s, 5, &slow), 0..5000);
        assert_eq!(s.sample_rate, SR / 2.0);
    }

    #[test]
    fn silence_is_put_in_anywhere() {
        for at in [0, 3, 10, 99] {
            let mut s = count(10);
            insert_silence(&mut s, at, 4);
            let at = at.min(10);
            assert_eq!(left(&s), (0..at).chain([0; 4]).chain(at..10).collect::<Vec<_>>());
        }
    }

    #[test]
    fn trimming_takes_the_quiet_ends_and_leaves_the_middle() {
        let mut left = vec![0.0001; 100];
        let mut right = left.clone();
        left[30] = 0.5;
        right[60] = -0.5;
        let quiet = mono(left.clone());
        let mut s = Sound::new(vec![left, right], SR);
        assert_eq!(trim_silence(&mut s, -60.0, 0), Some(30..61));
        assert_eq!((s.frames(), s.channels[0][0], s.channels[1][30]), (31, 0.5, -0.5));
        assert_eq!(trim_silence(&mut s, -60.0, 1000), Some(0..31));
        let mut s = quiet;
        assert_eq!(trim_silence(&mut s, -60.0, 5), Some(25..36));
        assert_eq!(trim_silence(&mut s, 0.0, 0), None);
        assert_eq!(s.frames(), 11);
    }

    #[test]
    fn mono_and_stereo_and_back() {
        let both = Sound::new(vec![vec![1.0, 0.0], vec![0.0, 0.5]], SR);
        for (how, want) in [(Mono::Left, [1.0, 0.0]), (Mono::Right, [0.0, 0.5]), (Mono::Mix, [0.5, 0.25])] {
            let mut s = both.clone();
            to_mono(&mut s, how);
            assert_eq!(s.channels, [want]);
            to_stereo(&mut s);
            assert_eq!(s.channels, [want, want]);
        }
        let mut s = both.clone();
        swap_channels(&mut s, 0..1);
        assert_eq!(s.channels, [[0.0, 0.0], [1.0, 0.5]]);
        let mut one = mono(vec![1.0]);
        swap_channels(&mut one, 0..1);
        to_mono(&mut one, Mono::Right);
        assert_eq!(one.channels, [[1.0]]);
    }
}
