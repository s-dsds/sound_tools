//! The whole effect, looked after once in every grid.

use crate::front::{self, Front};
use crate::gate::{Duck, Gate};
use crate::glide::{Glide, Slope, LAG};
use crate::kind::{frames, KINDS};
use crate::lines::Lines;
use crate::loss::{Decay, BANDS};
use crate::params::*;
use crate::past::Past;
use crate::{gain, Rows, GRID};
use std::f64::consts::{FRAC_PI_2, PI};

/// Decay in seconds of what is behind a gate while the gate is open, and how quickly it is swept out after.
const HELD: f64 = 4.0;
const SWEPT: f64 = 0.1;
/// Seconds in which one front gives way to another, and one pre-delay to another.
const CHANGE: f64 = 0.05;
/// An input under this is none.
const NOTHING: f64 = 1e-7;
/// A tail under this (-100 dBFS) for this many seconds has ended.
const ENDED: f64 = 1e-5;
const CALM: f64 = 0.2;
/// Seconds of the smoothing of the level that makes all spaces equally loud.
const LEVEL_LAG: f64 = 0.02;
const TEMPO: f64 = 120.0;

/// What an editor shows of the last block: amplitudes that fall slowly, and what gate and duck leave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    pub input: f32,
    pub wet: f32,
    pub gate: f32,
    /// dB, 0 or less.
    pub duck: f32,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self { input: 0.0, wet: 0.0, gate: 1.0, duck: 0.0 }
    }
}

/// A filter of the second order without resonance, one for both sides.
struct Cut {
    high_pass: bool,
    sr: f64,
    hz: Glide,
    made_for: f64,
    c: [f64; 3],
    state: [[f64; 2]; 2],
}

impl Cut {
    fn new(high_pass: bool, sr: f64) -> Self {
        Self { high_pass, sr, hz: Glide::new(LAG, sr), made_for: f64::NAN, c: [0.0; 3], state: [[0.0; 2]; 2] }
    }

    /// Glides in octaves.
    fn tick(&mut self, hz: f64, fresh: bool) {
        let to = hz.log2();
        if fresh {
            self.hz.snap(to);
        } else {
            self.hz.tick(to);
        }
        if self.hz.now() != self.made_for {
            self.made_for = self.hz.now();
            let g = (PI * self.made_for.exp2().min(0.45 * self.sr) / self.sr).tan();
            let a = 1.0 / (1.0 + g * (g + std::f64::consts::SQRT_2));
            self.c = [a, g * a, g * g * a];
        }
        self.state.iter_mut().flatten().filter(|v| !(v.abs() > 1e-30)).for_each(|v| *v = 0.0);
    }

    fn run(&mut self, x: &mut Rows, n: usize) {
        let [a1, a2, a3] = self.c;
        for (x, s) in x.iter_mut().zip(&mut self.state) {
            for x in &mut x[..n] {
                let v3 = *x - s[1];
                let band = a1 * s[0] + a2 * v3;
                let low = s[1] + a2 * s[0] + a3 * v3;
                *s = [2.0 * band - s[0], 2.0 * low - s[1]];
                *x = if self.high_pass { *x - std::f64::consts::SQRT_2 * band - low } else { low };
            }
        }
    }
}

/// The pre-delay: another one is faded in, never slid to.
struct Wait {
    past: [Past; 2],
    /// Frames before and after a change, and how far it is, 0 to 1.
    ago: [usize; 2],
    part: Slope,
    done: f64,
    step: f64,
}

impl Wait {
    fn new(sr: f64) -> Self {
        let longest = LONGEST_PRE * 1e3 + KINDS.iter().map(|k| k.wait).fold(0.0, f64::max);
        Self {
            past: std::array::from_fn(|_| Past::new(frames(longest, sr) + 2 * GRID)),
            ago: [0; 2],
            part: Slope::default(),
            done: 1.0,
            step: GRID as f64 / (CHANGE * sr),
        }
    }

    fn tick(&mut self, ago: usize, fresh: bool) {
        if fresh {
            (self.ago, self.done) = ([ago; 2], 1.0);
            self.part.snap(1.0);
        } else if self.done >= 1.0 && ago != self.ago[1] {
            self.ago = [self.ago[1], ago];
            self.part.snap(0.0);
            self.done = 0.0;
        }
        self.done = (self.done + self.step).min(1.0);
        self.part.go(self.done);
    }

    fn run(&mut self, x: &mut Rows, at: usize, n: usize) {
        for (past, x) in self.past.iter_mut().zip(x) {
            past.push(&x[..n]);
            let to = past.row(self.ago[1] + n, n);
            if self.part.at(0) == 1.0 {
                x[..n].copy_from_slice(to);
            } else {
                let from = past.row(self.ago[0] + n, n);
                (0..n).for_each(|i| x[i] = from[i] + (to[i] - from[i]) * self.part.at(at + i));
            }
        }
    }
}

pub struct Space {
    sr: f64,
    settings: Settings,
    bpm: f64,
    /// Nothing has passed yet: the first settings are there at once.
    fresh: bool,
    /// Frames of the current grid that are done.
    at: usize,
    cuts: [Cut; 2],
    wait: Wait,
    /// What comes out of the pre-delay.
    near: [Past<f32>; 2],
    fronts: [Front; 2],
    /// The front that is heard, how far it has faded in (0 to 1), and how loud each is.
    front: usize,
    faded: f64,
    fades: [Slope; 2],
    lines: Lines,
    /// What dies how fast: log2 of seconds and of Hz, on their way.
    decay: [Glide; 5],
    shaped: Option<Decay>,
    /// Makes every space about as loud as what goes in.
    level: Glide,
    level_to: f64,
    early: Glide,
    late: Glide,
    movement: Glide,
    width: Glide,
    dry: Glide,
    wet: Glide,
    gate: Gate,
    duck: Duck,
    depth: Glide,
    ducked: Slope,
    /// Frames since there was an input, and since the tail was over its end.
    quiet: usize,
    calm: usize,
    /// The most that rang in this grid.
    top: f64,
    idle: bool,
    telemetry: Telemetry,
    fall: f64,
}

/// Gains of the dry and the wet sound: up to the middle the dry one stays whole, from there the wet one is.
fn blend(mix: f64) -> [f64; 2] {
    [(2.0 - 2.0 * mix).min(1.0), (2.0 * mix).min(1.0)]
}

impl Space {
    /// `sample_rate` in Hz, 8000 or more.
    pub fn new(sample_rate: f64) -> Self {
        let sr = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 768_000.0) } else { 48_000.0 };
        let glide = || Glide::new(LAG, sr);
        Self {
            sr,
            settings: Settings::default(),
            bpm: TEMPO,
            fresh: true,
            at: 0,
            cuts: [Cut::new(true, sr), Cut::new(false, sr)],
            wait: Wait::new(sr),
            near: front::past(sr),
            fronts: [Front::new(sr), Front::new(sr)],
            front: 0,
            faded: 1.0,
            fades: [Slope::default(); 2],
            lines: Lines::new(sr),
            decay: std::array::from_fn(|_| glide()),
            shaped: None,
            level: Glide::new(LEVEL_LAG, sr),
            level_to: 1.0,
            early: glide(),
            late: glide(),
            movement: glide(),
            width: glide(),
            dry: glide(),
            wet: glide(),
            gate: Gate::new(sr),
            duck: Duck::new(sr),
            depth: glide(),
            ducked: Slope::default(),
            quiet: 0,
            calm: 0,
            top: 0.0,
            idle: true,
            telemetry: Telemetry::default(),
            fall: gain(-24.0 * GRID as f64 / sr),
        }
    }

    /// What it should be from the next grid on. The first settings after a start are there at once.
    pub fn set(&mut self, settings: &Settings) {
        self.settings = *settings;
    }

    /// Beats per minute, for a pre-delay in notes.
    pub fn set_tempo(&mut self, bpm: f64) {
        if bpm.is_finite() && bpm > 0.0 {
            self.bpm = bpm;
        }
    }

    /// As new: silent, and with the next settings there at once.
    pub fn reset(&mut self) {
        self.silence();
        self.fresh = true;
        self.at = 0;
        self.telemetry = Telemetry::default();
    }

    pub fn telemetry(&self) -> Telemetry {
        self.telemetry
    }

    /// Nothing rings, and nothing is computed until something comes in.
    pub fn is_idle(&self) -> bool {
        self.idle
    }

    /// Takes away every trace of what has been.
    fn silence(&mut self) {
        self.cuts.iter_mut().for_each(|c| c.state = [[0.0; 2]; 2]);
        self.wait.past.iter_mut().for_each(Past::clear);
        self.near.iter_mut().for_each(Past::clear);
        self.fronts.iter_mut().for_each(Front::clear);
        self.lines.clear();
        self.gate.snap(self.settings.on(GATE_ON));
        self.duck.clear();
        (self.quiet, self.calm, self.top, self.idle) = (0, 0, 0.0, true);
    }

    /// Works on `left` and `right` in place.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        let mut done = 0;
        while done < frames {
            if self.at == 0 {
                self.tick();
            }
            let n = (GRID - self.at).min(frames - done);
            self.run(&mut left[done..done + n], &mut right[done..done + n]);
            self.at = (self.at + n) % GRID;
            done += n;
        }
    }

    fn tick(&mut self) {
        let s = self.settings;
        let fresh = std::mem::take(&mut self.fresh);
        if fresh {
            self.gate.snap(s.on(GATE_ON));
            self.lines.fresh();
            self.shaped = None;
        }
        let to = |glide: &mut Glide, value: f64| if fresh { glide.snap(value) } else { glide.tick(value) };
        let [dry, wet] = blend(s.get(MIX));
        for (glide, value) in [
            (&mut self.early, s.level(EARLY)), (&mut self.late, s.level(LATE)), (&mut self.movement, s.get(MOVEMENT)),
            (&mut self.width, s.get(WIDTH)), (&mut self.dry, dry), (&mut self.wet, wet), (&mut self.depth, s.get(DUCK)),
        ] {
            to(glide, value);
        }
        let d = s.decay();
        for (glide, value) in self.decay.iter_mut().zip([d.mid, d.low, d.high, d.low_at, d.high_at]) {
            to(glide, value.log2());
        }
        let [mid, low, high, low_at, high_at] = self.decay.each_ref().map(|g| g.now().exp2());
        let asked = Decay { mid, low, high, low_at, high_at };

        self.gate.tick(s.on(GATE_ON), s.get(GATE_TIME) * 1e-3, s.get(GATE_FALL) * 1e-3);
        let held = if s.on(GATE_ON) {
            let longer = HELD.max(mid) / mid;
            Decay { mid: mid * longer, low: low * longer, high: high * longer, ..asked }
        } else {
            asked
        };
        let ringing = if self.gate.shut() { Decay { mid: SWEPT, low: SWEPT, high: SWEPT, ..asked } } else { held };

        // Another kind or size: once the last change is over, the resting front takes it on.
        let (kind, size) = (s.choice(TYPE), s.get(SIZE));
        let mut tuned = false;
        if fresh || (self.faded >= 1.0 && !self.fronts[self.front].is(kind, size)) {
            self.front = if fresh { self.front } else { 1 - self.front };
            self.fronts[self.front].tune(kind, size);
            self.faded = if fresh { 1.0 } else { 0.0 };
            tuned = true;
        }
        self.faded = if self.faded >= 1.0 { 1.0 } else { (self.faded + GRID as f64 / (CHANGE * self.sr)).min(1.0) };
        let turn = self.faded * FRAC_PI_2;
        let much = if self.faded >= 1.0 { [1.0, 0.0] } else { [turn.sin(), turn.cos()] };
        for (i, fade) in self.fades.iter_mut().enumerate() {
            let to = much[usize::from(i != self.front)];
            if fresh { fade.snap(to) } else { fade.go(to) }
        }

        let moved = self.lines.tick(kind, size, &ringing, self.movement.now(), !self.idle);
        self.fronts.iter_mut().for_each(Front::settle);
        if moved || tuned || self.shaped != Some(held) {
            self.shaped = Some(held);
            let start = self.lines.start();
            for (i, front) in self.fronts.iter_mut().enumerate() {
                let now = tuned && i == self.front;
                if now || i == self.front || self.faded < 1.0 {
                    front.shape(&held, start, now);
                }
            }
            self.level_to = self.loudness(&held, start);
        }
        to(&mut self.level, self.level_to);

        let wait = s.pre_delay(self.bpm) + KINDS[kind].wait * 1e-3;
        self.wait.tick((wait * self.sr).round() as usize, fresh);
        self.cuts[0].tick(s.get(LOW_CUT), fresh);
        self.cuts[1].tick(s.get(HIGH_CUT), fresh);

        let back = -self.depth.now() * self.duck.tick();
        if fresh { self.ducked.snap(gain(back)) } else { self.ducked.go(gain(back)) }
        let t = &mut self.telemetry;
        for peak in [&mut t.input, &mut t.wet] {
            *peak = if *peak > 1e-6 { (f64::from(*peak) * self.fall) as f32 } else { 0.0 };
        }
        (t.gate, t.duck) = (self.gate.now() as f32, back as f32);

        // Everything that rings lies in the lines, and none of them is longer than CALM.
        self.calm = if std::mem::take(&mut self.top) > ENDED { 0 } else { self.calm + GRID };
        let way = wait + 1e-3 * (KINDS[kind].spread * crate::kind::SIZES[1] + 30.0);
        if !self.idle && self.quiet as f64 > way * self.sr && self.calm as f64 > CALM * self.sr {
            self.silence();
        }
    }

    /// The gain that gives the space the power of its input, with as much sound in every octave. Behind a gate:
    /// that gives a blow the energy it had.
    fn loudness(&self, decay: &Decay, start: f64) -> f64 {
        let s = &self.settings;
        let front = &self.fronts[self.front];
        let power = if s.on(GATE_ON) {
            start * (s.get(GATE_TIME) + 0.4 * s.get(GATE_FALL)) * 1e-3 * self.sr
        } else {
            let (early, late) = (front.power(decay), self.lines.power(decay));
            early.iter().zip(late).map(|(e, l)| e + l).sum::<f64>() / BANDS.len() as f64
        };
        1.0 / power.max(1e-9).sqrt()
    }

    /// Part of one grid, from `self.at` on.
    fn run(&mut self, left: &mut [f32], right: &mut [f32]) {
        let (at, n) = (self.at, left.len());
        let mut x: Rows = [[0.0; GRID]; 2];
        for (x, from) in x.iter_mut().zip([&*left, &*right]) {
            for (x, v) in x.iter_mut().zip(from) {
                // The space takes no more than 60 dB over full scale; the dry sound has no limit.
                *x = if v.is_finite() { f64::from(*v).clamp(-1000.0, 1000.0) } else { 0.0 };
            }
        }
        let loud: [f64; GRID] = std::array::from_fn(|i| x[0][i].abs().max(x[1][i].abs()));
        let mut start = 0;
        if self.idle {
            // It wakes at the first sound, wherever that falls in the block.
            start = loud[..n].iter().position(|v| *v > NOTHING).unwrap_or(n);
            self.idle = start == n;
            x.iter_mut().for_each(|x| x[..start].fill(0.0));
        }
        let mut wet: Rows = [[0.0; GRID]; 2];
        if !self.idle {
            self.answer(at, n, &mut x, &mut wet, &loud, start);
        }
        for (ch, to) in [left, right].into_iter().enumerate() {
            for (i, y) in to.iter_mut().enumerate() {
                let dry = if y.is_finite() { f64::from(*y) } else { 0.0 };
                *y = (dry * self.dry.at(at + i) + wet[ch][i] * self.wet.at(at + i)) as f32;
            }
        }
    }

    fn answer(&mut self, at: usize, n: usize, x: &mut Rows, wet: &mut Rows, loud: &[f64; GRID], start: usize) {
        self.cuts.iter_mut().for_each(|c| c.run(x, n));
        self.wait.run(x, at, n);
        self.near.iter_mut().zip(&*x).for_each(|(near, x)| near.push(&x.map(|x| x as f32)[..n]));
        let (mut early, mut into, mut late): (Rows, Rows, Rows) = Default::default();
        for (front, fade) in self.fronts.iter_mut().zip(&self.fades) {
            let much = std::array::from_fn(|i| fade.at((at + i).min(GRID - 1)));
            if much[0] != 0.0 || much[n - 1] != 0.0 {
                front.run(at, n, &self.near, &much, &mut early, &mut into);
            }
        }
        self.lines.run(at, n, &into, &mut late);
        self.top = self.top.max(self.lines.loudest() * self.level.now());
        // What was before the first sound was silence.
        for i in start..n {
            let [e, l, level] = [&self.early, &self.late, &self.level].map(|g| g.at(at + i));
            let y = [0, 1].map(|ch| (early[ch][i] * e + late[ch][i] * l) * level);
            self.top = self.top.max(y[0].abs()).max(y[1].abs());
            let heard = loud[i];
            let much = self.gate.step(heard) * self.ducked.at(at + i);
            self.duck.hear(heard);
            let (mid, side) = (0.5 * (y[0] + y[1]), 0.5 * (y[0] - y[1]) * self.width.at(at + i));
            (wet[0][i], wet[1][i]) = ((mid + side) * much, (mid - side) * much);
            self.quiet = if heard > NOTHING { 0 } else { self.quiet + 1 };
            let t = &mut self.telemetry;
            t.input = t.input.max(heard as f32);
            t.wet = t.wet.max(wet[0][i].abs().max(wet[1][i].abs()) as f32);
        }
    }
}
