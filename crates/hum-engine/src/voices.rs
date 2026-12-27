//! Sounds that are listened to by themselves, beside the song: from the sample editor and the file browser.

use crate::orders::{Inbox, Worn};
use sample_kit::sample::SampleData;
use std::ops::Range;
use std::sync::Arc;

/// Frames in which a sound that is cut short dies away.
const FADE: f32 = 144.0;

/// One sound on its way through. Made and freed on the main thread.
pub(crate) struct Voice {
    sound: Arc<SampleData>,
    range: Range<usize>,
    looped: bool,
    /// The place of the next frame, from the start of the range, and what it moves by from one to the next.
    at: f64,
    step: f64,
    level: f32,
    leaving: bool,
}

impl Voice {
    /// None if there is nothing to hear in this range.
    pub fn new(sound: Arc<SampleData>, range: Range<usize>, looped: bool, sample_rate: f64) -> Option<Self> {
        let range = range.start..range.end.min(sound.frames());
        let step = sound.sample_rate() / sample_rate;
        let plays = !range.is_empty() && !sound.channels().is_empty() && step.is_finite() && step > 0.0;
        plays.then(|| Self { sound, range, looped, at: 0.0, step, level: 1.0, leaving: false })
    }

    /// Adds the next frames. False if there are no more.
    fn play(&mut self, left: &mut [f32], right: &mut [f32]) -> bool {
        let length = self.range.len() as f64;
        let channels = self.sound.channels();
        let Some(first) = channels.first() else { return false };
        let second = channels.get(1).unwrap_or(first);
        for (left, right) in left.iter_mut().zip(right) {
            if self.looped && self.at >= length {
                self.at %= length;
            }
            if self.at >= length || self.level <= 0.0 {
                return false;
            }
            *left += self.level * self.sample(first);
            *right += self.level * self.sample(second);
            self.at += self.step;
            self.level -= if self.leaving { 1.0 / FADE } else { 0.0 };
        }
        true
    }

    /// The sound at this place, with a curve through the four frames around it.
    fn sample(&self, channel: &[f32]) -> f32 {
        let place = self.at as usize;
        let t = (self.at - place as f64) as f32;
        let frame = |offset: isize| {
            let at = place as isize + offset;
            let length = self.range.len() as isize;
            let at = if self.looped { at.rem_euclid(length) } else { at.clamp(0, length - 1) };
            channel.get(self.range.start + at as usize).copied().unwrap_or(0.0)
        };
        if t == 0.0 {
            return frame(0);
        }
        let [a, b, c, d] = [-1, 0, 1, 2].map(frame);
        b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
    }
}

/// The one that is heard, and those before it that still die away.
#[derive(Default)]
pub(crate) struct Voices {
    now: Option<Box<Voice>>,
    leaving: [Option<Box<Voice>>; 3],
}

impl Voices {
    /// This one instead of the one that is heard; none for silence.
    pub fn begin(&mut self, voice: Option<Box<Voice>>, inbox: &mut Inbox) {
        let Some(mut old) = std::mem::replace(&mut self.now, voice) else { return };
        old.leaving = true;
        match self.leaving.iter_mut().find(|slot| slot.is_none()) {
            Some(slot) => *slot = Some(old),
            None => inbox.give_back(Worn::Voice(old)),
        }
    }

    /// Adds what they play.
    pub fn play(&mut self, left: &mut [f32], right: &mut [f32], inbox: &mut Inbox) {
        for slot in std::iter::once(&mut self.now).chain(&mut self.leaving) {
            let over = slot.as_mut().is_some_and(|voice| !voice.play(left, right));
            // Otherwise it stays until the next time, and is silent.
            if over && inbox.has_room() {
                slot.take().into_iter().for_each(|voice| inbox.give_back(Worn::Voice(voice)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(range: Range<usize>, looped: bool, rate: f64) -> Voice {
        let ramp: Vec<f32> = (0..100).map(|n| n as f32).collect();
        let down = ramp.iter().map(|x| -x).collect();
        Voice::new(Arc::new(SampleData::new(vec![ramp, down], rate)), range, looped, 48_000.0).unwrap()
    }

    fn play(voice: &mut Voice, frames: usize) -> (Vec<f32>, bool) {
        let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
        let goes_on = voice.play(&mut left, &mut right);
        assert!(left.iter().zip(&right).all(|(left, right)| *left == -right));
        (left, goes_on)
    }

    #[test]
    fn a_range_plays_as_it_is_once_or_round_and_round() {
        assert_eq!(play(&mut voice(10..13, false, 48_000.0), 5), (vec![10.0, 11.0, 12.0, 0.0, 0.0], false));
        assert_eq!(play(&mut voice(10..13, true, 48_000.0), 5), (vec![10.0, 11.0, 12.0, 10.0, 11.0], true));
        assert_eq!(play(&mut voice(98..500, false, 48_000.0), 3).0, [98.0, 99.0, 0.0]);
        let nothing = Arc::new(SampleData::new(vec![vec![0.0; 4]], 48_000.0));
        assert!(Voice::new(nothing.clone(), 4..9, true, 48_000.0).is_none() && Voice::new(nothing, 2..2, true, 48_000.0).is_none());
    }

    #[test]
    fn a_sound_of_another_rate_keeps_its_pitch() {
        assert_eq!(play(&mut voice(20..40, false, 24_000.0), 6).0, [20.0, 20.4375, 21.0, 21.5, 22.0, 22.5]);
        assert_eq!(play(&mut voice(20..40, false, 96_000.0), 3).0, [20.0, 22.0, 24.0]);
    }

    #[test]
    fn a_sound_that_is_cut_short_dies_away_and_is_over_then() {
        let mut voice = Voice::new(Arc::new(SampleData::new(vec![vec![1.0; 9_000]], 48_000.0)), 0..9_000, false, 48_000.0).unwrap();
        voice.leaving = true;
        let (left, goes_on) = {
            let (mut left, mut right) = ([0.0; 200], [0.0; 200]);
            let goes_on = voice.play(&mut left, &mut right);
            (left, goes_on)
        };
        assert!(!goes_on && left[0] == 1.0 && left[199] == 0.0);
        assert!(left.windows(2).all(|pair| pair[0] - pair[1] < 0.01 && pair[1] <= pair[0]));
    }
}
