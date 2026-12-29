//! The equaliser: a shelf at each end and two bells between them, then the bell that moves by itself.

use crate::dynbell::Tamer;
use crate::filter::{quality, Coefs, Curve, Kind, Svf, FLAT};
use crate::glide::{Fade, Glide};
use crate::params::{Settings, EQ_ON, HIGH_FREQ, LOW_FREQ, MID1_FREQ, MID2_FREQ};
use crate::Frame;

/// The kinds of the bands, and where their three parameters begin: frequency, gain, width.
pub const BANDS: [(Kind, usize); 4] =
    [(Kind::LowShelf, LOW_FREQ), (Kind::Bell, MID1_FREQ), (Kind::Bell, MID2_FREQ), (Kind::HighShelf, HIGH_FREQ)];

/// The curve of one band, for drawing.
pub fn band_curve(s: &Settings, band: usize) -> Curve {
    let (kind, first) = BANDS[band];
    Curve { kind, freq: s.get(first), q: quality(s.get(first + 2)), gain: s.get(first + 1) }
}

struct Band {
    /// Frequency and quality as logarithms, and the gain in dB.
    freq: Glide,
    q: Glide,
    gain: Glide,
    svf: Svf,
    flat: bool,
}

impl Band {
    fn new(sample_rate: f64) -> Self {
        let still = Glide::new(0.0, sample_rate);
        let svf = Svf::new(&Curve { kind: Kind::Bell, freq: 1000.0, q: FLAT, gain: 0.0 }, sample_rate);
        Self { freq: still, q: still, gain: still, svf, flat: true }
    }

    fn coefs(&self, kind: Kind, sample_rate: f64) -> Coefs {
        Coefs::new(&Curve { kind, freq: self.freq.now().exp(), q: self.q.now().exp(), gain: self.gain.now() }, sample_rate)
    }

    fn snap(&mut self, to: &Curve, sample_rate: f64) {
        self.freq.snap(to.freq.ln());
        self.q.snap(to.q.ln());
        self.gain.snap(to.gain);
        self.svf.clear();
        self.svf.snap(self.coefs(to.kind, sample_rate));
        self.flat = to.gain == 0.0;
    }

    fn tick(&mut self, to: &Curve, sample_rate: f64) {
        if self.flat && to.gain != 0.0 {
            // It grows out of nothing at the place where it will be.
            self.snap(&Curve { gain: 0.0, ..*to }, sample_rate);
        }
        self.freq.tick(to.freq.ln());
        self.q.tick(to.q.ln());
        self.gain.tick(to.gain);
        self.flat = to.gain == 0.0 && self.gain.now() == 0.0 && !self.gain.moves();
        if self.freq.moves() || self.q.moves() || self.gain.moves() {
            self.svf.go(self.coefs(to.kind, sample_rate));
        } else {
            self.svf.stay();
        }
        self.svf.flush();
    }
}

pub struct Eq {
    sample_rate: f64,
    fade: Fade,
    bands: [Band; 4],
    /// Has a switch of its own, but goes where the equaliser goes.
    tamer: Tamer,
}

impl Eq {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            fade: Fade::new(0, sample_rate),
            bands: std::array::from_fn(|_| Band::new(sample_rate)),
            tamer: Tamer::new(sample_rate),
        }
    }

    fn start(&mut self, s: &Settings) {
        for (i, band) in self.bands.iter_mut().enumerate() {
            band.snap(&band_curve(s, i), self.sample_rate);
        }
    }

    pub fn snap(&mut self, s: &Settings) {
        self.start(s);
        self.fade.snap(s.on(EQ_ON));
        self.tamer.snap(s);
    }

    /// `here`: it may be heard; otherwise it goes, as if switched off.
    pub fn tick(&mut self, s: &Settings, here: bool) {
        if self.fade.tick(s.on(EQ_ON) && here) {
            self.start(s);
        }
        if self.fade.awake() {
            for (i, band) in self.bands.iter_mut().enumerate() {
                band.tick(&band_curve(s, i), self.sample_rate);
            }
        }
        self.tamer.tick(s, here);
    }

    pub fn gone(&self) -> bool {
        self.fade.gone() && self.tamer.gone()
    }

    /// What the tamer does now, dB.
    pub fn tamed(&self) -> f64 {
        self.tamer.now()
    }

    pub fn run(&mut self, x: &mut [Frame], at: usize) {
        self.fade.blend(x, at, |x| {
            self.bands.iter_mut().filter(|b| !b.flat).for_each(|b| b.svf.run(x, at));
        });
        self.tamer.run(x, at);
    }
}
