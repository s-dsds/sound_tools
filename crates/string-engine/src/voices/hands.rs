//! What the two hands do with a string.

use super::{touch, Hold, Ramp, Voices, FINGERS, NODE, PALM, WIDE};
use crate::kind::Kind;
use crate::player::{Landing, Strike, Tool};
use string_model::{Pluck, StringVoice, Tip, Touch};

/// How hard the fingers of the left hand come down.
const LANDS: [f32; Kind::ALL.len()] = [0.6, 1.0, 1.0, 0.4];
/// How much of its foam lies on a string of Roots while it slides from fret to fret.
const SLIDES: f64 = 0.2;
/// Slower slides than this, falls and dives, are to ring.
const QUICK: f32 = 0.25;
/// How hard the right hand plucks along, softly, when the left hammers, pulls or slides a string that
/// has died down, against 0.5 for a usual note. Players do so too when a line is not to have holes.
const HELP: [f32; Kind::ALL.len()] = [0.4, 0.3, 0.32, 0.36];
/// Loudness of the noises of fingers: on the bridge of the double bass in newtons, on the others in
/// what a pickup gives.
const HANDS: [f32; Kind::ALL.len()] = [1.5, 0.02, 0.02, 0.02];
/// How firmly fingers lie on a dead string. On a guitar with all their weight they would be one more
/// place that stops it, and the piece from there to the bridge would ring; on the thick strings of a
/// bass so do any at all, and the damping alone makes them dead.
const LIE: [f64; Kind::ALL.len()] = [0.0, 0.85, 0.85, 0.0];
/// The skin of a finger that leaves the string: Hz, seconds, loudness as above.
const SKIN: [(f64, f64, f32); Kind::ALL.len()] =
    [(900.0, 0.022, 60.0), (1500.0, 0.01, 0.2), (1500.0, 0.01, 0.2), (850.0, 0.02, 0.35)];
/// The same for a pick or a finger going over a dead string.
const SCRAPE: [(f64, f64, f32); Kind::ALL.len()] =
    [(900.0, 0.03, 200.0), (2600.0, 0.045, 0.6), (2300.0, 0.05, 0.6), (900.0, 0.03, 1.4)];

impl Voices {
    pub(super) fn stop(&mut self, s: usize, fret: f32, how: Landing, noise: f32) {
        let set = how == Landing::Set;
        if set {
            self.take_string(s);
        }
        let from = self.shown_fret(s);
        let c = &mut self.courses[s];
        let string = self.rigs[c.rig].string(s);
        string.damp(None);
        string.touch(FINGERS, Touch::NONE);
        (c.hold, c.slide) = (Hold::Free, None);
        // A finger that lands makes a whole note of a harmonic.
        c.harmonic = 1.0;
        let to = f64::from(fret);
        match how {
            Landing::Set => {
                string.touch(NODE, Touch::NONE);
                c.push = Ramp::default();
                string.bend(self.bend.into());
                string.stop(to);
            }
            Landing::Hammer(force) => {
                string.hammer(to, f64::from(force * LANDS[self.kind as usize]));
                Self::help(self.kind, string, c.swing, fret, force);
            }
            Landing::Pull(force) => {
                string.pull(to, force.into());
                Self::help(self.kind, string, c.swing, fret, force);
            }
            Landing::Slide(seconds) => {
                // What the hand's own knob says is in the string already.
                let loud = if self.setup.noise > 0.0 { noise / self.setup.noise } else { 0.0 };
                // A note that was struck softly is not to get louder on its way.
                Self::help(self.kind, string, c.swing, from, 0.3 + 0.3 * (c.struck / 0.5).min(1.0));
                string.slide(to, seconds.into(), loud.into());
                if self.kind == Kind::Roots && seconds < QUICK {
                    string.touch(FINGERS, Touch::foam(SLIDES));
                }
                c.slide = Some((from, fret, 0.0, 1.0 / (seconds * self.rate).max(1.0)));
            }
        }
        c.fret = fret;
        if set && fret > 0.0 {
            // A fingertip on a fret, or on wood.
            let (hz, seconds) = if self.kind == Kind::Upright { (900.0, 0.02) } else { (2600.0, 0.012) };
            self.bursts.start(hz, 1.2, seconds, noise * HANDS[self.kind as usize]);
        }
    }

    /// Finds the string a new note of a course is to ring on.
    fn take_string(&mut self, s: usize) {
        let (home, now) = (2 * self.setup.strings, self.courses[s].rig);
        let dying = matches!(self.courses[s].hold, Hold::Damped(_)) && !self.rigs[now].string(s).is_idle();
        let next = match now {
            // New strings: what rings on the old ones is over.
            _ if now / 2 != self.setup.strings => home,
            _ if dying => now ^ 1,
            _ if self.rigs[home].string(s).is_idle() => home,
            _ => now,
        };
        if next == now {
            return;
        }
        // The bow may still be on its way off the string: nobody would come back to take it away.
        self.courses[s].bow = None;
        let left = self.rigs[now].string(s);
        left.bow(None);
        left.damp(Some(0.05));
        self.courses[s].rig = next;
        let string = self.rigs[next].string(s);
        if !string.is_idle() {
            // It has been dying for longer than the other.
            string.reset();
            self.cut = true;
        }
        (0..string_model::TOUCHES).for_each(|slot| string.touch(slot, Touch::NONE));
    }

    /// A soft pluck of what a string lacks for a note of this force.
    fn help(kind: Kind, string: &mut StringVoice, swing: f32, fret: f32, force: f32) {
        // A finger that only corrects itself is to be heard as little as can be.
        let goal = HELP[kind as usize] * (force / 0.3 - 1.0).clamp(0.0, 1.3);
        let lacks = goal * (1.0 - (swing / WIDE[kind as usize] / (1.5 * goal).max(1e-3)).powi(2));
        if lacks > 0.03 {
            let place = 0.22 * kind.scale_length() * 2f64.powf(-f64::from(fret) / 12.0);
            // A finger that joins in leaves what rings alone.
            let tip = if kind.is_guitar() { Tip::NAIL } else { Tip::SIDE };
            string.pluck(&Pluck { place, strength: lacks.into(), angle: 0.1, tip, ring_on: 0.9 });
        }
    }

    pub(super) fn damp(&mut self, s: usize, seconds: f32, noise: f32) {
        let whole = self.kind.scale_length();
        let c = &mut self.courses[s];
        let string = self.rigs[c.rig].string(s);
        let rang = !string.is_idle();
        string.damp(Some(seconds.into()));
        string.touch(NODE, Touch::NONE);
        // Fingers that go soft take the highs first; a hand that only leaves slowly does not.
        let weight = 0.9 * (1.0 - f64::from(seconds - 0.05) / 0.2).clamp(0.0, 1.0);
        let at = if c.fret > 0.5 { 0.93 * whole * 2f64.powf(-f64::from(c.fret) / 12.0) } else { 0.6 * whole };
        string.touch(FINGERS, if weight > 0.0 { Touch::fingers(at, weight) } else { Touch::NONE });
        if let Some(slide) = c.slide.take() {
            c.fret = slide.0 + (slide.1 - slide.0) * slide.2;
        }
        c.hold = Hold::Damped(((1.4 * seconds + 0.1) * self.rate) as u32 + 1);
        if rang && noise > 0.0 {
            let hz = if self.kind == Kind::Upright { 600.0 } else { 1700.0 };
            self.bursts.start(hz, 0.9, 0.02, noise * HANDS[self.kind as usize]);
        }
    }

    pub(super) fn palm(&mut self, s: usize, amount: f32) {
        self.courses[s].palm = amount;
        let string = self.rigs[self.courses[s].rig].string(s);
        // Little by little: a hand that rests already dulls a string, and one that means it leaves a
        // note that is short and still a note.
        let amount = 0.55 * f64::from(amount).powf(1.6);
        // Roots has a piece of foam under its strings, the others a hand on them.
        let touch = if amount <= 0.0 {
            Touch::NONE
        } else if self.kind == Kind::Roots {
            Touch::foam(amount)
        } else {
            Touch::palm(amount)
        };
        string.touch(PALM, touch);
    }

    pub(super) fn strike(&mut self, s: usize, strike: &Strike) {
        self.palm(s, strike.palm);
        let whole = self.kind.scale_length();
        let c = &mut self.courses[s];
        let string = self.rigs[c.rig].string(s);
        if c.hold != Hold::Free {
            // A dead string is an open one with fingers lying where they last held it. Stopped short
            // it would only be another note.
            string.stop(0.0);
            string.touch(FINGERS, Touch::fingers(whole * 2f64.powf(-f64::from(c.fret.max(2.0)) / 12.0), LIE[self.kind as usize]));
        }
        if strike.tool == Tool::Palm {
            string.strike(&touch::slap(strike));
            return;
        }
        string.pluck(&touch::pluck(self.kind, strike, 0.12));
        // What is heard of the hand itself: skin leaving a thick string, and on dead strings the
        // windings under a pick or a fingertip, which is most of the sound there is.
        let kind = self.kind as usize;
        let dead = c.hold != Hold::Free;
        let (hz, seconds, level) = if dead { SCRAPE[kind] } else { SKIN[kind] };
        if dead || !matches!(strike.tool, Tool::Pick) {
            let (hard, noise) = (strike.hardness, if dead { 0.4 + self.setup.noise } else { self.setup.noise });
            self.bursts.start(hz * f64::from(0.8 + 0.5 * hard), 0.6, seconds, noise * strike.strength.powf(1.4) * level * (0.4 + hard));
        }
        if c.hold == Hold::Free {
            self.lead = s;
            c.struck = strike.strength;
        }
    }

    pub(super) fn bow(&mut self, s: usize, force: f32, speed: f32, place: f32, seconds: f32) {
        let c = &mut self.courses[s];
        let steps = seconds * self.rate;
        let (mut v, mut press, was) = c.bow.unwrap_or((Ramp::default(), Ramp::still(force), place));
        if force <= 0.0 {
            if c.bow.is_some() {
                v.go(0.0, steps);
                c.bow = Some((v, press, was));
            }
            return;
        }
        // From a whisper to as loud as it gets: 0.05 to 0.7 m/s.
        v.go(0.05 * 14f32.powf(speed.clamp(0.0, 1.0)), steps);
        press.go(force, steps);
        c.bow = Some((v, press, place));
        c.struck = 1.0;
        self.lead = s;
    }
}
