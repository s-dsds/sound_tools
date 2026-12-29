//! What a player does untold: how far one of a section is from the others, and how a soloist shapes
//! a line. Both are off in the first sounds.

use crate::gesture::{ease, Lead, Style};
use crate::params::{Articulation, TRUMPET};
use crate::player::Dice;

/// Longest gap between two short notes that are tongued by turns, in seconds.
const QUICK: f64 = 0.3;
/// Rest after which a note may be scooped.
const REST: f64 = 0.2;
const SCOOP: f32 = 0.07;
/// Age at which a long note begins to swell; how long it takes up, and down again.
const LONG: f32 = 0.35;
const UP: f32 = 0.6;
const DOWN: f32 = 0.9;

/// The ways of one player with the note being played. As made, it changes nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Habit {
    /// Seconds later than looseness has it, cents off, and speed of the vibrato.
    pub late: f32,
    pub cents: f32,
    pub haste: f32,
    /// How long and how deep this one falls.
    fall_time: f32,
    fall_more: f32,
    /// How much of a soloist there is in the note.
    solo: f32,
    /// Cents below it starts, breath it gets on top, and share of the tongue.
    scoop: f32,
    pub push: f32,
    tongue: f32,
}

impl Default for Habit {
    fn default() -> Self {
        Self { late: 0.0, cents: 0.0, haste: 1.0, fall_time: 1.0, fall_more: 0.0, solo: 0.0, scoop: 0.0, push: 0.0, tongue: 1.0 }
    }
}

/// What a soloist remembers of the line, in seconds of the engine's clock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Line {
    key: Option<u8>,
    began: f64,
    ended: Option<f64>,
    light: bool,
}

impl Line {
    pub fn stop(&mut self, now: f64) {
        self.ended = Some(now);
    }

    /// Slurred on to `key`.
    pub fn slur(&mut self, key: u8, now: f64) {
        (self.key, self.began, self.ended) = (Some(key), now, None);
    }
}

fn leaps(from: Option<u8>, key: u8) -> bool {
    from.is_some_and(|last| key > last.saturating_add(7))
}

impl Habit {
    /// How `who` plays the next note.
    pub fn new(who: usize, key: u8, how: Articulation, lead: &Lead, line: &mut Line, now: f64, dice: &mut Dice) -> Self {
        // Drawn whether wanted or not: turning a knob does not make others of the players.
        let r: [f32; 8] = std::array::from_fn(|_| dice.roll());
        let part = lead.part;
        // Nobody can start before the key is struck: the lead waits a little, so that some of the
        // others are ahead of the trumpet and some behind.
        let late = if who == TRUMPET { 0.005 } else { 0.0095 * (r[0] + 1.0) };
        let mut habit = Self {
            late: part * late,
            cents: part * 9.0 * r[1],
            haste: 1.0 + 0.08 * part * r[2],
            fall_time: 1.0 + 0.2 * part * r[3],
            fall_more: 3.0 * part * r[4],
            ..Self::default()
        };
        let solo = lead.phrasing;
        if solo > 0.0 {
            habit.solo = solo;
            let rested = line.ended.is_none_or(|t| now - t > REST);
            if rested && how != Articulation::Scoop && r[5] < 1.0 / 3.0 {
                habit.scoop = solo * (55.0 + 25.0 * r[6]);
            }
            habit.push = if leaps(line.key, key) { 0.12 * solo } else { 0.0 };
            let quick = line.key.is_some() && now - line.began < QUICK;
            line.light = quick && !line.light;
            habit.tongue = if line.light { 1.0 - 0.4 * solo } else { 1.0 };
        }
        (line.key, line.began, line.ended) = (Some(key), now, None);
        habit
    }

    /// Goes on to another note without the tongue.
    pub fn slur(&mut self, key: u8, line: &mut Line, now: f64) {
        self.push = if leaps(line.key, key) { 0.12 * self.solo } else { 0.0 };
        line.slur(key, now);
    }

    /// The player's settings, as they are for this note.
    pub fn of(&self, style: &Style) -> Style {
        Style {
            fall: (style.fall + self.fall_more).max(0.5),
            fall_time: style.fall_time * self.fall_time,
            tongue: style.tongue * self.tongue,
            ..*style
        }
    }

    /// Breath added `age` seconds into a note.
    pub fn breath(&self, age: f32) -> f32 {
        let swell = ease((age - LONG) / UP) - ease((age - LONG - UP) / DOWN);
        self.push + 0.06 * self.solo * swell
    }

    /// Semitones off the note.
    pub fn bend(&self, age: f32) -> f32 {
        let left = 1.0 - (age / SCOOP).clamp(0.0, 1.0);
        -0.01 * self.scoop * left * left
    }

    /// Depth and speed of the vibrato, `since` seconds after it has begun.
    pub fn vibrato(&self, since: f32) -> (f32, f32) {
        let grown = 1.6 * ease(since / 1.4);
        (1.0 + self.solo * (grown - 1.0), self.haste * (1.0 - 0.12 * self.solo * ease((since - 0.5) / 1.5)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{defaults, index_of, SAX};

    fn lead(solo: f32, part: f32) -> Lead {
        Lead { phrasing: solo, part, ..Lead::read(&defaults()) }
    }

    #[test]
    fn without_the_knobs_nobody_has_habits() {
        let (mut line, mut dice) = (Line::default(), Dice::new(7));
        for n in 0..20 {
            let habit = Habit::new(n % 3, 60, Articulation::Plain, &lead(0.0, 0.0), &mut line, f64::from(n as u8), &mut dice);
            assert_eq!(habit, Habit::default());
        }
        let style = Style::read(&defaults(), SAX);
        assert_eq!(Habit::default().of(&style), style);
        assert_eq!((Habit::default().breath(1.0), Habit::default().bend(0.0), Habit::default().vibrato(1.0)), (0.0, 0.0, (1.0, 1.0)));
        assert_eq!(index_of("phrasing").map(|i| defaults()[i]), Some(0.0));
    }

    #[test]
    fn a_soloist_scoops_two_of_three_after_a_rest_and_none_in_a_run() {
        let (mut line, mut dice, lead) = (Line::default(), Dice::new(7), lead(1.0, 0.0));
        let mut play = |at: f64| {
            let habit = Habit::new(SAX, 60, Articulation::Plain, &lead, &mut line, at, &mut dice);
            line.stop(at + 0.2);
            habit
        };
        let scooped: Vec<f32> = (0..300).map(|n| play(f64::from(n)).scoop).filter(|s| *s > 0.0).collect();
        assert!((170..230).contains(&scooped.len()), "{}", scooped.len());
        assert!(scooped.iter().all(|s| (30.0..=80.0).contains(s)));
        let run: Vec<Habit> = (0..8).map(|n| play(1000.0 + 0.25 * f64::from(n))).collect();
        assert!(run[1..].iter().all(|h| h.scoop == 0.0));
        let tongues: Vec<f32> = run[1..].iter().map(|h| h.tongue).collect();
        assert!(tongues.windows(2).all(|w| w[0] != w[1]) && tongues[0] == 0.6, "{tongues:?}");
    }

    #[test]
    fn a_leap_up_gets_more_breath_and_a_long_note_swells_and_falls_back() {
        let (mut line, mut dice, lead) = (Line::default(), Dice::new(7), lead(1.0, 0.0));
        let mut push = |key: u8| Habit::new(SAX, key, Articulation::Plain, &lead, &mut line, 0.0, &mut dice).push;
        assert_eq!([push(60), push(67), push(75), push(60)], [0.0, 0.0, 0.12, 0.0]);
        let habit = Habit { solo: 1.0, ..Habit::default() };
        assert_eq!((habit.breath(0.3), habit.breath(3.0)), (0.0, 0.0));
        assert!(habit.breath(0.95) > 0.04);
        assert!(habit.vibrato(0.0).0 == 0.0 && (habit.vibrato(3.0).0 - 1.6).abs() < 1e-6 && (habit.vibrato(3.0).1 - 0.88).abs() < 1e-6);
    }
}
