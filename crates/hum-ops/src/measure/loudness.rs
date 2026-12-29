//! Loudness as the broadcast standards measure it.

use std::f64::consts::PI;

/// Blocks below this, in LUFS, are silence.
pub const GATE: f64 = -70.0;
/// Seconds between two values.
pub const STEP: f64 = 0.1;

/// The power of a sound every tenth of a second, weighted as BS.1770 says and summed over its channels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loudness {
    powers: Vec<f64>,
}

fn lufs(power: f64) -> f64 {
    -0.691 + 10.0 * power.max(1e-20).log10()
}

fn mean(powers: &[f64]) -> f64 {
    powers.iter().sum::<f64>() / powers.len().max(1) as f64
}

impl Loudness {
    pub fn of(channels: &[Vec<f32>], sample_rate: f64) -> Self {
        let frames = channels.iter().map(Vec::len).min().unwrap_or(0);
        let step = STEP * sample_rate;
        // Whole steps, and one more for a rest that is worth it: a short hit is less than one step.
        let whole = (frames as f64 / step + 1e-6).floor() as usize;
        let steps = if whole == 0 && frames > 0 { 1 } else { whole };
        let mut powers = vec![0.0; steps];
        for channel in channels {
            let mut filter = Weighting::new(sample_rate);
            for (k, power) in powers.iter_mut().enumerate() {
                let from = (k as f64 * step).round() as usize;
                let to = (((k + 1) as f64 * step).round() as usize).min(frames);
                let sum: f64 = channel[from..to].iter().map(|v| filter.run(f64::from(*v)).powi(2)).sum();
                *power += sum / (to - from).max(1) as f64;
                filter.settle();
            }
        }
        Self { powers }
    }

    /// The next step, for a sound that is still going on.
    pub(super) fn push(&mut self, power: f64) {
        self.powers.push(power);
    }

    pub fn seconds(&self) -> f64 {
        self.powers.len() as f64 * STEP
    }

    /// A part of it, in seconds.
    pub fn part(&self, from: f64, to: f64) -> Self {
        let step = |seconds: f64| ((seconds.max(0.0) / STEP).round() as usize).min(self.powers.len());
        let (from, to) = (step(from), step(to));
        Self { powers: self.powers[from.min(to)..to].to_vec() }
    }

    /// Integrated loudness in LUFS; None for silence. A sound shorter than the standard's block of 0.4 s is one block.
    pub fn integrated(&self) -> Option<f64> {
        let blocks = self.windows(4);
        let loud: Vec<f64> = blocks.into_iter().filter(|power| lufs(*power) > GATE).collect();
        let gate = lufs(mean(&loud)) - 10.0;
        let loud: Vec<f64> = loud.into_iter().filter(|power| lufs(*power) > gate).collect();
        (!loud.is_empty()).then(|| lufs(mean(&loud)))
    }

    /// The loudest 0.4 s.
    pub fn momentary(&self) -> Option<f64> {
        self.loudest(4)
    }

    /// The loudest 3 s.
    pub fn short_term(&self) -> Option<f64> {
        self.loudest(30)
    }

    /// The last 3 s.
    pub fn latest(&self) -> Option<f64> {
        let last = &self.powers[self.powers.len().saturating_sub(30)..];
        Some(lufs(mean(last))).filter(|loudness| *loudness > GATE)
    }

    fn loudest(&self, steps: usize) -> Option<f64> {
        let loudest = self.windows(steps).into_iter().fold(0.0, f64::max);
        Some(lufs(loudest)).filter(|loudness| *loudness > GATE)
    }

    /// Loudness range in LU after EBU Tech 3342: from the 10th to the 95th percentile of the short-term loudness,
    /// without what is more than 20 LU below its mean. None if there are less than 3 s.
    pub fn range(&self) -> Option<f64> {
        if self.powers.len() < 30 {
            return None;
        }
        let loud: Vec<f64> = self.windows(30).into_iter().filter(|power| lufs(*power) > GATE).collect();
        let gate = lufs(mean(&loud)) - 20.0;
        let mut loud: Vec<f64> = loud.into_iter().map(lufs).filter(|loudness| *loudness > gate).collect();
        loud.sort_by(f64::total_cmp);
        let at = |share: f64| loud.get(((loud.len() as f64 - 1.0) * share).round() as usize).copied();
        Some(at(0.95)? - at(0.10)?)
    }

    /// Mean loudness between two times without any gate, for a picture over time. A stretch may be shorter than a step:
    /// each step counts by as much as it shares with it. What is left of a sound behind its last whole step is as loud
    /// as that step.
    pub fn plain(&self, from: f64, to: f64) -> f64 {
        let (mut from, to, end) = (from.max(0.0) / STEP, to / STEP, self.powers.len() as f64);
        if from < to && (end..end + 1.0).contains(&from) {
            from = (end - 1.0).max(0.0);
        }
        let shares = self.powers.iter().zip(0u32..).skip(from as usize).take_while(|(_, k)| f64::from(*k) < to);
        let (mut sum, mut all) = (0.0, 0.0);
        for (power, k) in shares {
            let share = (to.min(f64::from(k) + 1.0) - from.max(k.into())).max(0.0);
            (sum, all) = (sum + power * share, all + share);
        }
        lufs(if all > 0.0 { sum / all } else { 0.0 }).max(-120.0)
    }

    fn windows(&self, steps: usize) -> Vec<f64> {
        if self.powers.is_empty() {
            return Vec::new();
        }
        let steps = steps.min(self.powers.len());
        self.powers.windows(steps).map(mean).collect()
    }
}

/// The two filters of BS.1770 in a row: a high shelf for the head and a low cut. The standard gives them for 48 kHz
/// only; the analogue filters behind them, which work at any rate, are from B. De Man, "Evaluation of
/// implementations of the EBU R128 loudness measurement" (AES 145, 2018).
pub(super) struct Weighting {
    shelf: Biquad,
    cut: Biquad,
}

struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Weighting {
    pub fn new(rate: f64) -> Self {
        let k = |hz: f64| (PI * (hz / rate).min(0.49)).tan();
        let (hz, gain, q) = (1_681.974_450_955_533, 3.999_843_853_973_347, 0.707_175_236_955_419_6);
        let (high, w) = (10f64.powf(gain / 20.0), k(hz));
        let (band, a0) = (high.powf(0.499_666_774_154_541_6), 1.0 + w / q + w * w);
        let b = [(high + band * w / q + w * w) / a0, 2.0 * (w * w - high) / a0, (high - band * w / q + w * w) / a0];
        let shelf = Biquad { b, a: [2.0 * (w * w - 1.0) / a0, (1.0 - w / q + w * w) / a0], z: [0.0; 2] };
        let (hz, q) = (38.135_470_876_024_44, 0.500_327_037_323_877_3);
        let w = k(hz);
        let a0 = 1.0 + w / q + w * w;
        let cut = Biquad { b: [1.0, -2.0, 1.0], a: [2.0 * (w * w - 1.0) / a0, (1.0 - w / q + w * w) / a0], z: [0.0; 2] };
        Self { shelf, cut }
    }

    pub fn run(&mut self, x: f64) -> f64 {
        self.cut.run(self.shelf.run(x))
    }

    pub fn settle(&mut self) {
        self.shelf.settle();
        self.cut.settle();
    }
}

impl Biquad {
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }

    /// Forgets what is far too quiet to matter. In a silence the filter would fade on into numbers so small that the
    /// processor takes many times as long over each.
    fn settle(&mut self) {
        for memory in self.z.iter_mut().filter(|memory| memory.abs() < 1e-30) {
            *memory = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::stage::{sine, RATE};
    use sample_ops::{measure, Channels, Sound};

    /// Stereo tones of 1 kHz one after the other, as (dB, seconds): the test conditions of the EBU documents.
    fn tones(parts: &[(f64, f64)]) -> Loudness {
        Loudness::of(&joined(parts).channels, RATE)
    }

    fn joined(parts: &[(f64, f64)]) -> Sound {
        let mut channels = vec![Vec::new(); 2];
        for (db, seconds) in parts {
            let tone = sine(1000.0, *db, *seconds);
            channels.iter_mut().zip(tone.channels).for_each(|(all, tone)| all.extend(tone));
        }
        Sound::new(channels, RATE)
    }

    #[track_caller]
    fn near(got: Option<f64>, want: f64, within: f64) {
        let got = got.expect("there is something to hear");
        assert!((got - want).abs() <= within, "{got} instead of {want}");
    }

    #[test]
    fn integrated_loudness_meets_the_conditions_of_tech_3341() {
        near(tones(&[(-23.0, 20.0)]).integrated(), -23.0, 0.1);
        near(tones(&[(-33.0, 20.0)]).integrated(), -33.0, 0.1);
        near(tones(&[(-36.0, 10.0), (-23.0, 60.0), (-36.0, 10.0)]).integrated(), -23.0, 0.1);
        near(tones(&[(-72.0, 10.0), (-36.0, 10.0), (-23.0, 60.0), (-36.0, 10.0), (-72.0, 10.0)]).integrated(), -23.0, 0.1);
        near(tones(&[(-26.0, 20.0), (-20.0, 20.1), (-26.0, 20.0)]).integrated(), -23.0, 0.1);
        let steady = tones(&[(-23.0, 20.0)]);
        near(steady.momentary(), -23.0, 0.1);
        near(steady.short_term(), -23.0, 0.1);
    }

    #[test]
    fn loudness_range_meets_the_conditions_of_tech_3342() {
        near(tones(&[(-20.0, 20.0), (-30.0, 20.0)]).range(), 10.0, 1.0);
        near(tones(&[(-20.0, 20.0), (-15.0, 20.0)]).range(), 5.0, 1.0);
        near(tones(&[(-40.0, 20.0), (-20.0, 20.0)]).range(), 20.0, 1.0);
        near(tones(&[(-50.0, 20.0), (-35.0, 20.0), (-20.0, 20.0), (-35.0, 20.0), (-50.0, 20.0)]).range(), 15.0, 1.0);
        assert_eq!(tones(&[(-20.0, 2.0)]).range(), None);
    }

    #[test]
    fn it_agrees_with_the_sample_editor_at_any_rate() {
        for rate in [22_050.0, 44_100.0, 96_000.0] {
            let wave: Vec<f32> = (0..(rate * 3.0) as usize).map(|i| ((i % 211) as f32 / 211.0 - 0.5) * 0.3).collect();
            let sound = Sound::new(vec![wave], rate);
            let known = measure::loudness(&sound, sound.all(), Channels::ALL, &|_| true).unwrap();
            near(Loudness::of(&sound.channels, rate).integrated(), known.unwrap(), 0.05);
        }
    }

    #[test]
    fn silence_and_scraps_have_no_loudness_and_do_no_harm() {
        for frames in [0, 1, 100, 96_000] {
            let silence = Loudness::of(&[vec![0.0; frames]], RATE);
            assert_eq!((silence.integrated(), silence.momentary()), (None, None));
        }
        assert_eq!(Loudness::of(&[], RATE).integrated(), None);
        assert!(Loudness::of(&[vec![0.5; 100]], RATE).integrated().is_some(), "a hit shorter than one step counts");
    }

    #[test]
    fn a_stretch_shorter_than_a_step_is_as_loud_as_what_it_lies_in() {
        let tone = tones(&[(-20.0, 5.0)]);
        for k in 0..50 {
            let from = f64::from(k) * 0.087;
            near(Some(tone.plain(from, from + 0.087)), -20.0, 0.5);
        }
        near(Some(tones(&[(-20.0, 1.0), (-120.0, 1.0)]).plain(0.95, 1.05)), -23.0, 0.5);
        near(Some(tone.plain(5.02, 5.08)), -20.0, 0.5);
        assert_eq!((tone.plain(9.0, 10.0), tone.plain(2.0, 1.0)), (-120.0, -120.0));
    }

    #[test]
    fn a_part_is_measured_alone() {
        let whole = tones(&[(-40.0, 5.0), (-20.0, 5.0)]);
        near(whole.part(0.0, 5.0).integrated(), -40.0, 0.1);
        near(whole.part(5.0, 99.0).integrated(), -20.0, 0.1);
        assert_eq!(whole.part(7.0, 3.0).integrated(), None);
    }
}
