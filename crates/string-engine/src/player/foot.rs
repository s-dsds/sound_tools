//! The foot on the wah pedal.
//!
//! The pedal always goes from the heel side to the toe side of where the Pedal knob has it, by
//! Depth; what makes it move is the player's choice. Wheels move all of that along, so they are
//! heard at any Depth.

use super::action::Action;
use super::gesture::Cx;
use super::groove::Clock;
use super::hands::Hands;
use super::settings::{Motion, Settings};
use super::styles::With;

/// Fast as a foot that follows the touch opens, and slow as it closes again, in seconds.
const OPEN: f32 = 0.015;
const CLOSE: f32 = 0.28;
/// One "wow" of the Quack style.
const WOW: (f32, f32) = (0.11, 0.3);

#[derive(Clone, Copy, Debug, Default)]
pub struct Foot {
    /// The half of the rock it is in, for Beat.
    half: Option<i64>,
    /// What the pedal was last told to rest at.
    rest: Option<f32>,
    /// A stroke moves it up to this frame; only then it goes where a knob or a wheel wants it.
    busy: u64,
}

/// Where the pedal is with the wheels: it goes from `low` to `high`.
#[derive(Clone, Copy, Debug)]
struct Travel {
    pedal: f32,
    low: f32,
    high: f32,
}

fn travel(s: &Settings, wheel: f32) -> Travel {
    let at = |place: f32| (place + wheel).clamp(0.0, 1.0);
    Travel { pedal: at(s.pedal), low: at(s.pedal * (1.0 - s.depth)), high: at(s.pedal + (1.0 - s.pedal) * s.depth) }
}

/// Where it is while nothing moves it.
fn resting(s: &Settings, t: Travel) -> f32 {
    match s.motion {
        Motion::Pedal | Motion::Groove => t.pedal,
        _ => t.low,
    }
}

fn go(hands: &mut Hands, at: u64, to: f32, seconds: f32) {
    // One foot: a new way takes the place of what it was going to do.
    hands.queue.cancel(|frame, a| frame >= at && matches!(a, Action::Foot { .. }));
    hands.push(at, Action::Foot { to, seconds });
}

impl Foot {
    /// The hand strikes at `at`.
    pub fn stroke(&mut self, cx: &Cx, hands: &mut Hands, wheel: f32, at: u64, up: bool, level: f32, with: With) {
        if !cx.s.wah {
            return;
        }
        let t = travel(cx.s, wheel);
        let rest = resting(cx.s, t);
        let (open, seconds, back) = match cx.s.motion {
            _ if with == With::Quack => (t.high.max(0.8), WOW.0, Some(WOW.1)),
            Motion::Touch => (t.low + (t.high - t.low) * level, OPEN, Some(CLOSE)),
            Motion::Strokes => (if up { t.high } else { t.low }, cx.s.foot, None),
            _ => return,
        };
        go(hands, at, open, seconds);
        self.busy = at + cx.frames(seconds);
        if let Some(seconds) = back {
            hands.push(self.busy, Action::Foot { to: rest, seconds });
            self.busy += cx.frames(seconds);
        }
        self.rest = Some(rest);
    }

    /// A step of a pattern with a wah line, whether it plays or not.
    pub fn step(&mut self, cx: &Cx, hands: &mut Hands, wheel: f32, at: u64, wah: f32) {
        if cx.s.wah && cx.s.motion == Motion::Groove {
            let drawn = cx.s.pedal + (wah - cx.s.pedal) * cx.s.depth;
            go(hands, at, (drawn + wheel).clamp(0.0, 1.0), cx.s.foot);
        }
    }

    /// A knob or a wheel has moved where it rests: when it follows, which is not while a stroke has
    /// it busy.
    pub fn strays(&self, s: &Settings, wheel: f32) -> Option<u64> {
        (s.wah && self.rest != Some(resting(s, travel(s, wheel)))).then_some(self.busy)
    }

    pub fn rest(&mut self, cx: &Cx, hands: &mut Hands, wheel: f32) {
        let to = resting(cx.s, travel(cx.s, wheel));
        self.rest = Some(to);
        go(hands, cx.now, to, if cx.s.motion == Motion::Pedal { 0.01 } else { cx.s.foot });
    }

    /// Rocking in time: when the next half begins, if before `end`. `awake`: somebody plays.
    pub fn due(&mut self, s: &Settings, clock: &Clock, awake: bool, now: u64, end: u64) -> Option<u64> {
        if !s.wah || s.motion != Motion::Beat || !awake {
            self.half = None;
            return None;
        }
        let half = 0.5 * s.rock;
        let at = |frame: u64| ((clock.beat(s.key_sync, frame) + clock_hair(clock)) / half).floor() as i64;
        if self.half != Some(at(now)) {
            return Some(now);
        }
        if at(end.saturating_sub(1)) == at(now) {
            return None;
        }
        // Where the next half begins, to the frame.
        let next = clock.frame(s.key_sync, (at(now) + 1) as f64 * half);
        Some(((next - HAIR).ceil() as u64).clamp(now + 1, end - 1))
    }

    /// The half that begins at `cx.now`.
    pub fn rock(&mut self, cx: &Cx, clock: &Clock, hands: &mut Hands, wheel: f32) {
        let half = 0.5 * cx.s.rock;
        let beat = clock.beat(cx.s.key_sync, cx.now) + clock_hair(clock);
        let n = (beat / half).floor();
        self.half = Some(n as i64);
        let t = travel(cx.s, wheel);
        let left = clock.frames((n + 1.0) * half - beat).max(1.0);
        go(hands, cx.now, if n.rem_euclid(2.0) == 0.0 { t.high } else { t.low }, (left / cx.sample_rate) as f32);
    }

    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

/// A frame this close before a boundary is on it.
const HAIR: f64 = 1e-3;

fn clock_hair(clock: &Clock) -> f64 {
    HAIR / clock.frames(1.0)
}
