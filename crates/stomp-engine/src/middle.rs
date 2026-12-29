//! Keeps the tail in its middle.
//!
//! The ceiling is even handed, but a note, its octave and what the drives made of it, each turned by
//! another angle, do not reach it equally often from above and from below: what it cuts off leaves an
//! offset of one or two hundredths. A low cut would take it away and turn the phase of the sub with it, and
//! would smear the punch. This looks at whole turns of the note instead and leans what goes into the ceiling the
//! other way, so nothing but the offset changes, and nothing goes over the ceiling.

/// Seconds between two looks at least; it is always whole turns.
const HOP: f64 = 0.005;
/// Never leans further than this.
const MOST: f64 = 0.25;

/// What came out of the ceiling in one frame: its mean, and how steep the ceiling was there.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Seen {
    pub mean: f64,
    pub slope: f64,
}

/// Sums over a look: what came out, how much a lean moves of that, and what the lean there was has moved.
#[derive(Clone, Copy, Debug, Default)]
struct Look {
    out: f64,
    reach: f64,
    moved: f64,
}

impl Look {
    fn add(&mut self, seen: Seen, open: f64, lean: f64, part: f64) {
        let reach = part * seen.slope * open;
        self.out += part * seen.mean;
        self.reach += reach;
        self.moved += reach * lean;
    }

    /// The lean that would have been right.
    fn asks(&self) -> f64 {
        if self.reach > 0.0 { (self.moved - self.out) / self.reach } else { 0.0 }
    }
}

/// A look rises over one hop and falls over the next, while the one after it rises: with hard edges, a
/// wave whose phase creeps under a moving scream would seem to have an offset.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Middle {
    /// The lean goes from one to the other during a hop.
    from: f64,
    to: f64,
    /// What the last look asked for, if nothing has happened since.
    asked: Option<f64>,
    /// Turns in this hop, 0 before the first, and how many are over.
    goal: f64,
    turned: f64,
    open: f64,
    /// Whether the falling look has had its rise: not in the first hop, nor after a chop.
    whole: bool,
    falling: Look,
    rising: Look,
}

impl Middle {
    /// What is to be added before the ceiling while the tail is open.
    pub fn lean(&self) -> f64 {
        if self.goal > 0.0 { self.from + (self.to - self.from) * (self.turned / self.goal).min(1.0) } else { 0.0 }
    }

    /// One more frame, `turn` turns of a note of `hz` long. Where a chop opens or shuts the tail (`open`) there
    /// are no whole turns to judge by: the lean stays, and it begins to look again after it.
    pub fn look(&mut self, seen: Seen, open: f64, turn: f64, hz: f64) {
        if turn <= 0.0 {
            return;
        }
        if self.goal == 0.0 || open != self.open {
            let lean = self.lean();
            *self = Self { from: lean, to: lean, goal: goal(hz), open, ..Self::default() };
        }
        // The hop ends somewhere within a frame; the rest of it belongs to the next.
        let part = ((self.goal - self.turned) / turn).min(1.0);
        self.add(seen, part, turn);
        if part < 1.0 || self.turned >= self.goal {
            if self.whole && open > 0.0 {
                self.aim();
            } else {
                self.from = self.to;
            }
            (self.falling, self.rising) = (self.rising, Look::default());
            (self.goal, self.turned, self.whole) = (goal(hz), 0.0, true);
            self.add(seen, 1.0 - part, turn);
        }
    }

    /// At the end of a hop.
    fn aim(&mut self) {
        let asked = self.falling.asks();
        // The look had its middle a hop ago, and this is for the end of the next.
        let next = asked + 2.0 * self.asked.map_or(0.0, |last| asked - last);
        (self.from, self.to, self.asked) = (self.to, next.clamp(-MOST, MOST), Some(asked));
    }

    fn add(&mut self, seen: Seen, part: f64, turn: f64) {
        let at = (self.turned + 0.5 * part * turn) / self.goal;
        let rise = 0.5 - 0.5 * (std::f64::consts::PI * at).cos();
        let lean = self.lean();
        self.falling.add(seen, self.open, lean, part * (1.0 - rise));
        self.rising.add(seen, self.open, lean, part * rise);
        self.turned += part * turn;
    }
}

/// How many turns of a note a hop takes.
fn goal(hz: f64) -> f64 {
    (HOP * hz).ceil().max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn a_wave_that_a_ceiling_bends_to_one_side_comes_back_to_its_middle_in_a_few_turns() {
        for hz in [27.5, 49.0, 392.0, 5000.0] {
            let mut middle = Middle::default();
            let (mut phase, mut late) = (0.0f64, 0.0f64);
            let mut before = 0.0f64;
            let turn = hz / 48_000.0;
            let wave = |phase: f64| (TAU * phase).sin() + 0.4 * (2.0 * TAU * phase + 1.0).sin();
            // Four turns, or as many as a few looks take.
            let settle = f64::max(6.0 / turn, 0.04 * 48_000.0) as usize;
            for i in 0..settle + 48_000 {
                let y = (wave(phase) + middle.lean()).tanh();
                middle.look(Seen { mean: y, slope: 1.0 - y * y }, 1.0, turn, hz);
                if i >= settle {
                    // Through a window, for it is no whole number of turns.
                    let part = (1.0 - (TAU * (i - settle) as f64 / 48_000.0).cos()) / 48_000.0;
                    (late, before) = (late + part * y, before + part * wave(phase).tanh());
                }
                phase = (phase + turn).fract();
            }
            assert!(before.abs() > 0.01, "{hz} Hz: there is something to mend: {before}");
            assert!(late.abs() < 1e-4, "{hz} Hz: {late}, without it {before}");
        }
    }
}
