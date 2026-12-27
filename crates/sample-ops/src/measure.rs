//! Numbers about a sound.

use crate::{to_db, Cancelled, Channels, Progress, Sound};
use sample_kit::slice;
use std::f64::consts::PI;
use std::ops::Range;

/// Peak, RMS and offset of one channel, as factors of full scale (`to_db` makes dB of them).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Stats {
    pub peak: f64,
    /// Where the peak is, counted from the start of the sound.
    pub peak_at: usize,
    pub rms: f64,
    pub dc: f64,
}

/// Measures the range, one entry for each chosen channel.
pub fn stats(sound: &Sound, range: Range<usize>, channels: Channels) -> Vec<Stats> {
    let start = sound.clamp(range.clone()).start;
    let one = |x: &[f32]| {
        let (mut peak, mut at, mut sum, mut squares) = (0.0f32, 0, 0.0f64, 0.0f64);
        for (i, &v) in x.iter().enumerate() {
            if v.abs() > peak {
                (peak, at) = (v.abs(), i);
            }
            sum += f64::from(v);
            squares += f64::from(v) * f64::from(v);
        }
        let n = x.len().max(1) as f64;
        Stats { peak: f64::from(peak), peak_at: start + at, rms: (squares / n).sqrt(), dc: sum / n }
    };
    sound.view(range, channels).into_iter().map(one).collect()
}

/// A run of samples cut off at full scale.
#[derive(Clone, Debug, PartialEq)]
pub struct Clipped {
    pub channel: usize,
    pub range: Range<usize>,
}

/// Samples from here on count as full scale (the highest 16 bit step is just below 1).
const FULL: f32 = 0.9999;

/// Lists the places where `shortest` samples (3 is usual) or more in a row are at full scale on the same
/// side.
pub fn clipped(sound: &Sound, range: Range<usize>, channels: Channels, shortest: usize) -> Vec<Clipped> {
    let range = sound.clamp(range);
    let side = |v: f32| if v >= FULL { 1 } else if v <= -FULL { -1 } else { 0 };
    let mut runs = Vec::new();
    for (c, channel) in sound.channels.iter().enumerate().filter(|(c, _)| channels.has(*c)) {
        let mut at = range.start;
        for run in channel[range.clone()].chunk_by(|a, b| side(*a) == side(*b)) {
            if side(run[0]) != 0 && run.len() >= shortest {
                runs.push(Clipped { channel: c, range: at..at + run.len() });
            }
            at += run.len();
        }
    }
    runs.sort_by_key(|r| (r.range.start, r.channel));
    runs
}

/// Blocks quieter than this, and those this far below the mean of the others, do not count.
const GATE: f64 = -70.0;
const RELATIVE_GATE: f64 = -10.0;
/// Frames between two questions whether to go on.
const PIECE: usize = 1 << 18;

/// The integrated loudness of the range in LUFS, after ITU-R BS.1770-4 (EBU R 128): what is heard as loud
/// counts more, and pauses do not count. All channels weigh the same. A sound shorter than one block of
/// the standard (0.4 s) is measured as one. None if there is nothing to hear.
pub fn loudness(sound: &Sound, range: Range<usize>, channels: Channels, progress: Progress) -> Result<Option<f64>, Cancelled> {
    let range = sound.clamp(range);
    let view = sound.view(range.clone(), channels);
    if view.is_empty() || range.is_empty() {
        return Ok(None);
    }
    // Blocks of 0.4 s that begin every 0.1 s: sums over quarters, added up in fours.
    let quarter = ((0.1 * sound.sample_rate).round() as usize).max(1);
    let short = range.len() < 4 * quarter;
    let quarter = if short { range.len() } else { quarter };
    let mut power = vec![0.0f64; range.len() / quarter];
    for (c, x) in view.iter().enumerate() {
        let mut shelf = Biquad::shelf(sound.sample_rate);
        let mut low_cut = Biquad::low_cut(sound.sample_rate);
        for (k, sum) in power.iter_mut().enumerate() {
            let from = k * quarter;
            for v in &x[from..from + quarter] {
                *sum += low_cut.run(shelf.run(f64::from(*v))).powi(2);
            }
            shelf.settle();
            low_cut.settle();
            let crossed = from / PIECE != (from + quarter) / PIECE;
            if crossed && !progress((c as f64 + (from + quarter) as f64 / range.len() as f64) / view.len() as f64) {
                return Err(Cancelled);
            }
        }
    }
    if !progress(1.0) {
        return Err(Cancelled);
    }
    let level = |power: f64| -0.691 + 10.0 * power.log10();
    let mean = |blocks: &[f64]| blocks.iter().sum::<f64>() / blocks.len().max(1) as f64;
    let per_block = if short { 1 } else { 4 };
    let blocks: Vec<f64> = power.windows(per_block).map(|w| w.iter().sum::<f64>() / (per_block * quarter) as f64).collect();
    let loud: Vec<f64> = blocks.into_iter().filter(|p| level(*p) > GATE).collect();
    let gate = level(mean(&loud)) + RELATIVE_GATE;
    let loud: Vec<f64> = loud.into_iter().filter(|p| level(*p) > gate).collect();
    Ok(if loud.is_empty() { None } else { Some(level(mean(&loud))) })
}

/// A second-order filter. The two of the standard are given there for 48 kHz only; their analogue
/// originals, which work at any rate, are from B. De Man, "Evaluation of implementations of the EBU R128
/// loudness measurement" (AES 145, 2018).
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    fn shelf(rate: f64) -> Self {
        let (hz, gain, q) = (1_681.974_450_955_533, 3.999_843_853_973_347, 0.707_175_236_955_419_6);
        let k = (PI * (hz / rate).min(0.49)).tan();
        let high = 10f64.powf(gain / 20.0);
        let band = high.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / q + k * k;
        Self {
            b: [(high + band * k / q + k * k) / a0, 2.0 * (k * k - high) / a0, (high - band * k / q + k * k) / a0],
            a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            z: [0.0; 2],
        }
    }

    fn low_cut(rate: f64) -> Self {
        let (hz, q) = (38.135_470_876_024_44, 0.500_327_037_323_877_3);
        let k = (PI * (hz / rate).min(0.49)).tan();
        let a0 = 1.0 + k / q + k * k;
        Self { b: [1.0, -2.0, 1.0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0], z: [0.0; 2] }
    }

    #[inline]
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

/// The tempo of the range if it is a loop of 1 to 16 whole bars of 4/4 between 70 and 180 BPM.
pub fn tempo(sound: &Sound, range: Range<usize>) -> Option<f64> {
    slice::guess_bpm_of(sound.clamp(range).len() as f64 / sound.sample_rate)
}

/// The pitch of a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pitch {
    pub hz: f64,
    /// The same as a MIDI note (69 is the A of 440 Hz), with the fraction in semitones.
    pub note: f64,
    /// The share of the places looked at that agree, 0 to 1.
    pub sure: f64,
}

/// Lowest and highest pitch looked for, in Hz.
const LOWEST: f64 = 27.0;
const HIGHEST: f64 = 2500.0;
/// Seconds that are compared with themselves later on, and places that are looked at.
const COMPARED: f64 = 0.046;
const PLACES: usize = 12;
/// How much of the wave may differ from itself one period later.
const UNLIKE: f64 = 0.15;
/// Places this far below the loudest one say nothing.
const FAINT: f64 = -24.0;

/// A guess of the note the range plays, for the root of an instrument. None for drums, noise, chords and
/// anything shorter than a few periods. The periods are found by the method of A. de Cheveigné and
/// H. Kawahara, "YIN, a fundamental frequency estimator for speech and music" (JASA 111, 2002).
pub fn root_note(sound: &Sound, range: Range<usize>, channels: Channels) -> Option<Pitch> {
    let range = sound.clamp(range);
    let view = sound.view(range.clone(), channels);
    let longest = ((sound.sample_rate / LOWEST) as usize).min(range.len() / 2);
    let window = ((COMPARED * sound.sample_rate) as usize).min(range.len() - longest);
    if view.is_empty() || longest < 8 {
        return None;
    }
    let room = range.len() - longest - window;
    let places: Vec<Vec<f32>> = (0..PLACES)
        .map(|k| k * room / (PLACES - 1))
        .map(|at| (at..at + longest + window).map(|i| crate::mixed(&view, i)).collect())
        .collect();
    let level = |x: &[f32]| (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
    let loudest = places.iter().map(|x| level(x)).fold(0.0, f64::max);
    if loudest <= 0.0 {
        return None;
    }
    let heard: Vec<&Vec<f32>> = places.iter().filter(|x| to_db(level(x) / loudest) > FAINT).collect();
    let mut notes: Vec<f64> = heard
        .iter()
        .filter_map(|x| period(x, window, longest, sound.sample_rate / HIGHEST))
        .map(|period| 69.0 + 12.0 * (sound.sample_rate / period / 440.0).log2())
        .collect();
    notes.sort_by(f64::total_cmp);
    let middle = *notes.get(notes.len() / 2)?;
    let agree: Vec<f64> = notes.into_iter().filter(|n| (n - middle).abs() < 0.5).collect();
    let sure = agree.len() as f64 / heard.len() as f64;
    if sure < 0.5 {
        return None;
    }
    let note = agree.iter().sum::<f64>() / agree.len() as f64;
    Some(Pitch { hz: 440.0 * 2f64.powf((note - 69.0) / 12.0), note, sure })
}

/// The first period after which the wave is much like itself, to a fraction of a frame.
fn period(x: &[f32], window: usize, longest: usize, shortest: f64) -> Option<f64> {
    let differ = |lag: usize| x[..window].iter().zip(&x[lag..]).map(|(a, b)| (a - b) * (a - b)).sum::<f32>();
    let mut sum = 0.0f64;
    // Each difference over the mean of those before it, which is 1 where nothing is alike.
    let mut scores = vec![1.0f64];
    for lag in 1..=longest {
        let d = f64::from(differ(lag));
        sum += d;
        scores.push(if sum > 0.0 { d * lag as f64 / sum } else { 1.0 });
    }
    let first = (shortest.ceil() as usize).max(2);
    let mut lag = (first..longest).find(|&l| scores[l] < UNLIKE)?;
    while lag + 1 < longest && scores[lag + 1] < scores[lag] {
        lag += 1;
    }
    // The bottom of the parabola through the lowest point and its neighbours.
    let (a, b, c) = (scores[lag - 1], scores[lag], scores[lag + 1]);
    let bend = a - 2.0 * b + c;
    let shift = if bend > 0.0 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 };
    Some(lag as f64 + shift)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::from_db;
    use crate::signals::*;

    fn lufs(s: &Sound) -> f64 {
        loudness(s, s.all(), Channels::ALL, &|_| true).unwrap().unwrap()
    }

    #[test]
    fn peak_rms_and_offset_of_known_signals() {
        let mut x: Vec<f32> = sine(441.0, 0.5, 44_100).iter().map(|v| v + 0.1).collect();
        x[700] = -0.9;
        let s = Sound::new(vec![vec![0.25; 44_100], x], SR);
        let all = stats(&s, s.all(), Channels::ALL);
        assert_eq!(all[0], Stats { peak: 0.25, peak_at: 0, rms: 0.25, dc: 0.25 });
        assert_eq!((all[1].peak_at, all[1].peak as f32), (700, 0.9));
        assert!((all[1].dc - 0.1).abs() < 1e-4 && (all[1].rms - (0.125f64 + 0.01).sqrt()).abs() < 1e-4);
        assert_eq!(stats(&s, 700..701, Channels::RIGHT)[0].peak_at, 700);
        assert_eq!(stats(&s, 9..9, Channels::LEFT), [Stats { peak_at: 9, ..Stats::default() }]);
    }

    #[test]
    fn clipped_runs_are_counted_and_placed() {
        let mut s = mono(sine(100.0, 1.5, 4410));
        crate::level::gain(&mut s, 0..4410, Channels::ALL, 0.0, crate::level::Over::Clip);
        let runs = clipped(&s, s.all(), Channels::ALL, 3);
        assert_eq!(runs.len(), 20, "two for each of ten periods");
        assert!(runs[0].range.start.abs_diff(51) < 2 && runs[0].range.end.abs_diff(170) < 2, "{:?}", runs[0]);
        let few = Sound::new(vec![vec![0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0], vec![1.0, 1.0, -1.0, -1.0, 0.0, 0.0, 0.0]], SR);
        assert_eq!(clipped(&few, few.all(), Channels::ALL, 3), [Clipped { channel: 0, range: 4..7 }]);
        assert_eq!(clipped(&few, few.all(), Channels::RIGHT, 2).len(), 2);
        assert!(clipped(&few, 3..3, Channels::ALL, 1).is_empty());
    }

    #[test]
    fn loudness_is_what_the_standard_says_for_its_test_tone() {
        // BS.1770: 997 Hz at full scale on one channel reads -3.01 LKFS, whatever the sample rate.
        for rate in [44_100.0, 48_000.0, 96_000.0, 22_050.0] {
            let x: Vec<f32> = (0..(rate * 5.0) as usize).map(|i| (2.0 * PI * 997.0 * i as f64 / rate).sin() as f32).collect();
            let one = Sound::new(vec![x.clone()], rate);
            assert!((lufs(&one) + 3.01).abs() < 0.03, "{rate}: {}", lufs(&one));
            let two = Sound::new(vec![x.iter().map(|v| v * 0.1).collect(), x.iter().map(|v| v * 0.1).collect()], rate);
            assert!((lufs(&two) + 20.0).abs() < 0.03, "{rate}: {}", lufs(&two));
        }
        // The filters match the table of the standard at 48 kHz.
        let (shelf, cut) = (Biquad::shelf(48_000.0), Biquad::low_cut(48_000.0));
        for (got, want) in shelf.b.iter().chain(&shelf.a).chain(&cut.a).zip([
            1.53512485958697, -2.69169618940638, 1.19839281085285, -1.69065929318241, 0.73248077421585, -1.99004745483398, 0.99007225036621,
        ]) {
            assert!((got - want).abs() < 1e-7, "{got} for {want}");
        }
    }

    #[test]
    fn pauses_do_not_count_and_low_tones_count_less() {
        let tone = sine(1000.0, 0.1, 5 * 44_100);
        let plain = lufs(&mono(tone.clone()));
        let mut gaps = tone.clone();
        gaps.extend(vec![0.0; 10 * 44_100]);
        gaps.extend(&tone);
        assert!((lufs(&mono(gaps)) - plain).abs() < 0.2);
        // Quiet passages 20 dB down fall under the second gate.
        let mut quiet = tone.clone();
        quiet.extend(tone.iter().map(|v| v * 0.1));
        assert!((lufs(&mono(quiet)) - plain).abs() < 0.3);
        assert!(lufs(&mono(sine(30.0, 0.1, 5 * 44_100))) < plain - 5.0);
        // A short hit has a loudness too; silence has none.
        assert!((lufs(&mono(sine(1000.0, 0.1, 9000))) - plain).abs() < 0.2);
        for x in [vec![0.0; 100_000], vec![], vec![1e-6; 1000]] {
            assert_eq!(loudness(&mono(x), 0..100_000, Channels::ALL, &|_| true), Ok(None));
        }
    }

    #[test]
    fn the_root_note_of_pitched_sounds_is_found() {
        for hz in [41.2, 110.0, 261.63, 997.0, 2100.0] {
            // A plucked sound: overtones stronger than the fundamental, dying away, over a little noise.
            let mut noise = Noise(6);
            let x: Vec<f32> = (0..44_100)
                .map(|i| {
                    let t = i as f64 / SR;
                    let tone: f64 = [0.3, 0.5, 0.3, 0.2].iter().enumerate().map(|(h, a)| a * (2.0 * PI * hz * (h + 1) as f64 * t).sin()).sum();
                    ((tone * from_db(-20.0 * t)) + 0.005 * noise.next()) as f32
                })
                .collect();
            let s = mono(x);
            let pitch = root_note(&s, s.all(), Channels::ALL).unwrap();
            let cents = 1200.0 * (pitch.hz / hz).log2();
            assert!(cents.abs() < 5.0, "{hz}: {pitch:?}, off by {cents} cents");
        }
        let a = root_note(&mono(sine(440.0, 0.5, 20_000)), 0..20_000, Channels::ALL).unwrap();
        assert!((a.note - 69.0).abs() < 0.02 && a.sure == 1.0);
    }

    #[test]
    fn noise_silence_and_scraps_have_no_root_note() {
        let mut noise = Noise(6);
        let hiss: Vec<f32> = (0..44_100).map(|_| noise.next() as f32).collect();
        for x in [hiss, vec![0.0; 44_100], vec![0.5; 44_100], vec![], vec![0.1], vec![0.3; 40]] {
            let s = mono(x);
            assert_eq!(root_note(&s, s.all(), Channels::ALL), None);
        }
    }

    #[test]
    fn the_tempo_of_a_bar_is_read_off_its_length() {
        let s = mono(vec![0.0; 100_000]);
        let bar = (SR * 240.0 / 170.0) as usize;
        assert!((tempo(&s, 100..100 + bar).unwrap() - 170.0).abs() < 0.01);
        assert_eq!(tempo(&s, 5..5), None);
    }
}
