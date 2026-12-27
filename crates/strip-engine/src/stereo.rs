//! Width, balance, and a bass that is the same on both sides.

use crate::filter::{Coefs, Curve, Kind, Svf, FLAT};
use crate::glide::{Fade, Glide};
use crate::params::{Settings, BALANCE, MONO_FREQ, MONO_ON, STEREO_ON, WIDTH};
use crate::{flush, Frame};
use std::f64::consts::PI;

/// The bass that differs between the sides is turned by a quarter of a wave between this frequency and the one
/// below which all is mono, before it joins the middle.
const DEEPEST: f64 = 30.0;

/// Below its frequency the difference between the sides goes to the middle. A quarter of a wave late it adds
/// to what is there by its power: bass on one side only keeps its level, and a bass whose sides cancel each
/// other is not lost. Middle and side both go through the split (two times two poles, which add up to the
/// same level at every frequency), so that above it they still fit each other.
struct Middle {
    sample_rate: f64,
    freq: Glide,
    fade: Fade,
    low: [Svf; 2],
    high: [Svf; 2],
    turn: Turn,
}

/// A first-order all-pass filter.
#[derive(Clone, Copy, Default)]
struct Turn {
    g: f64,
    z: f64,
}

impl Turn {
    #[inline]
    fn step(&mut self, x: f64) -> f64 {
        let v = (x - self.z) * self.g;
        let low = v + self.z;
        self.z = low + v;
        2.0 * low - x
    }
}

impl Middle {
    fn new(sample_rate: f64) -> Self {
        let svf = |kind| Svf::new(&Curve { kind, freq: 120.0, q: FLAT, gain: 0.0 }, sample_rate);
        Self {
            sample_rate,
            freq: Glide::new(0.0, sample_rate),
            fade: Fade::new(0, sample_rate),
            low: [svf(Kind::LowPass); 2],
            high: [svf(Kind::HighPass); 2],
            turn: Turn::default(),
        }
    }

    fn tune(&mut self, set: fn(&mut Svf, Coefs)) {
        let freq = self.freq.now().exp();
        for (kind, halves) in [(Kind::LowPass, &mut self.low), (Kind::HighPass, &mut self.high)] {
            let c = Coefs::new(&Curve { kind, freq, q: FLAT, gain: 0.0 }, self.sample_rate);
            halves.iter_mut().for_each(|h| set(h, c));
        }
        let g = (PI * (DEEPEST * freq).sqrt() / self.sample_rate).tan();
        self.turn.g = g / (1.0 + g);
    }

    fn start(&mut self, s: &Settings) {
        self.freq.snap(s.get(MONO_FREQ).ln());
        self.low.iter_mut().chain(&mut self.high).for_each(Svf::clear);
        self.turn.z = 0.0;
        self.tune(Svf::snap);
    }

    fn snap(&mut self, s: &Settings) {
        self.start(s);
        self.fade.snap(s.on(MONO_ON));
    }

    fn tick(&mut self, s: &Settings) {
        if self.fade.tick(s.on(MONO_ON)) {
            self.start(s);
        }
        if self.fade.awake() {
            self.freq.tick(s.get(MONO_FREQ).ln());
            if self.freq.moves() {
                self.tune(Svf::go);
            } else {
                self.low.iter_mut().chain(&mut self.high).for_each(Svf::stay);
            }
            self.low.iter_mut().chain(&mut self.high).for_each(Svf::flush);
            flush(&mut self.turn.z);
        }
    }

    /// Takes the middle and the side of frame `i` of the grid, and gives them back.
    #[inline]
    fn step(&mut self, ms: Frame, i: usize) -> Frame {
        let through = |halves: &mut [Svf; 2]| {
            halves.iter_mut().fold(ms, |x, h| {
                let c = h.at(i);
                h.step(&c, x)
            })
        };
        let (low, high) = (through(&mut self.low), through(&mut self.high));
        let much = self.fade.at(i);
        let to = [low[0] + high[0] + self.turn.step(low[1]), high[1]];
        std::array::from_fn(|k| ms[k] + much * (to[k] - ms[k]))
    }
}

pub struct Stereo {
    fade: Fade,
    width: Glide,
    balance: Glide,
    middle: Middle,
}

impl Stereo {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            fade: Fade::new(0, sample_rate),
            width: Glide::new(1.0, sample_rate),
            balance: Glide::new(0.0, sample_rate),
            middle: Middle::new(sample_rate),
        }
    }

    fn start(&mut self, s: &Settings) {
        self.width.snap(s.get(WIDTH));
        self.balance.snap(s.get(BALANCE));
        self.middle.snap(s);
    }

    pub fn snap(&mut self, s: &Settings) {
        self.start(s);
        self.fade.snap(s.on(STEREO_ON));
    }

    pub fn tick(&mut self, s: &Settings) {
        if self.fade.tick(s.on(STEREO_ON)) {
            self.start(s);
        }
        if self.fade.awake() {
            self.width.tick(s.get(WIDTH));
            self.balance.tick(s.get(BALANCE));
            self.middle.tick(s);
        }
    }

    pub fn run(&mut self, x: &mut [Frame], at: usize) {
        self.fade.blend(x, at, |x| {
            let still = |g: &Glide, v: f64| g.now() == v && !g.moves();
            if !still(&self.width, 1.0) || self.middle.fade.awake() {
                for (i, x) in x.iter_mut().enumerate() {
                    let mut ms = [0.5 * (x[0] + x[1]), 0.5 * (x[0] - x[1]) * self.width.at(at + i)];
                    if self.middle.fade.awake() {
                        ms = self.middle.step(ms, at + i);
                    }
                    *x = [ms[0] + ms[1], ms[0] - ms[1]];
                }
            }
            if !still(&self.balance, 0.0) {
                for (i, x) in x.iter_mut().enumerate() {
                    let b = self.balance.at(at + i);
                    x[0] *= 1.0 - b.max(0.0);
                    x[1] *= 1.0 + b.min(0.0);
                }
            }
        });
    }
}
