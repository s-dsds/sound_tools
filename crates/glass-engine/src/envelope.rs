//! An operator's level over time: a wait, a straight rise, two falls, a level to stay at, and a
//! last fall. Falls go by equal ratios, as everything that rings does; their times are for 60 dB.

/// Below this a level counts as nothing: 100 dB under the top.
pub const FLOOR: f32 = 1e-5;

/// Times in milliseconds, levels 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub delay: f32,
    pub attack: f32,
    pub decay1: f32,
    pub break_level: f32,
    pub decay2: f32,
    pub sustain: f32,
    pub release: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    Delay,
    Attack,
    Decay1,
    Decay2,
    Hold,
    Release,
    #[default]
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Envelope {
    pub stage: Stage,
    pub level: f32,
    /// Milliseconds since the start.
    waited: f32,
    /// The last fall worked out: its time, the stretch, and what is left after it.
    fall: [f32; 3],
}

impl Envelope {
    pub fn start() -> Self {
        Self { stage: Stage::Delay, level: 0.0, ..Self::default() }
    }

    pub fn release(&mut self) {
        if self.stage != Stage::Off {
            self.stage = if self.level > FLOOR { Stage::Release } else { Stage::Off };
        }
    }

    pub fn is_off(&self) -> bool {
        self.stage == Stage::Off
    }

    /// Goes on by `ms` and gives the level it has then.
    pub fn advance(&mut self, s: &Shape, ms: f32) -> f32 {
        let mut left = ms;
        // Every stage hands the time it did not need to the next: at most all of them once.
        for _ in 0..6 {
            if left <= 0.0 {
                break;
            }
            left = match self.stage {
                Stage::Delay => {
                    self.waited += left;
                    if self.waited < s.delay {
                        0.0
                    } else {
                        self.stage = Stage::Attack;
                        (self.waited - s.delay).min(left)
                    }
                }
                Stage::Attack => {
                    let need = (1.0 - self.level) * s.attack;
                    if need > left {
                        self.level += left / s.attack;
                        0.0
                    } else {
                        (self.level, self.stage) = (1.0, Stage::Decay1);
                        left - need
                    }
                }
                Stage::Decay1 => self.glide(s.break_level, s.decay1, left, Stage::Decay2),
                Stage::Decay2 => self.glide(s.sustain, s.decay2, left, Stage::Hold),
                Stage::Hold => {
                    self.level = s.sustain;
                    if s.sustain <= FLOOR {
                        (self.level, self.stage) = (0.0, Stage::Off);
                    }
                    0.0
                }
                Stage::Release => self.glide(0.0, s.release, left, Stage::Off),
                Stage::Off => {
                    self.level = 0.0;
                    0.0
                }
            };
        }
        if self.stage == Stage::Off {
            self.level = 0.0;
        }
        self.level
    }

    /// Falls (or rises) toward `to` at 60 dB in `time`; gives the time left over once it is there.
    fn glide(&mut self, to: f32, time: f32, left: f32, next: Stage) -> f32 {
        // ln(1000): 60 dB.
        const FALL: f32 = 6.907_755;
        let (from, to) = (self.level.max(FLOOR), to.max(FLOOR));
        if self.fall[0] != time || self.fall[1] != left {
            self.fall = [time, left, (-FALL * left / time).exp()];
        }
        let by = self.fall[2];
        let goes = if to < from { from * by } else { from / by };
        if (to < from && goes > to) || (to > from && goes < to) {
            self.level = goes;
            return 0.0;
        }
        (self.level, self.stage) = (to, next);
        left - (to / from).ln().abs() / FALL * time
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: Shape = Shape { delay: 20.0, attack: 10.0, decay1: 300.0, break_level: 0.1, decay2: 3000.0, sustain: 0.01, release: 60.0 };

    fn at(shape: &Shape, ms: f32, step: f32) -> f32 {
        let mut e = Envelope::start();
        let n = (ms / step).round() as usize;
        (0..n).fold(0.0, |_, _| e.advance(shape, step))
    }

    #[test]
    fn it_waits_rises_straight_and_falls_by_ratios() {
        for (ms, level) in [(19.0, 0.0), (25.0, 0.5), (30.0, 1.0), (80.0, 0.316_23), (130.0, 0.1), (630.0, 0.031_623), (1130.0, 0.01), (4000.0, 0.01)] {
            let now = at(&SHAPE, ms, 1.0);
            assert!((now - level).abs() < 2e-3 * level.max(0.01), "{ms} ms: {now}, not {level}");
        }
    }

    #[test]
    fn the_steps_it_is_asked_in_do_not_matter() {
        for ms in [21.0, 33.0, 131.0, 700.0] {
            let (coarse, fine) = (at(&SHAPE, ms, ms / 3.0), at(&SHAPE, ms, 0.25));
            assert!((coarse - fine).abs() < 1e-3 * fine.max(0.01), "{ms}: {coarse} and {fine}");
        }
    }

    #[test]
    fn a_release_ends_and_a_sound_that_fades_to_nothing_is_over_by_itself() {
        let mut e = Envelope::start();
        e.advance(&SHAPE, 30.0);
        e.release();
        assert!((e.advance(&SHAPE, 30.0) - 0.031_623).abs() < 1e-4);
        e.advance(&SHAPE, 80.0);
        assert!(e.is_off() && e.level == 0.0);
        let dying = Shape { sustain: 0.0, ..SHAPE };
        let mut e = Envelope::start();
        e.advance(&dying, 5000.0);
        assert!(e.is_off() && e.level == 0.0);
        let mut waiting = Envelope::start();
        waiting.advance(&SHAPE, 5.0);
        waiting.release();
        assert!(waiting.is_off(), "never begun, never heard");
    }

    #[test]
    fn a_second_level_over_the_first_is_risen_to() {
        let swell = Shape { break_level: 0.1, sustain: 0.5, decay2: 100.0, ..SHAPE };
        assert!((at(&swell, 1000.0, 1.0) - 0.5).abs() < 1e-4);
    }
}
