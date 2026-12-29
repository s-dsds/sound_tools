//! The whole strip: the sections in a row, looked after once in every grid.

use crate::colour::{self, Colour};
use crate::comp::Comp;
use crate::eq::Eq;
use crate::glide::{Fade, Glide};
use crate::input::Input;
use crate::limiter::Limiter;
use crate::loudness::Meter;
use crate::params::{Settings, ORDER, OUT_GAIN, OUT_ON, PARAMS};
use crate::shape::Shape;
use crate::stereo::Stereo;
use crate::watch::{Moment, Telemetry, Watch, PER_SECOND};
use crate::{gain, Frame, GRID};
use std::sync::Arc;

/// Peaks on the meters fall by this many dB in a second.
const FALL: f64 = 24.0;

/// The last gain.
struct Output {
    fade: Fade,
    level: Glide,
}

fn out_level(s: &Settings) -> f64 {
    let db = s.get(OUT_GAIN);
    if db <= f64::from(PARAMS[OUT_GAIN].spec.min) {
        0.0
    } else {
        gain(db)
    }
}

impl Output {
    fn snap(&mut self, s: &Settings) {
        self.fade.snap(s.on(OUT_ON));
        self.level.snap(out_level(s));
    }

    fn tick(&mut self, s: &Settings) {
        if self.fade.tick(s.on(OUT_ON)) {
            self.level.snap(out_level(s));
        }
        self.level.tick(out_level(s));
    }

    fn run(&self, x: &mut [Frame], at: usize) {
        self.fade.blend(x, at, |x| {
            for (i, x) in x.iter_mut().enumerate() {
                let level = self.level.at(at + i);
                x.iter_mut().for_each(|x| *x *= level);
            }
        });
    }
}

pub struct Strip {
    settings: Settings,
    /// Nothing has passed yet: the first settings are there at once.
    fresh: bool,
    /// Frames of the current grid that are done.
    at: usize,
    input: Input,
    eq: Eq,
    comp: Comp,
    /// The compressor comes first.
    comp_first: bool,
    shape: Shape,
    colour: Colour,
    stereo: Stereo,
    limiter: Limiter,
    output: Output,
    meters: [Meter; 2],
    /// Highest samples of input and output, falling.
    peaks: [Frame; 2],
    fall: f64,
    moment: Moment,
    /// Frames until the next moment of the history.
    until: f64,
    span: f64,
    written: u64,
    watch: Arc<Watch>,
}

impl Strip {
    /// `sample_rate` in Hz, 8000 or more.
    pub fn new(sample_rate: f64) -> Self {
        let sample_rate = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 768_000.0) } else { 48_000.0 };
        Self {
            settings: Settings::default(),
            fresh: true,
            at: 0,
            input: Input::new(sample_rate),
            eq: Eq::new(sample_rate),
            comp: Comp::new(sample_rate),
            comp_first: false,
            shape: Shape::new(sample_rate),
            colour: Colour::new(sample_rate),
            stereo: Stereo::new(sample_rate),
            limiter: Limiter::new(sample_rate),
            output: Output { fade: Fade::new(0, sample_rate), level: Glide::new(1.0, sample_rate) },
            meters: [Meter::new(sample_rate), Meter::new(sample_rate)],
            peaks: [[0.0; 2]; 2],
            fall: gain(-FALL * GRID as f64 / sample_rate),
            moment: Moment::default(),
            until: 0.0,
            span: sample_rate / PER_SECOND,
            written: 0,
            watch: Arc::new(Watch::new(sample_rate)),
        }
    }

    /// Frames from input to output, whatever is switched on.
    pub fn latency(&self) -> usize {
        colour::LATENCY + self.limiter.latency()
    }

    /// What it should be from the next grid on. The first settings after a start are there at once.
    pub fn set(&mut self, settings: &Settings) {
        self.settings = *settings;
    }

    /// As new: silent, and with the next settings there at once.
    pub fn reset(&mut self) {
        self.fresh = true;
        self.at = 0;
        self.meters.iter_mut().for_each(Meter::clear);
        self.peaks = [[0.0; 2]; 2];
        (self.moment, self.until) = (Moment::default(), 0.0);
    }

    /// For an editor, on any thread.
    pub fn watch(&self) -> Arc<Watch> {
        Arc::clone(&self.watch)
    }

    pub fn telemetry(&self) -> Telemetry {
        let (comp_reduction, comp_level) = self.comp.meters();
        Telemetry {
            in_peak: self.peaks[0].map(|v| v as f32),
            out_peak: self.peaks[1].map(|v| v as f32),
            in_loudness: self.meters[0].short_term() as f32,
            out_loudness: self.meters[1].short_term() as f32,
            comp_level: comp_level as f32,
            comp_reduction: comp_reduction as f32,
            limit_reduction: self.limiter.meters().1 as f32,
            shape_gain: self.shape.now() as f32,
            tamer_gain: self.eq.tamed() as f32,
        }
    }

    /// Works on `left` and `right` in place. `key` is the second input, for the compressor's detector.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], key: Option<[&[f32]; 2]>) {
        let frames = left.len().min(right.len());
        let mut done = 0;
        while done < frames {
            if self.at == 0 {
                self.tick();
            }
            let n = (GRID - self.at).min(frames - done);
            let mut x = [[0.0; 2]; GRID];
            let mut other = [[0.0; 2]; GRID];
            let clean = |v: Option<&f32>| v.copied().filter(|v| v.is_finite()).map_or(0.0, f64::from);
            for i in 0..n {
                x[i] = [clean(left.get(done + i)), clean(right.get(done + i))];
                if let Some([l, r]) = key {
                    other[i] = [clean(l.get(done + i)), clean(r.get(done + i))];
                }
            }
            self.run(&mut x[..n], &other[..n]);
            for i in 0..n {
                let [l, r] = x[i].map(|v| v.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32);
                (left[done + i], right[done + i]) = (l, r);
                self.watch.sample(self.written + i as u64, 0.5 * (l + r));
            }
            self.written += n as u64;
            self.at = (self.at + n) % GRID;
            done += n;
        }
        self.watch.publish(self.written);
    }

    fn tick(&mut self) {
        let s = self.settings;
        if self.fresh {
            self.fresh = false;
            self.comp_first = s.choice(ORDER) == 1;
            self.input.snap(&s);
            self.eq.snap(&s);
            self.comp.snap(&s);
            self.shape.snap(&s);
            self.colour.snap(&s);
            self.stereo.snap(&s);
            self.limiter.snap(&s);
            self.output.snap(&s);
        }
        self.input.tick(&s);
        // While the equaliser is away it does not matter which comes first: that is when they swap.
        let comp_first = s.choice(ORDER) == 1;
        if self.eq.gone() {
            self.comp_first = comp_first;
        }
        self.eq.tick(&s, comp_first == self.comp_first);
        self.comp.tick(&s);
        self.shape.tick(&s);
        self.colour.tick(&s);
        self.stereo.tick(&s);
        self.limiter.tick(&s);
        self.output.tick(&s);
        self.peaks.iter_mut().flatten().for_each(|p| *p = if *p > 1e-9 { *p * self.fall } else { 0.0 });
    }

    /// Part of one grid, from `self.at` on.
    fn run(&mut self, x: &mut [Frame], key: &[Frame]) {
        let at = self.at;
        self.look(0, x);
        self.input.run(x, at);
        if self.comp_first {
            self.comp.run(x, key, at, &self.settings);
            self.eq.run(x, at);
        } else {
            self.eq.run(x, at);
            self.comp.run(x, key, at, &self.settings);
        }
        self.shape.run(x, at);
        self.colour.run(x, at);
        self.stereo.run(x, at);
        self.limiter.run(x, at);
        self.output.run(x, at);
        self.look(1, x);
        self.remember(x);
    }

    fn look(&mut self, end: usize, x: &[Frame]) {
        self.meters[end].feed(x);
        for x in x {
            (0..2).for_each(|ch| self.peaks[end][ch] = self.peaks[end][ch].max(x[ch].abs()));
        }
    }

    fn remember(&mut self, x: &[Frame]) {
        let (peak, limit) = self.limiter.meters();
        let peak = if peak > 0.0 { peak } else { x.iter().flatten().fold(0.0, |m, v| v.abs().max(m)) };
        let m = &mut self.moment;
        (m.peak, m.limit) = (m.peak.max(peak as f32), m.limit.max(limit as f32));
        m.comp = m.comp.max(self.comp.meters().0 as f32);
        self.until -= x.len() as f64;
        if self.until <= 0.0 {
            self.until += self.span;
            self.watch.push(m);
            self.moment = Moment::default();
        }
    }
}
