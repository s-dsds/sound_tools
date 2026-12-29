//! The whole effect: the stages in a row, looked after once in every grid.

use crate::bands::Bands;
use crate::clip::Clipper;
use crate::gaps::Gaps;
use crate::glide::{Fade, Glide};
use crate::limiter::Limiter;
use crate::loudness::Loudness;
use crate::middle::Middle;
use crate::mono::Mono;
use crate::params::{Settings, IN_GAIN, ON, OUT_GAIN};
use crate::watch::{Telemetry, Watch};
use crate::{gain, Frame, Late, GRID};
use std::sync::Arc;

/// Peaks on the meters fall by this many dB in a second.
const FALL: f64 = 24.0;

/// A level in dB that glides.
struct Level(Glide);

impl Level {
    fn run(&self, x: &mut [Frame], at: usize) {
        if self.0.moves() {
            x.iter_mut().enumerate().for_each(|(i, x)| *x = x.map(|v| v * gain(self.0.at(at + i))));
        } else if self.0.now() != 0.0 {
            let g = gain(self.0.now());
            x.iter_mut().for_each(|x| *x = x.map(|v| v * g));
        }
    }
}

pub struct Finish {
    settings: Settings,
    /// Nothing has passed yet: the first settings are there at once.
    fresh: bool,
    /// Frames of the current grid that are done.
    at: usize,
    /// The untouched sound, as late as the rest.
    dry: Late<Frame>,
    fade: Fade,
    input: Level,
    bands: Bands,
    mono: Mono,
    drive: Level,
    clipper: Clipper,
    middle: Middle,
    limiter: Limiter,
    output: Level,
    loud: [Loudness; 2],
    gaps: [Gaps; 2],
    /// Highest samples of input and output, falling.
    peaks: [Frame; 2],
    pushed: f64,
    true_peak: f64,
    top: f64,
    reduction: f64,
    fall: f64,
    written: u64,
    watch: Arc<Watch>,
}

impl Finish {
    /// `sample_rate` in Hz, 8000 or more.
    pub fn new(sample_rate: f64) -> Self {
        let sample_rate = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 768_000.0) } else { 48_000.0 };
        let level = || Level(Glide::new(0.0, sample_rate));
        let (bands, clipper, limiter) = (Bands::new(sample_rate), Clipper::new(sample_rate), Limiter::new(sample_rate));
        let late = bands.latency() + clipper.latency() + limiter.latency();
        Self {
            settings: Settings::default(),
            fresh: true,
            at: 0,
            dry: Late::new(late),
            fade: Fade::new(late, sample_rate),
            input: level(),
            bands,
            mono: Mono::new(sample_rate),
            drive: level(),
            clipper,
            middle: Middle::new(sample_rate),
            limiter,
            output: level(),
            loud: [Loudness::new(sample_rate), Loudness::new(sample_rate)],
            gaps: [Gaps::default(), Gaps::default()],
            peaks: [[0.0; 2]; 2],
            pushed: 0.0,
            true_peak: 0.0,
            top: 0.0,
            reduction: 0.0,
            fall: gain(-FALL * GRID as f64 / sample_rate),
            written: 0,
            watch: Arc::new(Watch::new(sample_rate)),
        }
    }

    /// Frames from input to output, whatever is switched on.
    pub fn latency(&self) -> usize {
        self.dry.len()
    }

    /// What it should be from the next grid on. The first settings after a start are there at once.
    pub fn set(&mut self, settings: &Settings) {
        self.settings = *settings;
    }

    /// As new: silent, and with the next settings there at once.
    pub fn reset(&mut self) {
        self.fresh = true;
        self.at = 0;
        self.gaps.iter_mut().for_each(Gaps::clear);
        self.peaks = [[0.0; 2]; 2];
        (self.pushed, self.true_peak, self.reduction) = (0.0, 0.0, 0.0);
        self.forget();
    }

    /// The meters of everything since the start begin anew.
    pub fn forget(&mut self) {
        self.loud.iter_mut().for_each(Loudness::clear);
        self.top = 0.0;
    }

    /// For an editor, on any thread.
    pub fn watch(&self) -> Arc<Watch> {
        Arc::clone(&self.watch)
    }

    pub fn telemetry(&self) -> Telemetry {
        let (moved, levels) = self.bands.meters();
        let [came, went] = &self.loud;
        Telemetry {
            in_peak: self.peaks[0].map(|v| v as f32),
            out_peak: self.peaks[1].map(|v| v as f32),
            pushed: self.pushed as f32,
            true_peak: self.true_peak as f32,
            top: self.top as f32,
            in_loudness: came.short_term() as f32,
            loudness: went.short_term() as f32,
            loudest: went.loudest() as f32,
            all: went.integrated() as f32,
            moved: moved.map(|v| v as f32),
            levels: levels.map(|v| v as f32),
            clipped: self.clipper.share() as f32,
            reduction: self.reduction as f32,
        }
    }

    /// Works on `left` and `right` in place.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        let clean = |v: f32| if v.is_finite() { f64::from(v) } else { 0.0 };
        let mut done = 0;
        while done < frames {
            if self.at == 0 {
                self.tick();
            }
            let n = (GRID - self.at).min(frames - done);
            let (left, right) = (&mut left[done..done + n], &mut right[done..done + n]);
            let mut came = [[0.0; 2]; GRID];
            came.iter_mut().zip(left.iter().zip(&*right)).for_each(|(x, (l, r))| *x = [clean(*l), clean(*r)]);
            let mut x = came;
            self.run(&mut x[..n]);
            for i in 0..n {
                [left[i], right[i]] = x[i].map(|v| v.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32);
                let mid = |x: Frame| (0.5 * (x[0] + x[1])) as f32;
                self.watch.sample(self.written + i as u64, mid(came[i]), mid(x[i]));
            }
            self.written += n as u64;
            self.at = (self.at + n) % GRID;
            done += n;
        }
        self.watch.publish(self.written);
    }

    fn snap(&mut self, s: &Settings) {
        self.input.0.snap(s.get(IN_GAIN));
        self.bands.snap(s);
        self.mono.snap(s);
        self.drive.0.snap(s.drive());
        self.clipper.snap(s);
        self.middle.snap(s.drive() > 0.0);
        self.limiter.snap(s);
        self.output.0.snap(s.get(OUT_GAIN));
    }

    fn tick(&mut self) {
        let s = self.settings;
        if self.fresh {
            self.fresh = false;
            self.snap(&s);
            self.dry.clear();
            self.fade.snap(s.on(ON));
        } else if self.fade.tick(s.on(ON)) {
            self.snap(&s);
        }
        if self.fade.awake() {
            self.input.0.tick(s.get(IN_GAIN));
            self.bands.tick(&s);
            self.mono.tick(&s);
            self.drive.0.tick(s.drive());
            self.clipper.tick(&s);
            self.middle.tick(s.drive() > 0.0);
            self.limiter.tick(&s);
            self.output.0.tick(s.get(OUT_GAIN));
        }
        let fall = |v: &mut f64| *v = if *v > 1e-9 { *v * self.fall } else { 0.0 };
        self.peaks.iter_mut().flatten().chain([&mut self.pushed, &mut self.true_peak]).for_each(fall);
        // As dB: straight back.
        self.reduction = (self.reduction - FALL * GRID as f64 / self.watch.sample_rate()).max(0.0);
    }

    /// Part of one grid, from `self.at` on.
    fn run(&mut self, x: &mut [Frame]) {
        let at = self.at;
        self.look(0, x);
        let mut dry = [[0.0; 2]; GRID];
        dry.iter_mut().zip(&*x).for_each(|(dry, x)| *dry = self.dry.next(*x));
        if self.fade.awake() {
            self.input.run(x, at);
            self.bands.run(x, at);
            self.mono.run(x, at);
            self.drive.run(x, at);
            let mut cut = [[0.0; 2]; GRID];
            self.clipper.run(x, &mut cut, at);
            self.middle.run(x, &cut);
            self.limiter.run(x, at);
            let (pushed, reduction) = self.limiter.meters();
            (self.pushed, self.reduction) = (self.pushed.max(pushed), self.reduction.max(reduction));
            self.output.run(x, at);
        }
        if !self.fade.full() {
            for (i, (x, dry)) in x.iter_mut().zip(dry).enumerate() {
                let much = self.fade.at(at + i);
                *x = if much == 0.0 { dry } else { std::array::from_fn(|ch| dry[ch] + much * (x[ch] - dry[ch])) };
            }
        }
        self.look(1, x);
        for x in &*x {
            let gap = self.gaps[0].next(x[0], self.true_peak).max(self.gaps[1].next(x[1], self.true_peak));
            (self.true_peak, self.top) = (self.true_peak.max(gap), self.top.max(gap));
        }
    }

    fn look(&mut self, end: usize, x: &[Frame]) {
        self.loud[end].feed(x);
        for x in x {
            (0..2).for_each(|ch| self.peaks[end][ch] = self.peaks[end][ch].max(x[ch].abs()));
        }
    }
}
