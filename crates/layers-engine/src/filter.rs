//! The filter of a voice.

use crate::instrument::fit;
use dsp_kit::filter::{Svf, SvfCoefs};
use serde::{Deserialize, Serialize};

pub const MIN_CUTOFF: f32 = 20.0;
pub const MAX_CUTOFF: f32 = 20_000.0;
/// Most drive, in decibels.
pub const MAX_DRIVE: f32 = 36.0;
/// Octaves the cutoff can be moved by an envelope or the velocity.
pub const MAX_OCTAVES: f32 = 8.0;

/// What a filter lets through, and how steeply.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterKind {
    #[default]
    Off,
    /// 12 decibels per octave.
    Low12,
    Low24,
    High12,
    High24,
    Band12,
    Band24,
}

impl FilterKind {
    /// In the order of the parameter's choices.
    pub const ALL: [Self; 7] = [Self::Off, Self::Low12, Self::Low24, Self::High12, Self::High24, Self::Band12, Self::Band24];

    pub fn is_steep(self) -> bool {
        matches!(self, Self::Low24 | Self::High24 | Self::Band24)
    }
}

/// A filter's settings.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub kind: FilterKind,
    /// Hertz, 20 to 20000.
    pub cutoff: f32,
    /// 0 to 1, where it is about to whistle.
    pub resonance: f32,
    /// Decibels of soft saturation before it, 0 to 36.
    pub drive: f32,
    /// Octaves the short envelope (Mod Attack, Mod Decay) moves the cutoff, -8 to 8.
    pub envelope: f32,
    /// Octaves the cutoff is lower at the softest velocity (higher if negative), -8 to 8.
    pub velocity: f32,
    /// How much the cutoff follows the key: 1 is an octave for an octave, around C-5.
    pub key: f32,
}

impl Default for Filter {
    fn default() -> Self {
        Self { kind: FilterKind::Off, cutoff: 2000.0, resonance: 0.2, drive: 0.0, envelope: 0.0, velocity: 0.0, key: 0.0 }
    }
}

impl Filter {
    pub fn sanitize(&mut self) {
        let d = Self::default();
        fit(&mut self.cutoff, MIN_CUTOFF, MAX_CUTOFF, d.cutoff);
        fit(&mut self.resonance, 0.0, 1.0, d.resonance);
        fit(&mut self.drive, 0.0, MAX_DRIVE, d.drive);
        fit(&mut self.envelope, -MAX_OCTAVES, MAX_OCTAVES, d.envelope);
        fit(&mut self.velocity, -MAX_OCTAVES, MAX_OCTAVES, d.velocity);
        fit(&mut self.key, -2.0, 2.0, d.key);
    }

    /// Drive counts only while the filter is on.
    pub fn driven(&self) -> f32 {
        if self.kind == FilterKind::Off {
            0.0
        } else {
            self.drive
        }
    }
}

/// How sharp the two halves of a filter are at a resonance. A steep one shares it out: the first half
/// stays broad, the second carries the peak.
fn sharpness(kind: FilterKind, resonance: f32) -> [f64; 2] {
    let r = f64::from(resonance.clamp(0.0, 1.0));
    // From no peak at all to 30 dB of it, in even steps for the ear.
    let peak = std::f64::consts::FRAC_1_SQRT_2 * 32f64.powf(r);
    if kind.is_steep() {
        [0.541_196_1 * (1.0 + 0.6 * r), 1.306_563 * 18f64.powf(r)]
    } else {
        [peak, peak]
    }
}

/// How loud the magnitude of `filter` is at `hz` when its cutoff is at `cutoff`, as a gain. For
/// drawing.
pub fn response(kind: FilterKind, resonance: f32, cutoff: f64, hz: f64) -> f64 {
    let x = hz / cutoff.max(1.0);
    let one = |q: f64| {
        let below = ((1.0 - x * x).powi(2) + (x / q).powi(2)).sqrt();
        match kind {
            FilterKind::Off => 1.0,
            FilterKind::Low12 | FilterKind::Low24 => 1.0 / below,
            FilterKind::High12 | FilterKind::High24 => x * x / below,
            FilterKind::Band12 | FilterKind::Band24 => (x / q) / below,
        }
    };
    let [a, b] = sharpness(kind, resonance);
    if kind.is_steep() {
        one(a) * one(b)
    } else {
        one(a)
    }
}

/// One voice's filter, two channels.
#[derive(Clone, Copy, Debug)]
pub struct VoiceFilter {
    kind: FilterKind,
    coefs: [SvfCoefs; 2],
    states: [[Svf; 2]; 2],
}

impl Default for VoiceFilter {
    fn default() -> Self {
        Self { kind: FilterKind::Off, coefs: [SvfCoefs::new(1000.0, 0.7, 48_000.0); 2], states: Default::default() }
    }
}

impl VoiceFilter {
    pub fn reset(&mut self) {
        self.states = Default::default();
        self.kind = FilterKind::Off;
    }

    pub fn is_on(&self) -> bool {
        self.kind != FilterKind::Off
    }

    /// Sets it for the frames that follow.
    pub fn set(&mut self, kind: FilterKind, cutoff: f64, resonance: f32, sample_rate: f64) {
        self.kind = kind;
        if kind == FilterKind::Off {
            return;
        }
        let cutoff = cutoff.clamp(f64::from(MIN_CUTOFF) * 0.5, 0.45 * sample_rate);
        let q = sharpness(kind, resonance);
        self.coefs = [SvfCoefs::new(cutoff, q[0], sample_rate), SvfCoefs::new(cutoff, q[1], sample_rate)];
        for state in self.states.iter_mut().flatten() {
            state.flush();
        }
    }

    /// Filters a stretch of one channel in place.
    pub fn run(&mut self, channel: usize, samples: &mut [f32]) {
        let kind = self.kind;
        let halves = if kind.is_steep() { 2 } else { 1 };
        for (coefs, state) in self.coefs.iter().zip(&mut self.states[channel]).take(halves) {
            match kind {
                FilterKind::Off => {}
                FilterKind::Low12 | FilterKind::Low24 => samples.iter_mut().for_each(|x| *x = state.tick(coefs, *x).low),
                FilterKind::High12 | FilterKind::High24 => samples.iter_mut().for_each(|x| *x = state.tick(coefs, *x).high),
                FilterKind::Band12 | FilterKind::Band24 => samples.iter_mut().for_each(|x| *x = state.tick(coefs, *x).band_unity()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    /// The gain of a sine at `hz` through the filter.
    fn gain(kind: FilterKind, resonance: f32, cutoff: f64, hz: f64) -> f64 {
        let mut filter = VoiceFilter::default();
        filter.set(kind, cutoff, resonance, SR);
        let mut x: Vec<f32> = (0..24_000).map(|i| (std::f64::consts::TAU * hz * i as f64 / SR).sin() as f32).collect();
        filter.run(0, &mut x);
        let energy: f64 = x[12_000..].iter().map(|v| f64::from(*v).powi(2)).sum();
        (energy / 6000.0).sqrt()
    }

    #[test]
    fn each_kind_passes_and_stops_what_it_says_at_its_slope() {
        for (kind, slope) in [(FilterKind::Low12, 12.0), (FilterKind::Low24, 24.0)] {
            assert!((gain(kind, 0.0, 1000.0, 100.0) - 1.0).abs() < 0.02, "{kind:?}");
            let fall = -20.0 * (gain(kind, 0.0, 500.0, 4000.0) / gain(kind, 0.0, 500.0, 2000.0)).log10();
            assert!((fall - slope).abs() < 1.5, "{kind:?}: {fall} dB per octave");
        }
        for (kind, slope) in [(FilterKind::High12, 12.0), (FilterKind::High24, 24.0)] {
            assert!((gain(kind, 0.0, 1000.0, 10_000.0) - 1.0).abs() < 0.02, "{kind:?}");
            let fall = -20.0 * (gain(kind, 0.0, 2000.0, 200.0) / gain(kind, 0.0, 2000.0, 400.0)).log10();
            assert!((fall - slope).abs() < 1.5, "{kind:?}: {fall} dB per octave");
        }
        for kind in [FilterKind::Band12, FilterKind::Band24] {
            assert!((gain(kind, 0.3, 1000.0, 1000.0) - 1.0).abs() < 0.03 && gain(kind, 0.3, 1000.0, 100.0) < 0.2, "{kind:?}");
        }
    }

    #[test]
    fn resonance_raises_the_cutoff_and_the_drawn_curve_is_the_real_one() {
        for kind in [FilterKind::Low12, FilterKind::Low24, FilterKind::High24] {
            let (flat, sharp) = (gain(kind, 0.0, 1000.0, 1000.0), gain(kind, 0.7, 1000.0, 1000.0));
            assert!(flat < 0.75 && sharp > 5.0 * flat, "{kind:?}: {flat} to {sharp}");
        }
        for kind in FilterKind::ALL {
            for hz in [200.0, 900.0, 1500.0] {
                let (drawn, real) = (response(kind, 0.4, 1000.0, hz), if kind == FilterKind::Off { 1.0 } else { gain(kind, 0.4, 1000.0, hz) });
                assert!((drawn / real - 1.0).abs() < 0.05, "{kind:?} at {hz}: {drawn} and {real}");
            }
        }
    }
}
