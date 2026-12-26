//! What has sounded: the levels of the last seconds. Light on the desk is late by as much as the sound is, so
//! an echo is lit when it is heard.

use crate::editor::Ctx;
use std::collections::VecDeque;
use string_engine::rig::{BOXES, CABLES};

/// Seconds that are kept: longer than any echo that is still to be seen.
const LONG: f64 = 16.0;
/// Most looks at the engine that are kept.
const MOST: usize = 640;
/// Two looks further apart than this have nothing to do with each other: nothing sounded in between.
const GAP: f64 = 0.15;
/// Pieces of a tape that goes round in a circle.
pub const LOOP: usize = 96;

/// One look at the engine: peaks.
#[derive(Clone, Copy)]
struct Look {
    time: f64,
    input: [f32; BOXES],
    cables: [f32; CABLES],
}

/// Whose level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Of {
    Into(usize),
    Cable(usize),
}

#[derive(Default)]
pub struct Past {
    /// The oldest first.
    looks: VecDeque<Look>,
    now: f64,
}

impl Past {
    pub fn follow(&mut self, ctx: &Ctx) {
        if ctx.dt <= 0.0 && !self.looks.is_empty() {
            return;
        }
        self.now = ctx.time;
        let tel = &ctx.tel.rig;
        let sound = |v: f32| if ctx.playing && v.is_finite() { v.max(0.0) } else { 0.0 };
        self.looks.push_back(Look {
            time: ctx.time,
            input: tel.boxes.map(|b| sound(b.input)),
            cables: tel.cables.map(sound),
        });
        while self.looks.len() > MOST || self.looks.front().is_some_and(|look| self.now - look.time > LONG) {
            self.looks.pop_front();
        }
    }

    fn level(look: &Look, of: Of) -> f32 {
        match of {
            Of::Into(i) => look.input.get(i),
            Of::Cable(i) => look.cables.get(i),
        }
        .copied()
        .unwrap_or(0.0)
    }

    /// The peak `ago` seconds before now.
    pub fn at(&self, of: Of, ago: f32) -> f32 {
        let time = self.now - f64::from(ago.max(0.0));
        let after = self.looks.partition_point(|look| look.time < time);
        let Some(b) = self.looks.get(after) else { return self.looks.back().map_or(0.0, |look| Self::level(look, of)) };
        let Some(a) = after.checked_sub(1).and_then(|i| self.looks.get(i)) else {
            return if b.time - time < GAP { Self::level(b, of) } else { 0.0 };
        };
        let apart = b.time - a.time;
        if apart > GAP {
            return if b.time - time < 0.5 * GAP { Self::level(b, of) } else { 0.0 };
        }
        let share = ((time - a.time) / apart.max(1e-6)) as f32;
        Self::level(a, of) * (1.0 - share) + Self::level(b, of) * share
    }

    /// The loudest between two moments, `from` the nearer one.
    pub fn most(&self, of: Of, from: f32, to: f32) -> f32 {
        let [near, far] = [from, to].map(|ago| self.now - f64::from(ago.max(0.0)));
        let first = self.looks.partition_point(|look| look.time < far);
        let inside = self.looks.iter().skip(first).take_while(|look| look.time <= near).map(|look| Self::level(look, of));
        inside.fold(self.at(of, from), f32::max)
    }
}

/// What is on the tape of an echo that goes round without end: a level for each piece of the way.
#[derive(Clone, Copy)]
pub struct Round {
    pub levels: [f32; LOOP],
    /// Where it was read last.
    at: usize,
}

impl Round {
    /// The tape as it is when it is closed: what has gone in, as loud as it would come back.
    pub fn close(past: &Past, place: usize, turn: f32, seconds: f32, again: impl Fn(usize) -> f32) -> Self {
        let levels = std::array::from_fn(|i| {
            // Pieces in front of the head come next: they are what went in longest ago.
            let ahead = (i as f32 / LOOP as f32 - turn).rem_euclid(1.0);
            let first = (1.0 - ahead) * seconds;
            (0..8).map(|n| past.at(Of::Into(place), first + n as f32 * seconds) * again(n + 1)).fold(0.0, f32::max)
        });
        Self { levels, at: piece(turn) }
    }

    /// What is heard of it now is what is there.
    pub fn read(&mut self, turn: f32, level: f32) {
        let to = piece(turn);
        let mut i = self.at;
        // Whatever has gone by since the last look.
        for _ in 0..LOOP / 2 {
            if i == to {
                break;
            }
            i = (i + 1) % LOOP;
            self.levels[i] = level;
        }
        self.at = to;
    }
}

fn piece(turn: f32) -> usize {
    let turn = if turn.is_finite() { turn.rem_euclid(1.0) } else { 0.0 };
    ((turn * LOOP as f32) as usize).min(LOOP - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn past(levels: &[(f64, f32)]) -> Past {
        let mut past = Past::default();
        for (time, v) in levels {
            past.looks.push_back(Look { time: *time, input: [*v; BOXES], cables: [*v; CABLES] });
            past.now = *time;
        }
        past
    }

    #[test]
    fn a_level_is_found_again_as_long_ago_as_it_was() {
        let past = past(&[(1.0, 0.0), (1.1, 1.0), (1.2, 0.0), (1.3, 0.0)]);
        assert!((past.at(Of::Into(3), 0.2) - 1.0).abs() < 1e-3);
        assert!((past.at(Of::Cable(0), 0.15) - 0.5).abs() < 1e-3);
        assert_eq!((past.at(Of::Into(0), 0.0), past.at(Of::Into(0), 9.0), past.at(Of::Cable(0), 0.3)), (0.0, 0.0, 0.0));
        assert_eq!(past.most(Of::Into(0), 0.02, 0.28), 1.0);
        assert_eq!((past.at(Of::Into(99), 0.2), Past::default().at(Of::Into(0), 0.1)), (0.0, 0.0));
    }

    #[test]
    fn nothing_sounded_while_nobody_looked() {
        let past = past(&[(1.0, 0.8), (5.0, 0.6)]);
        assert_eq!((past.at(Of::Into(0), 2.0), past.at(Of::Into(0), 0.0)), (0.0, 0.6));
    }

    #[test]
    fn a_tape_that_goes_round_holds_what_went_in_and_then_what_comes_out() {
        let past = past(&[(0.0, 0.0), (0.1, 1.0), (0.2, 0.0), (0.3, 0.0), (0.4, 0.0), (0.5, 0.0)]);
        // A round is half a second: what went in 0.4 s ago comes back in 0.1 s, a fifth of a round on.
        let mut round = Round::close(&past, 0, 0.0, 0.5, |n| 0.5f32.powi(n as i32 - 1));
        let top = (0..LOOP).max_by(|a, b| round.levels[*a].total_cmp(&round.levels[*b])).unwrap();
        assert!((top as f32 / LOOP as f32 - 0.2).abs() < 0.03, "{top}");
        round.read(0.05, 0.7);
        assert_eq!((round.levels[2], round.levels[4]), (0.7, 0.7));
        assert!(round.levels[LOOP / 5] > 0.8, "not yet there");
        round.read(f32::NAN, 0.1);
    }
}
