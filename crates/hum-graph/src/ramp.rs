//! A value that moves in a straight line, so that a change does not click.

/// Every value is computed from where the line began, never from the one before, so that it does not matter how the
/// time is cut into blocks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ramp {
    from: f32,
    to: f32,
    /// Frames since the line began, up to `length`.
    at: u32,
    length: u32,
}

impl Ramp {
    pub fn still(value: f32, length: u32) -> Self {
        Self { from: value, to: value, at: length, length }
    }

    /// Goes there from where it is now.
    pub fn go(&mut self, to: f32) {
        if to != self.to {
            *self = Self { from: self.value(), to, at: 0, ..*self };
        }
    }

    /// Is there at once.
    pub fn jump(&mut self, to: f32) {
        *self = Self::still(to, self.length);
    }

    pub fn go_or_jump(&mut self, to: f32, jump: bool) {
        if jump {
            self.jump(to);
        } else {
            self.go(to);
        }
    }

    /// Of the last frame.
    pub fn value(&self) -> f32 {
        if self.at >= self.length {
            self.to
        } else {
            self.from + (self.to - self.from) * (self.at as f32 / self.length as f32)
        }
    }

    /// Of the next frame.
    pub fn next(&mut self) -> f32 {
        self.at = self.length.min(self.at + 1);
        self.value()
    }

    pub fn skip(&mut self, frames: usize) {
        self.at = (self.at as usize).saturating_add(frames).min(self.length as usize) as u32;
    }

    /// Stands at this value and stays there.
    pub fn rests_at(&self, value: f32) -> bool {
        self.at >= self.length && self.to == value
    }

    pub fn rests(&self) -> bool {
        self.at >= self.length
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ramp_arrives_exactly_after_its_length_and_starts_a_new_one_where_it_is() {
        let mut ramp = Ramp::still(0.0, 4);
        ramp.go(1.0);
        assert_eq!([0; 5].map(|_| ramp.next()), [0.25, 0.5, 0.75, 1.0, 1.0]);
        ramp.go(0.0);
        assert_eq!([ramp.next(), ramp.next()], [0.75, 0.5]);
        assert!(!ramp.rests());
        ramp.go(1.0);
        assert_eq!(ramp.next(), 0.625, "from the half on, in as many steps");
        ramp.jump(0.3);
        assert!(ramp.rests_at(0.3));
    }

    #[test]
    fn skipping_frames_is_the_same_as_taking_them() {
        let (mut taken, mut skipped) = (Ramp::still(0.1, 240), Ramp::still(0.1, 240));
        taken.go(0.7);
        skipped.go(0.7);
        for frames in [1, 64, 100, 300] {
            for _ in 0..frames {
                taken.next();
            }
            skipped.skip(frames);
            assert_eq!(taken.value(), skipped.value());
        }
    }
}
