//! The wah pedal, moved by the player's foot.

/// On its way from one place to the next, starting and stopping gently.
#[derive(Clone, Copy, Debug)]
pub struct Pedal {
    from: f32,
    to: f32,
    /// 0..=1 of the way, and how much of it goes by in a second.
    done: f32,
    speed: f32,
}

impl Pedal {
    pub fn at(place: f32) -> Self {
        Self { from: place, to: place, done: 1.0, speed: 1.0 }
    }

    pub fn go(&mut self, to: f32, seconds: f32) {
        *self = Self { from: self.place(), to: to.clamp(0.0, 1.0), done: 0.0, speed: 1.0 / seconds.max(0.002) };
    }

    pub fn place(&self) -> f32 {
        let u = self.done;
        self.from + (self.to - self.from) * u * u * (3.0 - 2.0 * u)
    }

    /// Where it is `seconds` later.
    pub fn step(&mut self, seconds: f32) -> f32 {
        self.done = (self.done + self.speed * seconds).min(1.0);
        self.place()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_gets_there_in_time_and_turns_round_where_it_is() {
        let mut p = Pedal::at(0.2);
        p.go(1.0, 0.1);
        let half: Vec<f32> = (0..50).map(|_| p.step(0.001)).collect();
        assert!(half.windows(2).all(|w| w[1] >= w[0]) && (p.place() - 0.6).abs() < 1e-3);
        p.go(0.0, 0.05);
        assert!((p.place() - 0.6).abs() < 1e-3, "no jump");
        (0..51).for_each(|_| _ = p.step(0.001));
        assert_eq!(p.place(), 0.0);
    }
}
