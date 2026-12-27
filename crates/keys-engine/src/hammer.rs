//! The blow: a small mass with a springy, lossy tip that flies into a bar and bounces off.
//!
//! The force is that of Hunt and Crossley (1975), F = K c^a (1 + m dc/dt) for a tip pressed in by c,
//! which measurements of piano hammers and models of this instrument's neoprene tips both use. A
//! harder blow presses further into the tip, where it is stiffer: it stays for a shorter time and
//! wakes higher overtones. Nothing else makes the tone follow the touch.

/// A tip: how heavy the hammer is, and how it meets a bar.
#[derive(Clone, Copy, Debug)]
pub struct Tip {
    /// kg.
    pub mass: f64,
    /// a above.
    pub power: f64,
    /// Seconds it stays on something of mass `against` when it comes at `speed` mm/s.
    pub stay: f64,
    pub against: f64,
    pub speed: f64,
    /// 0..1, how much is lost in the tip.
    pub loss: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Hammer {
    /// Position and speed, mm and mm/s, from where the bar rests.
    y: f64,
    v: f64,
    mass: f64,
    stiff: f64,
    power: f64,
    lossy: f64,
    /// Seconds until it is caught, whatever it does.
    left: f64,
    pub flying: bool,
}

impl Hammer {
    /// Starts it at the surface of the bar, `y` mm, with `speed` mm/s.
    pub fn throw(tip: &Tip, y: f64, speed: f64) -> Self {
        // For a spring of this kind the contact lasts I c / v, with c the deepest it is pressed in and
        // I the integral 2 / sqrt(1 - u^(a+1)) over u = 0..1: 2.94 for a = 1.5, 2.66 for a = 2.8.
        let p = tip.power;
        let mass = 1.0 / (1.0 / tip.mass + 1.0 / tip.against);
        let deep = tip.stay * tip.speed / (2.0 + 1.41 / p);
        let stiff = 0.5 * (p + 1.0) * mass * tip.speed.powi(2) / deep.powf(p + 1.0);
        Self { y, v: speed, mass: tip.mass, stiff, power: p, lossy: 1.5 * tip.loss / tip.speed, left: 6.0 * tip.stay + 0.004, flying: true }
    }

    /// Force on a bar whose surface is at `y` and moves at `v`, in kg mm/s²; moves the hammer on by `dt`.
    #[inline]
    pub fn push(&mut self, y: f64, v: f64, dt: f64) -> f64 {
        let deep = self.y - y;
        let closing = self.v - v;
        self.left -= dt;
        if self.left < 0.0 || (deep <= 0.0 && closing <= 0.0) {
            self.flying = false;
            return 0.0;
        }
        let force = if deep > 0.0 { self.stiff * deep.powf(self.power) * (1.0 + self.lossy * closing).max(0.0) } else { 0.0 };
        self.v -= force / self.mass * dt;
        self.y += self.v * dt;
        force
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIP: Tip = Tip { mass: 0.011, power: 2.8, stay: 0.002, against: 1e3, speed: 1000.0, loss: 0.0 };

    /// Seconds on a wall, and the speed it comes back with.
    fn bounce(tip: &Tip, speed: f64) -> (f64, f64) {
        let mut h = Hammer::throw(tip, 0.0, speed);
        let (dt, mut n) = (1.0 / 96_000.0, 0);
        while h.flying {
            h.push(0.0, 0.0, dt);
            n += 1;
        }
        (f64::from(n) * dt, -h.v)
    }

    #[test]
    fn a_tip_stays_as_long_as_told_and_shorter_when_it_comes_faster() {
        let (time, back) = bounce(&TIP, 1000.0);
        assert!((time - 0.002).abs() < 1.5e-4, "{time}");
        assert!((back - 1000.0).abs() < 20.0, "nothing lost: {back}");
        // T goes with speed to the power (1 - a) / (1 + a).
        let ratio = bounce(&TIP, 100.0).0 / time;
        assert!((ratio - 10f64.powf(1.8 / 3.8)).abs() < 0.15, "{ratio}");
        assert!(bounce(&Tip { loss: 0.4, ..TIP }, 1000.0).1 < 800.0);
    }
}
