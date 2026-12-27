//! Levels: gain, normalising, fades, drawn envelopes, DC, inverting, silencing.

use crate::{from_db, measure, to_db, Cancelled, Channels, Progress, Sound};
use std::ops::Range;

/// What happens to samples that end up above full scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Over {
    /// Cut off flat, as the old trackers' amplifier did: the quick way to a distorted kick.
    #[default]
    Clip,
    /// Rounded off from about -3 dB on, never quite reaching full scale.
    Soft,
    /// Left as they are; a sound in floats can hold them.
    Leave,
}

/// Where the soft clip starts to bend.
const KNEE: f32 = 0.7;

impl Over {
    #[inline]
    pub(crate) fn hold(self, v: f32) -> f32 {
        match self {
            Self::Clip => v.clamp(-1.0, 1.0),
            Self::Soft if v.abs() > KNEE => (KNEE + (1.0 - KNEE) * ((v.abs() - KNEE) / (1.0 - KNEE)).tanh()).copysign(v),
            _ => v,
        }
    }
}

/// The way a level goes from one value to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Curve {
    #[default]
    Linear,
    /// A quarter of a sine: two such fades across each other keep the power of unrelated sounds.
    EqualPower,
    /// Slow at both ends.
    Smooth,
    /// Even in dB: starts slowly, then rises fast. Sounds like a natural decay when fading out.
    Exponential,
    /// Rises fast at first and arrives slowly.
    Logarithmic,
}

impl Curve {
    /// The share of the way done at `t`, both 0 to 1; exactly 0 and 1 at the ends.
    pub fn at(self, t: f64) -> f64 {
        // The exponential covers 40 dB, shifted so that it reaches 0.
        let exponential = |t: f64| (100f64.powf(t) - 1.0) / 99.0;
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        match self {
            Self::Linear => t,
            Self::EqualPower => (t * std::f64::consts::FRAC_PI_2).sin(),
            Self::Smooth => t * t * (3.0 - 2.0 * t),
            Self::Exponential => exponential(t),
            Self::Logarithmic => 1.0 - exponential(1.0 - t),
        }
    }

    /// The level at `t` on the way from `from` to `to`; falling is the mirror image of rising.
    pub fn between(self, from: f64, to: f64, t: f64) -> f64 {
        if to >= from {
            from + (to - from) * self.at(t)
        } else {
            to + (from - to) * self.at(1.0 - t)
        }
    }
}

/// Makes the range louder or quieter by `db`. With [`Over::Clip`] and a lot of gain, a distortion.
pub fn gain(sound: &mut Sound, range: Range<usize>, channels: Channels, db: f64, over: Over) {
    scale(sound, range, channels, from_db(db), over);
}

fn scale(sound: &mut Sound, range: Range<usize>, channels: Channels, factor: f64, over: Over) {
    let factor = if factor.is_finite() { factor as f32 } else { 1.0 };
    for channel in sound.view_mut(range, channels) {
        for v in channel {
            *v = over.hold(*v * factor);
        }
    }
}

/// Brings the loudest sample of the range to `db` (0 is full scale), all channels by the same gain so
/// that the stereo image stays. Returns the gain in dB; silence is left alone.
pub fn normalise_peak(sound: &mut Sound, range: Range<usize>, channels: Channels, db: f64) -> f64 {
    let view = sound.view(range.clone(), channels);
    let peak = f64::from(view.iter().flat_map(|c| c.iter()).fold(0.0f32, |m, v| m.max(v.abs())));
    if peak == 0.0 || !peak.is_finite() || !db.is_finite() {
        return 0.0;
    }
    let factor = from_db(db) / peak;
    scale(sound, range, channels, factor, Over::Leave);
    to_db(factor)
}

/// Brings the loudness of the range to `lufs` (see [`measure::loudness`]; -14 is a common choice).
/// `over` says what happens to peaks that end up above full scale. Returns the gain in dB; silence is
/// left alone.
pub fn normalise_loudness(
    sound: &mut Sound,
    range: Range<usize>,
    channels: Channels,
    lufs: f64,
    over: Over,
    progress: Progress,
) -> Result<f64, Cancelled> {
    let Some(now) = measure::loudness(sound, range.clone(), channels, progress)? else { return Ok(0.0) };
    if !lufs.is_finite() {
        return Ok(0.0);
    }
    gain(sound, range, channels, lufs - now, over);
    Ok(lufs - now)
}

/// Fades in over the range: the first frame is silent, the last one untouched.
pub fn fade_in(sound: &mut Sound, range: Range<usize>, channels: Channels, curve: Curve) {
    ramp(sound, range, channels, 0.0, 1.0, curve);
}

/// Fades out over the range: the first frame is untouched, the last one silent.
pub fn fade_out(sound: &mut Sound, range: Range<usize>, channels: Channels, curve: Curve) {
    ramp(sound, range, channels, 1.0, 0.0, curve);
}

/// Goes from one gain (a factor, 1 is unchanged) to another over the range, reaching both exactly.
pub fn ramp(sound: &mut Sound, range: Range<usize>, channels: Channels, from: f64, to: f64, curve: Curve) {
    let range = sound.clamp(range);
    let steps = range.len().saturating_sub(1);
    for channel in sound.view_mut(range, channels) {
        if let [only] = channel {
            // One frame cannot do both ends: the quieter one.
            *only *= from.min(to) as f32;
            continue;
        }
        glide(channel, 0, steps, from, to, curve);
    }
}

/// Multiplies `x` by a gain on its way from `from` to `to`; `x[0]` is `first` frames on the way of `steps`.
fn glide(x: &mut [f32], first: usize, steps: usize, from: f64, to: f64, curve: Curve) {
    // The curve itself in at most 4096 places, straight lines between them: less than 24 bits can show.
    let stride = (steps / 4096).max(1);
    let gain = |i: usize| curve.between(from, to, i as f64 / steps.max(1) as f64);
    let mut at = first;
    let mut rest = x;
    while !rest.is_empty() {
        // The last frame, where the way ends, stands alone.
        let corner = if at < steps { at / stride * stride } else { at };
        let next = if at < steps { (corner + stride).min(steps) } else { at + 1 };
        let (a, b) = (gain(corner), gain(next));
        let (now, later) = rest.split_at_mut((next - at).min(rest.len()));
        let slope = (b - a) / (next - corner) as f64;
        now.iter_mut().enumerate().for_each(|(i, v)| *v *= (a + slope * (at - corner + i) as f64) as f32);
        (at, rest) = (next, later);
    }
}

/// A corner of a drawn gain envelope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GainPoint {
    /// Counted from the start of the sound.
    pub frame: usize,
    /// A factor: 1 is unchanged.
    pub gain: f64,
    /// The way to the next point.
    pub curve: Curve,
}

/// Applies a drawn gain envelope to the range. Before the first point its gain holds, and after the
/// last one that one's; two points on one frame make a step. Any order of points will do.
pub fn envelope(sound: &mut Sound, range: Range<usize>, channels: Channels, points: &[GainPoint]) {
    let range = sound.clamp(range);
    let mut points: Vec<GainPoint> = points.iter().copied().filter(|p| p.gain.is_finite()).collect();
    points.sort_by_key(|p| p.frame);
    let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) else { return };
    let start = range.start;
    for channel in sound.view_mut(range, channels) {
        // The parts of the range: before the points, between each two, and after them.
        let mut rest = channel;
        let mut at = start;
        let mut part = |to: usize, work: &dyn Fn(&mut [f32], usize)| {
            let len = to.saturating_sub(at).min(rest.len());
            let (now, later) = std::mem::take(&mut rest).split_at_mut(len);
            work(now, at);
            rest = later;
            at += len;
        };
        let hold = |x: &mut [f32], gain: f64| x.iter_mut().for_each(|v| *v *= gain as f32);
        part(first.frame, &|x, _| hold(x, first.gain));
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            part(b.frame, &|x, at| glide(x, at - a.frame, b.frame - a.frame, a.gain, b.gain, a.curve));
        }
        part(usize::MAX, &|x, _| hold(x, last.gain));
    }
}

/// Takes out a constant offset: each channel's mean over the range becomes 0. Returns the largest
/// offset that was removed.
pub fn remove_dc(sound: &mut Sound, range: Range<usize>, channels: Channels) -> f64 {
    let mut largest = 0.0f64;
    for channel in sound.view_mut(range, channels) {
        let mean = channel.iter().map(|v| f64::from(*v)).sum::<f64>() / channel.len().max(1) as f64;
        largest = largest.max(mean.abs());
        channel.iter_mut().for_each(|v| *v = (f64::from(*v) - mean) as f32);
    }
    largest
}

/// Turns the wave upside down.
pub fn invert(sound: &mut Sound, range: Range<usize>, channels: Channels) {
    sound.view_mut(range, channels).flatten().for_each(|v| *v = -*v);
}

/// Silences the range without changing the length.
pub fn silence(sound: &mut Sound, range: Range<usize>, channels: Channels) {
    sound.view_mut(range, channels).for_each(|c| c.fill(0.0));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals::*;

    const CURVES: [Curve; 5] = [Curve::Linear, Curve::EqualPower, Curve::Smooth, Curve::Exponential, Curve::Logarithmic];

    fn stereo(n: usize) -> Sound {
        Sound::new(vec![vec![0.5; n], vec![-0.25; n]], SR)
    }

    #[test]
    fn gain_changes_only_the_range_and_the_channels_asked_for() {
        let mut s = stereo(10);
        gain(&mut s, 2..4, Channels::RIGHT, 6.020_599_913, Over::Leave);
        assert_eq!(s.channels[0], [0.5; 10]);
        for (i, v) in s.channels[1].iter().enumerate() {
            let want = if (2..4).contains(&i) { -0.5 } else { -0.25 };
            assert!((v - want).abs() < 1e-6, "{i}: {v}");
        }
        // Ranges at the ends, beyond them, empty and inverted.
        let before = s.clone();
        for range in [10..20, 0..0, 10..10, std::ops::Range { start: 7, end: 3 }] {
            gain(&mut s, range, Channels::ALL, 40.0, Over::Leave);
        }
        assert_eq!(s, before);
        gain(&mut s, 9..99, Channels::LEFT, -200.0, Over::Clip);
        assert!(s.channels[0][9].abs() < 1e-9 && s.channels[0][8] == 0.5);
    }

    #[test]
    fn too_much_gain_clips_flat_bends_softly_or_is_left() {
        let run = |over| {
            let mut s = mono(sine(100.0, 0.5, 4410));
            gain(&mut s, 0..4410, Channels::ALL, 24.0, over);
            s.channels.remove(0)
        };
        let clipped = run(Over::Clip);
        assert!(clipped.iter().filter(|v| v.abs() == 1.0).count() > 3500, "mostly flat");
        let soft = run(Over::Soft);
        assert!(soft.iter().all(|v| v.abs() <= 1.0));
        assert!(soft.iter().zip(&clipped).all(|(s, c)| s.abs() <= c.abs() && (s - c).abs() < 0.31));
        // The bend is smooth: no jump in value where it starts.
        assert!((Over::Soft.hold(KNEE + 1e-4) - KNEE - 1e-4).abs() < 1e-6);
        assert_eq!(Over::Soft.hold(-0.6), -0.6);
        assert!(run(Over::Leave).iter().any(|v| v.abs() > 7.0));
    }

    #[test]
    fn normalising_reaches_the_peak_and_keeps_the_balance() {
        let mut s = stereo(100);
        let by = normalise_peak(&mut s, 0..100, Channels::ALL, -6.0);
        assert!((f64::from(s.channels[0][3]) - from_db(-6.0)).abs() < 1e-6);
        assert!((s.channels[1][3] / s.channels[0][3] + 0.5).abs() < 1e-6);
        assert!((by - (to_db(2.0) - 6.0)).abs() < 1e-6);
        let mut quiet = mono(vec![0.0; 5]);
        assert_eq!(normalise_peak(&mut quiet, 0..5, Channels::ALL, 0.0), 0.0);
        assert_eq!(quiet.channels[0], [0.0; 5]);
    }

    #[test]
    fn normalising_to_a_loudness_measures_that_loudness_afterwards() {
        let mut s = Sound::new(vec![music(1, 100_000), music(2, 100_000)], SR);
        let by = normalise_loudness(&mut s, 0..100_000, Channels::ALL, -12.0, Over::Leave, &|_| true).unwrap();
        assert!(by.abs() > 0.1);
        let now = measure::loudness(&s, 0..100_000, Channels::ALL, &|_| true).unwrap().unwrap();
        assert!((now + 12.0).abs() < 0.01, "{now}");
        let before = s.clone();
        assert_eq!(normalise_loudness(&mut s, 0..100_000, Channels::ALL, 0.0, Over::Leave, &|_| false), Err(Cancelled));
        assert_eq!(s, before);
    }

    #[test]
    fn fades_start_and_end_exactly_and_never_turn_back() {
        for curve in CURVES {
            let mut s = stereo(1000);
            fade_in(&mut s, 100..600, Channels::ALL, curve);
            let c = &s.channels[0];
            assert_eq!((c[99], c[100], c[599], c[600]), (0.5, 0.0, 0.5, 0.5), "{curve:?}");
            assert!(c[100..600].windows(2).all(|w| w[1] >= w[0]), "{curve:?}");
            let up: Vec<f32> = c[100..600].to_vec();
            let mut s = stereo(1000);
            fade_out(&mut s, 100..600, Channels::ALL, curve);
            let c = &s.channels[0];
            assert_eq!((c[99], c[100], c[599], c[600]), (0.5, 0.5, 0.0, 0.5), "{curve:?}");
            // Falling is rising backwards.
            assert!(c[100..600].iter().rev().zip(&up).all(|(a, b)| (a - b).abs() < 1e-6), "{curve:?}");
            assert_eq!(s.channels[1][599], 0.0);
        }
        // A long fade is worked out in fewer places, which must not show.
        let mut s = mono(vec![1.0; 1_000_003]);
        fade_out(&mut s, 0..1_000_003, Channels::ALL, Curve::Exponential);
        let exact = |i: usize| Curve::Exponential.at(1.0 - i as f64 / 1_000_002.0) as f32;
        let off = s.channels[0].iter().enumerate().map(|(i, v)| (v - exact(i)).abs()).fold(0.0, f32::max);
        assert!(off < 5e-7 && s.channels[0][1_000_002] == 0.0 && s.channels[0][0] == 1.0, "{off}");
        let halfway = |c: Curve| c.at(0.5);
        assert!((halfway(Curve::EqualPower) - 0.5f64.sqrt()).abs() < 1e-12);
        assert!(halfway(Curve::Exponential) < 0.1 && halfway(Curve::Logarithmic) > 0.9);
        let mut tiny = mono(vec![1.0, 1.0]);
        fade_in(&mut tiny, 0..1, Channels::ALL, Curve::Linear);
        fade_out(&mut tiny, 1..1, Channels::ALL, Curve::Linear);
        assert_eq!(tiny.channels[0], [0.0, 1.0]);
    }

    #[test]
    fn a_drawn_envelope_goes_through_its_points_and_holds_outside() {
        let point = |frame, gain| GainPoint { frame, gain, curve: Curve::Linear };
        let mut s = mono(vec![1.0; 12]);
        // Given out of order; two on frame 8 make a step.
        envelope(&mut s, 1..12, Channels::ALL, &[point(6, 0.0), point(2, 2.0), point(8, 1.0), point(8, 3.0)]);
        assert_eq!(s.channels[0], [1.0, 2.0, 2.0, 1.5, 1.0, 0.5, 0.0, 0.5, 3.0, 3.0, 3.0, 3.0]);
        let mut s = mono(vec![1.0; 6]);
        // Points outside the range still shape what is inside.
        envelope(&mut s, 2..4, Channels::ALL, &[point(0, 0.0), point(10, 1.0)]);
        assert!(off_by(&s.channels[0], &[1.0, 1.0, 0.2, 0.3, 1.0, 1.0]) < 1e-6);
        envelope(&mut s, 0..6, Channels::ALL, &[]);
        assert_eq!(s.channels[0][0], 1.0);
    }

    #[test]
    fn dc_goes_and_the_wave_stays() {
        let wave = sine(441.0, 0.5, 1000);
        let mut s = Sound::new(vec![wave.iter().map(|v| v + 0.2).collect(), wave.clone()], SR);
        assert!((remove_dc(&mut s, 0..1000, Channels::ALL) - 0.2).abs() < 1e-6);
        assert!(off_by(&s.channels[0], &wave) < 1e-6 && off_by(&s.channels[1], &wave) < 1e-6);
        assert_eq!(remove_dc(&mut s, 5..5, Channels::ALL), 0.0);
    }

    #[test]
    fn inverting_twice_gives_the_original_and_silence_is_silent() {
        let before = Sound::new(vec![music(1, 500), music(2, 500)], SR);
        let mut s = before.clone();
        invert(&mut s, 10..400, Channels::LEFT);
        assert_eq!(s.channels[0][20], -before.channels[0][20]);
        assert_eq!((s.channels[0][5], &s.channels[1]), (before.channels[0][5], &before.channels[1]));
        invert(&mut s, 10..400, Channels::LEFT);
        assert_eq!(s, before);
        silence(&mut s, 490..1000, Channels::ALL);
        assert!(s.channels.iter().all(|c| c[490..].iter().all(|v| *v == 0.0) && c[489] != 0.0));
        assert_eq!(s.frames(), 500);
    }
}
