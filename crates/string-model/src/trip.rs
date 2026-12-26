//! The round trip of a string: how long it is for the pitch it should have, how it is split between
//! the two waves, and how it changes while the string sounds.

use crate::ease::{Ease, Landing, LAID};
use crate::end::{shelf, Coefs, End, Loss};
use crate::pair::Pair;
use crate::string::{StringVoice, EVERY};
use crate::waves::{Waves, MASK};

/// Cells of the outgoing wave kept valid beyond where it is read: what the end remembers, and as
/// far as a bend may move the split between the two waves right after.
pub(crate) const PAST: usize = 1200;
/// Most samples back that the end is played again when the split moves.
const AGAIN: usize = 590;
/// The two directions of motion are never tuned exactly alike.
const APART: f64 = 0.35;

/// Where the outgoing wave is read, between cells: cubic, per direction of motion.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reader {
    at: [usize; 2],
    weight: [Pair; 4],
}

impl Reader {
    #[inline(always)]
    pub fn new(place: Pair) -> Self {
        let a = [place.0[0] as usize, place.0[1] as usize];
        let f = place - Pair([a[0] as f64, a[1] as f64]);
        let one = Pair::both(1.0);
        let (p, m, m2) = (f + one, f - one, f - Pair::both(2.0));
        let (fm, pm2) = (f * m, p * m2);
        Self { at: a, weight: [fm * m2 * (-1.0 / 6.0), pm2 * m * 0.5, pm2 * f * -0.5, p * fm * (1.0 / 6.0)] }
    }
    /// The value `back` samples ago.
    #[inline(always)]
    pub fn read(&self, w: &Waves, back: usize) -> Pair {
        let (a, b) = (w.out_at(self.at[0] + back), w.out_at(self.at[1] + back));
        let mut y = Pair::ZERO;
        for (i, weight) in self.weight.iter().enumerate() {
            // One cell nearer the bridge than the place itself, then away from it.
            let (i, j) = (a.wrapping_add(1).wrapping_sub(i) & MASK, b.wrapping_add(1).wrapping_sub(i) & MASK);
            y += Pair([w.cells[i].0[0], w.cells[j].0[1]]) * *weight;
        }
        y
    }
}

/// Cells over which the slope of a gap is measured.
const BACK: usize = 1;

impl StringVoice {
    pub(crate) fn hz(&self) -> f64 {
        (self.open_hz * 2f64.powf((self.stop + self.bend) / 12.0)).clamp(self.lowest, self.rate / 60.0)
    }

    /// Length of the sounding string in metres.
    pub fn length(&self) -> f64 {
        self.spec.length * 2f64.powf(-self.stop / 12.0)
    }

    fn loss(&self) -> Loss {
        let s = &self.settings;
        let sustain = self.spec.sustain * 5f64.powf(2.0 * s.sustain - 1.0);
        let flesh = if self.stop > 0.01 { self.spec.finger_loss } else { 0.0 };
        // Flesh at the end of the string takes its share of every swing, a fret and the neck less.
        let rubs = match (self.stop > 0.01, self.bare(), self.spec.board.frets) {
            (false, ..) => 1.0,
            (_, false, _) => 1.25,
            (_, _, 0) => 1.8,
            // Bare, but a thin string pressed hard on hard varnish.
            _ => 1.4,
        };
        let bare_flesh = if self.stop > 0.01 { self.spec.board.flesh } else { 0.0 };
        // The two directions do not die alike: that is the long tail.
        let sides = self.spec.sides;
        let held = if self.spec.board.frets == 0 { sides.map(|x| 1.0 / x) } else { [1.0; 2] };
        Loss {
            t60: Pair(sides) * sustain,
            highs: self.spec.highs * 2.6f64.powf(2.0 * s.bright - 1.0),
            friction: self.spec.friction * 4f64.powf(1.0 - 2.0 * s.bright) * rubs,
            stop: if self.bare() { Pair(held) * flesh.max(bare_flesh) } else { Pair::both(flesh * 0.5) },
        }
    }

    pub(crate) fn bare(&self) -> bool {
        self.settings.fretless || self.spec.board.frets == 0
    }

    /// Works out the round trip for the pitch it should have.
    fn design(&mut self) {
        let hz = self.hz();
        let period = self.rate / hz;
        let stiffness = (self.spec.stiffness * 2f64.powf(self.stop / 6.0)).min(0.02);
        let damping = self.hand.now();
        // While a hand comes down this is done often, and most of the work is for the string without it.
        if damping == 0.0 || self.stale || self.stop != self.based.1 || (hz / self.based.0 - 1.0).abs() > 2e-5 {
            self.free_end = Coefs::new(period, stiffness, &self.loss(), self.rate);
            self.based = (hz, self.stop);
        }
        let mut c = self.free_end;
        if damping > 0.0 {
            // What a hand takes in a round trip: half of it here, half at the bridge, so that there is no
            // piece of the string it does not reach whatever else lies in between.
            c = c.damped(3.0 * std::f64::consts::LN_10 * period / self.rate * damping);
            self.still_follow = 1.0 - (-std::f64::consts::TAU / (16.0 * period)).exp();
        }
        self.coefs_to = c;
        let mut rails = Pair::ZERO;
        for d in 0..2 {
            let own = hz * 2f64.powf(APART * (d as f64 - 0.5) / 1200.0);
            let w = std::f64::consts::TAU * own / self.rate;
            let bridge = if d == self.support.gives { self.support.lag(own, self.resistance) } else { 0.0 };
            let hand = shelf(1.0 - c.hush, self.still_follow, w.sin_cos()).1;
            rails.0[d] = (std::f64::consts::TAU - c.phase(w, d) - bridge - hand) / w;
        }
        self.rails = rails;
        self.period = period;
        self.energy_follow = 1.0 / (1.3 * period);
        self.designed = (hz, self.stop, damping);
        self.stale = false;
    }

    /// Cells from the bridge to the stop.
    pub(crate) fn half(&self) -> f64 {
        0.5 * self.period
    }

    /// The same for the length the string has got to on its way there.
    pub(crate) fn half_now(&self) -> f64 {
        self.half() + 0.5 * self.far as f64 + 0.25 * (self.reach - self.rails).sum()
    }

    /// The round trip that is wanted right now: a string swinging widely is pulled tighter.
    fn wanted(&self) -> Pair {
        let sharp = (self.stiffening * self.energy.sum()).min(self.spec.stretch * 1.7) * (1.0 - 0.9 * self.corrected);
        self.rails - Pair::both(self.period * sharp * (std::f64::consts::LN_2 / 1200.0))
    }

    /// Brings the round trip to the pitch: at once, or over the next samples.
    pub(crate) fn layout(&mut self, at_once: bool) {
        let hz = self.hz();
        let (at, stop, hand) = self.designed;
        if self.stale || (hz / at - 1.0).abs() > 2e-5 || self.stop != stop || self.hand.now() != hand {
            self.design();
        }
        let want = self.wanted();
        if at_once {
            let (reach, far) = self.balanced(want);
            self.reach = reach;
            self.far = far;
            self.coefs = self.coefs_to;
            self.gliding = false;
            self.reach_step = Pair::ZERO;
            self.reader = Reader::new(self.reach);
            self.placed();
            return;
        }
        let reach = want - Pair::both(self.far as f64);
        // Never so fast that what rings is audibly squeezed: it would jump in pitch and loudness.
        let step = ((reach - self.reach) * (1.0 / self.every as f64)).clamp(-0.25, 0.25);
        // Steps too small to hear are not worth the work.
        self.gliding = self.coefs != self.coefs_to || step.0.iter().any(|s| s.abs() >= 1e-7);
        self.reach_step = if self.gliding { step } else { Pair::ZERO };
        self.coefs_step = self.coefs.steps_to(&self.coefs_to, self.every);
        // The steps are for that many samples from now.
        self.count = 0;
    }

    /// The round trip for the stop as it is now, split; nothing is moved.
    pub(crate) fn plan(&mut self) -> (Pair, usize) {
        self.design();
        let hush = self.coefs.hush - self.coefs_to.hush;
        if hush != 0.0 {
            // What a hand was holding at the bridge is let go of like everything else.
            let next = self.waves.inc(0);
            let (off, speed) = ((self.was_in - self.still) * hush, (next - self.was_in) * hush);
            let left = self.lifting.map_or(Pair::ZERO, |l| l.now());
            self.lifting = Some(Landing::from(off + left, speed, LAID * self.rate));
        }
        self.coefs = self.coefs_to;
        self.gliding = false;
        self.reach_step = Pair::ZERO;
        self.balanced(self.wanted())
    }

    /// Splits a round trip evenly between the two waves.
    pub(crate) fn balanced(&self, rails: Pair) -> (Pair, usize) {
        let far = ((0.25 * rails.sum()).round() as usize).max(5);
        let reach = rails - Pair::both(far as f64);
        (Pair([reach.0[0].max(3.0), reach.0[1].max(3.0)]), far)
    }

    /// Where things are has changed: which cells are free, the board, what the pickup sees.
    pub(crate) fn placed(&mut self) {
        // Also at the end of the glide that is under way.
        let after = self.reach + self.reach_step * self.every as f64;
        let low = self.reach.0.iter().chain(&after.0).fold(f64::MAX, |a, b| a.min(*b)) as usize;
        let free = low.min(self.far).saturating_sub(2).max(2);
        self.lift_beyond(free);
        self.free = free;
        self.place_board();
        self.sense.place(&mut self.waves, self.cells, free);
    }

    /// Before a new note: all that was still on its way to new settings is there, at once. Such a
    /// note begins with the string at rest on them, and most of the old one is gone anyway.
    pub(crate) fn refresh(&mut self) {
        if !self.stale && self.feels_hand() {
            return;
        }
        self.hand = Ease::at(self.damping());
        self.every = EVERY;
        self.settle();
        let (reach, far) = self.plan();
        self.hand_over(reach, far, LAID);
        self.layout(false);
        self.placed();
    }

    /// [`StringVoice::replan`] for a string that sounds: what the new end does not have of the old wave is
    /// taken to nothing within `seconds`, from where it is and the way it is going.
    pub(crate) fn hand_over(&mut self, reach: Pair, far: usize, seconds: f64) {
        let (edge, off, speed) = self.replan(reach, far, Pair::ZERO);
        let mut left = Some(Landing::from(off, speed, seconds * self.rate));
        self.follow(-1.0);
        // Cells that nobody had written yet have a part of it.
        for k in edge + 1..far {
            let Some(l) = left else { break };
            let i = self.waves.in_at(k);
            self.waves.cells[i] += l.now();
            left = l.next();
        }
        self.follow(1.0);
        self.landing = left.filter(|l| l.swing != Pair::ZERO);
    }

    /// [`StringVoice::replan`], and the gap is spread over `soft` cells.
    pub(crate) fn refit(&mut self, reach: Pair, far: usize, soft: usize) {
        // A finger that is still landing goes on with its part of it.
        let held = self.landing.map_or(Pair::ZERO, |l| l.now());
        let (edge, off, _) = self.replan(reach, far, held);
        let off = off - held;
        let soft = soft.clamp(2, (edge / 2).max(2));
        self.follow(-1.0);
        for j in 0..soft.min(edge) {
            let i = self.waves.in_at(edge - j);
            let x = 0.5 + 0.5 * (std::f64::consts::PI * j as f64 / soft as f64).cos();
            self.waves.cells[i] -= off * x;
        }
        self.follow(1.0);
    }

    /// [`StringVoice::reread`] with everything that lies beyond the new end taken off the string.
    /// Returns the last cell of the old wave, and the gap from there to the new one: the string is that
    /// far from the new end, and by how much more in every cell. `held`: what a finger holds on to of it.
    pub(crate) fn replan(&mut self, reach: Pair, far: usize, held: Pair) -> (usize, Pair, Pair) {
        // Whatever lies beyond the new end first: the wave read there must already be without it.
        let free = (reach.0[0].min(reach.0[1]) as usize).min(far).saturating_sub(2).max(2);
        self.lift_beyond(free);
        self.follow(-1.0);
        let edge = far.min(self.far) - 1;
        let (last, before) = self.reread(reach, far);
        let off = self.waves.inc(edge) - last;
        let speed = (off - (self.waves.inc(edge - BACK) - before)) * (1.0 / BACK as f64);
        for k in edge + 1..far {
            let i = self.waves.in_at(k);
            self.waves.cells[i] += held;
        }
        self.follow(1.0);
        (edge, off, speed)
    }

    /// Contacts that measure speed: around anything that moves the string at once.
    pub(crate) fn follow(&mut self, sign: f64) {
        self.touches.iter_mut().for_each(|t| t.follow(&self.waves, sign));
        self.hair.follow(&self.waves, sign);
    }

    fn lift_beyond(&mut self, free: usize) {
        let before = self.waves.out(1);
        for t in &mut self.touches {
            t.lift_beyond(&mut self.waves, free);
        }
        if self.hair.on && self.hair.cell() >= free {
            self.hair.lift(&mut self.waves);
        }
        if self.finger.last() >= free {
            self.finger.let_go(&mut self.waves);
        }
        if self.thumb.cell() >= free {
            self.thumb.let_go(&mut self.waves);
        }
        self.follow_shift(before);
    }

    /// The round trip has moved so far to one side that contacts have no room: the same string,
    /// read from other cells.
    pub(crate) fn rebalance(&mut self) {
        let (reach, far) = self.balanced(self.reach + Pair::both(self.far as f64));
        self.settle();
        // While the length changes the waves are a little squeezed or drawn out, which playing them
        // again is not: the difference takes half the string to disappear.
        self.refit(reach, far, far / 2);
        self.placed();
    }

    /// Reads the outgoing wave at `reach` and writes the incoming one at `far` from now on, as if
    /// it had always been so. Returns what this would have put into the last cell that was already
    /// written.
    pub(crate) fn reread(&mut self, reach: Pair, far: usize) -> (Pair, Pair) {
        self.reader = Reader::new(reach);
        self.reach = reach;
        let c = self.coefs;
        let edge = far.min(self.far);
        let settle = (2.5 * c.still_delay().0[0].min(200.0)) as usize + 48;
        let from = settle.min(AGAIN) + far.saturating_sub(self.far);
        // The slow follower remembers longer than that: where it must have been back then to be where
        // it is now.
        let mut slow = self.end.slow_state();
        let level = self.reader.read(&self.waves, from.min(PAST - 4));
        if c.slow() * (from as f64) < 3.0 {
            let (all, part) = (1.0 / (1.0 - c.slow()), c.slow());
            for back in 1..=from {
                slow = (slow - self.reader.read(&self.waves, back.min(PAST - 4)) * part) * all;
            }
        } else {
            slow = level;
        }
        self.end = End::at(level);
        self.end.set_slow_state(slow);
        let (mut last, mut before) = (Pair::ZERO, Pair::ZERO);
        for back in (1..=from).rev() {
            // Only a string that got much longer reads further back, and there it was still.
            let x = self.reader.read(&self.waves, back.min(PAST - 4));
            let y = -self.end.tick(&c, x);
            if back <= far {
                let k = far - back;
                if k + 1 == edge {
                    last = y;
                }
                if k + 1 + BACK == edge {
                    before = y;
                }
                // Cells nobody has written yet.
                if k >= self.far {
                    let i = self.waves.in_at(k);
                    self.waves.cells[i] = y;
                }
            }
        }
        self.far = far;
        (last, before)
    }
}
