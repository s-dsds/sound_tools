//! Echoes that keep time, lose a little of their top and bottom each round, and make room for
//! what is being played.

use crate::line::Line;
use crate::tools::{clamp, guard, out, peak_of, pieces, soft2, unit, warp, Ducker, Geo, Lin, Pair, Tail};
use crate::DelaySettings;

/// How long it takes to move from one echo time to another. The old echoes fade into the new
/// ones; the pitch does not bend.
const FADE_SECONDS: f64 = 0.03;

/// Stereo echo.
pub struct Delay {
    sr: f64,
    target: DelaySettings,
    now: Option<Sound>,
    line: Line,
    /// Delay in samples, the one before it, and how far the fade between them has come.
    time: f64,
    old_time: f64,
    fade: f64,
    /// Low-pass and high-pass in the loop.
    low: Pair,
    high: Pair,
    duck: Ducker,
    tail: Tail,
}

#[derive(Clone, Copy)]
struct Sound {
    feedback: f64,
    pingpong: f64,
    /// One-pole tunings of the low- and high-pass.
    low: f64,
    high: f64,
    duck: f64,
    mix: f64,
}

impl Delay {
    /// Longest echo, in seconds.
    pub const MAX_SECONDS: f64 = 16.0;

    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        Self {
            sr,
            target: DelaySettings::default(),
            now: None,
            line: Line::new((Self::MAX_SECONDS * sr) as usize + 4),
            time: 0.0,
            old_time: 0.0,
            fade: 1.0,
            low: Pair::ZERO,
            high: Pair::ZERO,
            duck: Ducker::new(sr),
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &DelaySettings) {
        self.target = *settings;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    /// The delay in samples that is asked for.
    fn wanted(&self) -> f64 {
        let mut seconds = f64::from(self.target.time);
        if !(seconds > 0.001) {
            seconds = 0.001;
        }
        // Halving infinity would take a while.
        seconds = seconds.min(1e6);
        while seconds > Self::MAX_SECONDS {
            seconds *= 0.5;
        }
        seconds * self.sr
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let s = &self.target;
        let tone = clamp(s.tone, -1.0, 1.0);
        let to = Sound {
            feedback: 0.98 * unit(s.feedback),
            pingpong: unit(s.pingpong),
            low: warp(9000.0 * if tone < 0.0 { 0.06f64.powf(-tone) } else { 1.0 + tone }, self.sr),
            high: warp(70.0 * if tone > 0.0 { 20f64.powf(tone) } else { 1.0 }, self.sr),
            duck: unit(s.duck),
            mix: unit(s.mix),
        };
        let wanted = self.wanted();
        let from = match self.now.replace(to) {
            Some(from) => from,
            None => {
                (self.time, self.fade) = (wanted, 1.0);
                to
            }
        };
        let lin = |f: fn(&Sound) -> f64| Lin::new(f(&from), f(&to), n);
        let (mut feedback, mut pingpong) = (lin(|s| s.feedback), lin(|s| s.pingpong));
        let (mut duck, mut mix) = (lin(|s| s.duck), lin(|s| s.mix));
        let (mut low, mut high) = (Geo::new(from.low, to.low, n), Geo::new(from.high, to.high, n));
        let fade_step = 1.0 / (FADE_SECONDS * self.sr);
        let mut peak = peak_of(l, r);
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            if self.fade >= 1.0 && wanted != self.time {
                (self.old_time, self.time, self.fade) = (self.time, wanted, 0.0);
            }
            let x = Pair::new(guard(*l), guard(*r));
            let mut echo = self.line.read(self.time);
            if self.fade < 1.0 {
                self.fade += fade_step;
                let f = self.fade.min(1.0);
                let old = self.line.read(self.old_time);
                echo = old + (echo - old) * (f * f * (3.0 - 2.0 * f));
            }
            // What went in comes out as it went in; every further round is filtered once more.
            let g = low.next();
            let v = (echo - self.low) * (g / (1.0 + g));
            let round = self.low + v;
            self.low = round + v;
            let g = high.next();
            let v = (round - self.high) * (g / (1.0 + g));
            let under = self.high + v;
            self.high = under + v;
            let round = (round - under) * feedback.next();

            // Ping-pong: everything goes in on the left, and each round changes sides.
            let p = pingpong.next();
            let mono = 0.5 * (x.0[0] + x.0[1]);
            let into = Pair([x.0[0] + (mono * 1.2 - x.0[0]) * p, x.0[1] * (1.0 - p)]);
            let round = round + (round.swapped() - round) * p;
            let write = soft2(into + round, 2.5, 0.4);
            peak = peak.max(write.0[0].abs()).max(write.0[1].abs());
            self.line.push(write);

            let y = x + echo * (mix.next() * self.duck.tick(x, duck.next()));
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
        self.low.flush();
        self.high.flush();
        self.duck.flush();
        self.tail.feed(peak, n);
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.line.clear();
        self.low = Pair::ZERO;
        self.high = Pair::ZERO;
        self.duck.reset();
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        // Nothing written for longer than the line is being read.
        self.tail.over((self.time.max(self.old_time) + 0.05 * self.sr) as usize)
    }
}
