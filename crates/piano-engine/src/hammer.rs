//! The blow: a small mass with felt on it that flies into the strings, is pressed in, and thrown back.
//!
//! The felt pushes back with F = K c^p for a depth c, more on the way in than on the way out, as
//! measurements of piano hammers found: pressed further in it is harder. A harder blow is therefore a
//! shorter one with a steeper front, and wakes higher partials. Nothing else makes the tone follow the touch.

/// How a hammer is made.
#[derive(Clone, Copy, Debug)]
pub struct Felt {
    /// kg.
    pub mass: f64,
    /// p above.
    pub power: f64,
    /// Seconds it stays on a wall when it comes at `speed` m/s.
    pub stay: f64,
    pub speed: f64,
    /// 0..1: how much of the push is lost on the way out.
    pub loss: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Hammer {
    /// How far the felt reaches past the string (m; less than nothing: off it), and the hammer's speed.
    deep: f64,
    speed: f64,
    mass: f64,
    stiff: f64,
    power: f64,
    lossy: f64,
    /// Seconds until it is caught.
    left: f64,
    pub flying: bool,
}

/// A hammer this far from the string, and leaving, is gone: m.
const AWAY: f64 = 6e-4;

impl Hammer {
    pub fn throw(felt: &Felt, speed: f64) -> Self {
        // On a spring of this kind the contact lasts I c / v, with c the deepest it is pressed in and I the
        // integral 2 / sqrt(1 - u^(p+1)) over u from 0 to 1, within a hundredth (2 + 1.41 / p).
        let p = felt.power;
        let deep = felt.stay * felt.speed / (2.0 + 1.41 / p);
        let stiff = 0.5 * (p + 1.0) * felt.mass * felt.speed.powi(2) / deep.powf(p + 1.0);
        Self { deep: 0.0, speed, mass: felt.mass, stiff, power: p, lossy: felt.loss / speed.max(0.05), left: 0.014, flying: true }
    }

    /// The force in newtons over the next `dt` seconds on a string that moves at `string` m/s by itself and gives
    /// way by `give` m/s for every newton held that long. Solved for the middle of the step, so it is stable
    /// however hard the felt and loses nothing by itself.
    #[inline]
    pub fn push(&mut self, string: f64, give: f64, dt: f64) -> f64 {
        self.left -= dt;
        let closing = self.speed - string;
        let half = self.deep + 0.5 * closing * dt;
        if half <= 0.0 {
            self.deep += closing * dt;
            if self.left < 0.0 || (closing < 0.0 && self.deep < -AWAY) {
                self.flying = false;
            }
            return 0.0;
        }
        let stiff = self.stiff * (1.0 + self.lossy * closing).clamp(0.05, 3.0);
        let way = 0.25 * dt * (dt / self.mass + give);
        // way * F(c) + c = half: rises and bends upward, so from above every step stays above the answer.
        let mut c = half;
        for _ in 0..20 {
            let f = stiff * c.powf(self.power - 1.0);
            let off = c + way * f * c - half;
            let step = off / (1.0 + way * self.power * f);
            c -= step;
            if step < 1e-5 * half {
                break;
            }
        }
        let force = stiff * c.max(0.0).powf(self.power);
        self.deep = 2.0 * c - self.deep;
        self.speed -= force / self.mass * dt;
        if self.left < 0.0 {
            self.flying = false;
        }
        force
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FELT: Felt = Felt { mass: 0.009, power: 2.5, stay: 0.002, speed: 2.0, loss: 0.0 };

    /// Seconds on a wall, the greatest force, and the speed it comes back with.
    fn bounce(felt: &Felt, speed: f64, rate: f64) -> (f64, f64, f64) {
        let mut h = Hammer::throw(felt, speed);
        let (mut n, mut most) = (0, 0.0f64);
        while h.flying {
            let f = h.push(0.0, 0.0, 1.0 / rate);
            n += usize::from(f > 0.0);
            most = most.max(f);
        }
        (n as f64 / rate, most, -h.speed)
    }

    #[test]
    fn a_harder_blow_is_a_shorter_one() {
        let (time, force, back) = bounce(&FELT, 2.0, 192_000.0);
        println!("{time:.5} s, {force:.0} N, back at {back:.2} m/s");
        assert!((time - 0.002).abs() < 1.5e-4 && (back - 2.0).abs() < 0.1);
        let (soft, less, _) = bounce(&FELT, 0.4, 192_000.0);
        // The time goes with the speed to the power (1 - p) / (1 + p).
        assert!((soft / time - 5f64.powf(1.5 / 3.5)).abs() < 0.1, "{}", soft / time);
        assert!(less < force / 5.0);
        assert!(bounce(&Felt { loss: 0.4, ..FELT }, 2.0, 192_000.0).2 < 1.7, "felt keeps some");
    }

    #[test]
    fn the_blow_is_the_same_at_any_rate_even_when_it_is_very_short() {
        let short = Felt { stay: 0.0004, ..FELT };
        let (time, force, _) = bounce(&short, 5.0, 384_000.0);
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let (t, f, back) = bounce(&short, 5.0, rate);
            assert!((t - time).abs() < 2.5 / rate + 0.1 * time && (f / force - 1.0).abs() < 0.15 && back < 5.01, "{rate}: {t} {f} {back}, {time} {force}");
        }
    }
}
