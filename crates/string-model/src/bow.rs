//! The bow: hair and rosin that hold the string until they no longer can.
//!
//! At every sample the friction and the string's own resistance are solved together, with the
//! right memory: a string that slides goes on sliding until sliding is no longer possible, and one
//! that is held stays held until the force is too much (Friedlander's construction).

use crate::hand::Noise;
use crate::pair::Pair;
use crate::waves::Waves;

/// Grip of rosin when it holds, and when it slides fast; and the speed (m/s) at which it is
/// halfway between. The usual shape of the curve; the numbers are not measured ones, they are
/// chosen by how readily the string speaks.
const HOLDS: f64 = 0.85;
const SLIDES: f64 = 0.33;
const HALF_SPEED: f64 = 0.105;
/// The string also rolls under the hair: its resistance to being moved over the one to being
/// rolled. That is where a bowed string loses its squeal. It is held at both ends, so it can roll
/// only so far, and is back within this fraction of a period times the place of the bow.
const ROLLS: f64 = 2.6;
const UNROLLS: f64 = 0.73;
/// Bow force at the lightest press as a part of Schelleng's upper limit, and how much more the
/// heaviest is.
const LIGHT: f64 = 0.2;
const HEAVY: f64 = 2.5;
/// The bow bites first: this much more force, easing off over so many periods; and how many
/// periods it takes to come up to speed. Together they decide whether a string speaks at once or
/// scratches (Guettler's triangles); these were found by searching for the soonest regular motion
/// over all strings, places, speeds and forces.
const BITE: f64 = 3.66;
const BITE_PERIODS: f64 = 9.0;
const START_PERIODS: f64 = 0.47;

/// How it is bowed. Lifting the bow is [`crate::StringVoice::bow`] with `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bow {
    /// Metres from the bridge.
    pub place: f64,
    /// Metres per second; 0.05 a whisper, 0.25 normal, 0.7 loud. The sign is the direction.
    pub speed: f64,
    /// 0..=1 from airy to pressed. It stays between what the string needs and what it bears at
    /// this speed and place (Schelleng's limits), so it always speaks.
    pub press: f64,
    /// Hiss of the hair, 0..=1.
    pub hiss: f64,
}

impl Bow {
    pub(crate) fn clean(self) -> Self {
        let c = crate::clean;
        Self {
            place: c(self.place, 0.01, 1.0, 0.1),
            speed: c(self.speed, -1.5, 1.5, 0.0),
            press: c(self.press, 0.0, 1.0, 0.5),
            hiss: c(self.hiss, 0.0, 1.0, 0.0),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Hair {
    pub on: bool,
    pub want: Option<Bow>,
    cell: usize,
    push: Pair,
    was: Pair,
    /// As for a touch.
    fresh: bool,
    /// Metres per sample, now and where it is going.
    speed: f64,
    speed_step: f64,
    /// Bow force as a wave per sample.
    force: f64,
    force_step: f64,
    hiss: f64,
    slipping: bool,
    low: f64,
    /// How far the string is rolled, and how much of that it loses in a sample.
    rolled: f64,
    unroll: f64,
    /// Periods since it was set on the string, and the speed it was last to have.
    age: f64,
    top: f64,
}

impl Hair {
    pub fn new() -> Self {
        Self {
            on: false,
            want: None,
            cell: 1,
            push: Pair::ZERO,
            was: Pair::ZERO,
            fresh: false,
            speed: 0.0,
            speed_step: 0.0,
            force: 0.0,
            force_step: 0.0,
            hiss: 0.0,
            slipping: false,
            low: 0.0,
            rolled: 0.0,
            unroll: 1.0,
            age: 0.0,
            top: 0.0,
        }
    }

    /// Every `every` samples. `cells` per metre, `half`: cells from bridge to stop, `free` cells
    /// can be touched, `per_newton` as for the board, `resistance` of the string.
    #[allow(clippy::too_many_arguments)]
    pub fn glide(
        &mut self,
        waves: &mut Waves,
        cells: f64,
        half: f64,
        free: usize,
        resistance: f64,
        per_newton: f64,
        dt: f64,
        every: usize,
    ) {
        let (mut speed, mut force) = (0.0, 0.0);
        let mut ramp = 0.03;
        if let Some(b) = self.want {
            let last = ((half * 0.45) as usize).clamp(2, free.saturating_sub(1).max(2));
            let cell = ((b.place * cells).round() as usize).clamp(2, last);
            if !self.on || cell != self.cell {
                if self.on {
                    waves.shift_below(self.cell, self.push);
                } else {
                    self.speed = 0.0;
                    self.force = 0.0;
                    self.slipping = false;
                    self.rolled = 0.0;
                    self.age = 0.0;
                }
                self.on = true;
                self.cell = cell;
                self.push = Pair::ZERO;
                self.fresh = true;
            }
            speed = b.speed * dt;
            self.hiss = b.hiss;
            // Schelleng's upper limit; the lower one is a tenth or less of it on these strings.
            let beta = (self.cell as f64 / half).clamp(0.045, 0.4);
            self.unroll = 1.0 / (UNROLLS * beta * 2.0 * half).max(1.0);
            let most = 2.0 * resistance * b.speed.abs().max(0.04) / (beta * (HOLDS - SLIDES));
            let period = 2.0 * half * dt;
            self.age += every as f64 * dt / period;
            let bite = 1.0 + (BITE - 1.0) * (1.0 - self.age / BITE_PERIODS).max(0.0);
            // No arm weighs more than this, however fast and close to the bridge.
            force = (most * LIGHT * HEAVY.powf(b.press) * bite).min(12.0 * resistance) * per_newton;
            ramp = (START_PERIODS * period).max(0.012);
        } else if !self.on {
            return;
        }
        // The hand gives the string its first pull in about 25 ms and the weight of the arm sooner.
        let quick = |time: f64| 1.0 - (-(every as f64) * dt / time).exp();
        let steps = every as f64;
        // A steady pull, not a jerk: how soon a string speaks depends on it more than on anything.
        self.top = if speed == 0.0 { self.top } else { speed.abs() };
        let most = self.top * steps * dt / ramp;
        self.speed_step = (speed - self.speed).clamp(-most, most) / steps;
        self.force_step = (force - self.force) * quick(if force == 0.0 { 0.02 } else { 0.006 }) / steps;
        if self.want.is_none() && self.force < 1e-3 * per_newton {
            self.lift(waves);
        }
    }

    pub fn lift(&mut self, waves: &mut Waves) {
        if self.on {
            waves.shift_below(self.cell, self.push);
            self.on = false;
        }
    }
    #[cfg(test)]
    pub fn slipping(&self) -> bool {
        self.slipping
    }
    /// As for a touch.
    pub fn follow(&mut self, waves: &Waves, sign: f64) {
        self.was += waves.shape(self.cell) * sign;
    }
    pub fn cell(&self) -> usize {
        self.cell
    }
    pub fn scale(&mut self, by: f64) {
        self.push = self.push * by;
        self.was = self.was * by;
        self.rolled *= by;
    }

    #[inline(always)]
    pub fn lay(&self, waves: &mut Waves) {
        waves.lay(self.cell, self.push);
    }
    #[inline(always)]
    pub fn pass(&self, waves: &mut Waves) {
        waves.pass(self.cell, self.push);
    }
    pub fn at(&self, k: usize) -> Pair {
        if self.on && self.cell == k { self.push } else { Pair::ZERO }
    }
    pub fn fresh(&self) -> Option<usize> {
        (self.on && self.fresh).then_some(self.cell)
    }
    pub fn found(&mut self, was: Pair) {
        (self.was, self.fresh) = (was, false);
    }
    pub fn seen(&mut self, waves: &Waves) {
        self.was = waves.shape(self.cell);
    }
    #[inline(always)]
    pub fn tick(&mut self, waves: &mut Waves, noise: &mut Noise, dt: f64) {
        self.speed += self.speed_step;
        self.force += self.force_step;
        let (a, b) = (waves.out_at(self.cell), waves.in_at(self.cell));
        let free = waves.cells[a] + waves.cells[b];
        let v = free - self.was;
        self.low += (noise.next() - self.low) * 0.3;
        let grip = self.force * (1.0 + 0.5 * self.hiss * self.low);
        let (holds, slides, half) = (HOLDS * grip, SLIDES * grip, HALF_SPEED * dt);
        // How much slower than the hair the skin of the string would go by itself.
        let back = 1.0 / (1.0 + self.unroll);
        let behind = self.speed - v.0[1] + self.unroll * back * self.rolled;
        let (d, sign) = (behind.abs(), behind.signum());
        let give = 1.0 + ROLLS * back;
        let held = d <= give * holds;
        // Sliding at `s`: friction(s) = (d - s) / give, the larger root.
        let half_b = 0.5 * (d - half - give * slides);
        let root = half_b * half_b + half * (d - give * holds);
        let slides_at = if root >= 0.0 { half_b + root.sqrt() } else { -1.0 };
        let f = if held && (!self.slipping || slides_at <= 0.0) {
            self.slipping = false;
            d / give
        } else {
            self.slipping = true;
            (d - slides_at.max(0.0)) / give
        };
        self.rolled = (self.rolled + ROLLS * f * sign) * back;
        // It weighs on the string, which takes some of the up and down.
        let f = Pair([-v.0[0] * 0.2, f * sign]);
        self.push += f;
        self.was = free + f;
        waves.lay(self.cell, f);
    }
}
