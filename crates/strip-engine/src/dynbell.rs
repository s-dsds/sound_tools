//! The tamer: a bell that stands still until its own band gets loud, and then goes down (or up) by as much
//! as that band is over its threshold.

use crate::filter::{quality, Coefs, Curve, Kind, Svf};
use crate::glide::{Fade, Glide};
use crate::params::{Settings, TAMER_ATTACK, TAMER_FREQ, TAMER_ON, TAMER_RANGE, TAMER_RELEASE, TAMER_THRESHOLD, TAMER_WIDTH};
use crate::{flush, gain, Frame};
use dsp_kit::smooth::coef;

/// Seconds over which the band's power is averaged.
const AVERAGE: f64 = 0.005;
/// How much of what is over the threshold it moves by.
const SLOPE: f64 = 0.75;
/// A part of its way too small to matter.
const NOTHING: f64 = 1e-6;

/// The bell as far as it goes at most, for drawing.
pub fn bell(s: &Settings) -> Curve {
    Curve { kind: Kind::Bell, freq: s.get(TAMER_FREQ), q: quality(s.get(TAMER_WIDTH)), gain: s.get(TAMER_RANGE) }
}

pub struct Tamer {
    sample_rate: f64,
    fade: Fade,
    /// Frequency and quality as logarithms, dB otherwise.
    freq: Glide,
    q: Glide,
    threshold: Glide,
    range: Glide,
    ear: Svf,
    bell: Svf,
    average: f64,
    attack: f64,
    release: f64,
    power: Frame,
    /// How much of its range the bell has gone, 0 to 1.
    much: f64,
}

impl Tamer {
    pub fn new(sample_rate: f64) -> Self {
        let still = Glide::new(0.0, sample_rate);
        let svf = Svf::new(&Curve { kind: Kind::Bell, freq: 1000.0, q: 1.0, gain: 0.0 }, sample_rate);
        Self {
            sample_rate,
            fade: Fade::new(0, sample_rate),
            freq: still,
            q: still,
            threshold: still,
            range: still,
            ear: svf,
            bell: svf,
            average: coef(AVERAGE, sample_rate),
            attack: 1.0,
            release: 1.0,
            power: [0.0; 2],
            much: 0.0,
        }
    }

    /// What the bell does now, dB.
    pub fn now(&self) -> f64 {
        if self.fade.awake() {
            self.much * self.range.now()
        } else {
            0.0
        }
    }

    pub fn gone(&self) -> bool {
        self.fade.gone()
    }

    pub fn snap(&mut self, s: &Settings) {
        self.start(s);
        self.fade.snap(s.on(TAMER_ON));
    }

    fn start(&mut self, s: &Settings) {
        let to = bell(s);
        self.freq.snap(to.freq.ln());
        self.q.snap(to.q.ln());
        self.threshold.snap(s.get(TAMER_THRESHOLD));
        self.range.snap(to.gain);
        (self.power, self.much) = ([0.0; 2], 0.0);
        self.ear.clear();
        self.bell.clear();
        let (ear, bell) = self.coefs();
        self.ear.snap(ear);
        self.bell.snap(bell);
    }

    fn coefs(&self) -> (Coefs, Coefs) {
        let (freq, q) = (self.freq.now().exp(), self.q.now().exp());
        let bell = Curve { kind: Kind::Bell, freq, q, gain: self.much * self.range.now() };
        (Coefs::band(freq, q, self.sample_rate), Coefs::new(&bell, self.sample_rate))
    }

    /// `here`: it may be heard; otherwise it goes, as if switched off.
    pub fn tick(&mut self, s: &Settings, here: bool) {
        if self.fade.tick(s.on(TAMER_ON) && here) {
            self.start(s);
        }
        if !self.fade.awake() {
            return;
        }
        let to = bell(s);
        self.freq.tick(to.freq.ln());
        self.q.tick(to.q.ln());
        self.threshold.tick(s.get(TAMER_THRESHOLD));
        self.range.tick(to.gain);
        self.attack = coef(0.001 * s.get(TAMER_ATTACK), self.sample_rate);
        self.release = coef(0.001 * s.get(TAMER_RELEASE), self.sample_rate);
        self.power.iter_mut().for_each(flush);
        if !(self.much >= NOTHING) {
            self.much = 0.0;
        }
        let (ear, bell) = self.coefs();
        self.ear.go(ear);
        self.bell.go(bell);
        self.ear.flush();
        self.bell.flush();
    }

    pub fn run(&mut self, x: &mut [Frame], at: usize) {
        let Self { fade, ear, bell, power, much, average, attack, release, threshold, range, .. } = self;
        fade.blend(x, at, |x| {
            let floor = threshold.now();
            let (quiet, whole) = (gain(2.0 * floor), range.now().abs().max(NOTHING));
            for (i, x) in x.iter_mut().enumerate() {
                let c = ear.at(at + i);
                let heard = ear.step(&c, *x);
                (0..2).for_each(|ch| power[ch] += (heard[ch] * heard[ch] - power[ch]) * *average);
                // A sine reads as high as its peaks are.
                let level = 2.0 * power[0].max(power[1]);
                let wanted = if level > quiet { (SLOPE * (10.0 * level.log10() - floor) / whole).min(1.0) } else { 0.0 };
                *much += (wanted - *much) * if wanted > *much { *attack } else { *release };
                let c = bell.at(at + i);
                *x = bell.step(&c, *x);
            }
        });
    }
}
