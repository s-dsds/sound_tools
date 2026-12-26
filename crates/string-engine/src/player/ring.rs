//! What becomes of notes once they are struck: they end, go on to another fret, or get a finger put
//! right that came down before all keys of a chord were there.

use super::action::{Action, Landing};
use super::gesture::{Cx, Gesture, Holder};
use super::hands::{Hands, BEND, PUSHES, REST};
use super::plan::{bent, Plan};
use super::styles::{Ending, Length};
use super::voicing::Shape;
use super::TOGETHER;
use crate::kind::MAX_STRINGS;

/// Every struck note sounds at least so long, however short the key: a tap is a note.
const SHORTEST: f32 = 0.045;
/// Seconds a string takes to die under fingers that go soft in the middle of a chord.
const SOFTENED: f32 = 0.06;

impl Hands {
    /// Plans the end of what was struck, if it has one by itself. `last`: the last strike; `late`:
    /// how long after the start of its step the note was struck.
    pub(super) fn end(&mut self, cx: &Cx, p: &Plan, at: u64, last: u64, late: u64) {
        let (g, m) = (p.g, &p.g.manner);
        let shortest = last + cx.frames(0.012);
        let mut ends = g.until.map(|u| (u + late).max(last + cx.frames(0.03)));
        let mut close = cx.s.release;
        if let Length::Chop(times) = m.length {
            let chop = (at + cx.frames(cx.s.chop * times)).max(shortest);
            if ends.is_none_or(|e| chop <= e) {
                (ends, close) = (Some(chop), SOFTENED.min(cx.s.release));
            }
        }
        if let Ending::Dive { after, .. } = m.ending {
            ends = Some(last + cx.frames(after));
        }
        let Some(e) = ends else { return };
        for s in (0..MAX_STRINGS).filter(|s| p.struck[*s] && p.shape.fret(*s).is_some()) {
            if self.sings(s) {
                self.courses[s].close = close;
                // A finger that would have landed later stays away.
                self.call_off(s, e);
                self.finish(cx, s, e);
            }
        }
    }

    /// Lets a string go at a frame, the way its style does.
    pub(super) fn finish(&mut self, cx: &Cx, s: usize, at: u64) {
        let string = s as u8;
        let c = self.courses[s];
        let noise = 0.5 * cx.s.noise;
        let note = self.finger(s, at);
        let bottom = f32::from(cx.kind.range().0) - f32::from(cx.kind.tuning()[0]);
        let lets_down = s == 0 && note < 2.0 && note > bottom && matches!(c.ending, Some(Ending::Dive { .. }));
        self.lift_bow(s, at);
        match c.ending {
            Some(Ending::Fall { frets, seconds } | Ending::Dive { frets, seconds, .. }) if note >= 2.0 || lets_down => {
                // An open lowest string can only dive by its peg.
                let fret = if lets_down { bottom } else { (note - frets).max(1.0) };
                // A short way takes less time.
                let seconds = seconds * ((note - fret) / frets).sqrt();
                self.push(at, Action::Stop { string, fret, how: Landing::Slide(seconds), noise: 0.9 * cx.s.noise });
                self.push(at + cx.frames(0.85 * seconds), Action::Damp { string, seconds: 0.15, noise });
            }
            _ => self.push(at, Action::Damp { string, seconds: c.close, noise }),
        }
        self.courses[s].leaves = Some(at);
    }

    /// Now, or so many seconds after the last strike of a string if that is later.
    fn once_struck(&self, cx: &Cx, s: usize, seconds: f32) -> u64 {
        self.foresee(s, u64::MAX).struck.map_or(cx.now, |t| cx.now.max(t + cx.frames(seconds)))
    }

    /// Nobody holds this string any more.
    pub fn release(&mut self, cx: &Cx, s: usize) {
        self.courses[s].holder = Holder::Nobody;
        let at = self.once_struck(cx, s, SHORTEST);
        if self.sounds(s) && self.courses[s].leaves.is_none_or(|l| l > at) {
            self.call_off(s, at);
            self.finish(cx, s, at);
        }
    }

    /// Lets go of every string whose holder `holds` does not know.
    pub fn release_all_but(&mut self, cx: &Cx, holds: impl Fn(Holder) -> bool) {
        for s in 0..MAX_STRINGS {
            let holder = self.courses[s].holder;
            if holder != Holder::Nobody && !holds(holder) {
                self.release(cx, s);
            }
        }
    }

    /// The strings a stroke at `since` or later has struck by now, and that ring.
    pub fn fresh(&self, since: u64) -> Shape {
        let this = |s: usize| self.courses[s].wire.rings && self.courses[s].wire.struck >= Some(since);
        Shape { frets: std::array::from_fn(|s| if this(s) { self.note(s) as i8 } else { Shape::OFF }) }
    }

    /// Whether a note on this string goes on until somebody ends it.
    pub fn sings(&self, s: usize) -> bool {
        self.foresee(s, u64::MAX).rings
    }

    /// Takes the ringing note of a string to another fret. `how` is told where the finger is when
    /// it leaves, which with a landing still to come is not where it was going. False, and nothing
    /// done, if there is no way.
    pub fn go_on(&mut self, cx: &Cx, s: usize, fret: i8, holder: Holder, how: impl FnOnce(f32) -> Option<Landing>) -> bool {
        let (string, to) = (s as u8, f32::from(fret));
        let at = self.once_struck(cx, s, REST);
        let from = self.finger(s, at);
        let how = how(from);
        if how.is_none() && from != to {
            return false;
        }
        self.call_off(s, at);
        if self.foresee(s, at + 1).pushed != 0.0 {
            self.push(at, Action::Push { string, semitones: 0.0, seconds: if how.is_some() { 0.03 } else { BEND } });
        }
        // Called back before it left, it simply stays.
        if let Some(how) = how {
            let noise = cx.s.noise * if matches!(how, Landing::Slide(_)) { 0.8 } else { 0.5 };
            self.push(at, Action::Stop { string, fret: to, how, noise });
        }
        self.courses[s].holder = holder;
        if self.foresee(s, at + 1).bowed {
            self.push(at, self.bowed(cx, string, to, self.courses[s].draw, 0.03));
        }
        true
    }

    /// Damps a string at once.
    pub fn stop(&mut self, cx: &Cx, s: usize, seconds: f32) {
        self.call_off(s, cx.now);
        self.quiet(cx, s, cx.now, seconds);
    }

    /// The string was struck a moment ago. If its finger belongs somewhere else after all, it goes
    /// there: on the way it was to take anyway, or at once.
    pub(super) fn refinger(&mut self, cx: &Cx, g: &Gesture, s: usize, fret: i8, room: i8) {
        let string = s as u8;
        let (under, semitones) = bent(g, fret, room).unwrap_or((0.0, 0.0));
        let to = f32::from(fret) - under;
        let goes = self.foresee(s, self.courses[s].leaves.unwrap_or(u64::MAX));
        if (goes.fret, goes.pushed) == (to, semitones) {
            return;
        }
        let landing = |(at, action): (u64, &Action)| if let Action::Stop { how, .. } = action { Some((at, *how)) } else { None };
        let planned = self.queue.waiting(string).find_map(landing);
        self.call_off(s, cx.now);
        let is = self.courses[s].wire;
        // Right after the strike that is a finger late for it and not heard by itself.
        let ago = cx.seconds(cx.now - is.struck.unwrap_or(cx.now).min(cx.now));
        // In a pattern there was a whole stroke before it, and it is not to be another one.
        let force = if g.known { 0.1 } else { 0.3 } * (ago / TOGETHER).min(1.0);
        let finger = if to > is.fret { Landing::Hammer(force) } else { Landing::Pull(force) };
        let (at, how) = match planned {
            Some((at, how @ Landing::Slide(_))) if is.fret > 0.0 && to > 0.0 => (at, how),
            Some((at, how @ Landing::Hammer(_))) if to > is.fret => (at, how),
            _ => (cx.now, finger),
        };
        if to != is.fret {
            self.push(at, Action::Stop { string, fret: to, how, noise: 0.0 });
        }
        if semitones != is.pushed {
            let at = cx.now.max(is.struck.unwrap_or(0) + cx.frames(PUSHES));
            self.push(at, Action::Push { string, semitones, seconds: BEND * under.max(0.1) });
        }
        self.touch(cx, g, s, cx.now);
        self.courses[s].leaves = None;
    }
}
