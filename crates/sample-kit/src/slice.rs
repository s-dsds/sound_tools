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
use crate::spectrum::Spectrum;
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

/// Analysis frame length (rounded to a power of two) and how many frames overlap.
pub(crate) const FRAME: f64 = 0.023;
pub(crate) const OVERLAP: usize = 4;
/// Shortest time between two onsets.
pub(crate) const MIN_GAP: f64 = 0.040;
/// A slice starts this long before the attack it was found at.
pub(crate) const PRE_ROLL: f64 = 0.0015;
/// Frames on each side whose median the threshold follows (about 100 ms).
pub(crate) const MEDIAN_FRAMES: usize = 18;
/// Frames on each side an onset's score must be the highest of.
pub(crate) const PEAK_FRAMES: usize = 2;
/// Bins whose rises are multiplied together before taking one logarithm (each lane of four
/// takes eight values between 10^-8 and 1). Divides every bin count (128 to 4096).
const RISE_GROUP: usize = 32;
/// Frames tried for the loudest bin before the main pass: at most one in this many, or this
/// many.
const TOP_SEARCH: usize = 8;
const TOP_SEARCH_MIN: usize = 64;
/// Most threads scoring frames, and fewest frames worth a thread.
const MAX_WORKERS: usize = 8;
const WORKER_FRAMES: usize = 1024;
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
    let Some((score, energy)) = flux(&mono, n, hop, 50.0 + 30.0 * s, &|_| true) else { return onsets };
    let loudest = energy.iter().fold(0.0f64, |m, &v| m.max(v));
    if loudest <= 0.0 {
        return onsets;
    }

    // Peaks that stand out, loud enough, far enough apart.
    let margin = 2.0 + 10.0 * (1.0 - s).powf(1.5);
    let quietest = loudest * 10f64.powf(-(30.0 + 30.0 * s) / 10.0);
    let gap = (MIN_GAP * sr).round() as usize;
    let pre_roll = (PRE_ROLL * sr).round() as usize;
    let frames = score.len();
    let mut window: Vec<f64> = Vec::with_capacity(2 * MEDIAN_FRAMES + 1);
    let mut high: Vec<f32> = Vec::with_capacity(n + n / 2);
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
        let attack = attack_near(&mono, &mut high, k * hop, n);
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
    guess_bpm_of(sample.duration())
}

/// The same for a loop known only by its length in seconds.
pub fn guess_bpm_of(seconds: f64) -> Option<f64> {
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

/// The mono mix (the channel itself for a mono sample).
fn mono(sample: &SampleData) -> Cow<'_, [f32]> {
    let channels = sample.channels();
    if let [only] = channels {
        return Cow::Borrowed(&only[..sample.frames()]);
    }
    let scale = 1.0 / channels.len().max(1) as f32;
    let mut mix = vec![0.0f32; sample.frames()];
    for channel in channels {
        for (m, v) in mix.iter_mut().zip(channel) {
            *m += v;
        }
    }
    for m in &mut mix {
        *m *= scale;
    }
    Cow::Owned(mix)
}

/// Per frame of `n` samples every `hop`, centred on `k · hop`: the mean rise of its spectrum in
/// dB over the louder of the two frames before (bins floored `floor_db` below the loudest bin
/// of the whole sample), and its energy. The first frames are padded with silence before the
/// sample; the last ends at its end (the sample cut off would look like an attack). `go_on` is told
/// the share done, on this thread; None once it refuses.
pub(crate) fn flux(x: &[f32], n: usize, hop: usize, floor_db: f64, go_on: &dyn Fn(f64) -> bool) -> Option<(Vec<f64>, Vec<f64>)> {
    let frames = x.len().saturating_sub(n / 2) / hop + 1;
    let bins = n / 2;
    let mut spectrum = Spectrum::new(n);
    let mut power = vec![0.0f64; bins];

    // The floor follows the loudest bin of the whole sample. No bin of a frame is louder than
    // the square of the sum of its samples' magnitudes (the window is at most 1): the frames
    // with the highest bounds are tried first, until one cannot beat the loudest bin so far or
    // a share of the frames has been tried.
    let mut blocks: Vec<f64> = x.chunks(hop).map(|b| f64::from(b.iter().map(|v| v.abs()).sum::<f32>())).collect();
    blocks.resize(frames + OVERLAP, 0.0);
    // Frame k reads the blocks from k - OVERLAP / 2 (before the start: silence) on.
    let bound = |k: usize| {
        let sum: f64 = (k.saturating_sub(OVERLAP / 2)..k + OVERLAP / 2).map(|b| blocks[b]).sum();
        sum * sum
    };
    let mut order: Vec<(f64, usize)> = (0..frames).map(|k| (bound(k), k)).collect();
    let tried = (frames / TOP_SEARCH).max(TOP_SEARCH_MIN).min(frames);
    order.select_nth_unstable_by(tried - 1, |a, b| b.0.total_cmp(&a.0));
    order.truncate(tried);
    order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let mut top = 0.0f64;
    for &(most, k) in &order {
        // With room for rounding in the sums and the transform.
        if most * 1.01 < top {
            break;
        }
        spectrum.power(x, k * hop, &mut power);
        top = power.iter().fold(top, |m, &p| m.max(p));
    }
    drop(order);
    drop(blocks);

    // That is nearly always the loudest bin of all. When a frame has a louder one, every frame
    // is scored again with the floor it sets. The frames are shared out between threads; each
    // frame's score depends only on the sample, so not on how they are shared.
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(MAX_WORKERS)
        .min(frames.div_ceil(WORKER_FRAMES))
        .max(1);
    let share = frames.div_ceil(workers);
    let mut score = vec![0.0f64; frames];
    let mut energy = vec![0.0f64; frames];
    let stop = AtomicBool::new(false);
    // One thread's share, in parts between which it can be stopped.
    let work = |first: usize, top: f64, score: &mut [f64], energy: &mut [f64], go_on: &dyn Fn(f64) -> bool| {
        let (frames, mut loudest) = (score.len(), 0.0f64);
        for (k, (score, energy)) in score.chunks_mut(WORKER_FRAMES).zip(energy.chunks_mut(WORKER_FRAMES)).enumerate() {
            let done = k * WORKER_FRAMES;
            loudest = loudest.max(score_frames(x, n, hop, first + done, top, floor_db, score, energy));
            if !go_on((done + score.len()) as f64 / frames as f64) {
                stop.store(true, Ordering::Relaxed);
            }
            if stop.load(Ordering::Relaxed) {
                break;
            }
        }
        loudest
    };
    let mut run = |top: f64| {
        std::thread::scope(|scope| {
            let mut shares = score.chunks_mut(share).zip(energy.chunks_mut(share)).enumerate();
            let Some((_, (score, energy))) = shares.next() else { return 0.0 };
            let work = &work;
            let jobs: Vec<_> =
                shares.map(|(j, (score, energy))| scope.spawn(move || work(j * share, top, score, energy, &|_| true))).collect();
            // The first share on this thread.
            let loudest = work(0, top, score, energy, go_on);
            jobs.into_iter().map(|job| job.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).fold(loudest, f64::max)
        })
    };
    let loudest = run(top);
    if loudest > top && !stop.load(Ordering::Relaxed) {
        run(loudest);
    }
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    Some((score, energy))
}

/// Scores the frames from `first` on (as many as `score` holds) with the floor set by the
/// loudest bin `top`, and their energies. Returns the loudest bin among them.
#[allow(clippy::too_many_arguments)]
fn score_frames(x: &[f32], n: usize, hop: usize, first: usize, top: f64, floor_db: f64, score: &mut [f64], energy: &mut [f64]) -> f64 {
    let bins = n / 2;
    let floor = (top * 10f64.powf(-floor_db / 10.0)).max(1e-30);
    let mut spectrum = Spectrum::new(n);
    let (mut power, mut last, mut before) = (vec![0.0f64; bins], vec![0.0f64; bins], vec![0.0f64; bins]);
    // The two frames before the first, which its rise is measured over.
    for k in first.saturating_sub(2)..first {
        spectrum.power(x, k * hop, &mut power);
        std::mem::swap(&mut before, &mut last);
        last.copy_from_slice(&power);
    }
    let mut loudest = 0.0f64;
    for (i, (s, e)) in score.iter_mut().zip(energy.iter_mut()).enumerate() {
        spectrum.power(x, (first + i) * hop, &mut power);
        let (sum, most) = power.iter().fold((0.0f64, 0.0f64), |(s, m), &p| (s + p, m.max(p)));
        *e = sum;
        loudest = loudest.max(most);
        if first + i >= 2 {
            *s = rise(&power, &last, &before, floor, top);
        }
        std::mem::swap(&mut before, &mut last);
        last.copy_from_slice(&power);
    }
    loudest
}

/// The mean rise in dB of the bins of `power` over the louder of `last` and `before`, all
/// floored by `floor`. The sum of the rises is the dB of the product of the ratios: one
/// logarithm per group of bins, the values scaled by the loudest bin `top` so the products stay
/// in range.
fn rise(power: &[f64], last: &[f64], before: &[f64], floor: f64, top: f64) -> f64 {
    let scale = if top > 0.0 && top.is_finite() { 1.0 / top } else { 1.0 };
    let mut decibels = 0.0f64;
    for ((y, a), b) in power.chunks_exact(RISE_GROUP).zip(last.chunks_exact(RISE_GROUP)).zip(before.chunks_exact(RISE_GROUP)) {
        let (mut up, mut down) = ([1.0f64; 4], [1.0f64; 4]);
        for ((y, a), b) in y.chunks_exact(4).zip(a.chunks_exact(4)).zip(b.chunks_exact(4)) {
            for j in 0..4 {
                let held = (a[j].max(b[j]) + floor) * scale;
                up[j] *= ((y[j] + floor) * scale).max(held);
                down[j] *= held;
            }
        }
        let ratio = (up[0] * up[1]) * (up[2] * up[3]) / ((down[0] * down[1]) * (down[2] * down[3]));
        decibels += (10.0 * ratio.log10()).max(0.0);
    }
    decibels / power.len() as f64
}

/// Where the attack found in the frame of `n` samples centred on `centre` begins, in the signal or
/// its high frequencies, whichever shows it better. `high` is scratch space.
pub(crate) fn attack_near(x: &[f32], high: &mut Vec<f32>, centre: usize, n: usize) -> usize {
    let (from, to) = (centre.saturating_sub(n / 2), (centre + n / 2).min(x.len()));
    let plain = attack_start(x, from, to, n / 2);
    // The high-passed signal, just where it is looked at.
    let base = from.saturating_sub(n / 2);
    high.clear();
    high.extend((base..to).map(|i| x[i] - if i == 0 { 0.0 } else { x[i - 1] }));
    let sharp = attack_start(high, from - base, to - base, n / 2).map(|(at, contrast)| (at + base, contrast));
    [plain, sharp]
        .into_iter()
        .flatten()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(centre.saturating_sub(n / 4), |(at, _)| at)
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
    fn scores_do_not_depend_on_how_the_frames_are_shared_out() {
        let mut noise = Noise(6);
        let mut x = vec![0.0f32; ms(1500.0)];
        for k in 0..10 {
            burst(&mut x, ms(20.0 + 140.0 * k as f64), 0.1 + 0.08 * k as f32, 20.0, &mut noise);
        }
        let (n, hop) = (1024, 256);
        let frames = (x.len() - n / 2) / hop + 1;
        let whole = |top| {
            let (mut score, mut energy) = (vec![0.0; frames], vec![0.0; frames]);
            let loudest = score_frames(&x, n, hop, 0, top, 65.0, &mut score, &mut energy);
            (score, energy, loudest)
        };
        let (_, _, top) = whole(0.0);
        let (score, energy, _) = whole(top);
        assert!(score.iter().any(|&s| s > 1.0));
        for cuts in [vec![0, 1, frames], vec![0, 2, 3, 40, 41, frames], vec![0, frames / 2, frames]] {
            let (mut parts, mut energies) = (vec![0.0; frames], vec![0.0; frames]);
            for w in cuts.windows(2) {
                let loudest = score_frames(&x, n, hop, w[0], top, 65.0, &mut parts[w[0]..w[1]], &mut energies[w[0]..w[1]]);
                assert!(loudest <= top);
            }
            assert!(parts.iter().zip(&score).all(|(a, b)| a.to_bits() == b.to_bits()), "{cuts:?}");
            assert!(energies.iter().zip(&energy).all(|(a, b)| a.to_bits() == b.to_bits()), "{cuts:?}");
        }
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
