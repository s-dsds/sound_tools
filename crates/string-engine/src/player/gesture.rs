//! A gesture: one movement of both hands, before it is worked out string by string.

use super::action::Landing;
use super::fingering;
use super::random::Dice;
use super::settings::{Direction, Legato, Settings};
use super::styles::Manner;
use super::voicing::Shape;
use crate::kind::Kind;

/// Who keeps a note going.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Holder {
    #[default]
    Nobody,
    /// A key of the left hand.
    Key(u8),
    /// All keys of the left hand together: a chord as played.
    Chord,
    /// A right hand key.
    Right(u8),
    /// A pattern, as long as anything is held for it.
    Pattern,
}

/// What a gesture is played with.
#[derive(Clone, Copy)]
pub struct Cx<'a> {
    pub kind: Kind,
    pub s: &'a Settings,
    pub sample_rate: f64,
    pub now: u64,
    /// Dig and Mute with the wheels, and the vibrato of the wheels alone in semitones.
    pub dig: f32,
    pub mute: f32,
    pub vibrato: f32,
}

impl Cx<'_> {
    pub fn frames(&self, seconds: f32) -> u64 {
        (f64::from(seconds.max(0.0)) * self.sample_rate).round() as u64
    }
    pub fn seconds(&self, frames: u64) -> f32 {
        (frames as f64 / self.sample_rate) as f32
    }
}

/// One movement of the right hand and what the left hand does for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gesture {
    /// The frame it is meant for. If it was not `known` before, graces come first and it is late.
    pub at: u64,
    pub known: bool,
    pub manner: Manner,
    pub style: u8,
    /// How hard, 0..=1.
    pub level: f32,
    pub up: bool,
    /// What the left hand holds.
    pub shape: Shape,
    /// The strings the right hand goes over: the first, and the one after the last. A pick also
    /// hits those of them the left hand does not hold.
    pub over: (usize, usize),
    /// The frame its step is over, in patterns.
    pub until: Option<u64>,
    pub holder: Holder,
    /// Strings it is not about ring on (double stops).
    pub keep: bool,
    /// The same stroke again, with keys that came a moment later, and the frame it began at: what
    /// it has struck already is not struck again.
    pub joins: Option<u64>,
    /// The hand slides from where it is, in so many seconds, instead of being put there.
    pub slides: Option<f32>,
    /// Frames of a sixteenth.
    pub sixteenth: f64,
    pub dice: Dice,
}

/// Which way the next stroke goes.
pub fn direction(s: &Settings, was_up: bool, by_beat: bool) -> bool {
    match s.direction {
        Direction::Alternate => !was_up,
        Direction::ByBeat => by_beat,
        Direction::Down => false,
        Direction::Up => true,
    }
}

/// How an overlapping note of this level goes on from `from` to `to` on the same string; None: strike it.
pub fn legato(kind: Kind, s: &Settings, hand: &fingering::Hand, from: f32, to: i8, level: f32) -> Option<Landing> {
    let from = from.round() as i8;
    let far = (to - from).abs();
    if far == 0 || from < 0 || to < 0 {
        // Under the open string there is no fret to come from or go to.
        return None;
    }
    let near = match (from, to) {
        // To the open string from anywhere, from it as far as a finger falls.
        (_, 0) => true,
        (0, _) => far <= 5,
        // Two frets next to each other, or both under the hand.
        _ => far <= 2 || far <= fingering::span(kind) + 1 && hand.shift(kind, to) == 0.0,
    };
    let force = 0.33 + 0.35 * level;
    let finger = if to > from { Landing::Hammer(force) } else { Landing::Pull(force) };
    let slide = Landing::Slide(s.slide);
    match s.legato {
        Legato::Off => None,
        Legato::Hammer => near.then_some(finger),
        // Nothing slides to or from an open string.
        Legato::Slide => Some(if to == 0 || from == 0 { finger } else { slide }),
        Legato::ByInterval if near => Some(finger),
        Legato::ByInterval => (far <= 12 && from > 0).then_some(slide),
    }
}
