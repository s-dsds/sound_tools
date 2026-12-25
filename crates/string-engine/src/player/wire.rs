//! What is true of a string: one state, changed by movements that are carried out and by nothing
//! else. What will be true is the same state after what waits in the queue. So a plan that is
//! called off leaves no trace, and what the hands believe cannot differ from what the string does.

use super::action::{Action, Landing, Queue};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wire {
    /// Where the finger is, and how many semitones it pushes the string up there.
    pub fret: f32,
    pub pushed: f32,
    /// It presses the string down, or the string is open. If not, it only lies on it.
    pub stopped: bool,
    /// Struck or bowed like that, and not damped since.
    pub rings: bool,
    pub bowed: bool,
    /// The frame of the strike that made it ring last.
    pub struck: Option<u64>,
}

impl Wire {
    /// The movement is carried out. It must be one of this string.
    pub fn follow(&mut self, frame: u64, action: &Action) {
        match *action {
            Action::Stop { fret, how, .. } => {
                (self.fret, self.stopped) = (fret, true);
                if how == Landing::Set {
                    self.pushed = 0.0;
                }
            }
            Action::Push { semitones, .. } => self.pushed = semitones,
            Action::Damp { .. } => (self.stopped, self.rings) = (false, false),
            Action::Strike { .. } if self.stopped => (self.rings, self.struck) = (true, Some(frame)),
            Action::Bow { force, .. } => {
                if force > 0.0 && !self.bowed {
                    (self.rings, self.struck) = (true, Some(frame));
                }
                self.bowed = force > 0.0;
            }
            _ => {}
        }
    }

    /// The same string once everything that waits for it before `until` is done.
    pub fn after(mut self, queue: &Queue, string: usize, until: u64) -> Self {
        for (frame, action) in queue.waiting(string as u8).take_while(|w| w.0 < until) {
            self.follow(frame, action);
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::super::action::{Event, Strike};
    use super::*;

    #[test]
    fn a_plan_that_is_called_off_leaves_no_trace() {
        let stop = |fret, how| Action::Stop { string: 1, fret, how, noise: 0.0 };
        let mut queue = Queue::new();
        let mut wire = Wire::default();
        wire.follow(3, &stop(5.0, Landing::Set));
        wire.follow(3, &Action::Strike { string: 1, strike: Strike::default() });
        for (frame, action) in [(20, stop(7.0, Landing::Hammer(0.5))), (40, Action::Damp { string: 1, seconds: 0.1, noise: 0.0 })] {
            assert!(queue.push(frame, Event::Do(action)));
        }
        assert_eq!(wire.after(&queue, 1, 20), wire, "not yet");
        let later = wire.after(&queue, 1, 40);
        assert_eq!((later.fret, later.rings, later.struck), (7.0, true, Some(3)));
        assert!(!wire.after(&queue, 1, u64::MAX).rings);
        assert_eq!(wire.after(&queue, 0, u64::MAX), wire, "another string is no business of this one");
        queue.cancel_string(1, 10);
        assert_eq!(wire.after(&queue, 1, u64::MAX), wire);
    }

    #[test]
    fn a_strike_on_a_damped_string_does_not_make_it_ring() {
        let mut wire = Wire { fret: 3.0, ..Wire::default() };
        wire.follow(9, &Action::Strike { string: 0, strike: Strike::default() });
        assert_eq!(wire, Wire { fret: 3.0, ..Wire::default() });
    }
}
