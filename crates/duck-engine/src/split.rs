//! Two bands that are the input again when they are added up, to the last bit.
//!
//! The low band goes through a low-pass of four poles, which makes it late. The high band is the input, as late
//! as that, with the low band taken away: whatever the filter does, the sum is right. Being late by the same
//! time, the two cancel at low frequencies as far as the third order: the high band falls by 18 dB per octave,
//! the low band by 24. The time comes out of the look-ahead, which is there anyway.

use crate::glide::Glide;
use crate::{Frame, GRID};
use strip_engine::filter::{Coefs, Curve, Kind, Svf, FLAT};

/// Seconds of each of the two poles that a new frequency goes through.
const LAG: f64 = 0.012;

/// Frames by which the four poles delay what is far below them.
fn lateness(freq: f64, sample_rate: f64) -> f64 {
    std::f64::consts::SQRT_2 / (std::f64::consts::PI * freq / sample_rate).tan()
}

pub(crate) struct Split {
    sample_rate: f64,
    /// Logarithm of the frequency.
    freq: Glide,
    poles: [Svf; 2],
    /// Past of the low band.
    ring: Box<[Frame]>,
    mask: usize,
    at: usize,
    latency: f64,
    /// Frames the low band waits on top of its own lateness, at the start and at the end of the grid.
    wait: [f64; 2],
}

fn coefs(freq: f64, sample_rate: f64) -> Coefs {
    Coefs::new(&Curve { kind: Kind::LowPass, freq, q: FLAT, gain: 0.0 }, sample_rate)
}

impl Split {
    /// Late by `latency` frames in all.
    pub fn new(latency: usize, sample_rate: f64) -> Self {
        let curve = Curve { kind: Kind::LowPass, freq: 150.0, q: FLAT, gain: 0.0 };
        let size = (latency + 8).next_power_of_two();
        Self {
            sample_rate,
            freq: Glide::new(150f64.ln(), LAG, sample_rate),
            poles: [Svf::new(&curve, sample_rate); 2],
            ring: vec![[0.0; 2]; size].into_boxed_slice(),
            mask: size - 1,
            at: 0,
            latency: latency as f64,
            wait: [0.0; 2],
        }
    }

    fn waiting(&self) -> f64 {
        // Never less than one: the curve through four points needs one after the place it reads.
        (self.latency - lateness(self.freq.now().exp(), self.sample_rate)).max(1.0)
    }

    pub fn snap(&mut self, freq: f64) {
        self.freq.snap(freq.ln());
        let c = coefs(freq, self.sample_rate);
        self.poles.iter_mut().for_each(|p| {
            p.clear();
            p.snap(c);
        });
        self.ring.fill([0.0; 2]);
        self.wait = [self.waiting(); 2];
    }

    pub fn tick(&mut self, freq: f64) {
        self.freq.tick(freq.ln());
        self.wait[0] = self.wait[1];
        self.poles.iter_mut().for_each(Svf::flush);
        if self.freq.moves() {
            let c = coefs(self.freq.now().exp(), self.sample_rate);
            self.poles.iter_mut().for_each(|p| p.go(c));
            self.wait[1] = self.waiting();
        } else {
            self.poles.iter_mut().for_each(Svf::stay);
        }
    }

    /// The low band of `x`, which is frame `i` of the grid, late.
    #[inline]
    pub fn low(&mut self, x: Frame, i: usize) -> Frame {
        let mut y = x;
        for p in &mut self.poles {
            let c = p.at(i);
            y = p.step(&c, y);
        }
        self.at = (self.at + 1) & self.mask;
        self.ring[self.at] = y;
        let [from, to] = self.wait;
        let wait = if from == to { to } else { from + (to - from) * (i + 1) as f64 / GRID as f64 };
        let whole = wait as usize;
        let t = wait - whole as f64;
        let [a, b, c, d] = [whole - 1, whole, whole + 1, whole + 2].map(|k| self.ring[self.at.wrapping_sub(k) & self.mask]);
        // The cubic through the four. The band lies far below the sample rate: this is as good as exact.
        let w = [
            -t * (t - 1.0) * (t - 2.0) / 6.0,
            (t + 1.0) * (t - 1.0) * (t - 2.0) / 2.0,
            -(t + 1.0) * t * (t - 2.0) / 2.0,
            (t + 1.0) * t * (t - 1.0) / 6.0,
        ];
        std::array::from_fn(|ch| w[0] * a[ch] + w[1] * b[ch] + w[2] * c[ch] + w[3] * d[ch])
    }
}
