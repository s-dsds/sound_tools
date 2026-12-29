//! The whole effect: hears where hits begin, sets the curves off, and turns the bands down.

use crate::beat::Grid;
use crate::curve::{Runner, Speeds};
use crate::glide::Glide;
use crate::onset::Onset;
use crate::params::*;
use crate::split::Split;
use crate::watch::{Moment, Telemetry, Watch, PER_SECOND};
use crate::{Frame, GRID};
use std::sync::Arc;
use strip_engine::gain;

/// Milliseconds after a hit in which a swell of the low band without a click is no kick: a chord may beat that fast.
const DOUBT: f64 = 80.0;

/// Seconds from input to output: what it takes to hear that a hit has begun, and to be down by then.
const AHEAD: f64 = 0.006;
/// A hit is loud enough to be found this long after its very first sample; the way down ends as much before.
const LEAD: f64 = 0.001;
/// Seconds of each of the two poles that a changed depth goes through.
const LAG: f64 = 0.003;
/// Peaks on the meters fall by this many dB in a second.
const FALLS: f64 = 24.0;
/// With By Level, a hit as loud as this ducks all the way, dB.
const FULL: f64 = -6.0;

/// Where the song is at the first frame of a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Song {
    /// Position in beats while the song plays.
    pub beat: Option<f64>,
    /// Beats per minute.
    pub tempo: f64,
}

impl Default for Song {
    fn default() -> Self {
        Self { beat: None, tempo: 120.0 }
    }
}

/// How hard a hit was.
#[derive(Clone, Copy)]
enum Force {
    /// Its peak in the key.
    Peak(f64),
    /// 0 to 1.
    Part(f64),
}

/// What follows from the settings, made once whenever they change.
#[derive(Clone, Copy)]
struct Plan {
    key: bool,
    beat: bool,
    notes: bool,
    every: f64,
    shift: f64,
    over: f64,
    wait: usize,
    /// Frames after a hit in which only a sure one counts.
    doubt: usize,
    fall: usize,
    /// Frames from the news of a hit, and from a beat or a note, until the way down begins.
    after_hit: usize,
    after_beat: usize,
    beats: bool,
    /// Lengths of Stay and Back for both bands, in frames or in beats.
    lengths: [[f64; 2]; 2],
    /// 1 less the gain at the bottom.
    cuts: [f64; 2],
}

pub struct Duck {
    sample_rate: f64,
    latency: usize,
    settings: Settings,
    planned: Settings,
    plan: Plan,
    /// Nothing has passed yet: the first settings are there at once.
    fresh: bool,
    /// Frames of the current grid that are done.
    at: usize,
    onset: Onset,
    grid: Grid,
    /// Frames for which the key is not heard.
    deaf: usize,
    /// Frames since the last hit that counted.
    since: usize,
    /// The velocity of a note that begins with the next frame.
    note: Option<f64>,
    /// Ducks that are about to begin, from the key, the beat and notes: frames left, and how hard the hit was.
    due: [Option<(usize, Force)>; 3],
    runners: [Runner; 2],
    split: Split,
    /// The input on its way.
    ring: Box<[Frame]>,
    place: usize,
    cuts: [Glide; 2],
    apart: Glide,
    mix: Glide,
    telemetry: Telemetry,
    falls: f64,
    moment: Moment,
    until: f64,
    span: f64,
    watch: Arc<Watch>,
}

impl Duck {
    /// `sample_rate` in Hz, 8000 or more.
    pub fn new(sample_rate: f64) -> Self {
        let sample_rate = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 768_000.0) } else { 48_000.0 };
        let latency = (AHEAD * sample_rate).round() as usize;
        let onset = Onset::new(sample_rate);
        let settings = Settings::default();
        let plan = Plan::new(&settings, sample_rate, latency, onset.look());
        let glide = |v| Glide::new(v, LAG, sample_rate);
        Self {
            sample_rate,
            latency,
            settings,
            planned: settings,
            plan,
            fresh: true,
            at: 0,
            onset,
            grid: Grid::default(),
            deaf: 0,
            since: usize::MAX,
            note: None,
            due: [None; 3],
            runners: [Runner::new(); 2],
            split: Split::new(latency, sample_rate),
            ring: vec![[0.0; 2]; latency].into_boxed_slice(),
            place: 0,
            cuts: plan.cuts.map(glide),
            apart: glide(1.0),
            mix: glide(1.0),
            telemetry: Telemetry::default(),
            falls: gain(-FALLS * GRID as f64 / sample_rate),
            moment: Moment::default(),
            until: 0.0,
            span: sample_rate / PER_SECOND,
            watch: Arc::new(Watch::default()),
        }
    }

    /// Frames from input to output, whatever is set.
    pub fn latency(&self) -> usize {
        self.latency
    }

    /// What it should be from the next grid on. The first settings after a start are there at once.
    pub fn set(&mut self, settings: &Settings) {
        self.settings = *settings;
    }

    /// As new: silent, and with the next settings there at once.
    pub fn reset(&mut self) {
        self.fresh = true;
        self.at = 0;
        self.onset.clear();
        self.grid.clear();
        (self.deaf, self.since) = (0, usize::MAX);
        (self.note, self.due, self.runners) = (None, [None; 3], [Runner::new(); 2]);
        self.ring.fill([0.0; 2]);
        self.telemetry = Telemetry::default();
        (self.moment, self.until) = (Moment::default(), 0.0);
    }

    /// A note begins with the next frame that is processed, struck with `velocity` from 0 to 1. With Trigger on Notes
    /// the gain is all the way down when that frame comes out.
    pub fn note(&mut self, velocity: f64) {
        let velocity = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 1.0 };
        self.note = Some(self.note.map_or(velocity, |other| other.max(velocity)));
    }

    /// For an editor, on any thread.
    pub fn watch(&self) -> Arc<Watch> {
        Arc::clone(&self.watch)
    }

    pub fn telemetry(&self) -> Telemetry {
        self.telemetry
    }

    /// Works on `left` and `right` in place. `key` is the second input, the hits that make room; `song` is where
    /// the song is at the first frame, with the tempo of all of them.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], key: Option<[&[f32]; 2]>, song: &Song) {
        let clean = |v: Option<&f32>| v.copied().filter(|v| v.is_finite()).map_or(0.0, f64::from);
        let tempo = if song.tempo.is_finite() { song.tempo.clamp(1.0, 10_000.0) } else { 120.0 };
        let step = tempo / (60.0 * self.sample_rate);
        self.telemetry.tempo = tempo as f32;
        let start = song.beat.filter(|b| b.is_finite());
        for (i, (l, r)) in left.iter_mut().zip(right).enumerate() {
            if self.at == 0 {
                self.tick();
            }
            let hit = key.map_or([0.0; 2], |[l, r]| [clean(l.get(i)), clean(r.get(i))]);
            let x = [clean(Some(l)), clean(Some(r))];
            self.trigger(hit, start.map(|b| b + i as f64 * step), step);
            let y = self.frame(x, step);
            [*l, *r] = y.map(|v| v.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32);
            self.look(hit, x, y);
            self.at = (self.at + 1) % GRID;
        }
    }

    fn tick(&mut self) {
        let s = &self.settings;
        if self.fresh || *s != self.planned {
            self.planned = *s;
            self.plan = Plan::new(s, self.sample_rate, self.latency, self.onset.look());
        }
        let apart = if s.on(SPLIT_ON) { 1.0 } else { 0.0 };
        if self.fresh {
            self.fresh = false;
            (0..2).for_each(|b| self.cuts[b].snap(self.plan.cuts[b]));
            self.apart.snap(apart);
            self.mix.snap(s.get(MIX));
            self.split.snap(s.get(SPLIT));
        }
        (0..2).for_each(|b| self.cuts[b].tick(self.plan.cuts[b]));
        self.apart.tick(apart);
        self.mix.tick(s.get(MIX));
        self.split.tick(s.get(SPLIT));
        self.onset.listen(s.get(LISTEN_LOW), s.get(LISTEN_HIGH));
        for p in [&mut self.telemetry.key_peak, &mut self.telemetry.in_peak, &mut self.telemetry.out_peak] {
            *p = if *p > 1e-9 { *p * self.falls as f32 } else { 0.0 };
        }
    }

    /// Listens for what sets a duck off, and starts those that are due with this frame.
    #[inline]
    fn trigger(&mut self, key: Frame, beat: Option<f64>, step: f64) {
        let p = &self.plan;
        let hit = self.onset.hear(key, p.over);
        self.deaf = self.deaf.saturating_sub(1);
        self.since = self.since.saturating_add(1);
        if let Some(hit) = hit.filter(|hit| p.key && self.deaf == 0 && (hit.sure || self.since >= p.doubt)) {
            (self.deaf, self.since) = (p.wait, 0);
            self.due[0] = Some((p.after_hit, Force::Peak(hit.peak)));
        }
        match beat.filter(|_| p.beat) {
            Some(beat) => {
                if self.grid.frame(beat, step, p.every, p.shift) && !(p.key && self.deaf > 0) {
                    (self.deaf, self.since) = (p.wait, 0);
                    self.due[1] = Some((p.after_beat, Force::Part(1.0)));
                }
            }
            None => self.grid.stop(),
        }
        if let Some(velocity) = self.note.take().filter(|_| p.notes) {
            // One that comes before the way down has begun for the last is part of that duck, which stays in time.
            self.due[2] = match self.due[2] {
                Some((left, Force::Part(other))) => Some((left, Force::Part(other.max(velocity)))),
                _ => Some((p.after_beat, Force::Part(velocity))),
            };
        }
        for k in 0..3 {
            match self.due[k] {
                Some((0, force)) => {
                    self.due[k] = None;
                    self.start(force);
                }
                Some((left, force)) => self.due[k] = Some((left - 1, force)),
                None => {}
            }
        }
    }

    fn start(&mut self, force: Force) {
        let s = &self.planned;
        self.telemetry.ducks = self.telemetry.ducks.wrapping_add(1);
        let less = s.get(BY_LEVEL);
        let threshold = s.get(THRESHOLD).min(FULL - 1.0);
        let hard = match force {
            Force::Peak(peak) => ((strip_engine::db(peak) - threshold) / (FULL - threshold)).clamp(0.0, 1.0),
            Force::Part(part) => part,
        };
        let much = 1.0 - less * (1.0 - hard);
        for (b, runner) in self.runners.iter_mut().enumerate() {
            // The same part of the depth in dB, as a part of the way down.
            let to = if much >= 1.0 || self.plan.cuts[b] <= 0.0 {
                1.0
            } else {
                (1.0 - gain(-s.get(BANDS[b].depth) * much)) / self.plan.cuts[b]
            };
            runner.start(to);
        }
    }

    /// One frame of sound.
    #[inline]
    fn frame(&mut self, x: Frame, step: f64) -> Frame {
        let i = self.at;
        let late = std::mem::replace(&mut self.ring[self.place], x);
        self.place = if self.place + 1 == self.latency { 0 } else { self.place + 1 };
        let low = self.split.low(x, i);
        let mut closed = [0.0; 2];
        for b in 0..2 {
            if self.runners[b].is_open() {
                continue;
            }
            // Phases in beats move with the tempo of this very frame.
            let speed = if self.plan.beats { step } else { 1.0 };
            let [stay, back] = self.plan.lengths[b];
            let speeds = Speeds { fall: 1.0 / self.plan.fall as f64, stay: speed / stay, back: speed / back };
            closed[b] = self.runners[b].step(&speeds, self.planned.get(BANDS[b].bend)) * self.cuts[b].at(i);
        }
        let apart = self.apart.at(i);
        closed[1] = if apart == 1.0 { closed[1] } else { closed[0] + apart * (closed[1] - closed[0]) };
        for b in 0..2 {
            self.telemetry.gains[b] = (1.0 - closed[b]) as f32;
        }
        if closed == [0.0; 2] {
            return late;
        }
        let mix = self.mix.at(i);
        std::array::from_fn(|ch| {
            if closed[0] == closed[1] {
                late[ch] * (1.0 - mix * closed[0])
            } else {
                late[ch] - mix * (closed[0] * low[ch] + closed[1] * (late[ch] - low[ch]))
            }
        })
    }

    #[inline]
    fn look(&mut self, key: Frame, x: Frame, y: Frame) {
        let top = |x: Frame| x[0].abs().max(x[1].abs()) as f32;
        let (t, m) = (&mut self.telemetry, &mut self.moment);
        let (key, x) = (top(key), top(x));
        (t.key_peak, t.in_peak, t.out_peak) = (t.key_peak.max(key), t.in_peak.max(x), t.out_peak.max(top(y)));
        (m.key, m.input) = (m.key.max(key), m.input.max(x));
        (0..2).for_each(|b| m.gains[b] = m.gains[b].min(t.gains[b]));
        self.until -= 1.0;
        if self.until <= 0.0 {
            self.until += self.span;
            self.watch.push(m);
            self.moment = Moment::default();
        }
    }
}

impl Plan {
    fn new(s: &Settings, sample_rate: f64, latency: usize, look: usize) -> Self {
        let frames = |ms: f64| ms * 0.001 * sample_rate;
        let fall = (frames(s.get(FALL)).round() as usize).max(1);
        let beats = s.in_beats();
        let lengths = BANDS.map(|b| {
            if beats {
                [s.get(b.stay_beats), s.get(b.back_beats)]
            } else {
                [frames(s.get(b.stay)), frames(s.get(b.back))]
            }
        });
        // The last step of the way down falls on the frame it is for.
        let ahead = (latency + 1).saturating_sub(fall);
        Self {
            key: matches!(s.choice(TRIGGER), 0 | 2),
            beat: matches!(s.choice(TRIGGER), 1 | 2),
            notes: s.choice(TRIGGER) == 3,
            every: EVERY_BEATS[s.choice(EVERY)],
            shift: 0.25 * s.get(SHIFT),
            over: gain(s.get(THRESHOLD)),
            wait: frames(s.get(WAIT)) as usize,
            doubt: frames(DOUBT) as usize,
            fall,
            after_hit: ahead.saturating_sub(look + (LEAD * sample_rate) as usize),
            after_beat: ahead,
            beats,
            lengths,
            cuts: [0, 1].map(|b| 1.0 - s.floor(b)),
        }
    }
}
