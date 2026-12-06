//! Cutting a sample into slices, at its transients or on an even grid, and guessing a loop's
//! tempo. Offline: these allocate; never call them from the audio thread.
//!
//! Transients are found by spectral flux: the sample is cut into overlapping ~23 ms frames, and
//! a frame scores the mean rise (in dB, over every frequency bin) of its spectrum over the
//! louder of the two frames before it. A frame is an onset when its score stands out from the
//! scores around it (their median, plus a margin set by the sensitivity), is the highest within
//! a few frames, is loud enough, and comes at least 40 ms after the previous onset. Each onset is
//! then placed sample-accurately: at the first sample clearly above what came before, in the
//! signal (or its high frequencies) where the hit stands out most, moved back 1.5 ms so the
//! slice starts just before the attack.

use crate::sample::SampleData;

/// Analysis frame length (rounded to a power of two) and how many frames overlap.
const FRAME: f64 = 0.023;
const OVERLAP: usize = 4;
/// Shortest time between two onsets.
const MIN_GAP: f64 = 0.040;
/// A slice starts this long before the attack it was found at.
const PRE_ROLL: f64 = 0.0015;
/// Frames on each side whose median the threshold follows (about 100 ms).
const MEDIAN_FRAMES: usize = 18;
/// Frames on each side an onset's score must be the highest of.
const PEAK_FRAMES: usize = 2;
/// Bounds of a tempo guess.
const MIN_BPM: f64 = 70.0;
const MAX_BPM: f64 = 180.0;

/// Frames where the sample's transients start, always beginning with 0, in order. A higher
/// `sensitivity` (0..=1) finds quieter and less distinct hits.
pub fn transients(sample: &SampleData, sensitivity: f32) -> Vec<usize> {
    let mono = mono(sample);
    let sr = sample.sample_rate();
    let mut onsets = vec![0];
    let n = ((FRAME * sr) as usize).next_power_of_two().clamp(256, 8192);
    let hop = n / OVERLAP;
    if mono.len() < n {
        return onsets;
    }
    let s = f64::from(if sensitivity.is_finite() { sensitivity.clamp(0.0, 1.0) } else { 0.5 });
    let (score, energy) = flux(&mono, n, hop, 50.0 + 30.0 * s);
    let loudest = energy.iter().fold(0.0f64, |m, &v| m.max(v));
    if loudest <= 0.0 {
        return onsets;
    }

    // Peaks that stand out, loud enough, far enough apart.
    let margin = 2.0 + 10.0 * (1.0 - s).powf(1.5);
    let quietest = loudest * 10f64.powf(-(30.0 + 30.0 * s) / 10.0);
    let gap = (MIN_GAP * sr).round() as usize;
    let pre_roll = (PRE_ROLL * sr).round() as usize;
    let high = high_pass(&mono);
    let frames = score.len();
    let mut window: Vec<f64> = Vec::with_capacity(2 * MEDIAN_FRAMES + 1);
    for k in 1..frames {
        let lo = k.saturating_sub(PEAK_FRAMES);
        let hi = (k + PEAK_FRAMES + 1).min(frames);
        let highest = score[lo..hi].iter().enumerate().all(|(j, &v)| v < score[k] || (v == score[k] && lo + j >= k));
        if !highest || score[k] <= 0.0 {
            continue;
        }
        window.clear();
        window.extend_from_slice(&score[k.saturating_sub(MEDIAN_FRAMES)..(k + MEDIAN_FRAMES + 1).min(frames)]);
        window.sort_by(f64::total_cmp);
        let median = window[window.len() / 2];
        let loud = energy[k].max(energy.get(k + 1).copied().unwrap_or(0.0)) >= quietest;
        if score[k] <= median + margin || !loud {
            continue;
        }
        // The frame is centred on k · hop; the attack is in it.
        let centre = k * hop;
        let attack = [&mono[..], &high[..]]
            .iter()
            .filter_map(|x| attack_start(x, centre.saturating_sub(n / 2), (centre + n / 2).min(x.len()), n / 2))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(centre.saturating_sub(n / 4), |(at, _)| at);
        let last = *onsets.last().unwrap_or(&0);
        let at = attack.saturating_sub(pre_roll);
        if at >= last + gap && at < mono.len() {
            onsets.push(at);
        }
    }
    onsets
}

/// Frames `i · frames / parts` for `i` in `0..parts`: `parts` slices as even as whole frames
/// allow (fewer when there are fewer frames than parts). Always begins with 0.
pub fn grid(frames: usize, parts: usize) -> Vec<usize> {
    // More parts than frames would only repeat cuts (and could not be allocated).
    let parts = parts.clamp(1, frames.max(1));
    let mut cuts: Vec<usize> = (0..parts).map(|i| (i as u128 * frames as u128 / parts as u128) as usize).collect();
    cuts.dedup();
    cuts
}

/// The tempo of a loop, assuming it is a whole number of bars of 4/4: the bar count among 1, 2,
/// 4, 8 and 16 that puts the tempo between 70 and 180 BPM. When two do (a loop that could be 80
/// or 160 BPM), the one nearer the middle of that range (112 BPM) is taken. None for an empty
/// sample or one too short or long for any bar count.
pub fn guess_bpm(sample: &SampleData) -> Option<f64> {
    let seconds = sample.duration();
    if !(seconds > 0.0) || !seconds.is_finite() {
        return None;
    }
    let middle = (MIN_BPM * MAX_BPM).sqrt();
    [1.0, 2.0, 4.0, 8.0, 16.0]
        .into_iter()
        .map(|bars| bars * 4.0 * 60.0 / seconds)
        .filter(|bpm| (MIN_BPM..=MAX_BPM).contains(bpm))
        .min_by(|a, b| (a / middle).ln().abs().total_cmp(&(b / middle).ln().abs()))
}

/// The mono mix.
fn mono(sample: &SampleData) -> Vec<f32> {
    let channels = sample.channels();
    let scale = 1.0 / channels.len().max(1) as f32;
    (0..sample.frames()).map(|i| channels.iter().map(|c| c[i]).sum::<f32>() * scale).collect()
}

/// The first difference: mostly the high frequencies, where hats and clicks stand out over a
/// bass line.
fn high_pass(x: &[f32]) -> Vec<f32> {
    let mut last = 0.0;
    x.iter()
        .map(|&v| {
            let d = v - last;
            last = v;
            d
        })
        .collect()
}

/// Per frame of `n` samples every `hop`, centred on `k · hop`: the mean rise of its spectrum in
/// dB over the louder of the two frames before (bins floored `floor_db` below the loudest bin
/// of the whole sample), and its energy. The first frames are padded with silence before the
/// sample; the last ends at its end (the sample cut off would look like an attack).
fn flux(x: &[f32], n: usize, hop: usize, floor_db: f64) -> (Vec<f64>, Vec<f64>) {
    let frames = x.len().saturating_sub(n / 2) / hop + 1;
    let bins = n / 2;
    let window: Vec<f64> = (0..n).map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos()).collect();
    let fft = Fft::new(n);
    let (mut re, mut im) = (vec![0.0f64; n], vec![0.0f64; n]);
    let mut power = |k: usize, out: &mut [f64]| {
        let centre = (k * hop) as isize;
        for (i, (r, w)) in re.iter_mut().zip(&window).enumerate() {
            let at = centre - (n / 2) as isize + i as isize;
            *r = usize::try_from(at).ok().and_then(|at| x.get(at)).map_or(0.0, |&v| f64::from(v) * w);
        }
        im.fill(0.0);
        fft.run(&mut re, &mut im);
        for (b, p) in out.iter_mut().enumerate() {
            *p = re[b + 1] * re[b + 1] + im[b + 1] * im[b + 1];
        }
    };
    // First pass: the loudest bin, for the floor.
    let mut spectrum = vec![0.0f64; bins];
    let mut energy = Vec::with_capacity(frames);
    let mut top = 0.0f64;
    for k in 0..frames {
        power(k, &mut spectrum);
        top = spectrum.iter().fold(top, |m, &p| m.max(p));
        energy.push(spectrum.iter().sum::<f64>());
    }
    let floor = (top * 10f64.powf(-floor_db / 10.0)).max(1e-30);
    let mut score = vec![0.0f64; frames];
    let (mut before, mut last) = (vec![0.0f64; bins], vec![0.0f64; bins]);
    for (k, s) in score.iter_mut().enumerate() {
        power(k, &mut spectrum);
        for p in spectrum.iter_mut() {
            *p = 10.0 * (*p + floor).log10();
        }
        if k >= 2 {
            *s = spectrum.iter().zip(&last).zip(&before).map(|((y, a), b)| (y - a.max(*b)).max(0.0)).sum::<f64>() / bins as f64;
        }
        std::mem::swap(&mut before, &mut last);
        last.copy_from_slice(&spectrum);
    }
    (score, energy)
}

/// The first sample of an attack in `x[from..to]`: the first clearly above the loudest of the
/// `lead` samples before, with how much the attack stands out (peak over that level). None if
/// nothing in the range is louder than what came before.
fn attack_start(x: &[f32], from: usize, to: usize, lead: usize) -> Option<(usize, f64)> {
    let peak_of = |a: usize, b: usize| x[a.min(x.len())..b.min(x.len())].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let background = peak_of(from.saturating_sub(lead), from);
    let peak = peak_of(from, to);
    if peak <= background || peak == 0.0 {
        return None;
    }
    let threshold = background + 0.2 * (peak - background);
    let at = (from..to.min(x.len())).find(|&i| x[i].abs() > threshold)?;
    let contrast = if background > 0.0 { f64::from(peak / background) } else { f64::INFINITY };
    Some((at, contrast))
}

/// An in-place radix-2 FFT of one size.
struct Fft {
    n: usize,
    /// cos and sin of `-2πk/n` for k in 0..n/2.
    twiddles: Vec<(f64, f64)>,
}

impl Fft {
    fn new(n: usize) -> Self {
        let twiddles = (0..n / 2)
            .map(|k| {
                let a = -std::f64::consts::TAU * k as f64 / n as f64;
                (a.cos(), a.sin())
            })
            .collect();
        Self { n, twiddles }
    }

    fn run(&self, re: &mut [f64], im: &mut [f64]) {
        let n = self.n;
        let bits = n.trailing_zeros();
        for i in 0..n {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let stride = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (c, s) = self.twiddles[k * stride];
                    let (a, b) = (start + k, start + k + len / 2);
                    let tr = re[b] * c - im[b] * s;
                    let ti = re[b] * s + im[b] * c;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 44_100.0;

    /// A deterministic noise source in -1..1.
    struct Noise(u64);

    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 23) as f32 - 1.0
        }
    }

    fn ms(t: f64) -> usize {
        (t * 1e-3 * SR).round() as usize
    }

    /// Adds a decaying noise burst at `at` (frames), `level` peak, `decay_ms` time constant.
    fn burst(x: &mut [f32], at: usize, level: f32, decay_ms: f64, noise: &mut Noise) {
        for (i, v) in x[at..].iter_mut().enumerate().take(ms(decay_ms * 6.0)) {
            *v += level * noise.next() * (-(i as f64) / (decay_ms * 1e-3 * SR)).exp() as f32;
        }
    }

    /// Adds a kick: a falling sine with a click.
    fn kick(x: &mut [f32], at: usize, level: f32) {
        let mut phase = 0.0f64;
        for (i, v) in x[at..].iter_mut().enumerate().take(ms(250.0)) {
            let t = i as f64 / SR;
            phase += std::f64::consts::TAU * (50.0 + 120.0 * (-t / 0.03).exp()) / SR;
            *v += level * (phase.sin() * (-t / 0.08).exp()) as f32;
        }
    }

    fn sample(x: Vec<f32>) -> SampleData {
        SampleData::new(vec![x], SR)
    }

    /// Checks each expected hit is found at most `early` ms before it and not after it, and that
    /// nothing else is found.
    fn check(found: &[usize], hits: &[usize], early: f64) {
        assert_eq!(found[0], 0);
        // A hit in the first 40 ms is part of the first slice.
        let hits: Vec<usize> = hits.iter().copied().filter(|&h| h >= ms(40.0)).collect();
        let found = &found[1..];
        assert_eq!(found.len(), hits.len(), "found {found:?}, wanted {hits:?}");
        for (f, h) in found.iter().zip(&hits) {
            assert!(*f <= *h && *f + ms(early) >= *h, "found {f} for a hit at {h}");
        }
    }

    #[test]
    fn transients_find_bursts_and_clicks_at_any_level_just_before_they_start() {
        let mut noise = Noise(1);
        let mut x = vec![0.0f32; ms(3000.0)];
        let hits = [ms(200.0), ms(600.0), ms(1000.0), ms(1400.0), ms(1800.0), ms(2200.0)];
        let levels = [1.0, 0.3, 0.05, 0.01, 0.6, 0.15];
        for (&at, &level) in hits.iter().zip(&levels) {
            burst(&mut x, at, level, 30.0, &mut noise);
        }
        x[ms(2600.0)] = 0.5;
        x[ms(2600.0) + 1] = -0.4;
        let found = transients(&sample(x.clone()), 0.5);
        let mut all = hits.to_vec();
        all.push(ms(2600.0));
        check(&found, &all, 3.0);
        // The same in stereo, and with a little background noise.
        for v in x.iter_mut() {
            *v += 1e-4 * noise.next();
        }
        let stereo = SampleData::new(vec![x.clone(), x], SR);
        check(&transients(&stereo, 0.5), &all, 3.0);
    }

    #[test]
    fn transients_find_the_hits_of_a_loop_over_a_steady_bass() {
        let mut noise = Noise(2);
        // One bar at 120 BPM: kicks, snares, hats on eighths, over a held 80 Hz bass.
        let step = ms(250.0);
        let mut x: Vec<f32> = (0..8 * step).map(|i| 0.2 * (std::f64::consts::TAU * 80.0 * i as f64 / SR).sin() as f32).collect();
        let mut hits = Vec::new();
        for k in 0..8 {
            let at = k * step + ms(5.0);
            match k {
                0 | 5 => kick(&mut x, at, 0.9),
                2 | 6 => burst(&mut x, at, 0.6, 40.0, &mut noise),
                _ => {}
            }
            // The hat, a high-passed burst.
            let mut hat = vec![0.0f32; ms(60.0)];
            burst(&mut hat, 0, 0.25, 8.0, &mut noise);
            let mut last = 0.0;
            for (i, v) in hat.iter().enumerate() {
                x[at + i] += v - last;
                last = *v;
            }
            hits.push(at);
        }
        let found = transients(&sample(x), 0.5);
        check(&found, &hits, 4.0);
    }

    #[test]
    fn sensitivity_trades_quiet_hits_for_fewer_onsets() {
        let mut noise = Noise(3);
        let mut x = vec![0.0f32; ms(2000.0)];
        let loud = [ms(100.0), ms(600.0), ms(1100.0), ms(1600.0)];
        let ghosts = [ms(350.0), ms(850.0), ms(1350.0)];
        for &at in &loud {
            burst(&mut x, at, 0.9, 40.0, &mut noise);
        }
        for &at in &ghosts {
            burst(&mut x, at, 0.9 * 10f32.powf(-40.0 / 20.0), 40.0, &mut noise);
        }
        let s = sample(x);
        check(&transients(&s, 0.0), &loud, 3.0);
        let mut all: Vec<usize> = loud.iter().chain(&ghosts).copied().collect();
        all.sort();
        check(&transients(&s, 1.0), &all, 3.0);
        assert!(transients(&s, 0.5).len() >= 5);
    }

    #[test]
    fn onsets_are_at_least_forty_ms_apart() {
        let mut noise = Noise(4);
        let mut x = vec![0.0f32; ms(1000.0)];
        for k in 0..20 {
            burst(&mut x, ms(100.0 + 20.0 * k as f64), 0.5 + 0.02 * k as f32, 3.0, &mut noise);
        }
        let found = transients(&sample(x), 1.0);
        assert!(found.windows(2).all(|w| w[1] >= w[0] + ms(40.0)), "{found:?}");
        assert!(found.len() >= 6, "{found:?}");
    }

    #[test]
    fn empty_silent_and_steady_samples_have_one_slice() {
        assert_eq!(transients(&sample(vec![]), 0.5), [0]);
        assert_eq!(transients(&sample(vec![0.0; 50_000]), 0.5), [0]);
        assert_eq!(transients(&sample(vec![0.3; 50_000]), 1.0), [0]);
        let tone: Vec<f32> = (0..50_000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        assert_eq!(transients(&sample(tone), 1.0), [0]);
        assert_eq!(transients(&sample(vec![0.0; 100]), f32::NAN), [0]);
    }

    #[test]
    fn a_grid_cuts_evenly() {
        assert_eq!(grid(1000, 4), [0, 250, 500, 750]);
        assert_eq!(grid(1001, 3), [0, 333, 667]);
        assert_eq!(grid(1000, 0), [0]);
        assert_eq!(grid(3, 8), [0, 1, 2]);
        assert_eq!(grid(0, 4), [0]);
        assert_eq!(grid(usize::MAX, 2), [0, usize::MAX / 2]);
        assert_eq!(grid(1000, usize::MAX), (0..1000).collect::<Vec<_>>());
        assert_eq!(grid(0, usize::MAX), [0]);
    }

    #[test]
    fn the_tempo_of_whole_bars_is_found() {
        let of = |seconds: f64| guess_bpm(&SampleData::new(vec![vec![0.0; (seconds * SR).round() as usize]], SR));
        let near = |got: Option<f64>, want: f64| got.is_some_and(|g| (g - want).abs() < 0.01);
        assert!(near(of(2.0), 120.0), "one bar at 120");
        assert!(near(of(8.0), 120.0), "four bars at 120");
        assert!(near(of(4.0 * 60.0 / 95.0 * 2.0), 95.0), "two bars at 95");
        assert!(near(of(4.0 * 60.0 / 174.0), 174.0), "one bar at 174");
        assert!(near(of(3.0), 80.0), "80 or 160: the nearer the middle");
        assert!(near(of(4.0 * 60.0 / 88.0 * 2.0), 88.0));
        assert_eq!(of(0.1), None);
        assert_eq!(of(0.0), None);
        assert_eq!(of(200.0), None);
    }
}
