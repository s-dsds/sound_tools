//! One-pole smoothing.

/// Per-sample coefficient of a one-pole lowpass with time constant `seconds`: the fraction of
/// the remaining distance covered each sample. 1 (immediate) for zero or negative times.
pub fn coef(seconds: f64, sample_rate: f64) -> f64 {
    let samples = seconds * sample_rate;
    if samples > 0.0 {
        1.0 - (-1.0 / samples).exp()
    } else {
        1.0
    }
}

/// One step of `value` towards `target` by `coef` of the distance. Lands exactly on the target
/// once within `snap` of it, so a smoothed value really reaches its destination.
#[inline]
pub fn follow(value: f64, target: f64, coef: f64, snap: f64) -> f64 {
    let next = value + (target - value) * coef;
    if (target - next).abs() <= snap {
        target
    } else {
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coef_covers_63_percent_in_one_time_constant() {
        let k = coef(0.01, 48_000.0);
        let mut v = 0.0;
        for _ in 0..480 {
            v = follow(v, 1.0, k, 0.0);
        }
        assert!((v - (1.0 - (-1.0f64).exp())).abs() < 1e-9, "{v}");
        assert_eq!(coef(0.0, 48_000.0), 1.0);
        assert_eq!(coef(-1.0, 48_000.0), 1.0);
    }

    #[test]
    fn follow_lands_exactly_on_its_target() {
        let k = coef(0.003, 48_000.0);
        let mut v = 0.5;
        let mut steps = 0;
        while v != 1.0 {
            v = follow(v, 1.0, k, 1e-6);
            steps += 1;
            assert!(steps < 10_000);
        }
        assert!(steps > 100, "smooth, not a jump: {steps}");
        assert_eq!(follow(1.0, 1.0, k, 1e-6), 1.0);
    }
}
