//! The whole effect, looked after once in every grid.

use crate::glide::{Curve, Glide, Slope, LAG};
use crate::law::{gains, Gains};
use crate::line::{Kernel, Line};
use crate::moves::{self, Heard};
use crate::params::*;
use crate::phaser::Chain;
use crate::split::{Pole, Split, Tone};
use crate::{gain, Settings, GRID};
use std::f64::consts::PI;

/// Seconds in which one kind goes, and in which the next one comes.
const FADE: f64 = 0.006;
/// Seconds of the smoothing of what moves the voices: a jump would be heard as a slide.
const SLIDE: f64 = 0.04;
/// Between horn and drum of the rotor, and where the horn begins to lose its top, Hz.
const CROSS: f64 = 800.0;
const SHELF_AT: f64 = 3000.0;
/// What one round of the flanger loses: dB, at Hz.
const LOSS: (f64, f64) = (1.0, 8000.0);
/// A filter that loses this has its corner here.
pub(crate) const LOSS_AT: f64 = 15_700.0;
/// What rings under this (-120 dBFS) for this many seconds has ended.
const ENDED: f64 = 1e-6;
const CALM: f64 = 0.05;
const TEMPO: f64 = 120.0;
/// Most voices of any kind.
const VOICES: usize = 6;

/// What an editor shows of the last block: amplitudes that fall slowly, and where the movement stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Telemetry {
    pub input: f32,
    pub output: f32,
    /// The main movement and the second one, in turns: the quick one of the ensemble, the drum of the rotor.
    pub turns: [f32; 2],
}

/// What cannot glide: a change of it fades through the dry sound.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shape {
    kind: usize,
    stages: usize,
    through: bool,
}

impl Shape {
    fn of(s: &Settings) -> Self {
        let kind = s.choice(KIND);
        Self {
            kind,
            stages: if kind == PHASER { s.stages() } else { 0 },
            through: kind == FLANGER && s.on(THROUGH_ZERO),
        }
    }
}

/// Where everything that moves stands at both ends of a grid.
#[derive(Clone, Copy, Default)]
struct Places {
    /// Delays in frames.
    voices: [Curve; VOICES],
    /// The phaser's coefficients.
    angles: [Curve; 2],
    /// Way, horn, top and drum for each microphone.
    heard: [[Curve; 4]; 2],
}

pub struct Sway {
    sr: f64,
    settings: Settings,
    bpm: f64,
    /// Nothing has passed yet: the first settings are there at once.
    fresh: bool,
    /// Frames of the current grid that are done.
    at: usize,
    kernel: Kernel,
    keep: Split,
    /// What is above Low Keep, left and right, and what is below, as one.
    lines: [Line; 2],
    lows: Line,
    playing: Shape,
    /// How much of the effect there is: 1, except around a change of [`Shape`] and at a mix of nothing.
    present: Slope,
    faded: f64,
    /// Turns of the two movements, and Hz of horn and drum on their way.
    turns: [f64; 2],
    speeds: [f64; 2],
    places: Places,
    depth: Glide,
    middle: Glide,
    width: Glide,
    back: Glide,
    dry: Glide,
    mid: Glide,
    side: Glide,
    output: Glide,
    tone: Tone,
    chains: [Chain; 2],
    /// What goes round in the flanger, and its loss.
    rounds: [Line; 2],
    loss: Pole,
    lost: [f64; 2],
    /// Cuts the sound for the rotor: for the horn at each microphone, and for the drum.
    cross: [Split; 2],
    shelf: Pole,
    tops: [f64; 2],
    /// Frames since there was an input, and since anything was heard.
    quiet: usize,
    calm: usize,
    idle: bool,
    telemetry: Telemetry,
    fall: f64,
}

impl Sway {
    /// `sample_rate` in Hz, 8000 or more.
    pub fn new(sample_rate: f64) -> Self {
        let sr = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 768_000.0) } else { 48_000.0 };
        let line = || Line::new((moves::LONGEST * sr).ceil() as usize);
        let glide = |lag: f64| Glide::new(lag, sr);
        Self {
            sr,
            settings: Settings::default(),
            bpm: TEMPO,
            fresh: true,
            at: 0,
            kernel: Kernel::new(),
            keep: Split::new(sr),
            lines: [line(), line()],
            lows: line(),
            playing: Shape::default(),
            present: Slope::default(),
            faded: 0.0,
            turns: [0.0; 2],
            speeds: [0.0; 2],
            places: Places::default(),
            depth: glide(SLIDE),
            middle: glide(SLIDE),
            width: glide(SLIDE),
            back: glide(LAG),
            dry: glide(LAG),
            mid: glide(LAG),
            side: glide(LAG),
            output: glide(LAG),
            tone: Tone::new(sr),
            chains: [Chain::default(); 2],
            rounds: [line(), line()],
            loss: Pole::losing(LOSS.0, LOSS.1, sr),
            lost: [0.0; 2],
            cross: [Split::new(sr), Split::new(sr)],
            shelf: Pole::new(SHELF_AT, sr),
            tops: [0.0; 2],
            quiet: 0,
            calm: 0,
            idle: true,
            telemetry: Telemetry::default(),
            fall: gain(-24.0 * GRID as f64 / sr),
        }
    }

    /// What it should be from the next grid on. The first settings after a start are there at once.
    pub fn set(&mut self, settings: &Settings) {
        self.settings = *settings;
    }

    /// Beats per minute, for a rate in notes.
    pub fn set_tempo(&mut self, bpm: f64) {
        if bpm.is_finite() && bpm > 0.0 {
            self.bpm = bpm;
        }
    }

    /// As new: silent, at the start of its movement, and with the next settings there at once.
    pub fn reset(&mut self) {
        self.silence();
        self.fresh = true;
        self.at = 0;
        self.turns = [0.0; 2];
        self.telemetry = Telemetry::default();
    }

    pub fn telemetry(&self) -> Telemetry {
        self.telemetry
    }

    /// Nothing rings. The movement goes on.
    pub fn is_idle(&self) -> bool {
        self.idle
    }

    /// Takes away every trace of what has been.
    fn silence(&mut self) {
        self.keep.clear();
        self.lines.iter_mut().for_each(Line::clear);
        self.lows.clear();
        self.start_kind();
        (self.quiet, self.calm, self.idle) = (0, 0, true);
    }

    /// Everything that only some kinds use, empty.
    fn start_kind(&mut self) {
        self.tone.clear();
        self.chains.iter_mut().for_each(Chain::clear);
        self.rounds.iter_mut().for_each(Line::clear);
        self.cross.iter_mut().for_each(Split::clear);
        (self.lost, self.tops) = ([0.0; 2], [0.0; 2]);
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
            self.at += n;
            if self.at == GRID {
                self.at = 0;
                if !self.idle && self.quiet as f64 > moves::LONGEST * self.sr && self.calm as f64 > CALM * self.sr {
                    self.silence();
                }
            }
            done += n;
        }
    }

    fn tick(&mut self) {
        let s = self.settings;
        let fresh = std::mem::take(&mut self.fresh);
        let (asked, here) = (Shape::of(&s), s.get(MIX) > 0.0);

        // Another kind begins where the last one has gone.
        let turned = fresh || (self.faded == 0.0 && (asked != self.playing || here));
        if turned && asked != self.playing || fresh {
            self.playing = asked;
            self.start_kind();
        }
        let step = GRID as f64 / (FADE * self.sr);
        self.faded = if fresh {
            f64::from(here)
        } else if asked == self.playing && here {
            (self.faded + step).min(1.0)
        } else {
            (self.faded - step).max(0.0)
        };
        if fresh { self.present.snap(self.faded) } else { self.present.go(self.faded) }

        // While one kind fades out it keeps its own balance.
        if asked == self.playing {
            let Gains { dry, mid, side } = gains(&s);
            for (glide, value) in
                [(&mut self.dry, dry), (&mut self.mid, mid), (&mut self.side, side), (&mut self.back, s.back())]
            {
                if turned { glide.snap(value) } else { glide.tick(value) }
            }
        }
        for (glide, value) in [
            (&mut self.depth, s.get(DEPTH)), (&mut self.middle, s.get(MIDDLE).log2()), (&mut self.width, s.get(WIDTH)),
            (&mut self.output, gain(s.get(OUTPUT))),
        ] {
            if fresh { glide.snap(value) } else { glide.tick(value) }
        }
        self.tone.tick(s.get(TONE), fresh);
        self.keep.tick(s.get(LOW_KEEP), fresh);
        self.cross.iter_mut().for_each(|c| c.tick(CROSS, fresh));
        self.chains.iter_mut().for_each(Chain::settle);
        self.lost.iter_mut().chain(&mut self.tops).filter(|v| !(v.abs() > 1e-30)).for_each(|v| *v = 0.0);
        self.turn(&s, fresh, turned);

        let t = &mut self.telemetry;
        for peak in [&mut t.input, &mut t.output] {
            *peak = if *peak > 1e-6 { (f64::from(*peak) * self.fall) as f32 } else { 0.0 };
        }
        t.turns = self.turns.map(|t| t as f32);
    }

    /// Moves everything on by one grid.
    fn turn(&mut self, s: &Settings, fresh: bool, snap: bool) {
        let time = GRID as f64 / self.sr;
        let hz = s.hz(self.bpm);
        for ((speed, to), seconds) in self.speeds.iter_mut().zip(s.rotor()).zip(moves::ROTOR_GLIDE) {
            // Three times this constant is 95 % of the way.
            *speed = if fresh { to } else { to + (*speed - to) * (-3.0 * time / seconds).exp() };
        }
        let rates = match self.playing.kind {
            ROTOR => self.speeds,
            _ => [hz, moves::quick(hz)],
        };
        let was = self.places_at(self.turns);
        for (turn, rate) in self.turns.iter_mut().zip(rates) {
            *turn = (*turn + rate * time).fract();
        }
        let now = self.places_at(self.turns);
        let p = &mut self.places;
        let curves = p.voices.iter_mut().chain(&mut p.angles).chain(p.heard.iter_mut().flatten());
        for (curve, (was, now)) in curves.zip(was.into_iter().zip(now)) {
            if snap {
                curve.snap(was);
            }
            curve.go(now);
        }
    }

    /// Values for all curves of [`Places`], in their order.
    fn places_at(&self, turns: [f64; 2]) -> [f64; VOICES + 10] {
        let [depth, middle, width] = [&self.depth, &self.middle, &self.width].map(Glide::now);
        let mut to = [0.0; VOICES + 10];
        match self.playing.kind {
            CHORUS => to[..4].copy_from_slice(&moves::chorus(turns[0], depth).map(|d| d * self.sr)),
            ENSEMBLE => to[..6].copy_from_slice(&moves::ensemble(turns[0], turns[1], depth).map(|d| d * self.sr)),
            FLANGER => {
                let after = if self.playing.through { self.zero() as f64 } else { 0.0 };
                let delays = moves::flanger(turns[0], depth, middle, width, self.playing.through);
                to[..2].copy_from_slice(&delays.map(|d| after + d * self.sr));
            }
            PHASER => {
                let angle = |hz: f64| (PI * hz.min(0.45 * self.sr) / self.sr).tan();
                to[VOICES..VOICES + 2].copy_from_slice(&moves::phaser(turns[0], depth, middle, width).map(angle));
            }
            _ => {
                for (to, h) in to[VOICES + 2..].chunks_mut(4).zip(moves::rotor(turns[0], turns[1], depth, width)) {
                    let Heard { way, horn, top, drum } = h;
                    to.copy_from_slice(&[way * self.sr, horn, top, drum]);
                }
            }
        }
        to
    }

    /// Frames by which the dry sound waits when the flanger goes through zero.
    fn zero(&self) -> usize {
        (moves::ZERO * 1e-3 * self.sr).round() as usize
    }

    /// Part of one grid, from `self.at` on.
    fn run(&mut self, left: &mut [f32], right: &mut [f32]) {
        let heard = |x: &[f32]| x.iter().any(|v| *v != 0.0 && v.is_finite());
        if self.idle {
            if !heard(left) && !heard(right) {
                left.fill(0.0);
                right.fill(0.0);
                return;
            }
            self.idle = false;
        }
        let late = if self.playing.through { self.zero() } else { 0 };
        for (i, (l, r)) in (self.at..).zip(left.iter_mut().zip(right)) {
            let x = [*l, *r].map(|v| if v.is_finite() { f64::from(v) } else { 0.0 });
            let mut low = 0.0;
            for side in 0..2 {
                let [under, over] = self.keep.step(side, x[side]);
                low += 0.5 * under;
                self.lines[side].push(over);
            }
            self.lows.push(low);

            let mut wet = self.wet(i);
            let dry = self.dry.at(i);
            for (side, wet) in wet.iter_mut().enumerate() {
                *wet = self.tone.step(side, i, *wet);
            }
            let (low, much, output) = (self.lows.ago(late), self.present.at(i), self.output.at(i));
            let y: [f64; 2] = std::array::from_fn(|side| {
                let y = low + self.lines[side].ago(late) * dry + wet[side];
                (x[side] + (y - x[side]) * much) * output
            });
            let (into, out) = (x[0].abs().max(x[1].abs()), y[0].abs().max(y[1].abs()));
            self.quiet = if into > 0.0 { 0 } else { self.quiet + 1 };
            self.calm = if out > ENDED { 0 } else { self.calm + 1 };
            self.telemetry.input = self.telemetry.input.max(into as f32);
            self.telemetry.output = self.telemetry.output.max(out as f32);
            (*l, *r) = (y[0] as f32, y[1] as f32);
        }
    }

    /// What moves, left and right, at frame `i` of the grid.
    #[inline]
    fn wet(&mut self, i: usize) -> [f64; 2] {
        let mid = self.mid.at(i);
        match self.playing.kind {
            CHORUS => self.voices(i, mid, &moves::CHORUS),
            ENSEMBLE => self.voices(i, mid, &moves::ENSEMBLE),
            PHASER => {
                let back = self.back.at(i);
                std::array::from_fn(|side| {
                    let x = self.lines[side].ago(0);
                    self.chains[side].step(x, self.places.angles[side].at(i), self.playing.stages, back) * mid
                })
            }
            FLANGER => {
                // Rounds come in with the effect, so that they never begin with an edge.
                let back = self.back.at(i) * self.present.at(i);
                std::array::from_fn(|side| {
                    let ago = self.places.voices[side].at(i);
                    // This frame's round is not known yet: one frame less in its line.
                    let y = self.lines[side].read(ago, &self.kernel) + self.rounds[side].read(ago - 1.0, &self.kernel);
                    self.rounds[side].push(self.loss.step(&mut self.lost[side], y) * back);
                    y * mid
                })
            }
            _ => {
                // The drum stands still at the distance round which the horn swings.
                let away = (1e-3 * moves::ROTOR_WAY * self.sr).round() as usize;
                let still = 0.5 * (self.lines[0].ago(away) + self.lines[1].ago(away));
                let drum = self.cross[1].step(0, still)[0];
                std::array::from_fn(|side| {
                    let [way, horn, top, low] = self.places.heard[side].map(|s| s.at(i));
                    let near = 0.5 * (self.lines[0].read(way, &self.kernel) + self.lines[1].read(way, &self.kernel));
                    let high = self.cross[0].step(side, near)[1];
                    let soft = self.shelf.step(&mut self.tops[side], high);
                    (drum * low + (soft + (high - soft) * top) * horn) * mid
                })
            }
        }
    }

    #[inline]
    fn voices(&self, i: usize, mid: f64, voices: &[(f64, f64, usize)]) -> [f64; 2] {
        let mut sums = [0.0; 2];
        for (voice, place) in voices.iter().zip(&self.places.voices) {
            sums[voice.2] += self.lines[voice.2].read(place.at(i), &self.kernel);
        }
        let (both, apart) = ((sums[0] + sums[1]) * mid, (sums[0] - sums[1]) * self.side.at(i));
        [both + apart, both - apart]
    }
}
