//! Breath one hears beside the tone: not hiss, but a band of noise where the instrument lets it
//! out, as loud as the tone allows.
//!
//! The noise of a wind instrument is made in the jet and coloured by the air column, so it lies in
//! a broad band and fades to the top; and it swells and dies with the tone (Fletcher and Rossing,
//! "The Physics of Musical Instruments", ch. 16). Before the tone there is only what the tongue
//! lets go of, for some thousandths of a second.

use crate::instrument::Instrument;
use dsp_kit::filter::{Svf, SvfCoefs};

/// Sharpness of the band, and where it ends for good.
const BAND_Q: f64 = 0.7;
const TOP_HZ: f64 = 7000.0;
/// How fast the noise follows the tone, in seconds.
const FOLLOW: f64 = 0.005;
/// How long the tongue is heard, in seconds, and how far under the note, in dB.
pub const TONGUE: f32 = 0.012;
const TONGUE_DB: f32 = -33.0;

/// Loudness of the breath for the Air parameter: 1 at 35 %, 12 dB more at 100 %.
pub fn amount(air: f32) -> f32 {
    if air <= 0.0 { 0.0 } else { (air / 0.35).powf(1.316) }
}

/// Level of the noise under the tone, in dB: a soft note is breathier.
fn under(breath: f32) -> f32 {
    -36.0 - 24.0 * (breath - 0.35)
}

/// The noise of one player.
pub struct Air {
    band: (SvfCoefs, Svf),
    top: (SvfCoefs, Svf),
    /// Brings the noise to the level 1.
    even: f32,
    /// Mean square of the tone, and how fast it follows.
    tone: f32,
    follow: f32,
    /// Share of the tone, and the noise of the tongue.
    share: f32,
    tongue: f32,
}

impl Air {
    pub fn new(what: &Instrument, rate: f64) -> Self {
        let mut air = Self {
            band: (SvfCoefs::new(what.breath_hz, BAND_Q, rate), Svf::default()),
            top: (SvfCoefs::new(TOP_HZ, std::f64::consts::FRAC_1_SQRT_2, rate), Svf::default()),
            even: 1.0,
            tone: 0.0,
            follow: (1.0 - (-1.0 / (FOLLOW * rate)).exp()) as f32,
            share: 0.0,
            tongue: 0.0,
        };
        // What an even noise of -1..1 leaves behind the filters, from their answer to one click.
        let power: f32 = (0..(0.01 * rate) as usize).map(|i| air.colour(f32::from(u8::from(i == 0))).powi(2)).sum();
        air.even = (3.0 / power.max(1e-12)).sqrt();
        air.reset();
        air
    }

    pub fn reset(&mut self) {
        self.band.1.reset();
        self.top.1.reset();
        (self.tone, self.share, self.tongue) = (0.0, 0.0, 0.0);
    }

    fn colour(&mut self, noise: f32) -> f32 {
        let band = self.band.1.tick(&self.band.0, noise).band_unity();
        self.top.1.tick(&self.top.0, band).low
    }

    /// Settles how loud it is: `air` as [`amount`] gives it, the breath of the note, how long it has
    /// sounded, the level its tone will have, and how hard it was tongued.
    pub fn set(&mut self, air: f32, breath: f32, age: f32, tone_db: f32, tongue: f32) {
        self.share = air * 10f32.powf(under(breath) / 20.0);
        let left = (1.0 - age / TONGUE).max(0.0);
        self.tongue = air * tongue * left * left * 10f32.powf((tone_db + TONGUE_DB) / 20.0);
    }

    /// The noise that goes with one sample of the tone; `noise` is even in -1..1.
    #[inline]
    pub fn tick(&mut self, tone: f32, noise: f32) -> f32 {
        // The tiny number keeps the end of a note out of the slow range of floats.
        self.tone += self.follow * (tone * tone - self.tone) + 1e-24;
        self.even * (self.tone.max(0.0).sqrt() * self.share + self.tongue) * self.colour(noise)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument;

    #[test]
    fn noise_comes_out_at_the_level_that_was_asked_for() {
        for rate in [88_200.0, 96_000.0, 192_000.0] {
            for who in 0..3 {
                let mut air = Air::new(instrument::of(who), rate);
                air.set(1.0, 0.35, 1.0, -20.0, 1.0);
                let mut seed = 1u32;
                let mut roll = || {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    seed as i32 as f32 / 2_147_483_648.0
                };
                let out: Vec<f32> = (0..rate as usize).map(|i| {
                    let tone = (std::f64::consts::TAU * 220.0 * i as f64 / rate).sin() as f32;
                    air.tick(tone, roll())
                }).collect();
                let power = out[4800..].iter().map(|x| x * x).sum::<f32>() / (out.len() - 4800) as f32;
                let db = 10.0 * (2.0 * power).log10();
                assert!((db + 36.0).abs() < 0.8, "{who} at {rate}: {db}");
            }
        }
    }

    #[test]
    fn the_knob_ends_twelve_decibels_up_and_begins_at_nothing() {
        assert_eq!(amount(0.0), 0.0);
        assert!((amount(0.35) - 1.0).abs() < 1e-6 && (20.0 * amount(1.0).log10() - 12.0).abs() < 0.1);
    }
}
