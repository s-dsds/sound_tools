//! What hits: a stick, a beater, a finger. It is a small mass that meets the drum through a spring
//! that hardens as it is squeezed and gives back a little less than it took. The drum moves under
//! it, so how long it stays, how sharp the blow is and whether it touches twice come out by themselves.

/// One thing that hits.
#[derive(Clone, Copy, Debug)]
pub struct Hitter {
    /// Kilograms at the point that lands.
    pub mass: f32,
    /// Newtons per metre when barely touching, and how fast that grows with the squeeze (N/m²).
    pub spring: f32,
    pub hardening: f32,
    /// Seconds per metre: how much stiffer it is going in than coming out.
    pub loss: f32,
    /// Metres per second when it lands.
    pub speed: f32,
    /// Newtons that keep pressing it on, and how long (seconds) until they have let go, which they
    /// do little by little: a foot that jumped off would be a second blow.
    pub press: f32,
    pub hold: f32,
}

/// A blow going on.
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    what: Hitter,
    /// How far it has come since it first touched, and how fast it goes.
    z: f32,
    v: f32,
    /// How deep the spring was squeezed a frame ago; negative if there was room.
    squeeze: f32,
    dt: f32,
    /// How far spring and drum give way in a frame per newton.
    give: f32,
    left: f32,
    /// Seconds since it touched, and since it last did.
    age: f32,
    away: f32,
    over: bool,
    /// How much of its speed what presses it on takes: see [`FOOT`].
    limp: f32,
    /// The force of the last frame.
    last: f32,
}

/// Newtons per metre per second that a foot takes for every newton with which it presses.
const FOOT: f32 = 5.0;

/// A stick that has been off the drum for so long (seconds) is back in the hand.
const GONE: f32 = 0.012;

/// Steps in a frame of a blow that lands on something that does not give: hard on hard is over in
/// a few frames, too few to tell its course.
const FINE: usize = 4;

impl Contact {
    /// A blow on something that does not give; for [`Contact::step_alone`].
    pub fn alone(what: Hitter, dt: f32) -> Self {
        Self::new(what, 0.0, dt / FINE as f32)
    }

    /// The mean force of the next frame.
    #[inline]
    pub fn step_alone(&mut self) -> f32 {
        (0..FINE).map(|_| self.step(0.0)).sum::<f32>() / FINE as f32
    }

    /// `drum_gives`: see [`super::bank::Bank::give`].
    pub fn new(what: Hitter, drum_gives: f32, dt: f32) -> Self {
        let give = drum_gives + dt * dt / what.mass;
        Self { what, z: 0.0, v: what.speed, squeeze: 0.0, dt, give, left: what.hold, age: 0.0, away: 0.0, over: false, limp: FOOT, last: 0.0 }
    }

    /// The same on a drum that rings already: its surface is at `at` now, and there they meet.
    pub fn meet(mut self, at: f32) -> Self {
        self.z = at;
        self
    }

    /// The same pressed on for `hold` seconds with some newtons by loose fingers, under which it jumps: a buzz.
    pub fn buzzing(mut self, newtons: f32, hold: f32) -> Self {
        (self.what.press, self.what.hold, self.left, self.limp) = (newtons, hold, hold, 0.0);
        self
    }

    /// What it pushes with if somebody presses it on, newtons.
    pub fn pressing(&self) -> f32 {
        if self.left > 0.0 { self.last } else { 0.0 }
    }

    /// Whoever presses it lets go now.
    pub fn let_go(&mut self) {
        self.left = 0.0;
    }

    pub fn over(&self) -> bool {
        self.over
    }

    /// The force of the next frame, given where the drum will be at its end if left alone. The
    /// squeeze is taken in the middle between the frame's start and its end, where the force has
    /// already acted: so however hard the spring it cannot blow up, and it swallows nothing.
    #[inline]
    pub fn step(&mut self, drum: f32) -> f32 {
        if self.over {
            return 0.0;
        }
        let w = &self.what;
        let press = if self.left > 0.0 { w.press * (1.4 * self.left / w.hold).min(1.0).powi(2) } else { 0.0 };
        self.left -= self.dt;
        // The foot that presses is heavy and soft: it does not let the thing jump about.
        let limp = self.limp * press * (self.age * 125.0).min(1.0);
        self.v = (self.v + press * self.dt / w.mass) / (1.0 + limp * self.dt / w.mass);
        let free = self.z + self.v * self.dt - drum;
        let half = 0.5 * (self.squeeze + free);
        let force = if half > 0.0 {
            let rate = (free - self.squeeze) / self.dt;
            let d = (1.0 + w.loss * rate).clamp(0.1, 4.0) * 0.5 * self.give;
            // half - e = d (spring e + hardening e²): a quadratic in e.
            let (a, b) = (d * w.hardening, 1.0 + d * w.spring);
            let e = if a > 1e-6 * b { 2.0 * half / (b + (b * b + 4.0 * a * half).sqrt()) } else { half / b };
            (half - e) / (0.5 * self.give)
        } else {
            0.0
        };
        self.squeeze = free - self.give * force;
        self.away = if force > 0.0 { 0.0 } else { self.away + self.dt };
        self.v -= force * self.dt / w.mass;
        self.z += self.v * self.dt;
        self.age += self.dt;
        self.last = force;
        if self.away > GONE && self.v <= 0.0 && self.left <= 0.0 || self.away > 0.1 {
            self.over = true;
        }
        force
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WOOD: Hitter = Hitter { mass: 0.015, spring: 1.0e5, hardening: 5.0e8, loss: 0.05, speed: 3.0, press: 0.0, hold: 0.0 };

    /// Hits a wall that does not move; (length of the touch in seconds, impulse, highest force).
    fn wall(what: Hitter, rate: f32) -> (f32, f32, f32) {
        let mut c = Contact::new(what, 0.0, 1.0 / rate);
        let (mut time, mut impulse, mut top) = (0.0, 0.0, 0.0f32);
        while !c.over() {
            let f = c.step(0.0);
            time += if f > 0.0 { 1.0 / rate } else { 0.0 };
            impulse += f / rate;
            top = top.max(f);
        }
        (time, impulse, top)
    }

    #[test]
    fn a_harder_blow_is_shorter_and_sharper() {
        let soft = wall(Hitter { speed: 0.5, ..WOOD }, 48_000.0);
        let hard = wall(Hitter { speed: 5.0, ..WOOD }, 48_000.0);
        assert!(hard.0 < 0.75 * soft.0, "{} s, {} s", hard.0, soft.0);
        assert!(hard.2 > 10.0 * soft.2, "{} N, {} N", hard.2, soft.2);
        assert!((0.0002..0.002).contains(&hard.0), "{} s", hard.0);
    }

    #[test]
    fn it_comes_back_slower_than_it_went_and_never_faster() {
        for speed in [0.2, 1.0, 6.0] {
            let (_, impulse, _) = wall(Hitter { speed, ..WOOD }, 48_000.0);
            let back = impulse / WOOD.mass - speed;
            assert!(back > 0.3 * speed && back < speed, "in at {speed}, out at {back} m/s");
        }
    }

    #[test]
    fn the_blow_is_the_same_at_any_sample_rate() {
        let (a, b) = (wall(WOOD, 44_100.0), wall(WOOD, 192_000.0));
        assert!((a.1 / b.1 - 1.0).abs() < 0.05 && (a.2 / b.2 - 1.0).abs() < 0.05, "{a:?} {b:?}");
    }

    #[test]
    fn a_spring_as_hard_as_steel_stays_calm() {
        let what = Hitter { spring: 1.0e9, hardening: 1.0e13, ..WOOD };
        let (_, impulse, top) = wall(what, 44_100.0);
        assert!(impulse.is_finite() && impulse <= 2.0 * what.mass * what.speed + 1e-6 && top.is_finite());
    }

    #[test]
    fn pressed_on_it_stays_and_is_let_go_little_by_little() {
        let mut c = Contact::new(Hitter { press: 20.0, hold: 0.1, ..WOOD }, 0.0, 1.0 / 48_000.0);
        let forces: Vec<f32> = (0..4800).map(|_| c.step(0.0)).collect();
        let mean = |a: usize| forces[a..a + 200].iter().sum::<f32>() / 200.0;
        assert!((mean(1100) - 20.0).abs() < 3.0, "{}", mean(1100));
        assert!(mean(2400) < 0.8 * mean(1100) && mean(3600) < 0.5 * mean(2400), "{} {}", mean(2400), mean(3600));
        // No jump that would be a second blow.
        let jump = forces[1100..].windows(48).map(|w| (w[47] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(jump < 1.5, "{jump} N within a millisecond");
    }
}
