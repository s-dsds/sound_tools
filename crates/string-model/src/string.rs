//! One string: its state, and what happens in each sample. What a player does to it is in
//! `gesture.rs`.

use crate::board::Board;
use crate::bow::Hair;
use crate::bridge::Support;
use crate::ease::{Ease, Landing};
use crate::end::{Coefs, End};
use crate::fade::Fade;
use crate::gesture::Slide;
use crate::hand::{Finger, Noise, Thumb};
use crate::pair::Pair;
use crate::pickup::Sense;
use crate::spec::{StringSettings, StringSpec};
use crate::touch::Damper;
use crate::trip::{Reader, PAST};
use crate::waves::{Waves, MASK, RING};

/// Samples between two looks at everything that moves slowly.
pub(crate) const EVERY: usize = 64;
/// Seconds of each of the four stages in which a damping hand comes down, or off.
const LANDS: f64 = 0.0014;
/// Soft things that can lie on a string at once.
pub const TOUCHES: usize = 4;
/// Lowest note (Hz), where the ring is long enough for it.
const LOWEST: f64 = 18.0;

/// What came out of a string in one sample.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Heard {
    /// Speed under the pickup (m per sample), as the magnet sees it.
    pub pickup: f64,
    /// Knocks of the string on the board (N).
    pub wood: f64,
}

/// A string being played. See [`crate::Rig`] for how several live together.
pub struct StringVoice {
    pub(crate) spec: StringSpec,
    pub(crate) settings: StringSettings,
    pub(crate) support: Support,
    pub(crate) rate: f64,
    pub(crate) waves: Waves,
    pub(crate) end: End,
    pub(crate) coefs: Coefs,
    pub(crate) coefs_to: Coefs,
    pub(crate) coefs_step: Coefs,
    /// Whether `reach` or `coefs` are on their way somewhere.
    pub(crate) gliding: bool,

    // Tuning and stop.
    pub(crate) open_hz: f64,
    /// Semitones above the open string.
    pub(crate) stop: f64,
    pub(crate) bend: f64,
    pub(crate) bend_to: f64,
    pub(crate) slide: Option<Slide>,
    pub(crate) landing: Option<Landing>,
    /// The same for a hand that was off the bridge all at once.
    pub(crate) lifting: Option<Landing>,
    /// Seconds a hand lets it ring, over its own decay.
    pub(crate) damp: Option<f64>,
    /// The same as one over the seconds, on its way there.
    pub(crate) hand: Ease,
    /// The follower of what stands still at the bridge, which a hand leaves alone.
    pub(crate) still: Pair,
    pub(crate) still_follow: f64,
    /// `coefs_to` without a hand, and the pitch and the stop it is for.
    pub(crate) free_end: Coefs,
    pub(crate) based: (f64, f64),
    pub(crate) designed: (f64, f64, f64),
    pub(crate) lowest: f64,
    pub(crate) stale: bool,
    /// Cells per metre, resistance (kg/s), metres of wave per newton and sample.
    pub(crate) cells: f64,
    pub(crate) resistance: f64,
    pub(crate) per_newton: f64,
    /// Cents of sharpness per unit of `energy`.
    pub(crate) stiffening: f64,

    // Where the round trip leaves the cells and comes back to them.
    /// The round trip at rest without what `End` delays, in samples.
    pub(crate) rails: Pair,
    pub(crate) period: f64,
    pub(crate) reach: Pair,
    pub(crate) reach_step: Pair,
    pub(crate) reader: Reader,
    pub(crate) far: usize,
    /// Cells from the bridge that contacts may use.
    pub(crate) free: usize,

    // Contacts.
    pub(crate) board: Board,
    pub(crate) board_on: bool,
    pub(crate) touches: [Damper; TOUCHES],
    pub(crate) touched: bool,
    /// More than one of them.
    crowded: bool,
    pub(crate) finger: Finger,
    pub(crate) thumb: Thumb,
    pub(crate) hair: Hair,
    pub(crate) noise: Noise,
    /// What `noise` begins with, for a string that is to be as new.
    seed: Noise,
    squeak: [f64; 3],

    // At the bridge.
    pub(crate) was_in: Pair,
    pub(crate) bridge: Pair,
    /// Where the bridge was when the string woke is not known to it: a tilt that nobody hears and
    /// that is to be gone some time. This much of it in a sample.
    settles: f64,
    /// Pull on the bridge that the outside is not to hear at once: slow for a string that was
    /// pulled aside, as nobody hears that happen.
    pub(crate) hidden: Pair,
    /// Quick where a note was cut.
    pub(crate) gone: Fade<2>,
    /// What it still pulled with (newtons per rate) when it was put to rest, for the rig to go on with.
    pub(crate) left: Pair,
    /// The same of the pickup.
    pub(crate) left_heard: f64,
    hidden_fall: f64,

    pub(crate) sense: Sense,
    /// Mean square of what comes in to the bridge, per sample.
    pub(crate) energy: Pair,
    pub(crate) energy_follow: f64,
    /// 0..=1: a player bowing hears the note and puts the finger where it is in tune; nobody can
    /// do that for the first moment of a pluck.
    pub(crate) corrected: f64,
    pub(crate) count: usize,
    /// Samples between two looks at what moves slowly.
    pub(crate) every: usize,
    /// Samples since something was done to it.
    pub(crate) age: usize,
    pub(crate) awake: bool,
    /// How closely it is tied to the bridge: 1 when played, less when it only rings along.
    pub(crate) tie: f64,
    /// Whether the bridge keeps it from falling asleep.
    pub(crate) stirred: bool,
    /// Knock of a landing finger on the board, still to be heard (N, and its fall per sample).
    pub(crate) knock: f64,
    knock_fall: f64,
}

impl StringVoice {
    /// `rate` is the rate it runs at.
    pub(crate) fn new(spec: &StringSpec, support: &Support, rate: f64, seed: u32) -> Self {
        let spec = spec.clean();
        let seed = Noise(0x9e37_79b9 ^ seed.wrapping_mul(0x85eb_ca6b));
        let mut s = Self {
            open_hz: spec.open_hz,
            settings: StringSettings::default(),
            support: *support,
            rate,
            waves: Waves::new(),
            end: End::at(Pair::ZERO),
            coefs: Coefs::default(),
            coefs_to: Coefs::default(),
            coefs_step: Coefs::default(),
            gliding: false,
            stop: 0.0,
            bend: 0.0,
            bend_to: 0.0,
            slide: None,
            landing: None,
            lifting: None,
            damp: None,
            hand: Ease::at(0.0),
            still: Pair::ZERO,
            still_follow: 0.01,
            free_end: Coefs::default(),
            based: (0.0, 0.0),
            designed: (f64::NAN, f64::NAN, f64::NAN),
            lowest: LOWEST.max(1.05 * rate / (RING - PAST - 100) as f64),
            stale: true,
            cells: 1.0,
            resistance: 1.0,
            per_newton: 1.0,
            stiffening: 0.0,
            rails: Pair::both(100.0),
            period: 100.0,
            reach: Pair::both(50.0),
            reach_step: Pair::ZERO,
            reader: Reader::new(Pair::both(50.0)),
            far: 50,
            free: 40,
            board: Board::new(),
            board_on: false,
            touches: std::array::from_fn(|_| Damper::new()),
            touched: false,
            crowded: false,
            finger: Finger::new(),
            thumb: Thumb::new(),
            hair: Hair::new(),
            noise: seed,
            seed,
            squeak: [0.0; 3],
            was_in: Pair::ZERO,
            bridge: Pair::ZERO,
            settles: 1.0 / (0.15 * rate),
            hidden: Pair::ZERO,
            gone: Fade::new(rate),
            left: Pair::ZERO,
            left_heard: 0.0,
            hidden_fall: (-1.0 / (0.3 * rate)).exp(),
            sense: Sense::off(rate),
            energy: Pair::ZERO,
            energy_follow: 0.001,
            corrected: 0.0,
            count: 0,
            every: EVERY,
            age: 0,
            awake: false,
            tie: 1.0,
            stirred: false,
            knock: 0.0,
            knock_fall: (-1.0 / (0.0012 * rate)).exp(),
            spec,
        };
        s.retune();
        s
    }

    /// Everything that follows from the pitch of the open string.
    pub(crate) fn retune(&mut self) {
        let speed = 2.0 * self.spec.length * self.open_hz;
        self.cells = self.rate / speed;
        self.resistance = self.spec.mass * speed;
        self.per_newton = 0.5 / (self.rate * self.resistance);
        // What the strongest pluck, a fifth of the length from the bridge, puts into the open
        // string decides how much sharper it gets.
        let tension = self.resistance * speed;
        let (l, x) = (self.spec.length, 0.2 * self.spec.length);
        let slope2 = (self.spec.pull / tension).powi(2) * x * (l - x) / (l * l);
        self.stiffening = 4.0 * self.spec.stretch * self.cells * self.cells / slope2.max(1e-12);
        self.sense.set_iron(self.resistance, self.spec.pull);
        self.stale = true;
        self.layout(true);
    }

    /// Everything that moves slowly. Anchored to the string's own time, not to the host's blocks.
    #[cold]
    #[inline(never)]
    fn look(&mut self) {
        self.count = 0;
        self.age = self.age.saturating_add(self.every);
        // A hand that comes down or off changes a lot at once: any step in it is heard as a click.
        self.every = if self.feels_hand() { EVERY } else { EVERY / 4 };
        let every = self.every;
        if self.gliding {
            // To the last digit: the steps do not quite add up.
            self.coefs = self.coefs_to;
        }
        self.move_stop(every as f64 / self.rate);
        if self.bend != self.bend_to {
            let step = self.bend_to - self.bend;
            // The hand is not quicker than a few milliseconds.
            self.bend += step * (1.0 - (-(every as f64) / (0.004 * self.rate)).exp());
            if (self.bend_to - self.bend).abs() < 1e-4 {
                self.bend = self.bend_to;
            }
        }
        if !self.feels_hand() {
            self.hand.go(self.damping(), 1.0 - (-(every as f64) / (LANDS * self.rate)).exp());
        }
        self.layout(false);
        let after = self.reach + self.reach_step * every as f64;
        let (low, high) = (after.0[0].min(after.0[1]), after.0[0].max(after.0[1]));
        let even = 0.5 * (low + self.far as f64);
        if low < 0.9 * even - 1.0 || high > 1.1 * even + 1.0 || low < 3.0 {
            self.rebalance();
            self.layout(false);
            self.placed();
        }
        if self.slide.is_some() || (low as usize) < self.free + 2 {
            self.placed();
        }
        self.touched = false;
        self.crowded = false;
        let before = self.waves.out(1);
        // One hand comes down; fingers that let go of a string stay on it and go soft little by little.
        let soft = self.damp.map_or(0.009, |s| (0.4 * s).clamp(0.006, 0.04));
        for t in &mut self.touches {
            let time = if t.want.flat { soft } else { 0.0015 };
            let quick = 1.0 - (-(every as f64) / (time * self.rate)).exp();
            t.glide(&mut self.waves, self.cells, self.free, self.per_newton, quick);
            self.crowded |= self.touched && t.on;
            self.touched |= t.on;
        }
        let bowed = f64::from(self.hair.on && self.hair.want.is_some());
        self.corrected += (bowed - self.corrected) * (1.0 - (-(every as f64) / (0.08 * self.rate)).exp());
        let half = self.half();
        self.hair.glide(&mut self.waves, self.cells, half, self.free, self.resistance, self.per_newton, 1.0 / self.rate, every);
        self.follow_shift(before);
        self.find_string();
        self.watch_board();
        let still = self.energy.sum() < self.silence() && self.age as f64 > 3.0 * self.period;
        if still && !self.finger.on && !self.thumb.on && !self.hair.on && self.slide.is_none() && !self.stirred {
            // Waves that small nobody misses. But a string that hands held aside may be there yet, and
            // the whole of that pull must not go from one sample to the next.
            self.fade();
        }
        // Whatever happens, nothing that is not a number and nothing absurd stays.
        let e = self.energy.sum();
        if !(e * self.stiffening < 3e3 * self.spec.stretch.max(1.0)) || !self.was_in.is_finite() {
            self.rest();
        }
    }

    /// Tells contacts that have just come down where the string was in the last sample. The waves
    /// that have passed the place carry the pushes of whoever else holds the string right there.
    fn find_string(&mut self) {
        while let Some(k) = self.hair.fresh() {
            let was = self.last_shape(k);
            self.hair.found(was);
        }
        for i in 0..TOUCHES {
            while let Some(k) = self.touches[i].fresh() {
                let was = self.last_shape(k);
                self.touches[i].found(was);
            }
        }
    }

    fn last_shape(&self, k: usize) -> Pair {
        self.waves.out(k + 1) + self.waves.inc(k - 1) - self.held_at(k)
    }

    /// Where the string is at cell `k`, between samples.
    pub(crate) fn shape_now(&self, k: usize) -> Pair {
        self.waves.shape(k) + self.held_at(k)
    }

    /// What all contacts together have pushed at cell `k`. Each wave has a step of this size there
    /// that is no motion.
    pub(crate) fn held_at(&self, k: usize) -> Pair {
        let hands = self.finger.at(k) + self.thumb.at(k) + self.hair.at(k) + self.board.at(k);
        self.touches.iter().fold(hands, |a, t| a + t.at(k))
    }

    /// Energy at which nothing is left to hear: 110 dB under the strongest pluck, 85 under a hand,
    /// 55 when heavy hands have lain on it for seconds.
    fn silence(&self) -> f64 {
        let mut held = if self.damp.is_some() || self.touched { 300.0 } else { 1.0 };
        // Under heavy hands nothing rings for long, but what they hold aside creeps back for ever:
        // the longer ago it was played, the less of that is worth waiting for.
        if self.touches.iter().map(|t| t.drag()).sum::<f64>() > 4.0 {
            held *= 10f64.powf((self.age as f64 / self.rate - 1.0).clamp(0.0, 3.0));
        }
        held * 1e-11 * self.spec.stretch.max(1.0) / self.stiffening.max(1e-9)
    }

    /// Nothing moves any more.
    pub(crate) fn rest(&mut self) {
        self.waves.clear();
        self.end = End::at(Pair::ZERO);
        self.board.clear();
        self.finger = Finger::new();
        self.thumb = Thumb::new();
        self.hair = Hair::new();
        self.touches.iter_mut().for_each(|t| t.forget());
        self.touched = false;
        self.was_in = Pair::ZERO;
        self.still = Pair::ZERO;
        self.bridge = Pair::ZERO;
        self.hidden = Pair::ZERO;
        self.gone.clear();
        self.energy = Pair::ZERO;
        self.squeak = [0.0; 3];
        self.knock = 0.0;
        self.sense.clear();
        self.board_on = false;
        self.landing = None;
        self.lifting = None;
        self.left = Pair::ZERO;
        self.left_heard = 0.0;
        if let Some(s) = self.slide.take() {
            self.stop = s.to;
        }
        self.bend = self.bend_to;
        self.count = 0;
        self.awake = false;
        self.lie_still();
    }

    /// How hard the hand that damps it now is to press: one over the seconds.
    pub(crate) fn damping(&self) -> f64 {
        self.damp.map_or(0.0, |s| 1.0 / s)
    }

    /// Whether it is laid out for the hand that damps it now, or that has gone.
    pub(crate) fn feels_hand(&self) -> bool {
        self.hand.is_at(self.damping())
    }

    /// Laid out for the hand as it is, at once: on a string at rest nothing has to glide.
    pub(crate) fn lie_still(&mut self) {
        self.stale |= !self.feels_hand();
        self.hand = Ease::at(self.damping());
        self.every = EVERY;
        self.layout(true);
    }

    /// As it was when it was made, but for how it is set, tuned, stopped and bent.
    pub(crate) fn renew(&mut self) {
        let left = (self.left, self.left_heard);
        if self.awake {
            self.fade();
        } else {
            // Put to rest a moment ago, and the rig has not come round to it.
            self.rest();
            (self.left, self.left_heard) = left;
        }
        self.noise = self.seed;
        self.corrected = 0.0;
        // It may have been laid out for another pitch and only drifted to this one.
        self.retune();
    }

    /// What comes in to the bridge in this sample, against the last.
    #[inline(always)]
    pub(crate) fn arrive(&mut self) -> Pair {
        if self.count >= self.every {
            self.look();
        }
        self.count += 1;
        let step = self.waves.inc(0) - self.was_in;
        self.energy += (step.squared() - self.energy) * self.energy_follow;
        step
    }

    /// Pull of a sample's step on a bridge that stands still, as the outside is to hear it.
    #[inline(always)]
    pub(crate) fn heard_pull(&mut self, step: Pair) -> Pair {
        let p = step * 2.0 - self.hidden;
        self.gone.hear(p.0);
        self.hidden = self.hidden * self.hidden_fall;
        if self.gone.on {
            // It was cut from this sample on, not from the last.
            let gone = Pair(self.gone.now());
            self.gone.next();
            return p - gone;
        }
        p
    }

    /// The rest of the sample; `lift` is how far the bridge moved.
    #[inline(always)]
    pub(crate) fn step(&mut self, lift: Pair) -> Heard {
        let w = &mut self.waves;
        let at = w.t & MASK;
        self.bridge += lift - self.bridge * self.settles;
        self.was_in = w.cells[at];
        w.cells[at] = self.bridge - self.was_in;
        if self.coefs.hush > 0.0 {
            let moves = self.was_in - self.still;
            self.still += moves * self.still_follow;
            w.cells[at] += (self.was_in - self.still) * self.coefs.hush;
        } else {
            self.still = self.was_in;
        }
        if let Some(l) = self.lifting {
            w.cells[at] += l.now();
            self.lifting = l.next();
        }

        let mut heard = Heard { pickup: 0.0, wood: self.knock };
        self.knock *= self.knock_fall;
        // Each contact in three steps: see `Waves::lay`.
        let hands = self.finger.on || self.thumb.on || self.hair.on;
        let alone = !hands && !self.touched;
        let laid = self.touched && !hands && !self.crowded && (!self.board_on || self.board.away());
        if self.board_on && !alone {
            self.board.lay(w);
        }
        if self.touched && !laid {
            self.touches.iter().filter(|t| t.on).for_each(|t| t.lay(w));
        }
        if hands {
            if self.finger.on {
                self.finger.lay(w);
            }
            if self.thumb.on {
                self.thumb.lay(w);
            }
            if self.hair.on {
                self.hair.lay(w);
            }
        }

        let (mut over, mut let_go) = (false, false);
        if self.board_on {
            let (push, done) = if alone { self.board.tick::<true>(w) } else { self.board.tick::<false>(w) };
            heard.wood += push / self.per_newton;
            over = done;
        }
        if laid {
            self.touches.iter_mut().filter(|t| t.on).for_each(|t| t.tick::<true>(w));
        } else if self.touched {
            self.touches.iter_mut().filter(|t| t.on).for_each(|t| t.tick::<false>(w));
        }
        if hands {
            if self.finger.on {
                let_go = !self.finger.tick(w, &mut self.noise);
            }
            if self.thumb.on {
                let_go |= !self.thumb.tick(w);
            }
            if self.hair.on {
                self.hair.tick(w, &mut self.noise, 1.0 / self.rate);
            }
        }

        if hands || self.crowded || (self.touched && !laid) {
            // More than one at work, perhaps: each is to know what the others did.
            self.board.seen(w);
            self.touches.iter_mut().filter(|t| t.on).for_each(|t| t.seen(w));
            if self.finger.on {
                self.finger.seen(w);
            }
            if self.hair.on {
                self.hair.seen(w);
            }
        }
        if self.board_on && !alone {
            self.board.pass(w);
        }
        if self.touched && !laid {
            self.touches.iter().filter(|t| t.on).for_each(|t| t.pass(w));
        }
        if hands {
            if self.finger.on {
                self.finger.pass(w);
            }
            if self.thumb.on {
                self.thumb.pass(w);
            }
            if self.hair.on {
                self.hair.pass(w);
            }
        }
        heard.pickup = self.sense.tick(w);

        if self.gliding {
            self.reach += self.reach_step;
            self.coefs.add(&self.coefs_step);
            self.reader = Reader::new(self.reach);
        }
        let x = self.reader.read(w, 0);
        let mut y = -self.end.tick(&self.coefs, x);
        if let Some(s) = &self.slide {
            y += Pair::both(s.squeal(&mut self.noise, &mut self.squeak));
        }
        if let Some(l) = self.landing {
            y += l.now();
            self.landing = l.next();
        }
        let i = w.in_at(self.far);
        w.cells[i] = y;
        w.t = w.t.wrapping_add(1);

        if over {
            self.release_board();
        }
        if let_go {
            self.release_hand();
        }
        heard
    }

    /// The wave at the bridge is put somewhere else, which is no motion.
    pub(crate) fn come_in(&mut self, by: Pair) {
        self.was_in += by;
        self.still += by;
    }

    /// `shift_below` for whoever lets go between samples, with the bridge's memory.
    pub(crate) fn follow_shift(&mut self, before: Pair) {
        // The cell just behind the bridge is the last thing it sent out.
        let moved = self.waves.out(1) - before;
        self.come_in(-moved);
    }

    #[cold]
    fn release_board(&mut self) {
        let before = self.waves.out(1);
        self.board.let_go_done(&mut self.waves);
        self.follow_shift(before);
    }

    #[cold]
    fn release_hand(&mut self) {
        let before = self.waves.out(1);
        self.finger.let_go(&mut self.waves);
        self.thumb.let_go(&mut self.waves);
        self.follow_shift(before);
    }

    /// Ends every short contact, before the string is changed.
    pub(crate) fn settle(&mut self) {
        let before = self.waves.out(1);
        self.board.let_go_all(&mut self.waves);
        self.finger.let_go(&mut self.waves);
        self.thumb.let_go(&mut self.waves);
        self.follow_shift(before);
    }
}
