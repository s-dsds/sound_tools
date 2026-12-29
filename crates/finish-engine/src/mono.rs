//! A bass that is the same on both sides: under its frequency the difference between the sides goes, by 12
//! dB per octave. What both sides have in common is not touched.

use crate::glide::{Fade, Glide};
use crate::params::{Settings, MONO_BELOW, MONO_ON};
use crate::Frame;
use strip_engine::filter::{Coefs, Curve, Kind, Svf, FLAT};

pub struct Mono {
    sample_rate: f64,
    fade: Fade,
    freq: Glide,
    /// Only its first channel is used.
    side: Svf,
}

fn curve(freq: f64) -> Curve {
    Curve { kind: Kind::HighPass, freq, q: FLAT, gain: 0.0 }
}

impl Mono {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            fade: Fade::new(0, sample_rate),
            freq: Glide::new(0.0, sample_rate),
            side: Svf::new(&curve(110.0), sample_rate),
        }
    }

    fn start(&mut self, s: &Settings) {
        self.freq.snap(s.get(MONO_BELOW).ln());
        self.side.clear();
        self.side.snap(Coefs::new(&curve(self.freq.now().exp()), self.sample_rate));
    }

    pub fn snap(&mut self, s: &Settings) {
        self.start(s);
        self.fade.snap(s.on(MONO_ON));
    }

    pub fn tick(&mut self, s: &Settings) {
        if self.fade.tick(s.on(MONO_ON)) {
            self.start(s);
        }
        if self.fade.awake() {
            self.freq.tick(s.get(MONO_BELOW).ln());
            if self.freq.moves() {
                self.side.go(Coefs::new(&curve(self.freq.now().exp()), self.sample_rate));
            } else {
                self.side.stay();
            }
            self.side.flush();
        }
    }

    pub fn run(&mut self, x: &mut [Frame], at: usize) {
        if !self.fade.awake() {
            return;
        }
        for (i, x) in x.iter_mut().enumerate() {
            let side = 0.5 * (x[0] - x[1]);
            let c = self.side.at(at + i);
            let gone = self.fade.at(at + i) * (side - self.side.step(&c, [side, 0.0])[0]);
            if gone != 0.0 {
                *x = [x[0] - gone, x[1] + gone];
            }
        }
    }
}
