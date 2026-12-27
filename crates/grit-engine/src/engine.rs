//! The effect, live.

use crate::converter::{spread, Clock, Conversion, Outlet, Player, Recorder};
use crate::cycle::{Cycler, Plan};
use crate::filter::Coefs;
use crate::kernel::{Kernel, HALF, LATENCY};
use crate::models::{Model, Pitching};
use crate::settings::{from_db, Filter, Settings};
use dsp_kit::smooth::{coef, follow};

/// Frames between two looks at what moves slowly (rate, filter corner).
const GRID: u32 = 16;
/// Seconds a level takes to follow its control, and the rate or a corner to follow theirs.
const LEVEL_TIME: f64 = 0.004;
const SLIDE_TIME: f64 = 0.01;
/// Seconds to fade out before another machine is switched in, and as long again to fade in.
const SWITCH_TIME: f64 = 0.002;
/// Shortest crossfade between live and caught, in seconds.
const CHANGE_TIME: f64 = 0.0015;

/// Frames of a [`Picture`].
pub const PICTURE: usize = 1024;

/// A moment of sound, before and after, for drawing. Both channels summed, all three in time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picture {
    /// Counts the pictures taken.
    pub number: u32,
    pub dry: [f32; PICTURE],
    /// What the machine's converter holds, before the output filter.
    pub steps: [f32; PICTURE],
    pub wet: [f32; PICTURE],
}

impl Default for Picture {
    fn default() -> Self {
        Self { number: 0, dry: [0.0; PICTURE], steps: [0.0; PICTURE], wet: [0.0; PICTURE] }
    }
}

/// What the engine is doing, for the editor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Telemetry {
    /// Samples the machine takes a second, as of now.
    pub rate: f32,
    /// Corner of the output filter; 0 when there is none.
    pub corner: f32,
    /// Place in the caught piece, 0..1; below 0 when nothing is held.
    pub held: f32,
    /// Loudest value going in and coming out since the last look, before and after everything.
    pub peak_in: f32,
    pub peak_out: f32,
    /// The converter ran out of range since the last look.
    pub clipped: bool,
}

/// What cannot be changed while sound goes through without a click.
fn shape(s: &Settings) -> (Model, u8, bool, bool, bool) {
    let filter = match s.filter {
        Filter::Model => 0,
        Filter::Off => 1,
        Filter::Own(slope, _) => 1 + slope.poles() as u8,
    };
    (s.model, filter, s.dull_filter(), s.guard, s.mono)
}

/// A value on its way to its control.
#[derive(Clone, Copy, Debug, Default)]
struct Slide {
    now: f64,
    to: f64,
}

impl Slide {
    #[inline]
    fn next(&mut self, coef: f64, snap: f64) -> f64 {
        self.now = follow(self.now, self.to, coef, snap);
        self.now
    }
}

pub struct Engine {
    /// The controls. A change counts from the next [`Engine::process`] on.
    pub settings: Settings,
    sample_rate: f64,
    kernel: Kernel,
    recorder: Recorder,
    cycler: Cycler,
    player: Player,
    /// When samples are taken, and when they are played.
    taking: Clock,
    playing: Clock,
    /// The input on its way past the machine, as late as what comes out of it.
    dry: [[f32; 2]; LATENCY],
    dry_at: usize,

    /// The settings at work.
    active: Settings,
    fresh: bool,
    /// Tempo at work.
    bpm: f64,
    /// Keys held, one bit each.
    keys: u128,
    /// Keys and tempo have to be looked at again.
    stale: bool,
    conversion: Conversion,
    plan: Plan,
    guard: Option<Coefs>,
    outlet: Outlet,
    /// Samples taken and steps played for each frame.
    take_pace: f64,
    play_pace: f64,
    /// Logarithms of the rate and of the output filter's corner.
    rate: Slide,
    corner: Slide,
    grid: u32,
    drive: Slide,
    mix: Slide,
    level: Slide,
    width: Slide,
    /// Closes while another machine is switched in.
    gate: f32,
    gate_step: f32,
    level_coef: f64,
    slide_coef: f64,

    telemetry: Telemetry,
    picture: Box<Picture>,
    next_picture: Box<Picture>,
    picture_at: usize,
    /// The latest steps, on their way into the picture.
    held: [f32; HALF],
}

impl Engine {
    /// Allocates everything the engine will ever need.
    pub fn new(sample_rate: f64) -> Self {
        let sample_rate = if sample_rate.is_finite() { sample_rate.clamp(8_000.0, 768_000.0) } else { 48_000.0 };
        let settings = Settings::default();
        let conversion = Conversion::new(&settings);
        let plan = Plan {
            step: 1.0,
            written: 1.0,
            shifted: false,
            cycle: 1.0,
            fade: 0.0,
            change: 1.0,
            hold: false,
            length: 1.0,
            stretch: 1.0,
            quantiser: conversion.quantiser,
        };
        Self {
            settings,
            sample_rate,
            kernel: Kernel::new(),
            recorder: Recorder::default(),
            cycler: Cycler::new(),
            player: Player::default(),
            taking: Clock::default(),
            playing: Clock::default(),
            dry: [[0.0; 2]; LATENCY],
            dry_at: 0,
            active: settings,
            fresh: true,
            bpm: 120.0,
            keys: 0,
            stale: true,
            conversion,
            plan,
            guard: None,
            outlet: Outlet { main: None, dull: None },
            take_pace: 1.0,
            play_pace: 1.0,
            rate: Slide::default(),
            corner: Slide::default(),
            grid: 0,
            drive: Slide::default(),
            mix: Slide::default(),
            level: Slide::default(),
            width: Slide::default(),
            gate: 1.0,
            gate_step: (1.0 / (SWITCH_TIME * sample_rate)) as f32,
            level_coef: coef(LEVEL_TIME, sample_rate),
            slide_coef: coef(SLIDE_TIME, sample_rate / f64::from(GRID)),
            telemetry: Telemetry { held: -1.0, ..Telemetry::default() },
            picture: Box::default(),
            next_picture: Box::default(),
            picture_at: 0,
            held: [0.0; HALF],
        }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// Any key held catches the last beat or part of one, like [`Settings::hold`].
    pub fn note_on(&mut self, key: u8) {
        self.keys |= 1 << (key & 127);
        self.stale = true;
    }

    pub fn note_off(&mut self, key: u8) {
        self.keys &= !(1 << (key & 127));
        self.stale = true;
    }

    pub fn all_notes_off(&mut self) {
        self.keys = 0;
        self.stale = true;
    }

    /// As after [`Engine::new`], with the settings kept. Allocates nothing.
    pub fn reset(&mut self) {
        self.recorder.reset();
        self.cycler.reset();
        self.player.reset();
        self.taking = Clock::default();
        self.playing = Clock::default();
        self.dry = [[0.0; 2]; LATENCY];
        self.dry_at = 0;
        self.keys = 0;
        self.fresh = true;
        self.grid = 0;
        self.gate = 1.0;
        self.picture_at = 0;
        self.held = [0.0; HALF];
        self.telemetry = Telemetry { held: -1.0, ..Telemetry::default() };
    }

    /// Processes both channels in place, at the tempo `bpm`. What comes out is [`LATENCY`] frames late.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], bpm: f64) {
        let bpm = if bpm.is_finite() { bpm.clamp(20.0, 999.0) } else { 120.0 };
        if bpm != self.bpm {
            self.bpm = bpm;
            self.stale = true;
        }
        let wanted = self.settings.sane();
        let mut behind = self.fresh || self.stale || self.active != wanted;
        for (l, r) in left.iter_mut().zip(right) {
            if behind {
                self.follow(wanted);
                behind = self.active != wanted;
            }
            if self.grid == 0 {
                self.slow(false);
            }
            self.grid = (self.grid + 1) % GRID;
            [*l, *r] = self.frame([*l, *r]);
        }
        self.telemetry.rate = self.taken() as f32;
        self.telemetry.corner = if self.active.output_filter().is_some() { self.corner.now.exp2() as f32 } else { 0.0 };
        self.telemetry.held = self.cycler.held().unwrap_or(-1.0);
    }

    /// Brings the settings at work closer to the ones wanted.
    fn follow(&mut self, wanted: Settings) {
        let switch = !self.fresh && shape(&self.active) != shape(&wanted);
        if switch && self.gate > 0.0 {
            // Another machine comes in once this one is silent. Holding does not wait.
            self.gate = (self.gate - 2.0 * self.gate_step).max(-self.gate_step);
            self.active.hold = wanted.hold;
            if self.gate > 0.0 {
                return self.aim();
            }
        }
        if switch {
            self.gate = 0.0;
            self.player.reset_filters();
        }
        self.active = wanted;
        self.aim();
        if self.fresh || switch {
            self.fresh = false;
            for slide in [&mut self.rate, &mut self.corner, &mut self.drive, &mut self.mix, &mut self.level, &mut self.width] {
                slide.now = slide.to;
            }
            self.slow(true);
        }
    }

    /// Points everything at the settings at work.
    fn aim(&mut self) {
        let s = &self.active;
        self.stale = false;
        self.conversion = Conversion::new(s);
        self.rate.to = s.taken_rate().log2();
        self.corner.to = s.output_filter().map_or(self.corner.now, |(_, hz)| hz.log2());
        self.drive.to = from_db(s.drive);
        self.mix.to = s.mix;
        self.level.to = s.level.map_or(0.0, from_db);
        self.width.to = s.width;
        self.pace();
    }

    /// Samples taken a second, just now.
    fn taken(&self) -> f64 {
        if self.rate.now == self.rate.to {
            // Not by way of the logarithm, so that beats have whole lengths where they can.
            return self.active.taken_rate();
        }
        self.rate.now.exp2()
    }

    /// What moves slowly takes a step.
    fn slow(&mut self, now: bool) {
        self.recorder.flush();
        self.player.flush();
        let (rate, corner) = (self.rate.now, self.corner.now);
        // The home computer has no rates in between.
        let stepped = self.active.model.info().pitching == Pitching::Period;
        self.rate.next(if stepped { 1.0 } else { self.slide_coef }, 1e-4);
        self.corner.next(self.slide_coef, 1e-4);
        if now || self.rate.now != rate {
            self.pace();
            let (slope, part) = self.active.model.info().input;
            self.guard = self.active.guard.then(|| Coefs::new(slope, part * self.taken(), self.sample_rate));
        }
        if now || self.corner.now != corner {
            self.outlet = Outlet::new(&self.active, self.corner.now.exp2(), self.sample_rate);
        }
    }

    /// Sets both clocks, and how the memory is played.
    fn pace(&mut self) {
        let s = &self.active;
        let taken = self.taken();
        let ratio = s.ratio();
        let (steps, step) = s.model.playback(s.machine_rate(), taken, ratio);
        self.take_pace = taken / self.sample_rate;
        self.play_pace = steps / self.sample_rate;
        let cycle = (s.cycle * 0.001 * steps).max(2.0);
        self.plan = Plan {
            step,
            written: taken / steps,
            shifted: ratio != 1.0,
            cycle,
            fade: cycle * s.crossfade,
            change: (cycle * s.crossfade).max(CHANGE_TIME * steps).min(cycle.max(CHANGE_TIME * steps)),
            hold: s.hold || self.keys != 0,
            length: s.hold_beats * 60.0 / self.bpm * taken,
            stretch: s.stretch,
            quantiser: self.conversion.quantiser,
        };
    }

    #[inline]
    fn frame(&mut self, input: [f32; 2]) -> [f32; 2] {
        let input = input.map(|x| if x.is_finite() { x } else { 0.0 });
        let dry = std::mem::replace(&mut self.dry[self.dry_at], input);
        self.dry_at = (self.dry_at + 1) % LATENCY;

        self.conversion.gain = self.drive.next(self.level_coef, 1e-6) as f32;
        let mono = 0.5 * (input[0] + input[1]);
        self.recorder.push(self.guard.as_ref(), if self.active.mono { [mono; 2] } else { input });
        self.clocks();
        let wet = self.player.take(&self.outlet);

        let width = self.width.next(self.level_coef, 1e-6) as f32;
        let level = self.level.next(self.level_coef, 1e-7) as f32 * self.gate.max(0.0);
        self.gate = (self.gate + self.gate_step).min(1.0);
        let wet = spread(wet, width).map(|y| y * level);
        let mix = self.mix.next(self.level_coef, 1e-6) as f32;
        let out = if mix >= 1.0 { wet } else { [dry[0] + (wet[0] - dry[0]) * mix, dry[1] + (wet[1] - dry[1]) * mix] };
        self.look(input, dry, out);
        out
    }

    /// Everything both clocks do within this frame, in the order it happens.
    #[inline]
    fn clocks(&mut self) {
        self.taking.frame(self.take_pace);
        self.playing.frame(self.play_pace);
        let period = 1.0 / self.take_pace;
        // Without a pitch change most machines play each sample as they take it, on one clock.
        let one_clock = self.active.model.info().pitching != Pitching::Drop && self.cycler.direct(&self.plan);
        if one_clock {
            while let Some(ago) = self.taking.due(self.take_pace) {
                self.taking.taken();
                self.cycler.record(self.recorder.take(&self.kernel, &self.conversion, ago, period));
                let value = self.cycler.step(&self.plan);
                self.player.steps.step(&self.kernel, ago, value);
            }
            self.playing = self.taking;
            return;
        }
        loop {
            let (take, play) = (self.taking.due(self.take_pace), self.playing.due(self.play_pace));
            match (take, play) {
                (Some(ago), other) if other.is_none_or(|play| ago >= play) => {
                    self.taking.taken();
                    self.cycler.record(self.recorder.take(&self.kernel, &self.conversion, ago, period));
                }
                (_, Some(ago)) => {
                    self.playing.taken();
                    let value = self.cycler.step(&self.plan);
                    self.player.steps.step(&self.kernel, ago, value);
                }
                _ => return,
            }
        }
    }

    // ---- what the editor sees -----------------------------------------------------------------

    #[inline]
    fn look(&mut self, input: [f32; 2], dry: [f32; 2], out: [f32; 2]) {
        self.telemetry.peak_in = self.telemetry.peak_in.max(input[0].abs()).max(input[1].abs());
        self.telemetry.peak_out = self.telemetry.peak_out.max(out[0].abs()).max(out[1].abs());
        let at = self.picture_at;
        self.next_picture.dry[at] = 0.5 * (dry[0] + dry[1]);
        self.next_picture.wet[at] = 0.5 * (out[0] + out[1]);
        // The steps are ahead of what comes out by the lead of the kernel.
        let [l, r] = self.player.steps.held();
        self.next_picture.steps[at] = std::mem::replace(&mut self.held[at % HALF], 0.5 * (l + r));
        self.picture_at += 1;
        if self.picture_at == PICTURE {
            self.picture_at = 0;
            self.next_picture.number = self.picture.number.wrapping_add(1);
            std::mem::swap(&mut self.picture, &mut self.next_picture);
        }
    }

    /// The last moment looked at; its number tells whether it is a new one.
    pub fn picture(&self) -> &Picture {
        &self.picture
    }

    /// What is going on. The peaks begin anew.
    pub fn telemetry(&mut self) -> Telemetry {
        let mut told = self.telemetry;
        told.clipped = std::mem::take(&mut self.recorder.clipped);
        (self.telemetry.peak_in, self.telemetry.peak_out) = (0.0, 0.0);
        told
    }
}
