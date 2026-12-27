//! The loops over samples. All of them measure on the way, in lanes, so that the compiler can use vectors.

use crate::ramp::Ramp;

const LANES: usize = 8;

/// Goes through both and returns the greatest absolute value of what `each` returns.
#[inline(always)]
fn both(into: &mut [f32], from: &[f32], mut each: impl FnMut(&mut f32, f32) -> f32) -> f32 {
    let mut peaks = [0.0f32; LANES];
    let mut see = |lane: usize, value: f32| peaks[lane] = if value.abs() > peaks[lane] { value.abs() } else { peaks[lane] };
    let (mut into, from) = (into.chunks_exact_mut(LANES), from.chunks_exact(LANES));
    let rest = from.remainder();
    for (into, from) in into.by_ref().zip(from) {
        for lane in 0..LANES {
            see(lane, each(&mut into[lane], from[lane]));
        }
    }
    for (into, from) in into.into_remainder().iter_mut().zip(rest) {
        see(0, each(into, *from));
    }
    peaks.into_iter().fold(0.0, f32::max)
}

/// Adds `from` times the gain, or writes it if `first`. Both are of the same length. Returns the peak of what came.
pub(crate) fn add(into: &mut [f32], from: &[f32], gain: f32, first: bool) -> f32 {
    if first {
        both(into, from, |into, from| {
            *into = from * gain;
            *into
        })
    } else {
        both(into, from, |into, from| {
            let value = from * gain;
            *into += value;
            value
        })
    }
}

/// The same with a gain that is on its way.
pub(crate) fn add_moving(into: &mut [f32], from: &[f32], gain: &mut Ramp, first: bool) -> f32 {
    if first {
        into.fill(0.0);
    }
    let mut peak = 0.0f32;
    for (into, from) in into.iter_mut().zip(from) {
        let value = from * gain.next();
        *into += value;
        peak = peak.max(value.abs());
    }
    peak
}

pub(crate) fn peak(samples: &[f32]) -> f32 {
    let mut peaks = [0.0f32; LANES];
    let chunks = samples.chunks_exact(LANES);
    let rest = chunks.remainder().iter().fold(0.0f32, |peak, value| peak.max(value.abs()));
    for chunk in chunks {
        for lane in 0..LANES {
            peaks[lane] = if chunk[lane].abs() > peaks[lane] { chunk[lane].abs() } else { peaks[lane] };
        }
    }
    peaks.into_iter().fold(rest, f32::max)
}

/// Writes 0 over everything that is not a number or infinite, and returns the peak and whether there was any of it.
pub(crate) fn clean(samples: &mut [f32]) -> (f32, bool) {
    // Only what is not finite makes a difference of itself that is not 0.
    let mut wrong = [0.0f32; LANES];
    let mut chunks = samples.chunks_exact(LANES);
    for chunk in chunks.by_ref() {
        for lane in 0..LANES {
            wrong[lane] += chunk[lane] - chunk[lane];
        }
    }
    let wrong = wrong.iter().chain(chunks.remainder()).any(|value| !value.is_finite());
    if wrong {
        samples.iter_mut().filter(|sample| !sample.is_finite()).for_each(|sample| *sample = 0.0);
    }
    (peak(samples), wrong)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Long enough for some whole vectors and a rest.
    fn wave() -> Vec<f32> {
        (0..45).map(|i| ((i * 37 % 41) as f32 - 20.0) / 32.0).collect()
    }

    #[test]
    fn adding_is_exact_at_every_place_and_measures_only_what_came() {
        let from = wave();
        for loudest in 0..from.len() {
            let mut from = from.clone();
            from[loudest] = -3.0;
            let mut into = vec![9.0; 45];
            assert_eq!(add(&mut into, &from, 0.5, true), 1.5);
            assert_eq!(add(&mut into, &from, 2.0, false), 6.0);
            (0..45).for_each(|i| assert_eq!(into[i], from[i] * 0.5 + from[i] * 2.0));
            assert_eq!(peak(&from), 3.0);
        }
    }

    #[test]
    fn a_gain_on_its_way_ends_where_a_still_one_goes_on() {
        let (from, mut into) = (vec![1.0; 6], vec![9.0; 6]);
        let mut gain = Ramp::still(0.0, 4);
        gain.go(1.0);
        assert_eq!(add_moving(&mut into, &from, &mut gain, true), 1.0);
        assert_eq!(into, [0.25, 0.5, 0.75, 1.0, 1.0, 1.0]);
        add_moving(&mut into, &from, &mut gain, false);
        assert_eq!(into, [1.25, 1.5, 1.75, 2.0, 2.0, 2.0]);
    }

    #[test]
    fn whatever_is_not_finite_is_taken_out_wherever_it_is_and_the_rest_stays() {
        for at in 0..45 {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let mut samples = wave();
                samples[at] = bad;
                assert_eq!(clean(&mut samples), (peak(&samples), true));
                let mut expected = wave();
                expected[at] = 0.0;
                assert_eq!(samples, expected);
            }
        }
        assert_eq!(clean(&mut [f32::MAX; 20]), (f32::MAX, false), "loud, but a number");
        assert_eq!(clean(&mut []), (0.0, false));
    }
}
