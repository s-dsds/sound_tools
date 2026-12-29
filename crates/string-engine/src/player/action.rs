//! What the player's hands do, in words a string understands: it needs to know nothing of styles.
//!
//! For the left hand a string is always in one of two states:
//!
//! * **stopped**, after [`Action::Stop`]: it swings from the fret (0: open) to the bridge;
//! * **damped**, after [`Action::Damp`]: fingers lie on it at the last fret without pressing it
//!   down, and it dies within the given time. Struck like this it only goes "chk" or "thup".
//!
//! The right hand strikes ([`Action::Strike`]), which includes how much of the palm lies on the
//! string at that moment, or bows ([`Action::Bow`]).


/// What touches the string.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tool {
    /// The side of the thumb: widest and softest.
    Thumb,
    /// A fingertip, or on a double bass the whole side of the finger.
    #[default]
    Finger,
    /// A plectrum.
    Pick,
    /// A soft felt plectrum.
    Felt,
    /// The flat hand thrown on the strings: they hit the fingerboard, nothing is plucked.
    Palm,
    /// The bone of the thumb thrown on the string over the last frets: it hits them, springs back and rings.
    Slap,
    /// A finger hooked under the string that lets go of it high over the frets.
    Pop,
}

/// The right hand strikes one string.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Strike {
    pub tool: Tool,
    /// Where, in metres from the bridge. Always on the part that swings.
    pub place: f32,
    /// 0..=1 of what the tool can be: flesh to nail, soft to stiff.
    pub hardness: f32,
    /// How far the string is pulled, 0..=1.
    pub strength: f32,
    /// Which way: 0 along the top, 1 straight away from it, so it slaps back on the fingerboard.
    pub snap: f32,
    /// The palm on the strings by the bridge from now on, 0..=1.
    pub palm: f32,
    /// Upwards: from the high strings to the low ones.
    pub up: bool,
}

/// How a finger gets to a fret.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Landing {
    /// Put there for the strike that comes with it. What rang on the string before is over.
    Set,
    /// Comes down on the ringing string and sounds it by itself; how hard, 0..=1.
    Hammer(f32),
    /// Leaves to the side, which plucks the string at the lower fret; how hard, 0..=1.
    Pull(f32),
    /// Stays pressed and gets there in so many seconds, over the frets in between.
    Slide(f32),
}

/// One movement. Strings count from 0, the lowest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// The left hand stops a string. Frets count from the nut, 0 is open; below 0 (lowest string
    /// only) the string itself is let down, as with a detuner. `noise`, 0..=1, is the loudness of
    /// the finger: a click on a fret, a squeak along a wound string.
    Stop { string: u8, fret: f32, how: Landing, noise: f32 },
    /// The fingers go soft: the string dies within `seconds` (to -60 dB) and stays damped until
    /// the next Stop. The string itself says what is heard of the hand coming off.
    Damp { string: u8, seconds: f32 },
    /// A finger touches the string at a node, `node` frets above the stop, for a harmonic. It is
    /// there until this comes with 0, or until the next Stop or Damp.
    Touch { string: u8, node: f32 },
    /// The finger pushes the string aside: so many semitones over its fret, in `seconds`. A Stop
    /// that is Set starts from 0 again.
    Push { string: u8, semitones: f32, seconds: f32 },
    Strike { string: u8, strike: Strike },
    /// The bow is on the string, or changes how it is drawn; `force` 0 lifts it off. `speed` and
    /// `force` 0..=1, `place` in metres from the bridge, reached in `seconds`.
    Bow { string: u8, force: f32, speed: f32, place: f32, seconds: f32 },
    /// The palm on a string that rings comes down or up, 0..=1.
    Palm { string: u8, amount: f32 },
    /// The pitch wheel, for all strings.
    Bend { semitones: f32 },
    /// The left hand rocks, on all strings it stops: so many semitones up and down, reached in
    /// `seconds`.
    Vibrato { semitones: f32, hz: f32, seconds: f32 },
    /// A hand on the wood. `place`: 0 low on the big belly, 1 up on the shoulder and the side.
    Knock { place: f32, strength: f32 },
    /// Something hits the spring tank.
    Splash { strength: f32 },
    /// Everything goes into the echo, until it does not any more.
    Throw { on: bool },
    /// The foot takes the wah pedal to 0..=1 in `seconds`, starting and stopping gently.
    Foot { to: f32, seconds: f32 },
}

impl Action {
    /// The string it is about, if it is about one.
    pub const fn string(&self) -> Option<u8> {
        match *self {
            Action::Stop { string, .. }
            | Action::Damp { string, .. }
            | Action::Touch { string, .. }
            | Action::Push { string, .. }
            | Action::Strike { string, .. }
            | Action::Bow { string, .. }
            | Action::Palm { string, .. } => Some(string),
            _ => None,
        }
    }
}

/// What waits in the queue: movements, and marks for the display.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Event {
    Do(Action),
    /// The hand starts a stroke, asked for with this velocity.
    Stroke { style: u8, up: bool, place: f32, velocity: f32 },
}

/// Movements to come, in order of time; what was put in first comes first at the same frame.
#[derive(Clone)]
pub(crate) struct Queue {
    list: [(u64, Event); Queue::SIZE],
    len: usize,
}

impl Queue {
    /// More than six strings can have waiting.
    pub const SIZE: usize = 384;

    pub fn new() -> Self {
        Self { list: [(0, Event::Do(Action::Throw { on: false })); Self::SIZE], len: 0 }
    }
    pub fn clear(&mut self) {
        self.len = 0;
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// False if there is no room: then it is not in the queue.
    #[must_use]
    pub fn push(&mut self, frame: u64, event: Event) -> bool {
        if self.len == Self::SIZE {
            return false;
        }
        let at = self.list[..self.len].partition_point(|e| e.0 <= frame);
        self.list.copy_within(at..self.len, at + 1);
        self.list[at] = (frame, event);
        self.len += 1;
        true
    }

    /// The next movement, if it is before `end`.
    pub fn pop(&mut self, end: u64) -> Option<(u64, Event)> {
        if self.len == 0 || self.list[0].0 >= end {
            return None;
        }
        let first = self.list[0];
        self.list.copy_within(1..self.len, 0);
        self.len -= 1;
        Some(first)
    }

    /// What waits for a string, in order.
    pub fn waiting(&self, string: u8) -> impl Iterator<Item = (u64, &Action)> {
        self.list[..self.len].iter().filter_map(move |(frame, event)| match event {
            Event::Do(action) if action.string() == Some(string) => Some((*frame, action)),
            _ => None,
        })
    }

    /// Takes out what `gone` says.
    pub fn cancel(&mut self, gone: impl Fn(u64, &Action) -> bool) {
        let mut kept = 0;
        for i in 0..self.len {
            if !matches!(&self.list[i], (frame, Event::Do(action)) if gone(*frame, action)) {
                self.list[kept] = self.list[i];
                kept += 1;
            }
        }
        self.len = kept;
    }

    /// Takes out what `string` was going to do from `from` on.
    pub fn cancel_string(&mut self, string: u8, from: u64) {
        self.cancel(|frame, action| frame >= from && action.string() == Some(string));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn damp(string: u8) -> Event {
        Event::Do(Action::Damp { string, seconds: 0.1 })
    }

    #[test]
    fn movements_come_out_in_order_and_ties_as_they_went_in() {
        let mut q = Queue::new();
        for (frame, string) in [(5, 0), (3, 1), (5, 2), (9, 3), (3, 4)] {
            assert!(q.push(frame, damp(string)));
        }
        let out: Vec<_> = std::iter::from_fn(|| q.pop(9)).collect();
        assert_eq!(out, [(3, damp(1)), (3, damp(4)), (5, damp(0)), (5, damp(2))]);
        assert!(!q.is_empty() && q.pop(10).is_some() && q.is_empty());
    }

    #[test]
    fn a_string_can_be_told_to_forget_its_plans() {
        let mut q = Queue::new();
        for (frame, string) in [(1, 0), (2, 1), (3, 0), (4, 1)] {
            assert!(q.push(frame, damp(string)));
        }
        q.cancel_string(0, 2);
        let out: Vec<_> = std::iter::from_fn(|| q.pop(100)).collect();
        assert_eq!(out, [(1, damp(0)), (2, damp(1)), (4, damp(1))]);
    }

    #[test]
    fn a_full_queue_says_so() {
        let mut q = Queue::new();
        assert!((0..Queue::SIZE).all(|i| q.push(i as u64, damp(0))));
        assert!(!q.push(0, damp(1)));
        assert_eq!(q.pop(1), Some((0, damp(0))));
        assert!(q.push(0, damp(1)));
    }
}
