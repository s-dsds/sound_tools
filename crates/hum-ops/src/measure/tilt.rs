//! How a sound leans: more and more highs, or fewer and fewer, and the band that stands out from that line.

use super::{level, Spectrum};

/// Third octaves from 100 Hz to 10 kHz.
const THIRDS: i32 = 21;
const FIRST: f64 = 100.0;
/// Bands this far below the loudest hold nothing of the music; without a floor one of them would bend the line.
const FLOOR: f64 = 60.0;
/// Where finished records lie, in dB per octave. From memory, not measured.
pub const USUAL: f64 = -1.5;
/// From the middle of the bass to that of the highs.
const OCTAVES_UP: f64 = 5.0;

/// The straight line through the levels of the third octaves: pink noise has 0, brown noise -3 dB per octave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tilt {
    pub slope: f64,
    /// The band that is highest over the line: its middle in Hz, and by how many dB.
    pub peak: (f64, f64),
}

impl Tilt {
    /// None for silence.
    pub fn of(spectrum: &Spectrum) -> Option<Self> {
        let hz = |band: i32| FIRST * 2f64.powf(f64::from(band) / 3.0);
        let half = 2f64.powf(1.0 / 6.0);
        let levels: Vec<f64> = (0..THIRDS).map(|band| level(spectrum.density_power(hz(band) / half, hz(band) * half))).collect();
        let top = levels.iter().copied().fold(f64::MIN, f64::max);
        if top < -90.0 {
            return None;
        }
        let points: Vec<(f64, f64)> = levels.iter().zip(0..).map(|(level, band)| (f64::from(band) / 3.0, level.max(top - FLOOR))).collect();
        let count = points.len() as f64;
        let mean = |of: fn(&(f64, f64)) -> f64| points.iter().map(of).sum::<f64>() / count;
        let (x, y) = (mean(|point| point.0), mean(|point| point.1));
        let slope = points.iter().map(|point| (point.0 - x) * (point.1 - y)).sum::<f64>() / points.iter().map(|point| (point.0 - x).powi(2)).sum::<f64>();
        let over = |point: &(f64, f64)| point.1 - (y + slope * (point.0 - x));
        let peak = (0..THIRDS).zip(&points).map(|(band, point)| (hz(band), over(point))).max_by(|a, b| a.1.total_cmp(&b.1))?;
        Some(Self { slope, peak })
    }

    /// `-1.4 dB per octave, 2.5 kHz stands out by 4.0 dB`
    pub fn words(&self) -> String {
        let (hz, by) = self.peak;
        format!("{:+.1} dB per octave, {} stands out by {by:.1} dB", self.slope, band_name(hz))
    }

    /// What is wrong with it, for a whole mix.
    pub fn warning(&self) -> Option<String> {
        let by = (self.slope - USUAL) * OCTAVES_UP;
        if self.slope > -0.9 {
            return Some(format!(
                "bright (tilt {:+.1}): 4 kHz and up is about {by:.0} dB over what is usual against the lows; take high shelves back, or drive that adds highs",
                self.slope
            ));
        }
        (self.slope < -2.0).then(|| format!(
            "dull (tilt {:+.1}): 4 kHz and up is about {:.0} dB under what is usual against the lows; open filters, or bring up hats, strings and air",
            self.slope, -by
        ))
    }
}

/// The third octave as it is usually called: `2.5 kHz`.
fn band_name(hz: f64) -> String {
    const NAMES: [f64; 10] = [100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0, 630.0, 800.0];
    let band = (3.0 * (hz / FIRST).log2()).round() as usize;
    match NAMES[band % 10] * 10f64.powi((band / 10) as i32) {
        name if name >= 1000.0 => format!("{} kHz", (name / 10.0).round() / 100.0),
        name => format!("{name} Hz"),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::pool::stage::{sine, RATE};
    use rustfft::num_complex::Complex;
    use rustfft::FftPlanner;

    /// Noise whose power falls by so many dB per octave over that of white noise: -3 is pink. The two sides are other noises.
    pub fn noise(per_octave: f64, seconds: f64) -> Vec<Vec<f32>> {
        let n = ((seconds * RATE) as usize).next_power_of_two();
        let mut seed = 7u64;
        let mut turn = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            std::f64::consts::TAU * (seed >> 32) as f64 / 4_294_967_296.0
        };
        let mut wave = vec![Complex::default(); n];
        for (k, bin) in wave.iter_mut().enumerate().take(n / 2).skip(1) {
            let hz = k as f64 * RATE / n as f64;
            let height = if hz < 15.0 { 0.0 } else { 10f64.powf(per_octave * (hz / 1000.0).log2() / 20.0) };
            *bin = Complex::from_polar(height, turn());
        }
        FftPlanner::new().plan_fft_inverse(n).process(&mut wave);
        let top = wave.iter().map(|v| v.re.abs().max(v.im.abs())).fold(0.0, f64::max);
        [|v: &Complex<f64>| v.re, |v: &Complex<f64>| v.im].map(|side| wave.iter().map(|v| (0.3 * side(v) / top) as f32).collect()).into()
    }

    fn tilt(channels: &[Vec<f32>]) -> Tilt {
        Tilt::of(&Spectrum::of(channels, RATE)).unwrap()
    }

    #[test]
    fn pink_noise_lies_level_and_brown_noise_falls_by_three() {
        let (pink, brown) = (tilt(&noise(-3.0103, 80.0)), tilt(&noise(-6.0206, 80.0)));
        assert!(pink.slope.abs() < 0.05, "{pink:?}");
        assert!((brown.slope + 3.0103).abs() < 0.1, "{brown:?}");
        assert!(pink.peak.1 < 0.7 && pink.warning().unwrap().starts_with("bright (tilt "), "{pink:?}");
        assert!(brown.warning().unwrap().contains("about 8 dB under what is usual"), "{:?}", brown.warning());
        assert_eq!(tilt(&noise(-4.5, 20.0)).warning(), None);
    }

    #[test]
    fn a_band_that_stands_out_is_named() {
        let mut sound = noise(-4.5, 20.0);
        let power = |x: &[f32]| x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len() as f64;
        let tone = sine(2500.0, 10.0 * (2.0 * power(&sound[0])).log10() - 6.0, 30.0);
        sound.iter_mut().zip(&tone.channels).for_each(|(noise, tone)| noise.iter_mut().zip(tone).for_each(|(n, t)| *n += t));
        let found = tilt(&sound);
        assert!((found.peak.0 - 2540.0).abs() < 30.0 && found.words().contains(", 2.5 kHz stands out by "), "{}", found.words());
        assert_eq!([100.0, 1008.0, 10_159.0].map(band_name), ["100 Hz", "1 kHz", "10 kHz"]);
        assert_eq!(Tilt::of(&Spectrum::of(&[vec![0.0; 9000]], RATE)), None);
    }
}
