//! One note: six operators, once or twice, a filter, and a place between left and right.
//!
//! A voice works out where everything is going every [`TICK`] samples, counted from its own start,
//! and goes there in straight lines, so what it plays does not depend on how the time is cut up.

use crate::algorithm::Algorithm;
use crate::engine::Note;
use crate::envelope::{Envelope, Shape};
use crate::filter::{Low, Setting};
use crate::limit::Stack;
use crate::params::{self, op, Values, MIDDLE, OPS, RADIANS, SILENT, TABLE};
use crate::sine::{run, sine};

/// Samples of the inner rate between two looks at the envelopes: a third of a millisecond.
pub const TICK: usize = 32;
/// Looks between two at how far the operators may bend each other.
const REVIEW: u8 = 8;
/// Milliseconds a voice takes to go when it is cut.
const CUT_MS: f32 = 6.0;
/// Turns of its own wave that something heard takes to rise at least.
const RISE: f64 = 1.0 / std::f64::consts::TAU;
/// Milliseconds a vibrato takes to come in.
const VIBRATO_MS: f32 = 450.0;
/// Most an operator bends another, in radians.
const MOST: f32 = 12.0;
const COPIES: usize = 2;
/// Limits are worked out for a pitch a quarter tone higher.
const MARGIN: f32 = 1.03;

fn gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// How loud something at `pan` (-1..=1) is on the left and right: 1 on both in the middle, and never
/// louder or softer as a whole.
fn sides(pan: f32) -> [f32; 2] {
    let angle = std::f32::consts::FRAC_PI_4 * (1.0 + pan);
    // All the way over on one side the other is to be silent, not nearly.
    let part = |x: f32, none: bool| if none { 0.0 } else { std::f32::consts::SQRT_2 * x };
    [part(angle.cos(), pan >= 1.0), part(angle.sin(), pan <= -1.0)]
}

/// What an operator is set to, worked out once for all voices.
#[derive(Clone, Copy, Debug)]
struct OpPlan {
    /// Times the key's frequency, or Hz if fixed.
    factor: f64,
    fixed: bool,
    level: f32,
    /// What the macros do to it if it bends.
    bend: f32,
    /// The exponent of the velocity.
    velocity: f32,
    low: f32,
    high: f32,
    rate: f32,
    /// Its part of the left and right side.
    sides: [f32; 2],
    shape: Shape,
}

/// The sound, worked out once for all voices whenever it changes.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    /// Another number for another plan.
    pub version: u64,
    ops: [OpPlan; OPS],
    algorithm: usize,
    feedback: f32,
    copies: usize,
    /// Of each copy, in octaves.
    apart: f64,
    width: f32,
    key_pan: f32,
    tune: f32,
    cutoff: f32,
    filter: Shape,
    filter_env: f32,
    filter_key: f32,
    filter_vel: f32,
    /// Hz, cents, milliseconds.
    vibrato: (f32, f32, f32),
}

impl Plan {
    pub fn new(v: &Values, version: u64) -> Self {
        let (rise, fall) = (v[params::ATTACK], v[params::RELEASE]);
        let detune = f64::from(v[params::DETUNE]);
        let ops = std::array::from_fn(|n| {
            let v = &v[..];
            let at = |offset: usize| v[params::operator(n) + offset];
            let fixed = at(op::FIXED) >= 0.5;
            let ratio = at(op::RATIO);
            let own = if fixed || ratio > 6.0 { v[params::BELL] } else { v[params::BODY] };
            OpPlan {
                factor: if fixed { f64::from(at(op::HZ)) } else { f64::from(ratio) * (f64::from(at(op::FINE)) * detune / 1200.0).exp2() },
                fixed,
                level: if at(op::LEVEL) <= SILENT { 0.0 } else { gain(at(op::LEVEL)) },
                bend: RADIANS * gain(v[params::GLASS] + own),
                // Two octaves of loudness for the whole of it: v squared.
                velocity: 2.0 * at(op::VEL) * v[params::VELOCITY],
                low: at(op::LOW),
                high: at(op::HIGH),
                rate: at(op::RATE),
                sides: sides(at(op::PAN) * v[params::WIDTH]),
                shape: Shape {
                    delay: at(op::DELAY),
                    attack: (at(op::ATTACK) * rise).max(1.0),
                    decay1: at(op::DECAY1),
                    break_level: at(op::BREAK),
                    decay2: at(op::DECAY2),
                    sustain: at(op::SUSTAIN),
                    release: (at(op::RELEASE) * fall).max(5.0),
                },
            }
        });
        Self {
            version,
            ops,
            algorithm: params::index(v, params::ALGORITHM),
            feedback: v[params::FEEDBACK],
            copies: params::index(v, params::UNISON).clamp(1, COPIES),
            apart: f64::from(v[params::UNISON_DETUNE]) * detune / 2400.0,
            width: v[params::WIDTH],
            key_pan: v[params::KEY_PAN],
            tune: v[params::TUNE],
            cutoff: v[params::CUTOFF],
            filter: Shape {
                delay: 0.0,
                attack: (v[params::FILTER_ATTACK] * rise).max(1.0),
                decay1: v[params::FILTER_DECAY],
                break_level: v[params::FILTER_SUSTAIN],
                decay2: v[params::FILTER_DECAY],
                sustain: v[params::FILTER_SUSTAIN],
                release: (v[params::FILTER_RELEASE] * fall).max(5.0),
            },
            filter_env: v[params::FILTER_ENV],
            filter_key: v[params::FILTER_KEY],
            filter_vel: v[params::FILTER_VEL],
            vibrato: (v[params::VIBRATO_SPEED], v[params::VIBRATO], v[params::VIBRATO_DELAY]),
        }
    }

    /// Whether the filter is out of the way.
    fn is_open(&self) -> bool {
        self.cutoff >= TABLE[params::CUTOFF].spec.max && self.filter_env == 0.0 && self.filter_key == 0.0 && self.filter_vel == 0.0
    }
}

/// What all voices share at a moment.
#[derive(Clone, Copy)]
pub struct Common<'a> {
    pub plan: &'a Plan,
    /// The inner rate.
    pub rate: f64,
    /// The highest frequency nothing may reach.
    pub ceiling: f32,
    /// Semitones.
    pub bend: f32,
    /// The wheel and the pressure on all keys, 0..=1.
    pub wheel: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Down,
    Up,
    /// Cut short.
    Dying,
}

/// What the host does to a single note.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub gain: f32,
    pub pan: f32,
    pub tuning: f32,
    pub pressure: f32,
    pub brightness: f32,
}

impl Default for Touch {
    fn default() -> Self {
        Self { gain: 1.0, pan: 0.0, tuning: 0.0, pressure: 0.0, brightness: 0.0 }
    }
}

/// A value on its way through a tick.
#[derive(Clone, Copy, Debug, Default)]
struct Ramp {
    from: f32,
    to: f32,
}

impl Ramp {
    fn next(&mut self, to: f32, at_once: bool) {
        self.from = if at_once { to } else { self.to };
        self.to = to;
    }

    /// At a part of the way out of [`PARTS`].
    #[inline(always)]
    fn at(self, part: f32) -> f32 {
        self.from + (self.to - self.from) * part
    }

    fn is_nothing(self) -> bool {
        self.from == 0.0 && self.to == 0.0
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Operator {
    env: Envelope,
    /// Its level or bending at the top of the envelope for this key and velocity.
    top: f32,
    shape: Option<Shape>,
    /// The most it may bend.
    most: f32,
    amp: Ramp,
    /// Its part of the left and right side.
    sides: [Ramp; 2],
    phase: [u32; COPIES],
    /// The step of the phase now, by how much it grows with every sample, and where that ends.
    step: [u32; COPIES],
    grow: [u32; COPIES],
    goal: [u32; COPIES],
}

type Lane = [f32; TICK];

/// How much of a tick is over after each of its samples.
const PARTS: Lane = {
    let mut parts = [0.0; TICK];
    let mut i = 0;
    while i < TICK {
        parts[i] = (i + 1) as f32 / TICK as f32;
        i += 1;
    }
    parts
};

/// What the limits were last worked out for.
#[derive(Clone, Copy, Debug, Default)]
struct Reviewed {
    hz: [f32; OPS],
    index: [f32; OPS],
    feedback: f32,
}

impl Reviewed {
    /// Whether they still hold: nothing is higher, and nothing is so much lower that more would be allowed.
    fn covers(&self, hz: &[f32; OPS], index: &[f32; OPS], feedback: f32) -> bool {
        self.hz.iter().zip(hz).all(|(had, now)| *now <= *had && *had <= now * MARGIN * MARGIN) && self.index == *index && self.feedback == feedback
    }
}

#[derive(Clone, Debug)]
pub struct Voice {
    pub state: State,
    pub note: Note,
    pub order: u64,
    pub touch: Touch,
    /// Its key is up, but the pedal is down.
    pub pedalled: bool,
    velocity: f32,
    algorithm: usize,
    copies: usize,
    ops: [Operator; OPS],
    /// The last two samples of the operator that bends itself.
    past: [[f32; 2]; COPIES],
    feedback: Ramp,
    /// Where it is going.
    fed: f32,
    reviewed: Reviewed,
    filter_env: Envelope,
    /// Once in the way it stays there until the note is over.
    filtered: bool,
    low: [[Low; 2]; COPIES],
    last: [[f32; 2]; COPIES],
    settings: [Setting; 2],
    /// Turns.
    vibrato: f32,
    ms: f32,
    dying_ms: f32,
    /// Gains of each copy to the left and right.
    sides: [[Ramp; 2]; COPIES],
    /// Where each copy was last, and what that makes of the sides.
    placed: [(f32, [f32; 2]); COPIES],
    version: u64,
    review: u8,
    /// Samples into the tick; at `TICK` the next one is worked out.
    at: usize,
    fresh: bool,
    ending: bool,
}

impl Voice {
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            note: Note::default(),
            order: 0,
            touch: Touch::default(),
            pedalled: false,
            velocity: 0.0,
            algorithm: 0,
            copies: 1,
            ops: [Operator::default(); OPS],
            past: [[0.0; 2]; COPIES],
            feedback: Ramp::default(),
            fed: 0.0,
            reviewed: Reviewed::default(),
            filter_env: Envelope::default(),
            filtered: false,
            low: [[Low::default(); 2]; COPIES],
            last: [[0.0; 2]; COPIES],
            settings: [Setting::default(); 2],
            vibrato: 0.0,
            ms: 0.0,
            dying_ms: 0.0,
            sides: [[Ramp::default(); 2]; COPIES],
            placed: [(f32::NAN, [0.0; 2]); COPIES],
            version: 0,
            review: 0,
            at: 0,
            fresh: false,
            ending: false,
        }
    }

    /// Sounding, and not just being cut.
    pub fn is_sounding(&self) -> bool {
        matches!(self.state, State::Down | State::Up)
    }

    pub fn start(&mut self, note: Note, velocity: f32, order: u64, plan: &Plan) {
        *self = Self {
            state: State::Down,
            note,
            order,
            velocity: velocity.max(1.0 / 127.0),
            algorithm: plan.algorithm,
            copies: plan.copies,
            filter_env: Envelope::start(),
            at: TICK,
            fresh: true,
            ..Self::new()
        };
        for (o, p) in self.ops.iter_mut().zip(&plan.ops) {
            o.env = Envelope::start();
            // The second copy is a quarter turn of the key ahead, all its operators alike: the same
            // wave a little earlier, so the two do not begin as one.
            o.phase[1] = if p.fixed { 0 } else { ((p.factor * 0.25).fract() * 4_294_967_296.0) as u32 };
        }
    }

    pub fn release(&mut self) {
        if self.state == State::Down {
            (self.state, self.pedalled) = (State::Up, false);
            self.ops.iter_mut().for_each(|o| o.env.release());
            self.filter_env.release();
        }
    }

    /// Ends the note within a few milliseconds.
    pub fn cut(&mut self) {
        if self.is_sounding() {
            self.state = State::Dying;
        }
    }

    pub fn stop(&mut self) {
        self.state = State::Idle;
    }

    pub fn levels(&self) -> [f32; OPS] {
        self.ops.map(|o| o.env.level)
    }

    /// What this key and velocity make of the plan.
    fn adopt(&mut self, plan: &Plan) {
        self.version = plan.version;
        let algorithm = Algorithm::of(self.algorithm);
        let octaves = (f32::from(self.note.key) - MIDDLE) / 12.0;
        for (n, (o, p)) in self.ops.iter_mut().zip(&plan.ops).enumerate() {
            let scaled = if octaves < 0.0 { -octaves * p.low } else { octaves * p.high };
            let bend = if algorithm.bends(n) { p.bend } else { 1.0 };
            o.top = p.level * bend * self.velocity.powf(p.velocity) * gain(scaled.min(24.0));
            // At 60 % the times halve in 1.4 octaves.
            let slower = (-octaves * p.rate * 1.2).exp2();
            let mut s = p.shape;
            if !algorithm.bends(n) {
                // What is heard rises for a sixth of its own turn at least: on a low sine a faster rise is a click.
                let key = 440.0 * f64::from((f32::from(self.note.key) - 69.0) / 12.0).exp2();
                let hz = if p.fixed { p.factor } else { p.factor * key };
                s.attack = s.attack.max((1000.0 * RISE / hz.max(20.0)) as f32);
            }
            o.shape = Some(Shape { decay1: s.decay1 * slower, decay2: s.decay2 * slower, release: s.release * slower, ..s });
        }
    }

    /// Works out the next tick.
    fn update(&mut self, common: &Common) {
        let plan = common.plan;
        let fresh = std::mem::take(&mut self.fresh);
        let ms = (TICK as f64 * 1000.0 / common.rate) as f32;
        if fresh || self.version != plan.version {
            self.adopt(plan);
            self.review = 0;
        }
        self.ms += ms;

        // Pitch.
        let (speed, depth, delay) = plan.vibrato;
        let x = ((self.ms - delay) / VIBRATO_MS).clamp(0.0, 1.0);
        let hands = (common.wheel + self.touch.pressure).min(1.0);
        let cents = depth * x * x * (3.0 - 2.0 * x) + 50.0 * hands;
        self.vibrato = (self.vibrato + speed * ms / 1000.0).fract();
        let bent = common.bend + plan.tune + self.touch.tuning + 0.01 * cents * sine(self.vibrato);
        let key = (f64::from(f32::from(self.note.key) + bent) - 69.0) / 12.0;
        let mut hz = [0.0f32; OPS];
        for copy in 0..self.copies {
            let side = if self.copies == 1 { 0.0 } else { 1.0 - 2.0 * copy as f64 };
            let base = 440.0 * (key - side * plan.apart).exp2();
            for (o, (p, hz)) in self.ops.iter_mut().zip(plan.ops.iter().zip(&mut hz)) {
                let own = if p.fixed { p.factor } else { p.factor * base };
                *hz = hz.max(own as f32);
                let step = ((own / common.rate).fract() * 4_294_967_296.0) as u32;
                o.step[copy] = if fresh { step } else { o.goal[copy] };
                // Past half the rate a step turns the other way: both ends are read alike.
                o.grow[copy] = ((step.wrapping_sub(o.step[copy]) as i32) / TICK as i32) as u32;
                o.goal[copy] = step;
            }
        }

        // Levels.
        let algorithm = Algorithm::of(self.algorithm);
        let bright = if self.touch.brightness == 0.0 { 1.0 } else { gain(12.0 * self.touch.brightness) };
        if self.review == 0 {
            self.review = REVIEW;
            let index = std::array::from_fn(|n| if algorithm.bends(n) { (self.ops[n].top * bright).min(MOST) } else { 0.0 });
            // A little higher than it is, so that a vibrato does not ask again and again.
            if fresh || !self.reviewed.covers(&hz, &index, plan.feedback) {
                let stack = Stack { algorithm, hz: hz.map(|hz| hz * MARGIN), index, feedback: plan.feedback };
                self.reviewed = Reviewed { hz: stack.hz, index, feedback: plan.feedback };
                let (allowed, feedback) = stack.allowed(common.ceiling);
                self.fed = feedback;
                for (from, o) in self.ops.iter_mut().enumerate() {
                    let least = algorithm.edges.iter().filter(|(f, _)| *f == from).map(|(_, to)| allowed[*to]).fold(1.0, f32::min);
                    o.most = index[from] * least;
                }
            }
        }
        self.feedback.next(self.fed, fresh);
        self.review -= 1;
        let mut heard = false;
        for (n, o) in self.ops.iter_mut().enumerate() {
            // One that is silent for good takes no time.
            let Some(shape) = o.shape.as_ref().filter(|_| o.top > 0.0 || o.amp.to > 0.0 || o.env.level > 0.0) else {
                o.amp.next(0.0, false);
                continue;
            };
            let level = o.env.advance(shape, ms);
            let to = if algorithm.bends(n) {
                (level * o.top * bright).min(o.most)
            } else {
                heard |= !o.env.is_off() && o.top > 0.0;
                // What would be over half the rate is not there.
                let room = ((0.46 - hz[n] / common.rate as f32) / 0.04).clamp(0.0, 1.0);
                level * o.top * room
            };
            o.amp.next(to, false);
            for (ramp, part) in o.sides.iter_mut().zip(plan.ops[n].sides) {
                ramp.next(part, fresh);
            }
        }

        // The filter.
        let level = self.filter_env.advance(&plan.filter, ms);
        if !plan.is_open() || self.filtered {
            let octaves = plan.filter_env * level + plan.filter_key * (f32::from(self.note.key) + bent - MIDDLE) / 12.0
                - 3.0 * plan.filter_vel * (1.0 - self.velocity)
                + 2.0 * self.touch.brightness;
            let cutoff = (plan.cutoff * octaves.exp2()).max(60.0);
            // At the top of its range it leaves what can be heard alone.
            let cutoff = f64::from(cutoff) + 3e4 * (f64::from(cutoff.min(20_000.0)) / 20_000.0).powi(6);
            let setting = Setting::new(cutoff, common.rate);
            if !self.filtered {
                self.filtered = true;
                self.low = self.last.map(|sides| sides.map(Low::settled));
                self.settings[1] = if fresh { setting } else { Setting::new(5e4, common.rate) };
            }
            self.settings = [self.settings[1], setting];
        }

        // Where it is.
        let mut fade = 1.0;
        if self.state == State::Dying {
            self.dying_ms += ms;
            let x = (self.dying_ms / CUT_MS).min(1.0);
            fade = if x >= 1.0 { 0.0 } else { 0.5 + 0.5 * (std::f32::consts::PI * x).cos() };
        }
        let over = self.state == State::Dying && self.dying_ms >= CUT_MS;
        // One tick more, so that everything has arrived at nothing.
        self.ending = over || !heard;
        let far = (f32::from(self.note.key) - 60.0) / 36.0 * plan.key_pan;
        let alone = if self.copies == 1 { 1.0 } else { std::f32::consts::FRAC_1_SQRT_2 };
        for copy in 0..self.copies {
            let side = if self.copies == 1 { 0.0 } else { 1.4 * copy as f32 - 0.7 };
            let pan = ((far + side) * plan.width + self.touch.pan).clamp(-1.0, 1.0);
            let level = alone * self.touch.gain * fade;
            if self.placed[copy].0 != pan {
                self.placed[copy] = (pan, sides(pan));
            }
            for (ramp, gain) in self.sides[copy].iter_mut().zip(self.placed[copy].1) {
                ramp.next(level * gain, fresh);
            }
        }
    }

    /// Adds the next samples of the inner rate to `left` and `right`.
    pub fn render(&mut self, common: &Common, left: &mut [f32], right: &mut [f32]) {
        let mut done = 0;
        while done < left.len() && self.state != State::Idle {
            if self.at == TICK {
                if self.ending {
                    self.stop();
                    return;
                }
                self.update(common);
                self.at = 0;
            }
            let n = (TICK - self.at).min(left.len() - done);
            for copy in 0..self.copies {
                self.sound(copy, &mut left[done..done + n], &mut right[done..done + n]);
            }
            self.at += n;
            done += n;
        }
    }

    /// One copy from `self.at` on, within the tick.
    fn sound(&mut self, copy: usize, left: &mut [f32], right: &mut [f32]) {
        const TURN: f32 = 1.0 / std::f32::consts::TAU;
        let n = left.len();
        let parts = &PARTS[self.at..self.at + n];
        let algorithm = Algorithm::of(self.algorithm);
        let mut bent: [Lane; OPS] = [[0.0; TICK]; OPS];
        let mut is_bent = 0u8;
        let mut sums: [Lane; 2] = [[0.0; TICK]; 2];
        for op in (0..OPS).rev() {
            let o = &mut self.ops[op];
            if o.amp.is_nothing() {
                // Where the phase would be, without a look at the way there.
                let (count, step, grow) = (n as u32, o.step[copy], o.grow[copy]);
                o.phase[copy] = o.phase[copy].wrapping_add(step.wrapping_mul(count)).wrapping_add(grow.wrapping_mul(count * (count - 1) / 2));
                o.step[copy] = step.wrapping_add(grow.wrapping_mul(count));
                continue;
            }
            let mut wave: Lane = [0.0; TICK];
            let wave = &mut wave[..n];
            (o.phase[copy], o.step[copy]) = run(wave, o.phase[copy], o.step[copy], o.grow[copy]);
            if is_bent >> op & 1 == 1 {
                wave.iter_mut().zip(&bent[op]).for_each(|(t, b)| *t += TURN * b);
            }
            let amp = o.amp;
            if op == OPS - 1 && !self.feedback.is_nothing() {
                let past = &mut self.past[copy];
                for (t, part) in wave.iter_mut().zip(parts) {
                    let v = sine(*t + TURN * self.feedback.at(*part) * 0.5 * (past[0] + past[1]));
                    *past = [past[1], v];
                    *t = v * amp.at(*part);
                }
            } else {
                wave.iter_mut().zip(parts).for_each(|(t, part)| *t = sine(*t) * amp.at(*part));
            }
            let mut heard = true;
            for &(_, to) in algorithm.edges.iter().filter(|(from, _)| *from == op) {
                heard = false;
                is_bent |= 1 << to;
                bent[to].iter_mut().zip(&*wave).for_each(|(b, y)| *b += y);
            }
            if heard {
                for (sum, side) in sums.iter_mut().zip(o.sides) {
                    sum.iter_mut().zip(&*wave).zip(parts).for_each(|((s, y), part)| *s += y * side.at(*part));
                }
            }
        }
        self.last[copy] = sums.each_ref().map(|sum| sum[n - 1]);
        for (side, (out, sum)) in [left, right].into_iter().zip(&mut sums).enumerate() {
            if self.filtered {
                let low = &mut self.low[copy][side];
                for (x, part) in sum.iter_mut().zip(parts) {
                    *x = low.next(*x, self.settings[0].toward(self.settings[1], *part));
                }
            }
            let gain = self.sides[copy][side];
            out.iter_mut().zip(&*sum).zip(parts).for_each(|((y, x), part)| *y += x * gain.at(*part));
        }
    }
}
