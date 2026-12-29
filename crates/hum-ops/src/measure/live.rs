//! The numbers of a mix while it plays: fed with what passes, piece by piece.

use super::loudness::{Loudness, Weighting, STEP};
use super::peak::Reach;
use std::f64::consts::{FRAC_1_SQRT_2, PI};

/// Where the share of the sides is looked at, as in a report: below it a mix is mono, above it little is left.
const SIDES: (f64, f64) = (200.0, 8_000.0);

pub struct Live {
    rate: f64,
    weighting: [Weighting; 2],
    loudness: Loudness,
    /// Of the step that is being filled.
    sum: f64,
    filled: usize,
    reach: [Reach; 2],
    /// Low cut and high cut, for the middle and for the sides.
    band: [[Pole; 2]; 2],
    power: [f64; 2],
}

impl Live {
    pub fn new(rate: f64) -> Self {
        let rate = rate.max(1.0);
        Self {
            rate,
            weighting: [Weighting::new(rate), Weighting::new(rate)],
            loudness: Loudness::default(),
            sum: 0.0,
            filled: 0,
            reach: [Reach::default(), Reach::default()],
            band: [(); 2].map(|()| [Pole::new(SIDES.0, true, rate), Pole::new(SIDES.1, false, rate)]),
            power: [0.0; 2],
        }
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }

    pub fn feed(&mut self, frames: &[[f32; 2]]) {
        let step = (STEP * self.rate).round().max(1.0) as usize;
        for frame in frames {
            let frame = frame.map(|v| if v.is_finite() { v } else { 0.0 });
            for ((weighting, reach), v) in self.weighting.iter_mut().zip(&mut self.reach).zip(frame) {
                self.sum += weighting.run(f64::from(v)).powi(2);
                reach.next(v);
            }
            let [left, right] = frame.map(f64::from);
            for ((band, power), v) in self.band.iter_mut().zip(&mut self.power).zip([left + right, left - right]) {
                *power += band.iter_mut().fold(v, |v, pole| pole.run(v)).powi(2);
            }
            self.filled += 1;
            if self.filled == step {
                self.loudness.push(std::mem::take(&mut self.sum) / step as f64);
                self.filled = 0;
                self.weighting.iter_mut().for_each(Weighting::settle);
                self.band.iter_mut().flatten().for_each(Pole::settle);
            }
        }
    }

    /// LUFS of the last three seconds, or of what there is of them.
    pub fn short(&self) -> Option<f64> {
        self.loudness.latest()
    }

    /// LUFS of all that was fed.
    pub fn all(&self) -> Option<f64> {
        self.loudness.integrated()
    }

    /// The highest point of the wave so far, in dB of full scale.
    pub fn true_peak(&self) -> Option<f64> {
        let highest = self.reach.iter().fold(0.0f32, |m, reach| m.max(reach.highest));
        (highest > 1e-6).then(|| 20.0 * f64::from(highest).log10())
    }

    /// How much of the power from 200 Hz to 8 kHz so far is in the sides, 0 to 1.
    pub fn sides(&self) -> Option<f64> {
        let all = self.power[0] + self.power[1];
        (all > 1e-9).then(|| self.power[1] / all)
    }
}

/// A low or a high cut of two poles, without a peak.
struct Pole {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Pole {
    fn new(hz: f64, low_cut: bool, rate: f64) -> Self {
        let w = (PI * (hz / rate).min(0.49)).tan();
        let a0 = 1.0 + w / FRAC_1_SQRT_2 + w * w;
        let b = if low_cut { [1.0, -2.0, 1.0] } else { [w * w, 2.0 * w * w, w * w] };
        Self { b: b.map(|b| b / a0), a: [2.0 * (w * w - 1.0) / a0, (1.0 - w / FRAC_1_SQRT_2 + w * w) / a0], z: [0.0; 2] }
    }

    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }

    fn settle(&mut self) {
        self.z.iter_mut().filter(|z| z.abs() < 1e-30).for_each(|z| *z = 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::super::Report;
    use super::*;
    use sample_ops::Sound;

    /// Noise of two seeds, more alike than not, that gets louder half way.
    fn mix(frames: usize) -> Vec<[f32; 2]> {
        let mut seed = 7u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 23) as f32 - 1.0
        };
        let mut low = [0.0f32; 2];
        (0..frames).map(|i| {
            let (mid, side) = (noise(), noise() * 0.4);
            low = [low[0] + 0.3 * (mid + side - low[0]), low[1] + 0.3 * (mid - side - low[1])];
            low.map(|v| v * if i < frames / 2 { 0.1 } else { 0.4 })
        }).collect()
    }

    #[test]
    fn it_says_the_same_as_the_report_of_the_whole_sound_in_pieces_of_any_size() {
        for rate in [44_100.0, 48_000.0] {
            let frames = mix((rate * 8.0) as usize);
            let sound = Sound::new((0..2).map(|side| frames.iter().map(|frame| frame[side]).collect()).collect(), rate);
            let report = Report::of(&sound);
            let mut said = Vec::new();
            for piece in [64, 801, 48_000] {
                let mut live = Live::new(rate);
                frames.chunks(piece).for_each(|piece| live.feed(piece));
                said.push([live.short(), live.all(), live.true_peak(), live.sides()].map(Option::unwrap));
            }
            assert!(said.iter().all(|one| *one == said[0]), "{said:?}");
            let [short, all, peak, sides] = said[0];
            assert!((short - report.loudness.short_term().unwrap()).abs() < 0.3, "{short}");
            assert!((all - report.loudness.integrated().unwrap()).abs() < 0.05, "{all}");
            assert!((peak - report.peaks.true_peak_db()).abs() < 0.01, "{peak} {}", report.peaks.true_peak_db());
            assert!((sides - report.side().unwrap()).abs() < 0.015, "{sides} {:?}", report.side());
        }
    }

    #[test]
    fn silence_says_nothing_and_nonsense_does_no_harm() {
        let mut live = Live::new(48_000.0);
        live.feed(&[[0.0; 2]; 48_000]);
        assert_eq!([live.short(), live.all(), live.true_peak(), live.sides()], [None; 4]);
        live.feed(&[[f32::NAN, f32::INFINITY]; 100]);
        live.feed(&[[0.5, 0.5]; 48_000]);
        assert!(live.true_peak().unwrap().is_finite() && live.sides().unwrap() < 1e-6);
    }
}
