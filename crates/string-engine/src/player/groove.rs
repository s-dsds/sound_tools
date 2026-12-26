//! When a pattern plays: the clock, the steps that are due, and what the player makes of them.
//!
//! A step belongs to a place in the song, so its number counts from the start of the song (or of
//! the phrase, without one). Everything that is up to chance hangs on that number.
//!
//! What is early (negative Feel, a slide or a rake that has to be over on the beat) is decided
//! early. What is late is decided on the beat and waits: were the song to loop meanwhile, the step
//! would still be played, late as it was meant.

use super::random::Dice;
use super::settings::Settings;
use super::styles::{self, Into};
use crate::kind::Kind;
use crate::patch::{Degree, Grid, Groove, Grooves, Part, Step, GROOVES, STEPS};

/// A frame this close before a boundary is on it: positions of a host are rounded.
const HAIR: f64 = 1e-3;
/// Longest anything starts before its beat, in seconds.
const LONGEST_LEAD: f64 = 0.15;
/// A new song position off by more than this many beats is a jump, not a tempo that moves.
const JUMP: f64 = 0.05;
/// Two steps this close to each other, in seconds, are one.
const SAME: f64 = 0.004;
/// Farthest a player misses a beat, in seconds, with Human all the way up.
const LOOSE: f64 = 0.006;

/// A place that moves with the tempo.
#[derive(Clone, Copy, Debug)]
struct Line {
    frame: u64,
    beat: f64,
}

/// The song of the host, and a count of our own that starts with a phrase.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    sample_rate: f64,
    /// Beats per frame.
    rate: f64,
    song: Line,
    own: Line,
    pub running: bool,
    /// Frames that patterns are behind the song. Keys can only be heard so much later than they are
    /// pressed, and those on a beat are to be there before its step is.
    pub lag: u64,
}

impl Clock {
    pub fn new(sample_rate: f64) -> Self {
        let zero = Line { frame: 0, beat: 0.0 };
        Self { sample_rate, rate: 120.0 / 60.0 / sample_rate, song: zero, own: zero, running: false, lag: 0 }
    }

    fn at(&self, line: &Line, frame: u64) -> f64 {
        line.beat + (frame as f64 - line.frame as f64) * self.rate
    }
    fn line(&self, own: bool) -> &Line {
        if own || !self.running { &self.own } else { &self.song }
    }
    /// The position, in beats; `own`: counted from the start of the phrase even if a song runs.
    pub fn beat(&self, own: bool, frame: u64) -> f64 {
        self.at(self.line(own), frame)
    }
    /// The frame a beat falls on, exactly.
    pub fn frame(&self, own: bool, beat: f64) -> f64 {
        let line = self.line(own);
        line.frame as f64 + (beat - line.beat) / self.rate
    }
    pub fn frames(&self, beats: f64) -> f64 {
        beats / self.rate
    }

    /// Tempo and song position at `now`. True if the song starts, stops or jumps. `follows`: our own
    /// count is that of the song, and goes on where the song stops.
    pub fn set(&mut self, bpm: f64, beat: Option<f64>, now: u64, follows: bool) -> bool {
        let bpm = if bpm.is_finite() && bpm > 0.0 { bpm.clamp(10.0, 999.0) } else { 120.0 };
        let rate = bpm / (60.0 * self.sample_rate);
        let beat = beat.filter(|b| b.is_finite() && b.abs() < 1e9);
        let (song, own) = (self.at(&self.song, now), self.at(&self.own, now));
        // Where the song is by the host's count.
        let due = self.at(&self.song, now + self.lag);
        if rate != self.rate {
            // Only then, or our own count would collect a rounding error from every block.
            self.own = Line { frame: now, beat: own };
            self.rate = rate;
        }
        let was = std::mem::replace(&mut self.running, beat.is_some());
        match beat {
            Some(beat) => {
                self.song = Line { frame: now + self.lag, beat };
                !was || (beat - due).abs() > JUMP
            }
            None => {
                if was && follows {
                    // The song stops, the player is not done: on from here.
                    self.own = Line { frame: now, beat: song };
                }
                was
            }
        }
    }

    /// A phrase starts.
    pub fn start(&mut self, now: u64) {
        self.own = Line { frame: now + self.lag, beat: 0.0 };
    }
}

/// A step whose time has come.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Due {
    /// The frame to decide it at.
    pub frame: u64,
    /// The frame it is meant for, with Feel and all.
    pub at: u64,
    /// The frame it is written on.
    pub written: u64,
    /// Its number, counted from the start of the song.
    pub index: i64,
    /// Its place in the pattern.
    pub place: u8,
    pub step: Step,
    /// Frames of one step.
    pub length: f64,
    /// Beats of the pattern up to it, at its written speed: for the walk.
    pub beat: f64,
    pub grid: Grid,
}

/// Goes through a pattern.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stepper {
    next: i64,
    /// What the numbers of the steps are counted by; when it changes they start over.
    grid: Option<(u8, Grid, u64, bool)>,
    /// The last step that was handed out and had something to play.
    last: Option<Due>,
}

/// What a step is read with.
#[derive(Clone, Copy)]
pub struct Reading<'a> {
    pub kind: Kind,
    pub s: &'a Settings,
    pub clock: &'a Clock,
    pub grooves: &'a Grooves,
    /// The pattern that plays.
    pub slot: u8,
}

impl Reading<'_> {
    pub fn groove(&self) -> &Groove {
        &self.grooves[self.slot as usize % GROOVES]
    }
    /// Beats of a step of the song.
    fn step(&self) -> f64 {
        self.groove().grid.beats() / self.s.speed
    }
    /// The beat a step is on, swing included.
    fn beat(&self, index: i64) -> f64 {
        let swings = matches!(self.groove().grid, Grid::Eighth | Grid::Sixteenth) && index.rem_euclid(2) == 1;
        // Two thirds of the pair for the first is a shuffle: a third of a step late.
        let late = if swings { self.s.swing / 3.0 } else { 0.0 };
        (index as f64 + late) * self.step()
    }

    fn due(&self, index: i64) -> Due {
        let (groove, s) = (self.groove(), self.s);
        let sample_rate = self.clock.sample_rate;
        let place = index.rem_euclid(groove.active().len() as i64) as u8;
        let step = varied(self.kind, groove, index, s);
        let length = self.clock.frames(self.step());
        let exact = self.clock.frame(s.key_sync, self.beat(index));
        let miss = f64::from(Dice::new(s.seed, index).miss(MISS) * s.human) * LOOSE;
        // Only a player who means to run ahead is ever early: whoever changes a chord on the beat
        // gets there with the beat, and a step before it would be struck on the old one.
        let at = exact + (s.feel + miss) * sample_rate;
        let at = if s.feel < 0.0 { at } else { at.max(exact) };
        let lead = if step.on { (lead(self.kind, &step, s) * sample_rate).min(0.8 * length) } else { 0.0 };
        let frame = |x: f64| (x - HAIR).ceil().max(0.0) as u64;
        Due {
            frame: frame(exact.min(at - lead)),
            at: frame(at),
            written: frame(exact),
            index,
            place,
            step,
            length,
            beat: index as f64 * groove.grid.beats(),
            grid: groove.grid,
        }
    }
}

/// How long before its beat a step has to begin, in seconds.
fn lead(kind: Kind, step: &Step, s: &Settings) -> f64 {
    let lead = match styles::manner(kind, step.style).into {
        Into::Slide(_) => f64::from(s.slide),
        Into::Rake { strings, gap } => f64::from(strings) * f64::from(gap),
        _ => 0.0,
    };
    lead.min(LONGEST_LEAD)
}

impl Stepper {
    /// Starts at the first step that is not before `now`.
    pub fn seek(&mut self, r: &Reading, now: u64) {
        let beat = r.clock.beat(r.s.key_sync, now) - HAIR * r.clock.rate;
        let mut next = (beat / r.step()).floor() as i64 - 1;
        while r.beat(next) < beat {
            next += 1;
        }
        self.next = next;
        self.grid = Some(self.counted_by(r));
        // A loop of the song comes back to a beat that was already played a little early. The place
        // in the pattern may be another one, if the loop is shorter than that. That step is still the
        // last one, should there be a new chord for it.
        let near = |other: u64| other.abs_diff(r.due(next).written) as f64 <= SAME * r.clock.sample_rate;
        let covers = |last: &Due| last.written >= now && near(last.written);
        self.last = self.last.filter(covers);
        if self.last.is_some() {
            self.next += 1;
        }
    }

    /// Time went by, up to `now`, and nobody asked: goes on from there. What was meant for `since`
    /// or later is still remembered, as if it had been played to nobody.
    pub fn wake(&mut self, r: &Reading, now: u64, since: u64) {
        self.last = None;
        self.seek(r, now);
        while r.due(self.next).frame < now {
            self.next += 1;
        }
        self.last = (1..=3).map(|back| r.due(self.next - back)).find(|d| d.step.on && d.at >= since);
    }

    fn counted_by(&self, r: &Reading) -> (u8, Grid, u64, bool) {
        (r.slot, r.groove().grid, r.step().to_bits(), r.s.key_sync || !r.clock.running)
    }

    /// The next step, if it has to be decided before `end`. Asking changes nothing but a grid
    /// that is not the one it was.
    pub fn due(&mut self, r: &Reading, now: u64, end: u64) -> Option<Due> {
        if self.grid != Some(self.counted_by(r)) {
            self.seek(r, now);
        }
        let mut due = r.due(self.next);
        due.frame = due.frame.max(now);
        (due.frame < end).then_some(due)
    }

    /// `due` was dealt with.
    pub fn done(&mut self, due: Due) {
        self.next = due.index + 1;
        if due.step.on {
            self.last = Some(due);
        }
    }

    /// The last step that had something to play, if it was meant for `since` or later.
    pub fn recent(&self, since: u64) -> Option<Due> {
        self.last.filter(|d| d.at >= since)
    }

    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

/// Questions for the dice. 1..=9 are asked here.
const MISS: u32 = 1;
const SKIP: u32 = 2;
const CHANGE: u32 = 3;
const LOUD: u32 = 4;
const ADD: u32 = 5;
const GHOST: u32 = 6;

/// The step as it is played this time: Vary leaves out weak ones, puts ghosts in gaps, and now
/// and then takes another note. Beats stay as they are: they carry the pattern.
fn varied(kind: Kind, groove: &Groove, index: i64, s: &Settings) -> Step {
    let steps = groove.active();
    let count = steps.len() as i64;
    let place = index.rem_euclid(count);
    let mut step = steps[place as usize];
    if s.vary <= 0.0 || groove.is_empty() {
        return step;
    }
    let dice = Dice::new(s.seed, index);
    let per_beat = (1.0 / groove.grid.beats()).round() as i64;
    let strong = index.rem_euclid(per_beat) == 0;
    if step.on {
        step.velocity = (step.velocity * (1.0 + 0.3 * s.vary * dice.miss(LOUD))).clamp(0.0, 1.0);
        let weak = !strong && (step.velocity < 0.7 || styles::manner(kind, step.style).ghost);
        if weak && dice.happens(SKIP, 0.25 * s.vary) {
            step.on = false;
        } else if !strong && dice.happens(CHANGE, 0.2 * s.vary) {
            match (kind.is_guitar() && step.part != Part::Note, step.degree) {
                (true, _) => step.part = if step.part == Part::All { Part::High } else { Part::All },
                (_, Degree::Root) => step.degree = Degree::Octave,
                (_, Degree::Octave) => step.degree = Degree::Root,
                (_, Degree::Third) => step.degree = Degree::Fifth,
                _ => {}
            }
        }
        return step;
    }
    // Never into a note that still rings.
    let before = (1..=count.min(STEPS as i64)).find_map(|back| {
        let b = steps[(place - back).rem_euclid(count) as usize];
        b.on.then_some((back, b))
    });
    let Some((back, before)) = before else { return step };
    if before.length <= back as f32 && dice.happens(ADD, 0.25 * s.vary) {
        step = Step {
            on: true,
            style: styles::ghost(kind),
            velocity: 0.4 + 0.25 * dice.unit(GHOST),
            length: 0.5,
            degree: before.degree,
            shift: before.shift,
            wah: step.wah,
            ..Step::OFF
        };
    }
    step
}

/// Which way a hand that keeps moving goes at a step.
pub fn goes_up(grid: Grid, index: i64) -> bool {
    match grid {
        Grid::Eighth | Grid::Sixteenth | Grid::SixteenthTriplet => index.rem_euclid(2) == 1,
        // A shuffle is down on the beat and up on the last third.
        Grid::EighthTriplet => index.rem_euclid(3) != 0,
    }
}

#[cfg(test)]
#[path = "tests/groove.rs"]
mod tests;
