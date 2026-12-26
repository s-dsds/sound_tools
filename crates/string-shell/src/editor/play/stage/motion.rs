//! What moves on the stage: the strings as far as the engine says they swing, and the hand that struck
//! them, slowed down enough to be seen.

use super::board::Board;
use string_engine::kind::MAX_STRINGS;
use string_engine::player::styles::{Manner, Means};
use string_engine::Telemetry;

/// Turns of a string on screen in a second. The real ones would be a blur, and that is drawn as one.
const TURNS: f32 = 5.3;
/// How fast a swing falls behind the engine's, per second.
const FALL: f32 = 9.0;
/// How long the light of a stroke lasts, in seconds.
pub const FLASH: f32 = 0.32;
/// The least a hand takes across the strings on screen, and how long it needs back.
const SWEEP: f32 = 0.09;
const BACK: f32 = 0.24;

/// How fast a string that was bent is straight again once it is let go of, per second.
const BACK_UP: f32 = 22.0;
/// The most a string is bent, in semitones: a wheel at the end of its widest range.
const WIDEST: f32 = 24.0;

/// What is seen of one string.
#[derive(Clone, Copy, Debug)]
pub struct Swing {
    /// 0..=1.
    pub amount: f32,
    pub phase: f32,
    /// Seconds since it was struck.
    pub age: f32,
    hits: u8,
    /// Where it is stopped, in frets, and a light that follows the finger.
    pub fret: f32,
    pub trail: f32,
    /// How much higher it sounds than where it is stopped, in semitones: fingers that push it or rock on it,
    /// and the wheel.
    pub bend: f32,
    /// The string whose place on the neck says which way it is pushed: its own, or that of one that was bent
    /// before it. Two that go different ways could meet.
    pub leads: usize,
    /// Others are bent with it.
    pub crowd: bool,
    /// It hardly has a pitch: a palm or a resting finger is on it.
    pub dead: bool,
}

impl Default for Swing {
    fn default() -> Self {
        let (amount, phase, fret, trail, bend) = Default::default();
        Self { amount, phase, age: f32::MAX, hits: 0, fret, trail, bend, leads: 0, crowd: false, dead: false }
    }
}

impl Swing {
    /// The light of the stroke, 1 at first.
    pub fn flash(&self) -> f32 {
        (1.0 - self.age / FLASH).clamp(0.0, 1.0)
    }
}

/// The last stroke of the hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub age: f32,
    pub up: bool,
    pub style: u8,
    /// Seconds after the first string.
    pub met: [Option<f32>; MAX_STRINGS],
}

#[derive(Default)]
pub struct Motion {
    pub swings: [Swing; MAX_STRINGS],
    strokes: u8,
    pub stroke: Option<Stroke>,
    /// Where the bow is, -1..=1, and which way it goes.
    pub bow: f32,
    /// Another number in every frame in which something moves.
    pub tick: u32,
}

/// Something finite between 0 and `most`.
fn sound(x: f32, most: f32) -> f32 {
    if x.is_finite() { x.clamp(0.0, most) } else { 0.0 }
}

impl Motion {
    /// The engine's news, and the manner of the style in play. Not `playing`: whatever still swings comes to
    /// rest.
    pub fn follow(&mut self, tel: &Telemetry, playing: bool, manner: &Manner, dt: f32) {
        let dt = sound(dt, 0.5);
        let bowed = matches!(manner.means, Means::Bow);
        let mut leads = self.swings.iter().find(|s| s.bend != 0.0).map(|s| s.leads);
        for (i, (swing, view)) in self.swings.iter_mut().zip(&tel.strings).enumerate() {
            let level = if playing { sound(view.level, 1.0) } else { 0.0 };
            swing.age += dt;
            if playing && swing.hits != view.hits && (level > 0.0 || view.held) {
                swing.age = 0.0;
                swing.dead = view.damped > 0.5;
            }
            swing.hits = view.hits;
            // The wheel bends every string; it is seen on those that are held.
            let bent = playing && view.held && view.bend.is_finite();
            let to = if bent { view.bend.clamp(-WIDEST, WIDEST) } else { 0.0 };
            if swing.bend == 0.0 && to != 0.0 {
                swing.leads = *leads.get_or_insert(i);
            }
            swing.bend = if to != 0.0 { to } else { swing.bend * (-BACK_UP * dt).exp() };
            if swing.bend.abs() < 0.01 {
                swing.bend = 0.0;
            }
            let to = level.powf(0.5);
            swing.amount = if to > swing.amount { to } else { to + (swing.amount - to) * (-FALL * dt).exp() };
            if swing.amount < 0.01 {
                swing.amount = 0.0;
            }
            swing.phase = (swing.phase + dt * TURNS * std::f32::consts::TAU).rem_euclid(std::f32::consts::TAU);
            swing.fret = sound(view.fret, 40.0);
            swing.trail = swing.fret + (swing.trail - swing.fret) * (-7.0 * dt).exp();
            if (swing.trail - swing.fret).abs() < 0.02 || swing.age < 1e-6 {
                swing.trail = swing.fret;
            }
        }
        let crowd = self.swings.iter().filter(|s| s.bend != 0.0).count() > 1;
        self.swings.iter_mut().for_each(|s| s.crowd = crowd);
        if let Some(stroke) = &mut self.stroke {
            stroke.age += dt;
        }
        if playing && self.strokes != tel.strokes {
            self.stroke = Some(Stroke { age: 0.0, up: tel.up, style: tel.style, met: tel.strum });
        } else if let Some(stroke) = &mut self.stroke {
            // The later strings of a slow one come in later.
            if stroke.age < 0.5 {
                stroke.met = tel.strum;
            }
        }
        self.strokes = tel.strokes;
        let going = playing && bowed && tel.strings.iter().any(|s| s.held && s.level > 1e-3);
        if going {
            self.bow += dt * 0.55 * if tel.up { 1.0 } else { -1.0 };
            self.bow = self.bow.clamp(-1.0, 1.0);
        } else {
            self.bow -= self.bow * (3.0 * dt).min(1.0);
        }
        if self.is_moving() {
            self.tick = self.tick.wrapping_add(1);
        }
    }

    pub fn is_moving(&self) -> bool {
        self.swings.iter().any(|s| s.amount > 0.0 || s.age < FLASH || s.trail != s.fret || s.bend != 0.0)
            || self.stroke.is_some_and(|s| s.age < 1.0) || self.bow.abs() > 0.01
    }
}

impl Stroke {
    /// Its first and its last string, in the order they were met.
    pub fn strings(&self) -> Option<(usize, usize)> {
        let met = |i: &usize| self.met[*i].is_some();
        let (low, high) = ((0..MAX_STRINGS).find(met)?, (0..MAX_STRINGS).rev().find(met)?);
        Some(if self.up { (high, low) } else { (low, high) })
    }

    /// Where the hand is because of it: a height, and how much that counts against where it rests, 1..=0.
    pub fn hand(&self, b: &Board, x: f32) -> Option<(f32, f32)> {
        let (first, last) = self.strings()?;
        let took = self.met.iter().flatten().fold(SWEEP, |most, t| most.max(sound(*t, 0.4)));
        // It comes from above the first string and goes on past the last one.
        let way = if self.up { 1.0 } else { -1.0 };
        let (from, to) = (b.y(first, x) - 12.0 * way, b.y(last, x) + 12.0 * way);
        let along = (self.age / took).clamp(0.0, 1.0);
        let back = ((self.age - took) / BACK).clamp(0.0, 1.0);
        (back < 1.0).then(|| (from + (to - from) * along, 1.0 - back * back * (3.0 - 2.0 * back)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::player::styles::manner;
    use string_engine::Kind;
    use ui_kit::Rect;

    fn struck(hits: u8, level: f32) -> Telemetry {
        let mut tel = Telemetry { strokes: hits, ..Telemetry::default() };
        tel.strings[1] = string_engine::telemetry::StringView { fret: 5.0, held: true, level, hits, ..Default::default() };
        tel.strum[1] = Some(0.0);
        tel
    }

    #[test]
    fn a_string_swings_when_it_is_struck_and_comes_to_rest() {
        let mut m = Motion::default();
        m.follow(&struck(1, 0.8), true, manner(Kind::Roots, 0), 0.03);
        assert!(m.swings[1].amount > 0.5 && m.swings[1].flash() == 1.0 && m.swings[0].amount == 0.0 && m.is_moving());
        let tick = m.tick;
        m.follow(&struck(1, 0.4), true, manner(Kind::Roots, 0), 0.03);
        assert!(m.swings[1].flash() < 1.0 && m.tick != tick);
        (0..200).for_each(|_| m.follow(&struck(1, 0.0), false, manner(Kind::Roots, 0), 0.03));
        assert!(!m.is_moving() && m.swings[1].amount == 0.0);
    }

    #[test]
    fn a_string_is_bent_as_far_as_the_engine_says_and_straight_again_at_rest() {
        let mut m = Motion::default();
        let mut tel = struck(1, 0.8);
        for bend in [0.0, 0.7, 2.0, 1.9, -1.0] {
            // The wheel is up for all of them, also for those that are silent.
            tel.strings.iter_mut().for_each(|s| s.bend = bend);
            m.follow(&tel, true, manner(Kind::Wacka, 0), 0.03);
            assert_eq!((m.swings[0].bend, m.swings[1].bend), (0.0, bend));
        }
        tel.strings[1] = string_engine::telemetry::StringView { hits: 1, bend: 2.0, ..Default::default() };
        (0..60).for_each(|_| m.follow(&tel, true, manner(Kind::Wacka, 0), 0.03));
        assert!(m.swings[1].bend == 0.0 && !m.is_moving(), "nothing is left to draw while the wheel stays up");
    }

    #[test]
    fn strings_that_are_bent_together_go_the_same_way() {
        let mut m = Motion::default();
        let mut tel = struck(1, 0.8);
        tel.strings[1].bend = 2.0;
        m.follow(&tel, true, manner(Kind::Wacka, 0), 0.03);
        assert_eq!(m.swings[1].leads, 1);
        tel.strings.iter_mut().for_each(|s| (s.held, s.bend) = (true, 1.0));
        m.follow(&tel, true, manner(Kind::Wacka, 0), 0.03);
        assert!(m.swings.iter().all(|s| s.leads == 1 && s.bend == 1.0 && s.crowd));
        // The next time it is up to another one.
        (0..60).for_each(|_| m.follow(&Telemetry::default(), false, manner(Kind::Wacka, 0), 0.03));
        tel.strings.iter_mut().take(4).for_each(|s| s.held = false);
        m.follow(&tel, true, manner(Kind::Wacka, 0), 0.03);
        assert_eq!((m.swings[4].leads, m.swings[5].leads, m.swings[1].bend), (4, 4, 0.0));
    }

    #[test]
    fn the_hand_goes_across_the_strings_and_back() {
        let b = Board::new(Kind::Wacka, Rect::new(0.0, 52.0, 1240.0, 300.0));
        let met = [None, Some(0.0), Some(0.004), Some(0.008), None, None];
        for up in [false, true] {
            let at = |age: f32| Stroke { age, up, style: 0, met }.hand(&b, 900.0);
            let (first, last) = (at(0.0).unwrap(), at(SWEEP).unwrap());
            assert_eq!(first.0 < last.0, up, "a stroke up goes down the picture: the highest string is on top");
            assert_eq!((first.1, last.1), (1.0, 1.0));
            assert!(at(SWEEP + 0.5 * BACK).unwrap().1 < 1.0 && at(1.0).is_none());
        }
        assert_eq!(Stroke { age: 0.0, up: false, style: 0, met: [None; 6] }.hand(&b, 900.0), None);
    }

    #[test]
    fn nonsense_from_the_engine_stays_out_of_the_picture() {
        let mut m = Motion::default();
        let mut tel = struck(1, f32::NAN);
        tel.strings[1].fret = f32::INFINITY;
        tel.strum[1] = Some(f32::NAN);
        for (dt, bend) in [(f32::NAN, f32::NAN), (-1.0, f32::INFINITY), (0.03, 1e30)] {
            tel.strings[1].bend = bend;
            m.follow(&tel, true, manner(Kind::Upright, 10), dt);
        }
        assert!(m.swings[1].bend == WIDEST);
        let sound = |s: &Swing| [s.amount, s.fret, s.trail, s.phase, s.bend].iter().all(|x| x.is_finite());
        assert!(m.swings.iter().all(sound));
        let b = Board::new(Kind::Roots, Rect::new(0.0, 52.0, 1240.0, 300.0));
        assert!(m.stroke.unwrap().hand(&b, 900.0).unwrap().0.is_finite());
    }
}
