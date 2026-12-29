//! How far a wave reaches: between its samples too.

use std::f64::consts::PI;

/// Values between two samples that are worked out, as BS.1770 asks for: four times oversampled.
const BETWEEN: usize = 3;
/// Samples on each side that such a value is made from.
const REACH: usize = 12;
const BLOCK: usize = 256;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Peaks {
    /// Factor of full scale, and the frame.
    pub sample: f32,
    pub sample_at: usize,
    /// The highest point of the wave that a converter will make of the samples.
    pub true_peak: f32,
    /// Samples beyond full scale, or cut off flat at it, on all channels.
    pub clipped: usize,
    pub first_clip: Option<usize>,
    /// The mean of each channel.
    pub offset: Vec<f64>,
    /// Mean square of each channel.
    pub power: Vec<f64>,
}

/// From here on three samples in a row on one side count as cut off.
const FULL: f32 = 0.9999;

impl Peaks {
    pub fn of(channels: &[Vec<f32>]) -> Self {
        let mut found = Self::default();
        let tables = tables();
        for channel in channels {
            let (mut sum, mut squares, mut flat) = (0.0f64, 0.0f64, 0usize);
            for (at, &v) in channel.iter().enumerate() {
                let v = if v.is_finite() { v } else { 0.0 };
                if v.abs() > found.sample {
                    (found.sample, found.sample_at) = (v.abs(), at);
                }
                sum += f64::from(v);
                squares += f64::from(v) * f64::from(v);
                let same_side = at > 0 && channel[at - 1].abs() >= FULL && channel[at - 1].signum() == v.signum();
                flat = if v.abs() >= FULL { if same_side { flat + 1 } else { 1 } } else { 0 };
                let clips = match flat {
                    _ if v.abs() > 1.0 => 1,
                    3 => 3,
                    4.. => 1,
                    _ => 0,
                };
                if clips > 0 {
                    found.clipped += clips;
                    let first = at + 1 - clips;
                    found.first_clip = Some(found.first_clip.map_or(first, |known| known.min(first)));
                }
            }
            found.offset.push(sum / channel.len().max(1) as f64);
            found.power.push(squares / channel.len().max(1) as f64);
            found.true_peak = found.true_peak.max(found.sample);
            between(channel, &tables, &mut found.true_peak);
        }
        found
    }

    pub fn true_peak_db(&self) -> f64 {
        20.0 * f64::from(self.true_peak).max(1e-7).log10()
    }
}

/// Weights for the points a quarter, a half and three quarters of the way to the next sample.
fn tables() -> [[f32; 2 * REACH]; BETWEEN] {
    let mut tables = [[0.0; 2 * REACH]; BETWEEN];
    for (k, table) in tables.iter_mut().enumerate() {
        let shift = (k + 1) as f64 / (BETWEEN + 1) as f64;
        let weight = |i: usize| {
            let x = i as f64 - (REACH as f64 - 1.0) - shift;
            let window = (0.5 * PI * x / REACH as f64).cos().powi(2);
            if x == 0.0 { 1.0 } else { (PI * x).sin() / (PI * x) * window }
        };
        let sum: f64 = (0..2 * REACH).map(weight).sum();
        table.iter_mut().enumerate().for_each(|(i, w)| *w = (weight(i) / sum) as f32);
    }
    tables
}

fn between(x: &[f32], tables: &[[f32; 2 * REACH]; BETWEEN], highest: &mut f32) {
    // Silence around the sound.
    let mut padded = vec![0.0; REACH];
    padded.extend(x.iter().map(|v| if v.is_finite() { *v } else { 0.0 }));
    padded.extend([0.0; REACH]);
    let places = padded.len() - (2 * REACH - 1);
    let mut at = 0;
    while at < places {
        let end = (at + BLOCK).min(places);
        // The weights can at most add up to 2.5 times the samples, so a quiet stretch needs no looking at.
        let loudest = padded[at..end + 2 * REACH - 1].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        if loudest * 2.5 > *highest {
            for start in at..end {
                let near = &padded[start..start + 2 * REACH];
                for table in tables {
                    let v: f32 = near.iter().zip(table).map(|(a, b)| a * b).sum();
                    *highest = highest.max(v.abs());
                }
            }
        }
        at = end;
    }
}

/// The highest point of one channel while it goes on, the way [`Peaks`] finds it.
pub(super) struct Reach {
    pub highest: f32,
    tables: [[f32; 2 * REACH]; BETWEEN],
    /// What is still needed, twice in a row, so that the last samples are always in one piece.
    last: [f32; 4 * REACH],
    at: usize,
    /// Samples that a loud one still has a say in.
    loud: usize,
}

impl Default for Reach {
    fn default() -> Self {
        Self { highest: 0.0, tables: tables(), last: [0.0; 4 * REACH], at: 0, loud: 0 }
    }
}

impl Reach {
    pub fn next(&mut self, v: f32) {
        self.highest = self.highest.max(v.abs());
        (self.last[self.at], self.last[self.at + 2 * REACH]) = (v, v);
        self.at = (self.at + 1) % (2 * REACH);
        // As above: among quiet samples there is nothing to look for.
        self.loud = if v.abs() * 2.5 > self.highest { 2 * REACH } else { self.loud.saturating_sub(1) };
        if self.loud > 0 {
            let near = &self.last[self.at..self.at + 2 * REACH];
            for table in &self.tables {
                let v: f32 = near.iter().zip(table).map(|(a, b)| a * b).sum();
                self.highest = self.highest.max(v.abs());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn tone(share: f64, degrees: f64, peak: f64) -> Vec<f32> {
        (0..4800).map(|i| (peak * (TAU * share * i as f64 + degrees.to_radians()).sin()) as f32).collect()
    }

    #[test]
    fn the_true_peak_meets_the_conditions_of_tech_3341() {
        // A quarter, a sixth and an eighth of the sample rate at half of full scale, at angles where no sample is at
        // the top. The document allows +0.2 and -0.4 dB. The start of each tone is a corner, so it is faded in.
        for (share, degrees) in [(0.25, 0.0), (0.25, 45.0), (1.0 / 6.0, 60.0), (0.125, 67.5)] {
            let mut wave = tone(share, degrees, 0.5);
            let long = wave.len();
            for i in 0..480 {
                wave[i] *= i as f32 / 480.0;
                wave[long - 1 - i] *= i as f32 / 480.0;
            }
            let peaks = Peaks::of(&[wave]);
            let db = peaks.true_peak_db();
            assert!((-6.42..=-5.82).contains(&db), "{share} at {degrees}: {db}");
        }
        let between = Peaks::of(&[tone(0.25, 45.0, 0.5)]);
        assert!(between.sample < 0.36, "the samples alone say -9 dB");
    }

    #[test]
    fn samples_over_full_scale_and_flat_tops_are_clipped() {
        let peaks = Peaks::of(&[vec![0.0, 0.5, 1.0, 1.0, 1.0, 1.0, 0.5, 1.0, 0.0, -1.2, 0.0], vec![0.0; 11]]);
        assert_eq!((peaks.clipped, peaks.first_clip), (5, Some(2)), "four flat ones and one beyond; one alone may touch");
        assert_eq!((peaks.sample, peaks.sample_at), (1.2, 9));
        assert_eq!(Peaks::of(&[tone(0.01, 0.0, 1.0)]).clipped, 0, "a full sine is not clipped");
    }

    #[test]
    fn offset_and_nonsense() {
        assert_eq!(Peaks::of(&[vec![0.25; 100]]).offset, [0.25]);
        for wave in [vec![], vec![f32::NAN; 40], vec![f32::INFINITY; 3]] {
            assert_eq!(Peaks::of(&[wave]).sample, 0.0);
        }
        assert_eq!(Peaks::of(&[]), Peaks::default());
    }
}
