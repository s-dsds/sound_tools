//! Pictures of a synthesized drum for the editor: its waveform, and how its spectrum moves over
//! time, from one hit rendered offline.
//!
//! The hit is rendered at the lowest rate a host plays at: the drums are made for that and up, so
//! the picture shows what is heard, although it needs nothing above 10 kHz. It is drawn over a
//! fixed span picked from a few round lengths, so making a sound shorter or longer shows as such
//! instead of the picture stretching to fit.

use drum_synth::{render, Hit, Sound};

/// Sample rate of the rendered hit.
pub const RATE: f64 = 44_100.0;
/// Longest hit rendered, in seconds.
pub const MAX_SECONDS: f64 = 2.0;
/// Columns of the waveform.
pub const COLUMNS: usize = 480;
/// Time steps of the spectrum.
pub const STEPS: usize = 96;
/// Frequency bands of the spectrum, evenly spaced in pitch from [`LOW_HZ`] to [`HIGH_HZ`].
pub const BANDS: usize = 36;
pub const LOW_HZ: f64 = 40.0;
pub const HIGH_HZ: f64 = 10_000.0;
/// Levels this far below the loudest point of the spectrum are drawn as nothing.
pub const RANGE_DB: f32 = 60.0;
/// Analysis window of the spectrum, in samples.
const WINDOW: usize = 1024;
/// The spans a picture can have, in seconds.
const SPANS: [f32; 5] = [0.25, 0.5, 1.0, 1.5, 2.0];

/// One hit of a sound, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct SynthPreview {
    pub sound: Sound,
    /// How long the hit sounds, in seconds (at most [`MAX_SECONDS`]).
    pub seconds: f32,
    /// The time the picture covers, in seconds: the hit, rounded up to a round length.
    pub span: f32,
    /// Lowest and highest value of the mono mix in each of [`COLUMNS`] equal parts of the span.
    pub wave: Vec<[f32; 2]>,
    /// The level of each band (lowest first) in each of [`STEPS`] equal parts of the span, from
    /// 0 ([`RANGE_DB`] or more below the loudest) to 1 (the loudest).
    pub spectrum: Vec<[f32; BANDS]>,
}

/// The shortest of the round spans that holds `seconds`.
pub fn span_for(seconds: f32) -> f32 {
    SPANS.iter().copied().find(|&s| seconds <= s).unwrap_or(SPANS[SPANS.len() - 1])
}

/// Renders one full-velocity hit of `sound` and draws it. Takes a few milliseconds (more for
/// long cymbals): call it away from the window's thread.
pub fn make(sound: &Sound) -> SynthPreview {
    let (left, right) = render(sound, Hit::default(), RATE, MAX_SECONDS);
    let mono: Vec<f32> = left.iter().zip(&right).map(|(l, r)| (l + r) * 0.5).collect();
    let seconds = mono.len() as f32 / RATE as f32;
    let span = span_for(seconds);
    let frames = (f64::from(span) * RATE) as usize;
    SynthPreview { sound: *sound, seconds, span, wave: wave(&mono, frames), spectrum: spectrum(&mono, frames) }
}

/// Min and max of `mono` in [`COLUMNS`] parts of its first `frames` frames (silence past its end).
fn wave(mono: &[f32], frames: usize) -> Vec<[f32; 2]> {
    (0..COLUMNS)
        .map(|c| {
            let a = c * frames / COLUMNS;
            let b = ((c + 1) * frames / COLUMNS).max(a + 1);
            let part = &mono[a.min(mono.len())..b.min(mono.len())];
            if part.is_empty() {
                [0.0, 0.0]
            } else {
                part.iter().fold([f32::MAX, f32::MIN], |[lo, hi], &v| [lo.min(v), hi.max(v)])
            }
        })
        .collect()
}

/// The band edges, in FFT bins of [`WINDOW`] samples at [`RATE`].
fn band_bins() -> [(usize, usize); BANDS] {
    let bin_hz = RATE / WINDOW as f64;
    let ratio = (HIGH_HZ / LOW_HZ).powf(1.0 / BANDS as f64);
    std::array::from_fn(|b| {
        let lo = LOW_HZ * ratio.powi(b as i32);
        let hi = lo * ratio;
        let first = (lo / bin_hz).round() as usize;
        let last = ((hi / bin_hz).round() as usize).max(first + 1);
        (first.max(1), last.min(WINDOW / 2).max(first.max(1) + 1))
    })
}

/// The level of each band over [`STEPS`] windows across the first `frames` frames of `mono`.
fn spectrum(mono: &[f32], frames: usize) -> Vec<[f32; BANDS]> {
    let bins = band_bins();
    let hann: Vec<f32> = (0..WINDOW).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WINDOW as f32).cos()).collect();
    let (mut re, mut im) = (vec![0.0f32; WINDOW], vec![0.0f32; WINDOW]);
    let mut power = vec![[0.0f32; BANDS]; STEPS];
    for (step, bands) in power.iter_mut().enumerate() {
        let centre = (step * 2 + 1) * frames / (STEPS * 2);
        let start = centre as isize - (WINDOW / 2) as isize;
        for i in 0..WINDOW {
            let at = start + i as isize;
            re[i] = usize::try_from(at).ok().and_then(|at| mono.get(at)).map_or(0.0, |v| v * hann[i]);
            im[i] = 0.0;
        }
        fft(&mut re, &mut im);
        for (band, &(first, last)) in bands.iter_mut().zip(&bins) {
            let sum: f32 = (first..last).map(|k| re[k] * re[k] + im[k] * im[k]).sum();
            *band = sum / (last - first) as f32;
        }
    }
    let loudest = power.iter().flatten().fold(0.0f32, |a, &b| a.max(b));
    if loudest <= 0.0 {
        return vec![[0.0; BANDS]; STEPS];
    }
    power
        .iter()
        .map(|bands| bands.map(|p| if p > 0.0 { (1.0 + 10.0 * (p / loudest).log10() / RANGE_DB).clamp(0.0, 1.0) } else { 0.0 }))
        .collect()
}

/// In-place radix-2 FFT; the length must be a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -std::f64::consts::TAU / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wi, wr) = (angle * k as f64).sin_cos();
                let (wr, wi) = (wr as f32, wi as f32);
                let (a, b) = (start + k, start + k + len / 2);
                let tr = re[b] * wr - im[b] * wi;
                let ti = re[b] * wi + im[b] * wr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drum_synth::{factory_sounds, Model};

    fn sound(name: &str) -> Sound {
        factory_sounds().into_iter().find(|(n, _)| *n == name).map(|(_, s)| s).unwrap()
    }

    /// The pitch-weighted middle band of the first quarter of a preview.
    fn centre_band(p: &SynthPreview) -> f32 {
        let (mut sum, mut weight) = (0.0, 0.0);
        for bands in &p.spectrum[..STEPS / 4] {
            for (b, level) in bands.iter().enumerate() {
                sum += b as f32 * level;
                weight += level;
            }
        }
        sum / weight
    }

    #[test]
    fn a_sine_lights_the_band_holding_its_frequency() {
        let hz = 1000.0;
        let mono: Vec<f32> = (0..RATE as usize).map(|i| (std::f64::consts::TAU * hz * i as f64 / RATE).sin() as f32).collect();
        let picture = spectrum(&mono, mono.len());
        let loudest = (0..BANDS).max_by(|&a, &b| picture[STEPS / 2][a].total_cmp(&picture[STEPS / 2][b])).unwrap();
        let ratio = (HIGH_HZ / LOW_HZ).powf(1.0 / BANDS as f64);
        let (lo, hi) = (LOW_HZ * ratio.powi(loudest as i32), LOW_HZ * ratio.powi(loudest as i32 + 1));
        assert!(lo <= hz * 1.05 && hz <= hi * 1.05, "1 kHz landed in {lo:.0}..{hi:.0} Hz");
        assert!(picture[STEPS / 2][0] < 0.3, "far bands stay dark");
    }

    #[test]
    fn a_kick_sits_low_and_a_closed_hat_high() {
        let kick = make(&sound("Synth kick"));
        let hat = make(&sound("Synth closed hat"));
        assert!(centre_band(&kick) + 10.0 < centre_band(&hat), "{} vs {}", centre_band(&kick), centre_band(&hat));
        assert_eq!((kick.wave.len(), kick.spectrum.len()), (COLUMNS, STEPS));
        assert!(kick.wave.iter().any(|[lo, hi]| hi - lo > 0.1), "the kick is drawn");
    }

    #[test]
    fn the_span_is_the_shortest_round_length_holding_the_hit() {
        assert_eq!(span_for(0.07), 0.25);
        assert_eq!(span_for(0.25), 0.25);
        assert_eq!(span_for(0.6), 1.0);
        assert_eq!(span_for(9.0), 2.0);
        let hat = make(&sound("Synth closed hat"));
        assert!(hat.seconds < hat.span && hat.span == 0.25, "{} in {}", hat.seconds, hat.span);
        let crash = make(&Sound::new(Model::Cymbal));
        assert_eq!(crash.span, 2.0);
        assert!(crash.seconds <= MAX_SECONDS as f32 + 0.02);
    }

    #[test]
    fn every_drum_of_every_kit_dies_away_in_its_picture() {
        for kit in drum_synth::kits() {
            for (name, sound) in kit.sounds {
                let p = make(&sound);
                let height = |part: &[[f32; 2]]| part.iter().fold(0.0f32, |m, [lo, hi]| m.max(hi - lo));
                let (whole, end) = (height(&p.wave), height(&p.wave[COLUMNS * 19 / 20..]));
                assert!(end < 0.25 * whole, "{} {name}: {end} at the end of {whole}", kit.name);
            }
        }
    }

    #[test]
    fn silence_draws_flat_and_dark() {
        let picture = spectrum(&[0.0; 100], 2205);
        assert!(picture.iter().flatten().all(|&l| l == 0.0));
        assert!(wave(&[], 100).iter().all(|c| *c == [0.0, 0.0]));
    }
}
