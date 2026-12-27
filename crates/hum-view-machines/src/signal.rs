//! What is known about the sound that passes a cable: the last frames, a spectrum, and the level over time.

/// Frames kept.
const KEPT: usize = 8192;
/// Frames that one spectrum looks at.
const WINDOW: usize = 4096;
/// Frames in one step of the level's history.
const STEP: usize = 1024;
/// Steps kept: ten seconds at the usual rates.
pub const STEPS: usize = 480;
/// The scale of the spectrum and of the history, in dB of full level.
pub const FLOOR: f32 = -72.0;
/// The lowest and highest frequency shown.
pub const LOW: f32 = 30.0;
pub const HIGH: f32 = 18_000.0;
pub const BANDS: usize = 64;
/// dB that a bar of the spectrum falls from one drawing to the next.
const FALL: f32 = 2.0;
/// Steps that the peak stands still: about two seconds.
const HOLD: usize = 96;

pub struct Signal {
    pub rate: u32,
    frames: Vec<[f32; 2]>,
    /// Peaks of the steps so far, the last one still growing.
    steps: Vec<f32>,
    filled: usize,
    /// dB for each band.
    pub bands: [f32; BANDS],
    window: Vec<f32>,
    turns: Vec<(f32, f32)>,
    work: Vec<(f32, f32)>,
}

impl Default for Signal {
    fn default() -> Self {
        let angle = |i: usize| i as f32 / WINDOW as f32 * std::f32::consts::TAU;
        Self {
            rate: 48_000,
            frames: Vec::new(),
            steps: Vec::new(),
            filled: 0,
            bands: [FLOOR; BANDS],
            window: (0..WINDOW).map(|i| 0.5 - 0.5 * angle(i).cos()).collect(),
            turns: (0..WINDOW / 2).map(|i| (angle(i).cos(), -angle(i).sin())).collect(),
            work: vec![(0.0, 0.0); WINDOW],
        }
    }
}

impl Signal {
    /// Another cable is looked at.
    pub fn clear(&mut self) {
        self.frames.clear();
        self.steps.clear();
        self.filled = 0;
        self.bands = [FLOOR; BANDS];
    }

    pub fn frames(&self) -> &[[f32; 2]] {
        &self.frames
    }

    /// Takes in the frames that passed since the last time.
    pub fn feed(&mut self, new: &[[f32; 2]], rate: u32) {
        self.rate = rate.max(1);
        for frame in new {
            let peak = frame[0].abs().max(frame[1].abs());
            if self.steps.is_empty() || self.filled == STEP {
                self.steps.push(0.0);
                self.filled = 0;
            }
            self.filled += 1;
            if let Some(step) = self.steps.last_mut() {
                *step = step.max(peak);
            }
        }
        let old = self.steps.len().saturating_sub(STEPS);
        self.steps.drain(..old);
        let new = &new[new.len().saturating_sub(KEPT)..];
        let old = (self.frames.len() + new.len()).saturating_sub(KEPT);
        self.frames.drain(..old.min(self.frames.len()));
        self.frames.extend_from_slice(new);
        self.analyse();
    }

    /// The level of each step in dB, the newest last.
    pub fn history(&self) -> impl DoubleEndedIterator<Item = f32> + ExactSizeIterator + '_ {
        self.steps.iter().map(|peak| crate::levels::decibels(*peak).max(FLOOR))
    }

    /// The highest level of the last two seconds.
    pub fn held(&self) -> f32 {
        self.history().rev().take(HOLD).fold(FLOOR, f32::max)
    }

    /// Where the wave begins to rise through zero, so that a steady tone stands still in the picture. `len` frames
    /// follow it.
    pub fn trigger(&self, len: usize) -> usize {
        let latest = self.frames.len().saturating_sub(len);
        let mid = |i: usize| self.frames[i][0] + self.frames[i][1];
        let earliest = latest.saturating_sub(self.rate as usize / 25).max(1);
        (earliest..latest).rev().find(|i| mid(i - 1) < 0.0 && mid(*i) >= 0.0).unwrap_or(latest)
    }

    fn analyse(&mut self) {
        for (i, slot) in self.work.iter_mut().enumerate() {
            let at = (self.frames.len() + i).checked_sub(WINDOW);
            let frame = at.and_then(|at| self.frames.get(at)).copied().unwrap_or([0.0; 2]);
            *slot = ((frame[0] + frame[1]) * 0.5 * self.window[i], 0.0);
        }
        transform(&mut self.work, &self.turns);
        let width = self.rate as f32 / WINDOW as f32;
        for band in 0..BANDS {
            let (from, to) = (frequency(band as f32) / width, frequency(band as f32 + 1.0) / width);
            // Low bands are narrower than what the transform can tell apart: they take the nearest value.
            let (first, last) = (from.round() as usize, (to.round() as usize).max(from.round() as usize + 1));
            let bins = self.work[..WINDOW / 2].iter().take(last).skip(first);
            let peak = bins.map(|(re, im)| re.hypot(*im)).fold(0.0, f32::max);
            // The window halves a tone, and so does the transform, which gives half of it to the negative side.
            let db = crate::levels::decibels(peak * 4.0 / WINDOW as f32).max(FLOOR);
            self.bands[band] = db.max(self.bands[band] - FALL);
        }
    }
}

/// The lower edge of a band; bands are evenly spaced as one hears them.
pub fn frequency(band: f32) -> f32 {
    LOW * (HIGH / LOW).powf(band / BANDS as f32)
}

/// Where a frequency is among the bands.
pub fn band_of(frequency: f32) -> f32 {
    (frequency / LOW).ln() / (HIGH / LOW).ln() * BANDS as f32
}

/// The plain fast Fourier transform, in place, for a length that is a power of two. `turns` holds the first half of
/// the unit circle, clockwise.
fn transform(values: &mut [(f32, f32)], turns: &[(f32, f32)]) {
    let len = values.len();
    let shift = usize::BITS - len.trailing_zeros();
    for i in 0..len {
        let j = i.reverse_bits() >> shift;
        if i < j {
            values.swap(i, j);
        }
    }
    let mut half = 1;
    while half < len {
        let stride = len / (2 * half);
        for block in values.chunks_exact_mut(2 * half) {
            let (low, high) = block.split_at_mut(half);
            for ((a, b), turn) in low.iter_mut().zip(high).zip(turns.iter().step_by(stride)) {
                let turned = (b.0 * turn.0 - b.1 * turn.1, b.0 * turn.1 + b.1 * turn.0);
                (*a, *b) = ((a.0 + turned.0, a.1 + turned.1), (a.0 - turned.0, a.1 - turned.1));
            }
        }
        half *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(frequency: f32, amplitude: f32, len: usize) -> Vec<[f32; 2]> {
        let value = |i: usize| (i as f32 * frequency / 48_000.0 * std::f32::consts::TAU).sin() * amplitude;
        (0..len).map(|i| [value(i); 2]).collect()
    }

    #[test]
    fn a_sine_shows_one_peak_at_its_frequency_and_with_its_level() {
        for tone in [110.0, 1000.0, 7000.0] {
            let mut signal = Signal::default();
            signal.feed(&sine(tone, 0.5, 8192), 48_000);
            let (at, top) = signal.bands.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
            assert!((at as f32 + 0.5 - band_of(tone)).abs() <= 1.0, "{tone}: band {at}, not {}", band_of(tone));
            assert!((top + 6.0).abs() < 1.6, "{tone}: {top} dB");
            let far = signal.bands.iter().enumerate().filter(|(i, _)| i.abs_diff(at) > 6);
            assert!(far.clone().all(|(_, db)| *db < top - 40.0), "{tone} has other peaks");
        }
    }

    #[test]
    fn the_history_keeps_the_peak_of_every_step() {
        let mut signal = Signal::default();
        signal.feed(&sine(500.0, 1.0, STEP), 48_000);
        signal.feed(&vec![[0.0; 2]; STEP * 3], 48_000);
        let history: Vec<f32> = signal.history().collect();
        assert_eq!(history.len(), 4);
        assert!(history[0].abs() < 0.1 && history[3] == FLOOR);
        assert!(signal.held().abs() < 0.1, "the peak is held");
        signal.feed(&vec![[0.0; 2]; STEP * HOLD], 48_000);
        assert_eq!(signal.held(), FLOOR, "but not for ever");
    }

    #[test]
    fn a_steady_tone_is_always_drawn_from_the_same_point_of_its_wave() {
        let mut signal = Signal::default();
        let wave = sine(441.0, 0.7, 48_000);
        for part in wave.chunks(731).take(40) {
            signal.feed(part, 48_000);
            if signal.frames().len() > 4000 {
                let start = signal.frames()[signal.trigger(1024)][0];
                assert!((0.0..0.05).contains(&start), "{start}");
            }
        }
    }

    #[test]
    fn very_much_sound_at_once_keeps_only_the_newest() {
        let mut signal = Signal::default();
        signal.feed(&sine(100.0, 0.1, 100), 48_000);
        signal.feed(&vec![[0.25; 2]; 48_000], 48_000);
        assert_eq!(signal.frames().len(), KEPT);
        assert!(signal.frames().iter().all(|f| f[0] == 0.25));
    }
}
