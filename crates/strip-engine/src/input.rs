//! The way in: gain, polarity, and the two filters at the edges of the band.

use crate::filter::{Coefs, Curve, Kind, Svf, FLAT};
use crate::glide::{Fade, Glide};
use crate::params::{Settings, HP_FREQ, HP_SLOPE, IN_FLIP, IN_GAIN, IN_ON, LP_FREQ, LP_SLOPE, RESONANCE};
use crate::{gain, Frame};

/// The two halves of a filter of four poles without a peak.
const STEEP: [f64; 2] = [0.541_196_100_146_197, 1.306_562_964_876_377];
/// The quality at full resonance: 20 dB.
const SHARP: f64 = 10.0;

/// The one or two halves of an edge filter: `slope` 0 is off, 1 is 12 dB per octave, 2 is 24 dB.
fn qualities(slope: usize, resonance: f64) -> [f64; 2] {
    let sharp = |q: f64| q * (SHARP / q).powf(resonance);
    if slope == 2 {
        [STEEP[0], sharp(STEEP[1])]
    } else {
        [sharp(FLAT), sharp(STEEP[1])]
    }
}

/// What the high-pass or the low-pass of `s` is made of, for drawing.
pub fn edge_curves(s: &Settings, high_pass: bool) -> impl Iterator<Item = Curve> {
    let (kind, slope, freq) = if high_pass { (Kind::HighPass, HP_SLOPE, HP_FREQ) } else { (Kind::LowPass, LP_SLOPE, LP_FREQ) };
    let (slope, freq) = (s.choice(slope), s.get(freq));
    let q = qualities(slope, s.get(RESONANCE));
    (0..slope).map(move |i| Curve { kind, freq, q: q[i], gain: 0.0 })
}

struct Edge {
    kind: Kind,
    slope: usize,
    freq: usize,
    sample_rate: f64,
    /// The frequency and both qualities as logarithms: they move by equal ratios.
    at: Glide,
    q: [Glide; 2],
    halves: [Svf; 2],
    fades: [Fade; 2],
}

impl Edge {
    fn new(kind: Kind, slope: usize, freq: usize, sample_rate: f64) -> Self {
        Self {
            kind,
            slope,
            freq,
            sample_rate,
            at: Glide::new(0.0, sample_rate),
            q: [Glide::new(0.0, sample_rate); 2],
            halves: [Svf::new(&Curve { kind, freq: 1000.0, q: FLAT, gain: 0.0 }, sample_rate); 2],
            fades: [Fade::new(0, sample_rate); 2],
        }
    }

    fn coefs(&self, i: usize) -> Coefs {
        Coefs::new(&Curve { kind: self.kind, freq: self.at.now().exp(), q: self.q[i].now().exp(), gain: 0.0 }, self.sample_rate)
    }

    fn start(&mut self, s: &Settings) {
        self.at.snap(s.get(self.freq).ln());
        let q = qualities(s.choice(self.slope), s.get(RESONANCE));
        for i in 0..2 {
            self.q[i].snap(q[i].ln());
            self.halves[i].clear();
            self.halves[i].snap(self.coefs(i));
        }
    }

    fn snap(&mut self, s: &Settings) {
        self.start(s);
        (0..2).for_each(|i| self.fades[i].snap(s.choice(self.slope) > i));
    }

    fn tick(&mut self, s: &Settings) {
        let slope = s.choice(self.slope);
        if slope > 0 && !self.fades.iter().any(Fade::awake) {
            self.start(s);
        }
        let begins: [bool; 2] = std::array::from_fn(|i| self.fades[i].tick(slope > i));
        if !self.fades.iter().any(Fade::awake) {
            return;
        }
        self.at.tick(s.get(self.freq).ln());
        let q = qualities(slope.max(1), s.get(RESONANCE));
        for i in 0..2 {
            self.q[i].tick(q[i].ln());
            self.halves[i].flush();
            if begins[i] {
                self.halves[i].clear();
                self.halves[i].snap(self.coefs(i));
            } else if self.at.moves() || self.q[i].moves() {
                self.halves[i].go(self.coefs(i));
            } else {
                self.halves[i].stay();
            }
        }
    }

    fn run(&mut self, x: &mut [Frame], at: usize) {
        for (half, fade) in self.halves.iter_mut().zip(&self.fades) {
            if fade.full() {
                half.run(x, at);
            } else if fade.awake() {
                for (i, x) in x.iter_mut().enumerate() {
                    let y = half.step(&half.at(at + i), *x);
                    let much = fade.at(at + i);
                    (0..2).for_each(|ch| x[ch] += much * (y[ch] - x[ch]));
                }
            }
        }
    }
}

pub struct Input {
    fade: Fade,
    /// Negative when the wave is turned over.
    level: Glide,
    edges: [Edge; 2],
}

fn level(s: &Settings) -> f64 {
    gain(s.get(IN_GAIN)) * if s.on(IN_FLIP) { -1.0 } else { 1.0 }
}

impl Input {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            fade: Fade::new(0, sample_rate),
            level: Glide::new(1.0, sample_rate),
            edges: [
                Edge::new(Kind::HighPass, HP_SLOPE, HP_FREQ, sample_rate),
                Edge::new(Kind::LowPass, LP_SLOPE, LP_FREQ, sample_rate),
            ],
        }
    }

    pub fn snap(&mut self, s: &Settings) {
        self.fade.snap(s.on(IN_ON));
        self.level.snap(level(s));
        self.edges.iter_mut().for_each(|e| e.snap(s));
    }

    pub fn tick(&mut self, s: &Settings) {
        if self.fade.tick(s.on(IN_ON)) {
            self.level.snap(level(s));
            self.edges.iter_mut().for_each(|e| e.snap(s));
        }
        if self.fade.awake() {
            self.level.tick(level(s));
            self.edges.iter_mut().for_each(|e| e.tick(s));
        }
    }

    pub fn run(&mut self, x: &mut [Frame], at: usize) {
        self.fade.blend(x, at, |x| {
            for (i, x) in x.iter_mut().enumerate() {
                let level = self.level.at(at + i);
                x.iter_mut().for_each(|x| *x *= level);
            }
            self.edges.iter_mut().for_each(|e| e.run(x, at));
        });
    }
}
