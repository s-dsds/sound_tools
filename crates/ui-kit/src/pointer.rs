//! The pointer and its left button, handed to the frames in the order things happened.
//!
//! A frame knows one place of the pointer. If a press, a quick pull and the release all came before
//! it, the press would count where the pointer is by now, and miss the knob it was on. So a press or a
//! release is the last thing that happens in a frame, and what comes after it waits for the next one.
//! A pull has a frame before the release that ends it: with the button up already it would move nothing.

use crate::geom::Pos;
use crate::input::Input;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const DOUBLE_CLICK_TIME: Duration = Duration::from_millis(350);
const DOUBLE_CLICK_DISTANCE: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pointing {
    /// To this place, in logical pixels.
    Move(Pos),
    /// The left button, and when.
    Press(Instant),
    Release,
}

#[derive(Default)]
pub(crate) struct Pointer {
    /// The coming frame has its press or release already.
    full: bool,
    later: VecDeque<Pointing>,
    /// Where and when the button went down last, if the next press can make a double click of it.
    last_press: Option<(Instant, Pos)>,
}

impl Pointer {
    /// Something happened: it goes into `input`, or waits for a later frame.
    pub fn take(&mut self, input: &mut Input, what: Pointing) {
        if self.later.is_empty() && self.fits(input, what) {
            return self.apply(input, what);
        }
        match (self.later.back_mut(), what) {
            (Some(Pointing::Move(last)), Pointing::Move(to)) => *last = to,
            _ => self.later.push_back(what),
        }
    }

    /// A frame is done: `input` gets what the next one is to know. True if there is anything.
    pub fn next(&mut self, input: &mut Input) -> bool {
        self.full = false;
        let more = !self.later.is_empty();
        while let Some(what) = self.later.front().copied().filter(|what| self.fits(input, *what)) {
            self.later.pop_front();
            self.apply(input, what);
        }
        more
    }

    /// Whether the coming frame can still take this in.
    fn fits(&self, input: &Input, what: Pointing) -> bool {
        let pulled = input.down && input.mouse_delta != Pos::default();
        !self.full && !(pulled && what == Pointing::Release)
    }

    /// The button is taken out of the hand: what waited is forgotten, but for the place.
    pub fn let_go(&mut self, input: &mut Input) {
        let place = self.later.iter().rev().find_map(|what| if let Pointing::Move(to) = what { Some(*to) } else { None });
        self.later.clear();
        (self.full, self.last_press) = (false, None);
        if let Some(to) = place {
            self.apply(input, Pointing::Move(to));
        }
    }

    fn apply(&mut self, input: &mut Input, what: Pointing) {
        match what {
            Pointing::Move(to) => {
                input.mouse_delta = input.mouse_delta + (to - input.mouse);
                input.mouse = to;
            }
            Pointing::Press(now) => {
                input.double = self.last_press.is_some_and(|(at, place)| {
                    now.duration_since(at) < DOUBLE_CLICK_TIME && place.distance(input.mouse) < DOUBLE_CLICK_DISTANCE
                });
                // A third quick press starts over instead of chaining doubles.
                self.last_press = (!input.double).then_some((now, input.mouse));
                (input.pressed, input.down) = (true, true);
                self.full = true;
            }
            Pointing::Release => {
                // The button may have been taken out of the hand since: see `Waker::let_go`.
                input.released |= std::mem::take(&mut input.down);
                self.full = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Pointing::*;
    use super::*;

    /// What a frame sees: place, pressed, released, down, double.
    type Seen = ((f32, f32), bool, bool, bool, bool);

    /// Plays `what` before the first frame and says what the frames see until nothing is left.
    fn frames(what: &[Pointing]) -> Vec<Seen> {
        let (mut pointer, mut input) = (Pointer::default(), Input::default());
        what.iter().for_each(|what| pointer.take(&mut input, *what));
        let mut seen = Vec::new();
        loop {
            seen.push(((input.mouse.x, input.mouse.y), input.pressed, input.released, input.down, input.double));
            input.end_frame();
            if !pointer.next(&mut input) {
                return seen;
            }
        }
    }

    fn to(x: f32, y: f32) -> Pointing {
        Move(Pos::new(x, y))
    }

    #[test]
    fn a_quick_pull_before_the_first_frame_begins_where_it_was_pressed() {
        let seen = frames(&[to(1.0, 1.0), to(50.0, 60.0), Press(Instant::now()), to(50.0, 50.0), to(50.0, 20.0), Release, to(90.0, 20.0)]);
        assert_eq!(
            seen,
            [
                ((50.0, 60.0), true, false, true, false),
                ((50.0, 20.0), false, false, true, false),
                ((50.0, 20.0), false, true, false, false),
                ((90.0, 20.0), false, false, false, false),
            ]
        );
    }

    #[test]
    fn the_last_bit_of_a_pull_comes_before_the_release() {
        let (mut pointer, mut input) = (Pointer::default(), Input::default());
        for what in [to(5.0, 5.0), Press(Instant::now())] {
            pointer.take(&mut input, what);
        }
        input.end_frame();
        assert!(!pointer.next(&mut input));
        for what in [to(5.0, 9.0), Release, to(8.0, 9.0), to(9.0, 9.0)] {
            pointer.take(&mut input, what);
        }
        assert!(input.down && !input.released && input.mouse_delta.y == 4.0);
        input.end_frame();
        assert!(pointer.next(&mut input), "there is more to draw");
        assert!(input.released && !input.down && input.mouse.x == 5.0);
        input.end_frame();
        assert!(pointer.next(&mut input));
        assert!(!input.released && input.mouse.x == 9.0);
        input.end_frame();
        assert!(!pointer.next(&mut input));
    }

    #[test]
    fn a_click_within_one_frame_is_a_press_and_then_a_release() {
        let seen = frames(&[to(5.0, 5.0), Press(Instant::now()), Release]);
        assert_eq!(seen, [((5.0, 5.0), true, false, true, false), ((5.0, 5.0), false, true, false, false)]);
    }

    #[test]
    fn two_quick_clicks_are_a_double_click_even_if_no_frame_came_between_them() {
        let now = Instant::now();
        let soon = now + Duration::from_millis(120);
        let double = |what: &[Pointing]| frames(what).iter().filter(|seen| seen.4).count();
        assert_eq!(double(&[to(5.0, 5.0), Press(now), Release, Press(soon), Release]), 1);
        assert_eq!(double(&[to(5.0, 5.0), Press(now), Release, to(40.0, 5.0), Press(soon), Release]), 0, "somewhere else");
        assert_eq!(double(&[to(5.0, 5.0), Press(now), Release, Press(now + Duration::from_secs(1)), Release]), 0, "too late");
        let third = now + Duration::from_millis(240);
        assert_eq!(double(&[to(5.0, 5.0), Press(now), Release, Press(soon), Release, Press(third), Release]), 1, "not chained");
    }

    #[test]
    fn moving_between_frames_adds_up() {
        let (mut pointer, mut input) = (Pointer::default(), Input::default());
        pointer.take(&mut input, to(10.0, 0.0));
        input.end_frame();
        assert!(!pointer.next(&mut input));
        for x in [12.0, 15.0, 11.0] {
            pointer.take(&mut input, to(x, 0.0));
        }
        assert_eq!((input.mouse.x, input.mouse_delta.x), (11.0, 1.0));
    }

    #[test]
    fn a_button_taken_out_of_the_hand_does_nothing_more() {
        let (mut pointer, mut input) = (Pointer::default(), Input::default());
        for what in [to(5.0, 5.0), Press(Instant::now()), to(9.0, 9.0), Release, Press(Instant::now())] {
            pointer.take(&mut input, what);
        }
        input.let_go();
        pointer.let_go(&mut input);
        assert!(!input.down && !input.pressed);
        assert_eq!((input.mouse.x, input.mouse.y), (9.0, 9.0), "but it is where it is");
        input.end_frame();
        assert!(!pointer.next(&mut input));
        pointer.take(&mut input, Release);
        assert!(!input.released, "a late release is none");
    }
}
