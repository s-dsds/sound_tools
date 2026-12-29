//! The frets as the coils hear them. They are steel in the same field, and a string that is thrown on them is heard
//! as a short bright knock before its note. Nothing goes back to the string.

use std::f64::consts::{PI, TAU};

/// Under this (Hz) a fret does not speak.
const FRET: f64 = 2600.0;
/// Metres per second of string that a newton on a fret is worth.
const NEWTON: f64 = 0.06;
/// No knock is worth more than this, in metres per second: the field gives no more.
const MOST: f64 = 1.5;
/// How long a string touches a fret, in seconds.
const TOUCH: f64 = 0.00015;
/// The blow and its bounces over the frets under it: when, in seconds, and how hard. Uneven, or they would be a tone.
#[rustfmt::skip]
const BOUNCES: [(f64, f64); 10] = [
    (0.0, 1.0), (0.00047, -0.85), (0.00121, 0.8), (0.00209, 0.72), (0.00284, -0.66),
    (0.00395, 0.55), (0.00518, -0.45), (0.00671, 0.36), (0.00853, 0.25), (0.01072, -0.15),
];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Clank {
    amount: f64,
    rate: f64,
    low: [f64; 2],
    follow: f64,
    /// Of the last blow, and samples since then.
    speed: f64,
    since: u32,
}

impl Clank {
    /// Silent until [`Clank::set`]. `rate`: of the strings.
    pub fn new(rate: f64) -> Self {
        Self { amount: 0.0, rate, low: [0.0; 2], follow: 1.0 - (-TAU * FRET / rate).exp(), speed: 0.0, since: 0 }
    }

    pub fn set(&mut self, amount: f64) {
        self.amount = amount;
        if amount == 0.0 {
            self.clear();
        }
    }

    #[inline(always)]
    pub fn on(&self) -> bool {
        self.amount > 0.0
    }

    /// A blow and its bounces are not over yet.
    pub fn busy(&self) -> bool {
        self.speed > 0.0
    }

    pub fn blow(&mut self, speed: f64) {
        if self.on() {
            (self.speed, self.since) = (speed, 0);
        }
    }

    /// One sample: `force` of the strings on the board in newtons, out in metres of string per sample.
    #[inline(always)]
    pub fn tick(&mut self, force: f64) -> f64 {
        let mut x = force * NEWTON;
        if self.speed > 0.0 {
            x += self.speed * self.bounce();
        }
        for low in &mut self.low {
            *low += (x - *low) * self.follow;
            x -= *low;
        }
        self.amount * x / (1.0 + x.abs() / MOST) / self.rate
    }

    fn bounce(&mut self) -> f64 {
        let t = f64::from(self.since) / self.rate;
        self.since += 1;
        if t > BOUNCES[BOUNCES.len() - 1].0 + TOUCH {
            self.speed = 0.0;
        }
        let one = |(at, hard): (f64, f64)| if (at..at + TOUCH).contains(&t) { hard * (PI * (t - at) / TOUCH).sin() } else { 0.0 };
        BOUNCES.into_iter().map(one).sum()
    }

    /// Nothing smaller than a number should be is carried along.
    pub fn settle(&mut self) {
        self.low.iter_mut().filter(|low| low.abs() < 1e-15).for_each(|low| *low = 0.0);
    }

    pub fn clear(&mut self) {
        (self.low, self.speed, self.since) = ([0.0; 2], 0.0, 0);
    }
}

#[cfg(test)]
mod tests {
    use crate::{Pluck, Rig, Strike, StringSpec, StringVoice, Support, Tip};

    fn strings() -> Vec<StringSpec> {
        (0..4).map(|s| StringSpec::for_bass(3, s)).collect()
    }
    fn render(rate: f64, set: impl Fn(&mut Rig), act: impl Fn(&mut Rig)) -> Vec<f32> {
        let mut rig = Rig::new(&strings(), &Support::SOLID_BASS, rate);
        set(&mut rig);
        act(&mut rig);
        let (mut heard, mut bridge) = (vec![0.0; (0.5 * rate) as usize], vec![0.0; (0.5 * rate) as usize]);
        rig.process(&mut heard, &mut bridge);
        heard
    }
    fn thump(v: &mut StringVoice) {
        v.strike(&Strike { place: 0.28, strength: 0.4, hard: 0.85 });
    }

    #[test]
    fn without_it_everything_is_the_same_to_the_last_bit() {
        let plain = render(48_000.0, |_| {}, |r| thump(r.string(0)));
        let off = render(48_000.0, |r| r.set_clank(0.0), |r| {
            thump(r.string(0));
            r.clack(5.0);
        });
        assert!(plain.iter().zip(&off).all(|(a, b)| a.to_bits() == b.to_bits()));
    }

    #[test]
    fn a_blow_is_short_and_bright_and_leaves_nothing() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let x = render(rate, |r| r.set_clank(1.0), |r| r.clack(1.5));
            let peak = |from: f64, to: f64| x[(from * rate) as usize..(to * rate) as usize].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak(0.0, 0.01) > 0.01 && peak(0.0, 0.01) < 1.0, "{rate}: {}", peak(0.0, 0.01));
            assert!(peak(0.03, 0.5) < 1e-3 * peak(0.0, 0.01), "{rate}: {}", peak(0.03, 0.5));
            let band = |lo, hi| crate::analysis::band_db(&x, rate, 0, 1024, lo, hi);
            assert!(band(2000.0, 7000.0) > band(40.0, 1000.0) + 15.0, "{rate}");
        }
    }

    #[test]
    fn silence_stays_silence_and_nonsense_does_nothing() {
        let x = render(48_000.0, |r| r.set_clank(1.0), |r| r.clack(f64::NAN));
        assert!(x.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn however_hard_it_stays_in_bounds() {
        let x = render(48_000.0, |r| r.set_clank(1.0), |r| {
            r.string(3).pluck(&Pluck { place: 0.2, strength: 1.0, angle: 1.45, tip: Tip::FINGERTIP, ring_on: 0.0 });
            r.clack(20.0);
        });
        assert!(x.iter().all(|v| v.is_finite() && v.abs() < 4.0));
    }
}
