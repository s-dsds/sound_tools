//! Where the player is on a line of points: an envelope, a pattern's curve or a parameter column.

use crate::clock::{Clock, NEVER};
use crate::score::{Kind, Spot};
use hum_song::Shape;

/// A line that moves is looked at this often, in frames.
const STEP: i64 = 64;

/// The next frame of the grid that begins at `origin`. The grid belongs to the last start or jump and not to the
/// line, so that lines that move together do so at the same frames.
fn grid_after(origin: i64, frame: i64) -> i64 {
    origin + ((frame - origin).div_euclid(STEP) + 1) * STEP
}

/// How the places of a line's points become beats.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ruler {
    /// The beat of place 0 in the first pass.
    origin: f64,
    per_beat: f64,
    /// Length of a pass. An envelope has one that never ends.
    rows: f64,
}

impl Ruler {
    /// For envelopes, whose points are in beats.
    pub const SONG: Self = Self { origin: 0.0, per_beat: 1.0, rows: f64::INFINITY };

    /// For a pattern that plays from `first_row` at `start`.
    pub fn rows(start: f64, first_row: u32, rows: u32, per_beat: f64) -> Self {
        Self { origin: start - f64::from(first_row) / per_beat, per_beat, rows: f64::from(rows) }
    }

    fn beat(&self, pass: u32, at: f64) -> f64 {
        // Nothing times infinity would be no number.
        let before = if pass == 0 { 0.0 } else { f64::from(pass) * self.rows };
        self.origin + (before + at) / self.per_beat
    }

    fn row(&self, pass: u32, beat: f64) -> f64 {
        let before = if pass == 0 { 0.0 } else { f64::from(pass) * self.rows };
        (beat - self.origin) * self.per_beat - before
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Cursor {
    pass: u32,
    /// Points of this pass that are behind.
    passed: usize,
    /// The beat of the next point or of the next pass, and its frame.
    ahead: f64,
    arrival: i64,
    moving: bool,
    /// When to look at it again.
    pub next: i64,
    /// What it sent last; no number if nothing since it began.
    pub last: f64,
}

/// What a line says at a frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reading {
    pub value: f64,
    /// It is a cell of a parameter column, which counts even if nothing changed.
    pub written: bool,
}

impl Cursor {
    /// At the beat `from`: everything up to it is behind, everything later still to come.
    pub fn at(from: f64, spots: &[Spot], ruler: &Ruler) -> Self {
        let mut pass = 0;
        if ruler.rows.is_finite() {
            pass = (ruler.row(0, from) / ruler.rows).max(0.0) as u32;
            // The division may fall on either side of the border.
            if ruler.beat(pass + 1, 0.0) <= from {
                pass += 1;
            }
        }
        let passed = spots.partition_point(|spot| ruler.beat(pass, spot.at) <= from);
        Self { pass, passed, ahead: from, arrival: i64::MIN, moving: false, next: NEVER, last: f64::NAN }
    }

    /// Moves on to `frame` and reads the line there.
    pub fn read(&mut self, frame: i64, spots: &[Spot], kind: Kind, ruler: &Ruler, clock: &Clock, origin: i64) -> Option<Reading> {
        let mut arrived = false;
        let arrives = self.arrival <= frame;
        while arrives {
            if ruler.rows.is_finite() && clock.frame_of(ruler.beat(self.pass + 1, 0.0)) <= frame {
                (self.pass, self.passed, arrived) = (self.pass + 1, 0, false);
                continue;
            }
            match spots.get(self.passed) {
                Some(spot) if clock.frame_of(ruler.beat(self.pass, spot.at)) <= frame => {
                    self.passed += 1;
                    arrived = true;
                }
                _ => break,
            }
        }
        if arrives {
            self.set_out(frame, spots, ruler, clock, origin);
        } else {
            self.plan_next(frame, origin);
        }
        let value = self.value(clock.beat_at(frame), arrived, spots, kind, ruler)?;
        Some(Reading { value, written: arrived && kind == Kind::Column })
    }

    fn look_ahead(&mut self, spots: &[Spot], ruler: &Ruler) {
        let next = spots.get(self.passed);
        let here = self.passed.checked_sub(1).and_then(|n| spots.get(n));
        let point = next.map_or(f64::INFINITY, |spot| ruler.beat(self.pass, spot.at));
        let pass = if ruler.rows.is_finite() { ruler.beat(self.pass + 1, 0.0) } else { f64::INFINITY };
        self.ahead = point.min(pass);
        self.moving = here.zip(next).is_some_and(|(a, b)| a.shape != Shape::Hold && a.value != b.value);
    }

    /// The tempo changed at `frame`. What is due there stays due.
    pub fn retime(&mut self, frame: i64, clock: &Clock, origin: i64) {
        if self.arrival > frame {
            self.arrival = clock.frame_of(self.ahead).max(frame + 1);
        }
        if self.next > frame {
            self.plan_next(frame, origin);
        }
    }

    /// Finds the next point and the frame of it, when `frame` and all before it are done.
    fn set_out(&mut self, frame: i64, spots: &[Spot], ruler: &Ruler, clock: &Clock, origin: i64) {
        self.look_ahead(spots, ruler);
        self.arrival = clock.frame_of(self.ahead).max(frame + 1);
        self.plan_next(frame, origin);
    }

    fn plan_next(&mut self, frame: i64, origin: i64) {
        self.next = if self.moving { grid_after(origin, frame).min(self.arrival) } else { self.arrival };
    }

    /// Goes on for a cursor of the plan before, which sent `last`, when `frame` is played next. A line that did not
    /// change goes on as if nothing had happened.
    pub fn follow(&mut self, last: f64, frame: i64, spots: &[Spot], ruler: &Ruler, clock: &Clock, origin: i64) {
        self.last = last;
        self.set_out(frame - 1, spots, ruler, clock, origin);
    }

    /// The value while it does not move.
    pub fn at_rest(&self, spots: &[Spot], kind: Kind, ruler: &Ruler) -> Option<f64> {
        if self.moving { None } else { self.value(self.ahead, true, spots, kind, ruler) }
    }

    fn value(&self, beat: f64, arrived: bool, spots: &[Spot], kind: Kind, ruler: &Ruler) -> Option<f64> {
        let (first, last) = (spots.first()?, spots.last()?);
        let Some(here) = self.passed.checked_sub(1).and_then(|n| spots.get(n)) else {
            return match kind {
                Kind::Curve => Some(first.value),
                // What the pass before left behind.
                Kind::Column => (self.pass > 0).then_some(last.value),
            };
        };
        let Some(next) = spots.get(self.passed) else { return Some(here.value) };
        // On the point itself: its own value, not that of the part of a frame behind it.
        if arrived {
            return Some(here.value);
        }
        let part = ((ruler.row(self.pass, beat) - here.at) / (next.at - here.at)).clamp(0.0, 1.0);
        let part = match here.shape {
            Shape::Hold => 0.0,
            Shape::Line => part,
            Shape::Smooth => part * part * (3.0 - 2.0 * part),
        };
        Some(here.value + (next.value - here.value) * part)
    }
}
