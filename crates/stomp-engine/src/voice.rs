//! One kick from its key to its end.
//!
//! What moves slowly (pitch, windows, levels) is worked out once a frame and goes in a straight line
//! from frame to frame; everything that is heard is made at the high rate.

use crate::config::{gain, Config, Cut};
use crate::engine::Note;
use crate::filter::{Coefs, Filter, Kind};
use crate::middle::{Middle, Seen};
use crate::params::{Values, COUNT, STAGES, TABLE};
use crate::shape;
use dsp_kit::clip::{Clip, Curve};
use dsp_kit::fine_clip::FineClip;
use std::f64::consts::TAU;

/// Frames between two looks at the parameters.
pub(crate) const TICK: usize = 8;
/// Seconds in which changes of parameters, levels and tuning arrive.
const EASE: f64 = 0.002;
/// Seconds in which a kick begins, and in which it goes when the next one takes its place.
const RISE: f64 = 0.0004;
const FADE: f64 = 0.0015;
/// The octave of the sub against its note, with all its harmonics.
const OCTAVE: f64 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum State {
    #[default]
    Idle,
    /// Its key is down, or it does not care about keys.
    Down,
    /// Fading as the release says.
    Up,
    /// Making room for the next.
    Dying,
}

/// What all voices share.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Common {
    pub rate: f64,
    pub ratio: usize,
    pub bpm: f64,
    /// Semitones of the pitch wheel.
    pub wheel: f64,
    pub cut: Cut,
}

/// What goes in a straight line from one frame to the next.
#[derive(Clone, Copy, Debug, Default)]
struct Moving {
    hz: f64,
    feed: f64,
    punch: f64,
    punch_gain: f64,
    click: f64,
    click_hz: f64,
    tail: f64,
    sub: f64,
    /// How far the chop is open, and what keeps the tail in its middle.
    open: f64,
    lean: f64,
    drive: [f64; STAGES],
}

impl Moving {
    fn map(&self, to: &Self, f: impl Fn(f64, f64) -> f64) -> Self {
        Self {
            hz: f(self.hz, to.hz),
            feed: f(self.feed, to.feed),
            punch: f(self.punch, to.punch),
            punch_gain: f(self.punch_gain, to.punch_gain),
            click: f(self.click, to.click),
            click_hz: f(self.click_hz, to.click_hz),
            tail: f(self.tail, to.tail),
            sub: f(self.sub, to.sub),
            open: f(self.open, to.open),
            lean: f(self.lean, to.lean),
            drive: std::array::from_fn(|n| f(self.drive[n], to.drive[n])),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct StageState {
    low: Filter,
    bell: Filter,
    high: Filter,
    clip: FineClip,
}

/// From one pitch to another, in keys.
#[derive(Clone, Copy, Debug, Default)]
struct Slide {
    from: f64,
    to: f64,
    done: u32,
    frames: u32,
}

impl Slide {
    fn now(&self) -> f64 {
        if self.done >= self.frames {
            self.to
        } else {
            self.from + (self.to - self.from) * shape::smooth(f64::from(self.done) / f64::from(self.frames))
        }
    }
}

pub(crate) struct Voice {
    pub state: State,
    pub note: Note,
    pub order: u64,
    /// Its key is up but the pedal is down.
    pub pedalled: bool,
    /// The sound as it is just now, as it is to be, and what that means.
    values: Values,
    wanted: Values,
    stirred: bool,
    config: Config,
    /// Whether its tail has been heard at all: one that is turned down for good need not be made.
    tailed: bool,
    /// Frames since it began.
    age: u64,
    slide: Slide,
    /// This and what expressions say: as it is now and as it is to be.
    velocity: (f64, f64),
    level: (f64, f64),
    tuning: (f64, f64),
    /// Frames since the release or the fade began.
    let_go: u32,
    fading: u32,
    chop: f64,
    middle: Middle,
    now: Moving,
    // What sounds.
    phase: f64,
    click_phase: f64,
    punch_bell: Filter,
    punch_clip: Clip,
    stages: [StageState; STAGES],
    scream: Filter,
    scream_coefs: Coefs,
    scream_hz: f64,
    tail_cut: [Filter; 2],
    sub_clip: Clip,
    #[cfg(test)]
    pub work: Work,
}

/// How many steps of the high rate went through what.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Work {
    pub steps: usize,
    pub punch: usize,
    pub click: usize,
    pub stages: [usize; STAGES],
    pub scream: usize,
    pub tail_cut: usize,
    pub rounded_sub: usize,
}

impl Voice {
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            note: Note::default(),
            order: 0,
            pedalled: false,
            values: crate::params::defaults(),
            wanted: crate::params::defaults(),
            stirred: false,
            config: Config::default(),
            tailed: false,
            age: 0,
            slide: Slide::default(),
            velocity: (1.0, 1.0),
            level: (1.0, 1.0),
            tuning: (0.0, 0.0),
            let_go: 0,
            fading: 0,
            chop: 0.0,
            middle: Middle::default(),
            now: Moving::default(),
            phase: 0.0,
            click_phase: 0.0,
            punch_bell: Filter::default(),
            punch_clip: Clip::default(),
            stages: Default::default(),
            scream: Filter::default(),
            scream_coefs: Coefs::default(),
            scream_hz: 0.0,
            tail_cut: Default::default(),
            sub_clip: Clip::default(),
            #[cfg(test)]
            work: Work::default(),
        }
    }

    /// A new kick with the sound as `values` say.
    pub fn start(&mut self, note: Note, velocity: f32, order: u64, values: &Values, common: &Common) {
        *self = Self { state: State::Down, note, order, values: *values, wanted: *values, ..Self::new() };
        self.velocity = (velocity.into(), velocity.into());
        self.config = Config::new(values, common.rate * common.ratio as f64);
        self.tailed = self.config.tail_level > 0.0;
        self.slide.to = f64::from(note.key);
    }

    pub fn sounds(&self) -> bool {
        matches!(self.state, State::Down | State::Up)
    }

    /// Milliseconds since it began, and where its scream is in Hz.
    pub fn report(&self, rate: f64) -> (f32, f32) {
        ((1000.0 * self.age as f64 / rate) as f32, self.scream_hz as f32)
    }

    /// The same kick goes on under another key.
    pub fn slide_to(&mut self, note: Note, velocity: Option<f32>, seconds: f64, common: &Common) {
        self.note = note;
        self.pedalled = false;
        self.slide = Slide { from: self.slide.now(), to: f64::from(note.key), done: 0, frames: (seconds * common.rate) as u32 };
        if let Some(velocity) = velocity {
            self.velocity.1 = f64::from(velocity);
        }
    }

    pub fn release(&mut self) {
        if self.state == State::Down {
            (self.state, self.let_go, self.pedalled) = (State::Up, 0, false);
        }
    }

    /// Out of the way, quickly.
    pub fn cut(&mut self) {
        if self.sounds() {
            (self.state, self.fading) = (State::Dying, 0);
        }
    }

    pub fn is_one_shot(&self) -> bool {
        self.config.one_shot.is_some()
    }

    pub fn set_tuning(&mut self, semitones: f32) {
        self.tuning.1 = f64::from(semitones);
        if self.age == 0 {
            self.tuning.0 = self.tuning.1;
        }
    }

    pub fn set_level(&mut self, gain: f32) {
        self.level.1 = f64::from(gain);
        if self.age == 0 {
            self.level.0 = self.level.1;
        }
    }

    /// Parameter `i` is to be `value`.
    pub fn set_value(&mut self, i: usize, value: f32) {
        if self.sounds() && self.wanted[i] != value {
            (self.wanted[i], self.stirred) = (value, true);
        }
    }

    /// Once every [`TICK`] frames: follows the parameters.
    pub fn look(&mut self, common: &Common) {
        if !std::mem::take(&mut self.stirred) || !self.sounds() {
            return;
        }
        let ease = 1.0 - (-(TICK as f64) / (EASE * common.rate)).exp() as f32;
        for i in 0..COUNT {
            let (from, to) = (self.values[i], self.wanted[i]);
            if from == to {
                continue;
            }
            let spec = &TABLE[i].spec;
            let near = (to - from).abs() <= 1e-4 * (spec.max - spec.min).min(to.abs().max(1.0));
            self.values[i] = if near || spec.is_stepped() { to } else { from + ease * (to - from) };
            self.stirred |= self.values[i] != to;
        }
        self.config = Config::new(&self.values, common.rate * common.ratio as f64);
        self.tailed |= self.config.tail_level > 0.0;
        // The bell stands still once it has arrived; its own knobs may have moved.
        self.scream_hz = 0.0;
    }

    /// Everything that moves slowly, `age` frames in.
    fn moving(&self, common: &Common) -> Moving {
        let c = &self.config;
        let t = self.age as f64 / common.rate;
        let bend = c.bend.0 * shape::smooth((t - c.bend.1) / c.bend.2);
        let key = self.slide.now() + c.drops.at(t) + bend + c.tune + common.wheel + self.tuning.0;
        // No faster than the band is wide, whatever is asked for.
        let hz = (440.0 * ((key - 69.0) / 12.0).exp2()).min(0.45 * common.rate);
        let up = |frames: u32, seconds: f64| f64::from(frames) / (seconds * common.rate);
        let mut env = shape::round(t / RISE) * self.level.0 * (1.0 - c.vel_level * (1.0 - self.velocity.0 * self.velocity.0));
        let mut stays = 1.0;
        if self.state != State::Down {
            stays *= 1.0 - shape::round(up(self.let_go, c.release));
        }
        if self.state == State::Dying {
            stays *= 1.0 - shape::round(up(self.fading, FADE));
        }
        env *= stays;
        let punch = shape::punch(t, c.punch_length);
        let gone = punch * shape::share(c.punch_level);
        let rise = (1.0 - gone) * shape::swell(t, c.swell) * env;
        let piece = 60.0 * c.chop_beats / common.bpm;
        let open = 1.0 - c.chop_depth * (1.0 - shape::gate(self.chop * piece, piece));
        // Gone within eight times its time, which for an exponential is 70 dB.
        let left = (1.0 - (t / (8.0 * c.click_time)).powi(2)).max(0.0);
        Moving {
            hz,
            feed: 1.0 - (1.0 - shape::FEED) * gone,
            punch: punch * c.punch_level * env,
            punch_gain: c.punch_gain,
            click: if left > 0.0 { c.click_level * (-t / c.click_time).exp() * left * left * env } else { 0.0 },
            click_hz: c.click_hz * (0.5 + 0.5 * (-t / 0.043).exp()),
            tail: rise * open * c.tail_level,
            sub: rise * c.sub_level,
            open,
            lean: if common.cut.whole() { open * stays * self.middle.lean() } else { 0.0 },
            drive: std::array::from_fn(|n| {
                let less = if n < 2 { 12.0 * c.vel_drive * (1.0 - self.velocity.0) } else { 0.0 };
                gain(c.stages[n].drive_db - less)
            }),
        }
    }

    /// The bell that moves.
    fn aim_scream(&mut self, common: &Common) {
        let s = &self.config.scream;
        let hz = shape::scream(self.age as f64 / common.rate, s.from, s.to, s.time);
        if hz != self.scream_hz {
            self.scream_hz = hz;
            // A change of either comes through `look`, which has this worked out again.
            if s.db > 0.0 && self.tailed {
                self.scream_coefs = Coefs::new(Kind::Bell { q: s.q, db: s.db }, hz, common.rate * common.ratio as f64);
            }
        }
    }

    /// Everything that counts frames, one further.
    fn step(&mut self, common: &Common) {
        self.age += 1;
        self.slide.done = self.slide.done.saturating_add(1).min(self.slide.frames);
        self.chop = (self.chop + common.bpm / (60.0 * common.rate * self.config.chop_beats)).fract();
        let ease = 1.0 - (-1.0 / (EASE * common.rate)).exp();
        for (now, to) in [&mut self.velocity, &mut self.level, &mut self.tuning] {
            *now = if (*to - *now).abs() < 1e-5 { *to } else { *now + ease * (*to - *now) };
        }
        if self.state != State::Down {
            self.let_go += u32::from(self.let_go > 0 || self.state == State::Up);
        }
        self.fading += u32::from(self.state == State::Dying);
        if self.config.one_shot.is_some_and(|length| self.age as f64 >= length * common.rate) {
            self.release();
        }
    }

    fn is_over(&self, common: &Common) -> bool {
        let past = |frames: u32, seconds: f64| f64::from(frames) >= seconds * common.rate;
        (self.state != State::Down && past(self.let_go, self.config.release)) || (self.state == State::Dying && past(self.fading, FADE))
    }

    /// Adds the next frame to `main`, and the driven tail alone to `tail` as well.
    pub fn render(&mut self, common: &Common, main: &mut [f64], tail: &mut [f64]) {
        if self.age == 0 {
            self.now = self.moving(common);
        }
        self.aim_scream(common);
        let from = self.now;
        self.step(common);
        self.now = self.moving(common);
        let part = 1.0 / common.ratio as f64;
        let by = from.map(&self.now, |a, b| (b - a) * part);
        self.frame(from, &by, part / common.rate, common.cut, main, tail);
        if self.is_over(common) {
            self.state = State::Idle;
        }
    }

    /// What the ceiling made of the last frame. The punch is left as it is.
    pub fn hear(&mut self, common: &Common, seen: Seen) {
        let c = &self.config;
        let start = c.drops.end().max(if c.punch_level > 0.0 { c.punch_length } else { 0.0 });
        if self.state == State::Down && common.cut.whole() && self.age as f64 > start * common.rate {
            self.middle.look(seen, self.now.open, self.now.hz / common.rate, self.now.hz);
        }
    }

    /// One frame at the high rate, whose steps are `dt` seconds long.
    fn frame(&mut self, mut m: Moving, by: &Moving, dt: f64, cut: Cut, main: &mut [f64], tail: &mut [f64]) {
        let c = &self.config;
        let punching = m.punch != 0.0 || by.punch != 0.0;
        // The drive that rounds the sub, and how high its wave comes then.
        let round = (c.sub_harmonics > 0.0).then(|| gain(12.0 * c.sub_harmonics)).map(|drive| (drive, drive.tanh()));
        let clicking = (m.click != 0.0 || by.click != 0.0) && cut != Cut::Punch;
        #[cfg(test)]
        {
            let (w, steps, tails) = (&mut self.work, main.len(), self.tailed && cut.reaches(0));
            let count = |on: bool| if on { steps } else { 0 };
            w.steps += steps;
            w.punch += count(punching);
            w.click += count(clicking);
            for (n, (sum, stage)) in w.stages.iter_mut().zip(&c.stages).enumerate() {
                *sum += count(tails && cut.reaches(n) && stage.on);
            }
            w.scream += count(tails && cut.reaches(c.scream.before) && c.scream.db > 0.0);
            w.tail_cut += count(tails && cut.whole());
            w.rounded_sub += count(cut.whole() && round.is_some());
        }
        for (main, tail) in main.iter_mut().zip(tail) {
            let (sine, cosine) = (TAU * self.phase).sin_cos();
            self.phase = (self.phase + m.hz * dt).fract();
            let mut sum = 0.0;
            if punching {
                sum += m.punch * self.punch_clip.tick(Curve::Soft, m.punch_gain * self.punch_bell.tick(&c.punch_bell, sine));
            }
            if clicking {
                sum += m.click * (TAU * self.click_phase).sin();
                self.click_phase = (self.click_phase + m.click_hz * dt).fract();
            }
            if self.tailed && cut.reaches(0) {
                let mut x = sine * m.feed;
                for (n, (stage, s)) in c.stages.iter().zip(&mut self.stages).enumerate() {
                    if !cut.reaches(n) {
                        break;
                    }
                    if n == c.scream.before && c.scream.db > 0.0 {
                        x = self.scream.tick(&self.scream_coefs, x);
                    }
                    if stage.on {
                        let shaped = s.bell.tick(&stage.bell, s.low.tick(&stage.low, x));
                        x = s.high.tick(&stage.high, s.clip.tick(stage.curve, m.drive[n] * shaped));
                    }
                }
                if cut.whole() {
                    x = self.tail_cut.iter_mut().fold(x, |x, f| f.tick(&c.tail_cut, x));
                }
                let own = m.tail * x;
                *tail += own;
                sum += own;
            }
            if cut.whole() {
                let sub = if let Some((drive, top)) = round {
                    let h = c.sub_harmonics;
                    let (bent, straight) = self.sub_clip.tick_both(Curve::Soft, drive * sine);
                    // The octave lies between the note and the tail, where a wave bent evenly has nothing.
                    // As a sine: a cosine would leave the ceiling with an offset.
                    (1.0 - h) * straight / drive + h * bent / top + OCTAVE * h * 2.0 * sine * cosine
                } else {
                    sine
                };
                sum += m.sub * sub;
            }
            *main += sum + m.lean;
            m = m.map(by, |a, b| a + b);
        }
    }
}
