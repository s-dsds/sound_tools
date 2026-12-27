//! The flow through a narrow opening: lips or reed.
//!
//! Air goes through the slit as a jet that loses its energy inside (Bernoulli, no pressure
//! recovery), so the flow grows with the square root of the pressure difference:
//! `u = a * sign(d) * sqrt(|d|)`, `d = mouth - p`. What the flow does to the pressure behind the
//! slit, `p = history + z * u`, closes the loop at once, without a step of delay; the pair has one
//! solution, found here in closed form.

/// Flow through an opening `a` from `mouth` into a place whose pressure is `history + z * flow`.
#[inline]
pub fn flow(a: f64, mouth: f64, history: f64, z: f64) -> f64 {
    if a <= 0.0 {
        return 0.0;
    }
    // d + z a s sqrt(|d|) = drop, so with r = sqrt(|d|): r^2 + z a r = |drop|.
    let drop = mouth - history;
    let b = z * a;
    let c = drop.abs();
    // The form without a difference of near-equal numbers.
    let r = 2.0 * c / (b + (b * b + 4.0 * c).sqrt() + 1e-30);
    a * r * drop.signum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flow_satisfies_both_equations_in_either_direction() {
        for (a, mouth, history, z) in [(0.4, 1.0, 0.2, 0.5), (1.3, 0.1, 0.9, 2.0), (0.01, 3.0, -2.0, 0.1), (5.0, 1.0, 1.0 - 1e-9, 1.0)] {
            let u = flow(a, mouth, history, z);
            let d: f64 = mouth - (history + z * u);
            assert!((u - a * d.signum() * d.abs().sqrt()).abs() < 1e-9 * a.max(1.0), "{a} {mouth} {history} {z}: {u}");
        }
        assert_eq!(flow(-0.1, 1.0, 0.0, 1.0), 0.0, "a closed slit passes nothing");
        assert_eq!(flow(1.0, 0.5, 0.5, 1.0), 0.0);
    }
}
