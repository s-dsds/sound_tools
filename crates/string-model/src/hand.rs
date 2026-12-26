//! What strikes the string: fingers, nails, picks, a thumb.
//!
//! A pluck is a contact. The pulled-aside string is put there at once, with the finger holding it
//! (so there is no waiting for a pull that would take 30 ms), and then the finger lets go the way
//! flesh or a pick does. That way of letting go is the tone.

use crate::pair::Pair;
use crate::waves::Waves;

/// Most cells a finger is wide.
const CELLS: usize = 12;

/// What touches the string, and how it leaves it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tip {
    /// Metres of string it covers.
    pub width: f64,
    /// Seconds it takes to slide off the string.
    pub release: f64,
    /// Damping of what still rings under it, as a fraction of the string's own resistance.
    pub damping: f64,
    /// Radians the string is turned by as it rolls off: a round fingertip sends it into an orbit.
    pub roll: f64,
    /// Noise of skin or pick on the winding, 0..=1.
    pub scrape: f64,
    /// Seconds it goes on rubbing.
    pub rub: f64,
    /// Click of landing on the string, 0..=1.
    pub click: f64,
    /// How different one stroke is from the next, 0..=1: no hand comes back to the same millimetre.
    pub vary: f64,
}

impl Tip {
    /// The side of the thumb: round, slow, no edge at all.
    pub const THUMB: Tip = Tip { width: 0.028, release: 0.0055, damping: 1.2, roll: 0.5, scrape: 0.2, rub: 0.012, click: 0.06, vary: 0.5 };
    /// The side of the first finger laid along the string, as jazz bassists do.
    pub const SIDE: Tip = Tip { width: 0.022, release: 0.0036, damping: 1.0, roll: 0.6, scrape: 0.6, rub: 0.012, click: 0.12, vary: 0.5 };
    /// The tip of the finger.
    pub const FINGERTIP: Tip = Tip { width: 0.011, release: 0.0020, damping: 0.7, roll: 0.4, scrape: 0.45, rub: 0.01, click: 0.1, vary: 0.5 };
    pub const FELT: Tip = Tip { width: 0.008, release: 0.0013, damping: 0.5, roll: 0.2, scrape: 0.5, rub: 0.012, click: 0.12, vary: 0.5 };
    pub const NAIL: Tip = Tip { width: 0.002, release: 0.00045, damping: 0.3, roll: 0.2, scrape: 0.5, rub: 0.007, click: 0.3, vary: 0.5 };
    pub const PICK: Tip = Tip { width: 0.0008, release: 0.00012, damping: 0.2, roll: 0.05, scrape: 0.6, rub: 0.006, click: 0.6, vary: 0.5 };

    /// From the thumb (0) over the side of the finger, the fingertip and the nail to a pick (1).
    pub fn hardness(hard: f64) -> Tip {
        const STEPS: [Tip; 5] = [Tip::THUMB, Tip::SIDE, Tip::FINGERTIP, Tip::NAIL, Tip::PICK];
        let x = crate::clean(hard, 0.0, 1.0, 0.3) * 4.0;
        let i = (x as usize).min(3);
        STEPS[i].blend(STEPS[i + 1], x - i as f64)
    }

    /// Between two; sizes and times by ratio.
    pub fn blend(self, o: Tip, x: f64) -> Tip {
        let ratio = |a: f64, b: f64| a * (b / a).powf(x);
        let mix = |a: f64, b: f64| a + (b - a) * x;
        Tip {
            width: ratio(self.width, o.width),
            release: ratio(self.release, o.release),
            damping: mix(self.damping, o.damping),
            roll: mix(self.roll, o.roll),
            scrape: mix(self.scrape, o.scrape),
            rub: ratio(self.rub, o.rub),
            click: mix(self.click, o.click),
            vary: mix(self.vary, o.vary),
        }
    }

    pub(crate) fn clean(self) -> Tip {
        let c = crate::clean;
        Tip {
            width: c(self.width, 0.0001, 0.1, 0.01),
            release: c(self.release, 0.00002, 0.03, 0.002),
            damping: c(self.damping, 0.0, 10.0, 0.5),
            roll: c(self.roll, -3.2, 3.2, 0.0),
            scrape: c(self.scrape, 0.0, 1.0, 0.0),
            rub: c(self.rub, 0.0005, 0.1, 0.01),
            click: c(self.click, 0.0, 1.0, 0.0),
            vary: c(self.vary, 0.0, 1.0, 0.0),
        }
    }
}

/// One pluck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pluck {
    /// Metres from the bridge.
    pub place: f64,
    /// 0..=1 of the strongest pull the string takes.
    pub strength: f64,
    /// Radians: 0 pulls across the fingerboard, PI/2 straight off it (it comes back to slap),
    /// negative presses towards it.
    pub angle: f64,
    pub tip: Tip,
    /// What the landing finger leaves of the note that still rang: 1 all of it, 0 nothing.
    pub ring_on: f64,
}

impl Default for Pluck {
    fn default() -> Self {
        Self { place: 0.2, strength: 0.6, angle: 0.3, tip: Tip::FINGERTIP, ring_on: 0.25 }
    }
}

impl Pluck {
    pub(crate) fn clean(self) -> Self {
        let c = crate::clean;
        Self {
            place: c(self.place, 0.0, 2.0, 0.2),
            strength: c(self.strength, 0.0, 1.0, 0.5),
            angle: c(self.angle, -1.6, 1.6, 0.3),
            tip: self.tip.clean(),
            ring_on: c(self.ring_on, 0.0, 1.0, 0.25),
        }
    }
}

/// A thing with weight thrown at the string and bouncing off: the thumb of a slap, the hand of a
/// slapped upright.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    /// Metres from the bridge.
    pub place: f64,
    /// 0..=1.
    pub strength: f64,
    /// 0 a flat palm, 1 the bone of the thumb.
    pub hard: f64,
}

/// Small deterministic noise.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Noise(pub u32);

impl Noise {
    /// -1..1.
    #[inline(always)]
    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0 as i32) / 2_147_483_648.0
    }
}

/// The finger on the string.
#[derive(Clone, Debug)]
pub(crate) struct Finger {
    pub on: bool,
    first: usize,
    count: usize,
    step: usize,
    weight: [f64; CELLS],
    /// Sum of the squared weights: how much the part under the finger gives as one.
    give: f64,
    push: Pair,
    was: Pair,
    rest: Pair,
    /// What it takes to hold the string, per sample.
    hold: Pair,
    roll: f64,
    drag: f64,
    spring: f64,
    /// How it still goes along with the string it landed on, in two stages, and how much of that is left
    /// a sample later; 0 if it does not.
    flow: [Pair; 2],
    ebb: f64,
    /// Samples until it finds out.
    feels: u32,
    age: f64,
    per_sample: f64,
    /// How hard it rubs now (metres of wave per sample), what a sample leaves of that, and when it is over.
    rub: f64,
    rub_fall: f64,
    rub_end: f64,
    /// The band of the noise it makes, and the followers that cut it out: two from above, one from below.
    grain: [f64; 2],
    low: [Pair; 3],
    /// What the noise has pushed so far. It comes from under the middle of the finger: spread evenly over
    /// its width the fine part of it would cancel itself out.
    grit: Pair,
    middle: usize,
}

/// Where a pull on the string acts, before it does.
pub(crate) struct Grip {
    pub first: usize,
    pub count: usize,
    pub step: usize,
    pub weight: [f64; CELLS],
}

impl Grip {
    /// `width` cells around `centre`, inside `1..free`. More in the middle than at the sides.
    pub fn new(centre: usize, width: f64, free: usize) -> Self {
        let wide = (width.round() as usize).clamp(1, free / 4 + 1);
        let step = wide.div_ceil(CELLS).max(1);
        let count = (wide / step).clamp(1, CELLS);
        let span = (count - 1) * step;
        let first = centre.saturating_sub(span / 2).clamp(1, free.saturating_sub(span + 1).max(1));
        let mut weight = [0.0; CELLS];
        let mut sum = 0.0;
        for (i, w) in weight[..count].iter_mut().enumerate() {
            let x = (i as f64 + 0.5) / count as f64;
            *w = (std::f64::consts::PI * x).sin();
            sum += *w;
        }
        weight.iter_mut().for_each(|w| *w /= sum);
        Self { first, count, step, weight }
    }
    pub fn centre(&self) -> f64 {
        (0..self.count).map(|i| (self.first + i * self.step) as f64 * self.weight[i]).sum()
    }
    /// Something along the string, averaged as the finger feels it.
    pub fn mean(&self, y: impl Fn(usize) -> Pair) -> Pair {
        (0..self.count).fold(Pair::ZERO, |a, i| a + y(self.first + i * self.step) * self.weight[i])
    }
    /// Share of the pull at cell `k`.
    pub fn at(&self, k: usize) -> f64 {
        if k < self.first || (k - self.first) % self.step != 0 {
            return 0.0;
        }
        let i = (k - self.first) / self.step;
        if i < self.count {
            self.weight[i]
        } else {
            0.0
        }
    }
}

impl Finger {
    pub fn new() -> Self {
        Self {
            on: false,
            first: 1,
            count: 0,
            step: 1,
            weight: [0.0; CELLS],
            give: 1.0,
            push: Pair::ZERO,
            was: Pair::ZERO,
            rest: Pair::ZERO,
            hold: Pair::ZERO,
            roll: 0.0,
            drag: 0.0,
            spring: 0.0,
            age: 0.0,
            flow: [Pair::ZERO; 2],
            ebb: 0.0,
            feels: 0,
            per_sample: 1.0,
            rub: 0.0,
            rub_fall: 0.0,
            rub_end: 0.0,
            grain: [1.0; 2],
            low: [Pair::ZERO; 3],
            grit: Pair::ZERO,
            middle: 1,
        }
    }

    /// Takes hold of a string that is at `rest` and already has the shape of being held with `hold`
    /// (metres of wave per sample), and starts letting go.
    pub fn take(&mut self, rest: Pair, grip: &Grip, hold: Pair, tip: &Tip, rate: f64, spring: f64) {
        self.on = true;
        self.first = grip.first;
        self.count = grip.count;
        self.step = grip.step;
        self.weight = grip.weight;
        self.give = grip.weight.iter().map(|w| w * w).sum();
        self.rest = rest;
        self.was = rest;
        // One sample back, so that the first adds nothing yet.
        self.push = -hold;
        self.hold = hold;
        self.roll = tip.roll;
        self.drag = tip.damping;
        self.spring = spring;
        self.age = 0.0;
        (self.flow, self.ebb, self.feels) = ([Pair::ZERO; 2], 0.0, 0);
        self.per_sample = 1.0 / (tip.release * rate).max(1.0);
        self.rub = 0.0;
        self.low = [Pair::ZERO; 3];
        self.grit = Pair::ZERO;
        self.middle = grip.first + grip.count / 2 * grip.step;
    }

    /// It lands on a string that moves: it goes along with that and comes to a stop with it within a few
    /// milliseconds. Otherwise its drag stops the string in one sample, and that is a knock.
    pub fn go_along(&mut self, rate: f64) {
        // In the sample of the stroke itself nothing has moved yet.
        self.feels = 2;
        self.ebb = (-1.0 / (0.0015 * rate)).exp();
    }

    /// Rubs over the string from now on: a noise of `force` (metres of wave per sample) that is gone
    /// `seconds` later, as fine as the windings and the edge that goes over them make it (`hz`).
    pub fn rub(&mut self, force: f64, seconds: f64, hz: f64, rate: f64) {
        self.rub = force;
        self.rub_end = 0.01 * force;
        self.rub_fall = (-4.6 / (seconds * rate)).exp();
        self.grain = [2.3, 0.5].map(|x| 1.0 - (-std::f64::consts::TAU * x * hz / rate).exp());
    }

    fn under(&self, waves: &Waves) -> Pair {
        let mut y = Pair::ZERO;
        for i in 0..self.count {
            y += waves.shape(self.first + i * self.step) * self.weight[i];
        }
        y
    }

    #[inline(always)]
    pub fn lay(&self, waves: &mut Waves) {
        for i in 0..self.count {
            waves.lay(self.first + i * self.step, self.push * self.weight[i]);
        }
        waves.lay(self.middle, self.grit);
    }
    #[inline(always)]
    pub fn pass(&self, waves: &mut Waves) {
        for i in 0..self.count {
            waves.pass(self.first + i * self.step, self.push * self.weight[i]);
        }
        waves.pass(self.middle, self.grit);
    }
    pub fn seen(&mut self, waves: &Waves) {
        self.was = self.under(waves);
    }

    /// One sample; false once it has let go.
    #[inline(always)]
    pub fn tick(&mut self, waves: &mut Waves, noise: &mut Noise) -> bool {
        self.age += self.per_sample;
        let x = self.age.min(1.0);
        // Slowly at first; then the skin is off the string all of a sudden. That end is the snap.
        let left = (0.5 * std::f64::consts::PI * x).cos();
        // The string rolls off a round tip: the pull turns down, towards the board.
        let (sin, cos) = (self.roll * x).sin_cos();
        let hold = self.hold;
        let hold = Pair([hold.0[0] * cos - hold.0[1] * sin, hold.0[1] * cos + hold.0[0] * sin]);
        let free = self.under(waves);
        if self.ebb > 0.0 {
            if self.feels > 0 {
                self.feels -= 1;
                if self.feels == 0 {
                    // Against where it would be now if the finger held it as it does and did nothing else.
                    self.flow = [free + hold * self.give - self.was; 2];
                }
            }
            self.flow[0] = self.flow[0] * self.ebb;
            self.flow[1] = self.flow[0] + (self.flow[1] - self.flow[0]) * self.ebb;
            self.rest += self.flow[1];
        }
        let pull = hold + (self.rest - free) * self.spring - (free - self.was - self.flow[1]) * self.drag;
        let f = pull * (left / (1.0 + left * self.give * (self.spring + self.drag)));
        let rubs = self.rub > self.rub_end;
        if rubs {
            // Skin or an edge on winding catches and slips, in both directions of motion.
            let n = Pair([noise.next(), noise.next()]);
            let [first, high, low] = &mut self.low;
            *first += (n - *first) * self.grain[0];
            *high += (*first - *high) * self.grain[0];
            *low += (*high - *low) * self.grain[1];
            let grit = (*high - *low) * (self.rub * x);
            self.grit += grit;
            waves.lay(self.middle, grit);
            self.rub *= self.rub_fall;
        }
        self.push += f;
        self.was = free + f * self.give;
        for i in 0..self.count {
            waves.lay(self.first + i * self.step, f * self.weight[i]);
        }
        x < 1.0 || rubs
    }

    /// The furthest cell it holds.
    pub fn last(&self) -> usize {
        self.first + self.count.saturating_sub(1) * self.step
    }
    /// What it has pushed so far at cell `k`.
    pub fn at(&self, k: usize) -> Pair {
        let held = if self.on { self.count } else { 0 };
        let here = (0..held).filter(|i| self.first + i * self.step == k);
        let grit = if self.on && k == self.middle { self.grit } else { Pair::ZERO };
        here.fold(grit, |a, i| a + self.push * self.weight[i])
    }
    /// Between samples.
    pub fn let_go(&mut self, waves: &mut Waves) {
        if self.on {
            self.on = false;
            for i in 0..self.count {
                waves.shift_below(self.first + i * self.step, self.push * self.weight[i]);
            }
            waves.shift_below(self.middle, self.grit);
        }
    }
}

/// The thumb in flight.
#[derive(Clone, Debug)]
pub(crate) struct Thumb {
    pub on: bool,
    cell: usize,
    at: f64,
    speed: f64,
    /// Contact spring, and how far one sample of force moves the thumb, against the string.
    spring: f64,
    weight: f64,
    push: f64,
    samples: u32,
}

impl Thumb {
    pub fn new() -> Self {
        Self { on: false, cell: 1, at: 0.0, speed: 0.0, spring: 0.0, weight: 0.0, push: 0.0, samples: 0 }
    }

    pub fn cell(&self) -> usize {
        self.cell
    }
    /// From where the string is, `at`: `metres` per second towards the board, `mass` in kg,
    /// `stiffness` in N/m.
    #[allow(clippy::too_many_arguments)]
    pub fn throw(&mut self, at: f64, cell: usize, metres: f64, mass: f64, stiffness: f64, per_newton: f64, dt: f64) {
        *self = Self {
            on: true,
            cell,
            at,
            speed: -metres * dt,
            spring: stiffness * per_newton,
            weight: dt * dt / mass / per_newton,
            push: 0.0,
            samples: (0.02 / dt) as u32,
        };
    }

    #[inline(always)]
    pub fn lay(&self, waves: &mut Waves) {
        waves.lay(self.cell, Pair([self.push, 0.0]));
    }
    #[inline(always)]
    pub fn pass(&self, waves: &mut Waves) {
        waves.pass(self.cell, Pair([self.push, 0.0]));
    }

    /// One sample; false once it has bounced off.
    #[inline(always)]
    pub fn tick(&mut self, waves: &mut Waves) -> bool {
        let (a, b) = (waves.out_at(self.cell), waves.in_at(self.cell));
        let free = waves.cells[a].0[0] + waves.cells[b].0[0];
        let at = self.at + self.speed;
        let f = (self.spring * (free - at) / (1.0 + self.spring * (1.0 + self.weight))).max(0.0);
        self.push -= f;
        self.speed += f * self.weight;
        self.at += self.speed;
        waves.lay(self.cell, Pair([-f, 0.0]));
        self.samples = self.samples.saturating_sub(1);
        self.samples > 0 && (f > 0.0 || self.speed < 0.0)
    }

    pub fn at(&self, k: usize) -> Pair {
        if self.on && self.cell == k { Pair([self.push, 0.0]) } else { Pair::ZERO }
    }
    pub fn let_go(&mut self, waves: &mut Waves) {
        if self.on {
            self.on = false;
            waves.shift_below(self.cell, Pair([self.push, 0.0]));
        }
    }
}
