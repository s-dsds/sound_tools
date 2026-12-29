//! What sits in or before the bell, and where one listens from.
//!
//! A mute is a small resonator that the sound has to pass; what it does to the note is mostly a
//! filter on what comes out. The published measurements agree on the outline (Ancell, "Sound
//! pressure spectra of a muted cornet", JASA 32, 1960; Backus, "Input impedance curves for the
//! brass instruments", JASA 60, 1976; Sluchin and Caussé, "Sourdines des cuivres", 1991):
//!
//! * a **straight** mute holds back the low partials and lets everything above about 1.8 kHz
//!   through: thin and biting;
//! * a **cup** lets a band around 1 kHz through and closes off the top as well: soft, distant;
//! * a **hand** or plunger is a cavity with an opening that moves: nearly shut, one low, narrow
//!   vowel ("oo"); open, a wide and high one ("ah").
//!
//! A trombone's mutes are bigger, and their bands lie lower by about the ratio of the bells.

use crate::instrument::Voice;
use dsp_kit::filter::{Svf, SvfCoefs};

/// A filter as this module mixes it: where, how sharp, and how much of each of its outputs.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stage {
    /// Hz as a power of two, so that smoothing moves in even steps.
    octave: f32,
    q: f32,
    /// 1, 1, 1 lets everything through as it is.
    low: f32,
    band: f32,
    high: f32,
}

/// Two filters one after the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    stages: [Stage; 2],
}

/// What a player has in the bell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mute {
    #[default]
    Open,
    Straight,
    Cup,
    Hand,
}

impl Mute {
    pub fn from_value(v: f32) -> Self {
        [Mute::Open, Mute::Straight, Mute::Cup, Mute::Hand].get(v.max(0.0).round() as usize).copied().unwrap_or_default()
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Shape {
    /// `size`: where this bell's bands lie against a trumpet's. `bright`: -1 covered..1 straight
    /// at the listener. `hand`: 0 shut..1 open.
    pub fn new(mute: Mute, size: f32, bright: f32, hand: f32) -> Self {
        let stage = |hz: f32, q: f32, low: f32, band: f32, high: f32| Stage { octave: (hz * size).log2(), q, low, band, high };
        // Away from the axis of the bell the high partials are missing; on it they beam.
        let shelf = 10f32.powf(bright * if bright < 0.0 { 14.0 } else { 7.0 } / 20.0);
        let tone = Stage { octave: (2400.0 * size).log2(), q: 0.6, low: 1.0, band: mix(1.0, shelf, 0.6), high: shelf };
        let stages = match mute {
            Mute::Open => [tone, stage(6000.0, 0.7, 1.0, 1.0, 1.0)],
            Mute::Straight => [stage(1900.0, 1.1, 0.10, 0.75, 1.0 * shelf), stage(900.0, 0.8, 0.28, 0.9, 1.15)],
            Mute::Cup => [stage(1050.0, 1.0, 0.22, 1.0, 0.24 * shelf.sqrt()), stage(2300.0, 0.7, 1.0, 0.5, 0.12 * shelf)],
            Mute::Hand => {
                let open = hand.clamp(0.0, 1.0);
                let hz = 480.0 * (1750.0f32 / 480.0).powf(open);
                [
                    stage(hz, mix(2.6, 1.1, open), mix(0.35, 0.42, open), mix(1.0, 1.0, open), mix(0.03, 0.5 * shelf, open * open)),
                    stage(hz * 2.6, 0.7, 1.0, mix(0.9, 1.3, open), mix(0.05, 0.8, open)),
                ]
            }
        };
        Self { stages }
    }

    /// Goes `share` of the way to `other`.
    pub fn follow(&mut self, other: &Shape, share: f32) {
        for (a, b) in self.stages.iter_mut().zip(&other.stages) {
            for (x, y) in [
                (&mut a.octave, b.octave), (&mut a.q, b.q), (&mut a.low, b.low), (&mut a.band, b.band), (&mut a.high, b.high),
            ] {
                *x += share * (y - *x);
            }
        }
    }
}

/// The filters at work.
pub struct Bell {
    pub shape: Shape,
    coefs: [SvfCoefs; 2],
    filters: [Svf; 2],
}

impl Bell {
    pub fn new(sample_rate: f64) -> Self {
        let shape = Shape::new(Mute::Open, 1.0, 0.0, 0.0);
        let mut bell = Self { shape, coefs: [SvfCoefs::new(1000.0, 1.0, sample_rate); 2], filters: Default::default() };
        bell.retune(sample_rate);
        bell
    }

    pub fn reset(&mut self) {
        self.filters.iter_mut().for_each(Svf::reset);
    }

    /// Brings the filters to the shape.
    pub fn retune(&mut self, sample_rate: f64) {
        for (c, s) in self.coefs.iter_mut().zip(&self.shape.stages) {
            *c = SvfCoefs::new(f64::from(s.octave.exp2()), f64::from(s.q), sample_rate);
        }
    }

    #[inline]
    pub fn tick(&mut self, mut x: f32) -> f32 {
        for ((filter, c), s) in self.filters.iter_mut().zip(&self.coefs).zip(&self.shape.stages) {
            let y = filter.tick(c, x);
            x = s.low * y.low + s.band * y.band_unity() + s.high * y.high;
        }
        x
    }

    /// How loud a steady tone of `hz` comes through.
    pub fn gain(shape: &Shape, hz: f32) -> f32 {
        shape.stages.iter().map(|s| {
            // Analogue response of the state-variable filter.
            let r = hz / s.octave.exp2();
            let (re, im) = (1.0 - r * r, r / s.q);
            let (nr, ni) = (s.low - s.high * r * r, s.band * im);
            ((nr * nr + ni * ni) / (re * re + im * im)).sqrt()
        }).product()
    }
}

/// What colours the tone behind the model: [`Voice`] at work.
pub struct Throat {
    voice: Voice,
    coefs: [SvfCoefs; 4],
    filters: [Svf; 4],
    /// Share of band and top behind the shelf, where they are and how they move per sample.
    shelf: [f32; 2],
    step: [f32; 2],
    height: [f32; 2],
}

/// Breaths at which the shelf is at its lowest and its highest.
const SOFT: f32 = 0.15;
const LOUD: f32 = 0.85;

impl Throat {
    pub fn new(voice: &Voice, sample_rate: f64) -> Self {
        let [a, b] = voice.formants;
        let coefs = [(voice.shelf_hz, 0.7), (a.0, a.1), (b.0, b.1), (voice.top_hz, std::f64::consts::FRAC_1_SQRT_2)].map(|(hz, q)| SvfCoefs::new(hz, q, sample_rate));
        let gain = |db: f32| 10f32.powf(db / 20.0);
        Self { voice: *voice, coefs, filters: Default::default(), shelf: [1.0; 2], step: [0.0; 2], height: [gain(a.2), gain(b.2)] }
    }

    pub fn reset(&mut self) {
        self.filters.iter_mut().for_each(Svf::reset);
    }

    /// Opens to a breath within the next `ticks` samples.
    pub fn open(&mut self, breath: f32, ticks: usize) {
        let (soft, loud) = self.voice.shelf_db;
        let db = mix(soft, loud, ((breath - SOFT) / (LOUD - SOFT)).clamp(0.0, 1.2));
        let goal = [db * 0.5, db].map(|db| 10f32.powf(db / 20.0));
        self.step = std::array::from_fn(|i| (goal[i] - self.shelf[i]) / ticks as f32);
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        for (now, step) in self.shelf.iter_mut().zip(self.step) {
            *now += step;
        }
        let y = self.filters[0].tick(&self.coefs[0], x);
        let mut x = y.low + self.shelf[0] * y.band_unity() + self.shelf[1] * y.high;
        for i in 0..2 {
            let y = self.filters[i + 1].tick(&self.coefs[i + 1], x);
            x = y.low + self.height[i] * y.band_unity() + y.high;
        }
        self.filters[3].tick(&self.coefs[3], x).low
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db(mute: Mute, size: f32, hand: f32, hz: f32) -> f32 {
        20.0 * Bell::gain(&Shape::new(mute, size, 0.0, hand), hz).log10()
    }

    #[test]
    fn an_open_bell_changes_nothing() {
        for hz in [100.0, 1000.0, 2400.0, 8000.0] {
            assert!(db(Mute::Open, 1.0, 0.0, hz).abs() < 0.01, "{hz}: {}", db(Mute::Open, 1.0, 0.0, hz));
        }
    }

    #[test]
    fn mutes_pass_the_bands_the_measurements_give() {
        // Straight: lows well down, everything high through.
        assert!(db(Mute::Straight, 1.0, 0.0, 300.0) < db(Mute::Straight, 1.0, 0.0, 2500.0) - 18.0);
        assert!(db(Mute::Straight, 1.0, 0.0, 7000.0) > db(Mute::Straight, 1.0, 0.0, 2500.0) - 6.0);
        // Cup: a band about 1 kHz, weaker on both sides.
        let top = db(Mute::Cup, 1.0, 0.0, 1050.0);
        assert!(top > db(Mute::Cup, 1.0, 0.0, 250.0) + 8.0 && top > db(Mute::Cup, 1.0, 0.0, 4000.0) + 15.0);
        // On a trombone the same an octave or so lower.
        assert!((db(Mute::Cup, 0.5, 0.0, 525.0) - top).abs() < 0.01);
    }

    #[test]
    fn the_hand_moves_a_vowel_up_as_it_opens() {
        let peak = |hand: f32| (0..60).map(|i| 200.0 * 2f32.powf(i as f32 / 12.0)).max_by(|a, b| db(Mute::Hand, 1.0, hand, *a).total_cmp(&db(Mute::Hand, 1.0, hand, *b))).unwrap();
        assert!(peak(0.0) < 600.0 && peak(1.0) > 1300.0, "{} {}", peak(0.0), peak(1.0));
        assert!(db(Mute::Hand, 1.0, 0.0, 3000.0) < db(Mute::Hand, 1.0, 1.0, 3000.0) - 20.0, "shut, the top is gone");
    }

    #[test]
    fn the_filters_do_what_the_drawing_says() {
        let rate = 96_000.0;
        for (mute, hand) in [(Mute::Straight, 0.0), (Mute::Cup, 0.0), (Mute::Hand, 0.2), (Mute::Hand, 0.9)] {
            let mut bell = Bell::new(rate);
            bell.shape = Shape::new(mute, 1.0, 0.0, hand);
            bell.retune(rate);
            for hz in [220.0f32, 900.0, 2500.0] {
                bell.reset();
                let out: Vec<f32> = (0..48_000).map(|i| bell.tick((std::f64::consts::TAU * f64::from(hz) * i as f64 / rate).sin() as f32)).collect();
                let peak = out[24_000..].iter().fold(0.0f32, |m, x| m.max(x.abs()));
                assert!((peak / Bell::gain(&bell.shape, hz) - 1.0).abs() < 0.03, "{mute:?} {hz}");
            }
        }
    }
}
