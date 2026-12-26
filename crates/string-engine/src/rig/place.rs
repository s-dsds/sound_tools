//! One place of the rig: a device, its switch, and the one that is just leaving.

use super::shelf::{Now, Unit};
use super::{add, near, peak, quiet, Mono, Stereo, KNOBS, SILENCE};

/// Most feedback of an echo that is turned off: what is in it has to end.
const LAST: f32 = 0.6;

pub struct Place {
    pub unit: Option<Unit>,
    /// The one before it, until it is not heard any more.
    pub old: Option<Unit>,
    /// Whether the rig has a box here. If its device has not been brought yet, it is a plain cable.
    pub there: bool,
    /// It has just been put down where nothing was.
    pub came: bool,
    /// How much of the new one is heard, and how far the switch is on, 0..=1.
    cross: f32,
    open: f32,
    /// How far it is one of those that only add something to a sound that gets out without them: turned
    /// off, nothing goes past them, or that sound would be there twice.
    beside: f32,
    /// There is a way around it.
    pub around: bool,
    /// `open` and `beside` of the one before, as they were when it had to go.
    left: (f32, f32),
    pub on: bool,
    /// An echo here is held; a wet device gives only what it adds.
    pub held: bool,
    pub alone: bool,
    /// Somebody heard the last step of it.
    pub awake: bool,
    /// The step it has just made, and the one before if a loop needs it.
    pub out: Stereo,
    pub before: Stereo,
    pub looped: bool,
    /// Loudest value that went in and that came out.
    pub input: f32,
    pub output: f32,
}

/// How a unit is mixed with what goes past it, at the start and at the end of a step.
#[derive(Clone, Copy)]
struct Mix {
    into: (f32, f32),
    from: (f32, f32),
    past: (f32, f32),
}

const ALL: (f32, f32) = (1.0, 1.0);

impl Mix {
    /// How a unit is opened: one that keeps what it hears by its way in, so that it rings out when it is
    /// closed again, and any other by its way out. `past` of what it does not get goes past it.
    fn new(unit: &Unit, open: (f32, f32), past: f32) -> Self {
        let (into, from) = if unit.keeps() { (open, ALL) } else { (ALL, open) };
        Self { into, from, past: (past * (1.0 - open.0), past * (1.0 - open.1)) }
    }
}

/// Runs `x` through a unit, unless both are silent.
fn work(unit: &mut Unit, x: &Stereo, mix: Mix, now: &Now) -> Stereo {
    let mut y = [SILENCE; 2];
    if mix.from != (0.0, 0.0) {
        let mut wet = [SILENCE; 2];
        add(&mut wet, x, mix.into);
        if unit.idle() && wet.iter().all(quiet) {
            unit.rest();
        } else {
            if unit.mono() && wet[0] != wet[1] {
                let sum: Mono = std::array::from_fn(|i| 0.5 * (wet[0][i] + wet[1][i]));
                wet = [sum; 2];
            }
            unit.wake();
            unit.tell(now);
            let [l, r] = &mut wet;
            unit.process(l, r);
            add(&mut y, &wet, mix.from);
        }
    }
    add(&mut y, x, mix.past);
    y
}

/// The switch and all knobs of a unit, 0..=1 each.
pub fn dial(unit: &mut Unit, knobs: &[f32; KNOBS + 1]) {
    for (k, (spec, v)) in unit.model().knobs.iter().zip(&knobs[1..]).enumerate() {
        let v = spec.from_normalized(*v);
        unit.turn(k, if knobs[0] < 0.5 && unit.feedback() == Some(k) { v.min(LAST) } else { v });
    }
}

impl Place {
    pub fn new() -> Self {
        Self {
            unit: None,
            old: None,
            there: false,
            came: false,
            cross: 1.0,
            open: 1.0,
            beside: 0.0,
            around: false,
            left: (1.0, 0.0),
            on: true,
            held: false,
            alone: false,
            awake: true,
            out: [SILENCE; 2],
            before: [SILENCE; 2],
            looped: false,
            input: 0.0,
            output: 0.0,
        }
    }

    /// The switch and all knobs, 0..=1 each.
    pub fn dial(&mut self, knobs: &[f32; KNOBS + 1]) {
        self.on = knobs[0] >= 0.5;
        if let Some(unit) = &mut self.unit {
            dial(unit, knobs);
        }
    }

    /// One knob, 0..=1.
    pub fn turn(&mut self, knob: usize, v: f32) {
        if let Some(unit) = &mut self.unit {
            if let Some(spec) = unit.model().knobs.get(knob) {
                unit.turn(knob, spec.from_normalized(v));
            }
        }
    }

    /// Another device comes in, or none; what was there goes on until [`Place::over`]. At once: it is not
    /// heard, so it is given back.
    pub fn exchange(&mut self, new: Option<Unit>, knobs: &[f32; KNOBS + 1], at_once: bool) -> Option<Unit> {
        let old = std::mem::replace(&mut self.unit, new);
        self.dial(knobs);
        self.left = (self.open, self.beside);
        (self.open, self.beside) = (f32::from(u8::from(self.on)), self.wants_beside());
        if at_once || old.is_none() {
            self.cross = 1.0;
            return old;
        }
        (self.old, self.cross) = (old, 0.0);
        None
    }

    fn wants_beside(&self) -> f32 {
        f32::from(u8::from(self.around && self.unit.as_ref().is_some_and(Unit::wet)))
    }

    /// The old device is not heard any more. (Where the box itself has gone, it is its cables that fade.)
    pub fn over(&self) -> bool {
        self.old.is_none() || self.there && self.cross >= 1.0
    }

    /// Everything where it should be, and silence.
    pub fn reset(&mut self) {
        if let Some(unit) = &mut self.unit {
            unit.hold(self.held && self.on, self.alone);
            unit.reset();
        }
        (self.open, self.beside, self.cross) = (f32::from(u8::from(self.on)), self.wants_beside(), 1.0);
        self.hush();
        self.awake = true;
    }

    fn hush(&mut self) {
        (self.out, self.before) = ([SILENCE; 2], [SILENCE; 2]);
        (self.input, self.output) = (0.0, 0.0);
    }

    /// Nobody hears it: it is not worked out, and starts anew when somebody does.
    pub fn rest(&mut self) {
        // Nor does anybody hear one device go and another come.
        self.cross = 1.0;
        if std::mem::replace(&mut self.awake, false) {
            self.hush();
        }
    }

    /// Nothing left to ring.
    pub fn idle(&self) -> bool {
        // Bridged, it is not worked out at all.
        let bridged = self.open == 0.0 && self.unit.as_ref().is_some_and(|u| !u.keeps());
        let still = |u: &Option<Unit>| u.as_ref().is_none_or(Unit::idle);
        !self.awake || (bridged || still(&self.unit)) && still(&self.old) && self.out.iter().chain(&self.before).all(quiet)
    }

    /// It is an echo, and its loop is closed.
    pub fn holds(&self) -> bool {
        self.held && self.on && self.unit.as_ref().is_some_and(|u| u.model().category == amp_kit::Category::Echoes)
    }

    /// One step. `most`: how far a fade gets in it.
    pub fn run(&mut self, x: &Stereo, now: &Now, most: f32) {
        if !std::mem::replace(&mut self.awake, true) {
            self.reset();
        }
        self.input = peak(x);
        let (goal, side) = (f32::from(u8::from(self.on)), self.wants_beside());
        let from = self.open;
        self.open = near(from, goal, most);
        // While it is on this changes nothing, so then it may jump.
        self.beside = if (from, self.open) == (1.0, 1.0) { side } else { near(self.beside, side, most) };
        self.out = match &mut self.unit {
            Some(unit) => {
                // One that is switched off has to end.
                unit.hold(self.held && self.on, self.alone);
                if from == 0.0 && self.open > 0.0 && !unit.keeps() {
                    unit.reset();
                }
                let mut mix = Mix::new(unit, (from, self.open), 1.0 - self.beside);
                if self.old.is_some() && self.there {
                    // It comes in for another one, in the same way: a second fade on top of its own.
                    let cross = (self.cross, near(self.cross, 1.0, most));
                    let more = Mix::new(unit, cross, 0.0);
                    mix.into = (mix.into.0 * more.into.0, mix.into.1 * more.into.1);
                    mix.from = (mix.from.0 * more.from.0, mix.from.1 * more.from.1);
                    mix.past = (mix.past.0 * cross.0, mix.past.1 * cross.1);
                }
                work(unit, x, mix, now)
            }
            None if self.there => *x,
            None => [SILENCE; 2],
        };
        if let Some(old) = &mut self.old {
            let (open, beside) = self.left;
            let y = work(old, x, Mix::new(old, (open, open), 1.0 - beside), now);
            if self.there {
                let from = self.cross;
                self.cross = near(from, 1.0, most);
                add(&mut self.out, &y, (1.0 - from, 1.0 - self.cross));
            } else {
                self.out = y;
            }
        }
        // Whatever a device might do, the next one gets a sound and not a number.
        for x in self.out.iter_mut().flatten() {
            *x = if x.is_finite() { x.clamp(-MOST, MOST) } else { 0.0 };
        }
        self.output = peak(&self.out);
    }
}

/// No sound gets louder than this (+30 dB). What a loop makes of it still has to stay a sound.
const MOST: f32 = 32.0;
