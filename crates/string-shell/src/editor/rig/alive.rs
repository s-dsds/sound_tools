//! What moves on the canvas: the engine reports at its own pace and stops when nothing sounds; light and
//! reels go on from there and come to rest by themselves.

use super::seats::Cells;
use crate::editor::Ctx;
use string_engine::rig::{BOXES, CABLES};

/// Seconds in which light fades to a third.
const FADE: f32 = 0.16;
/// The same for a spring that was kicked.
const SHAKE: f32 = 0.45;
/// The same for a box on the way to its new place.
const WALK: f32 = 0.055;
/// How far light travels along a cable in a second, in pixels.
pub const FLOW: f32 = 64.0;
/// What a compressor held back lately, so many frames of it.
pub const TRACE: usize = 64;

/// One box.
#[derive(Clone, Copy)]
pub struct Motion {
    /// Peaks before and after it, falling slowly.
    pub input: f32,
    pub output: f32,
    /// Decibels taken away, 0 or less.
    pub held: f32,
    /// Round once with what goes round in it, 0..=1; and seconds of a round, 0 if not known.
    pub turn: f32,
    pub seconds: f32,
    /// Something turns, for as long as it plays.
    pub reel: f32,
    /// How much the springs move, 0..=1.
    pub shake: f32,
    pub trace: [f32; TRACE],
    pub sounds: bool,
}

/// A box at rest.
pub const STILL: Motion = Motion {
    input: 0.0, output: 0.0, held: 0.0, turn: 0.0, seconds: 0.0, reel: 0.0, shake: 0.0, trace: [0.0; TRACE], sounds: false,
};

/// 0..=1 for a peak: nothing at -54 dB, all of it at full scale.
pub fn lit(peak: f32) -> f32 {
    (1.0 + 20.0 * peak.max(1e-9).log10() / 54.0).clamp(0.0, 1.0)
}

/// The same in ten steps: for colours, so that a box is not painted again for a change nobody sees.
pub fn glow(peak: f32) -> f32 {
    (10.0 * lit(peak)).round() / 10.0
}

fn fall(now: f32, to: f32, dt: f32, time: f32) -> f32 {
    let v = to.max(now * (-dt / time).exp());
    if v < 1e-4 { 0.0 } else { v }
}

pub struct Alive {
    pub boxes: [Motion; BOXES],
    /// How bright the light on each cable is, 0..=1.
    pub cables: [f32; CABLES],
    /// Seconds that something has been sounding, for all that goes at an even pace.
    pub clock: f32,
    /// Where the boxes are drawn: on their way to where they belong.
    pub cells: Cells,
    walking: bool,
}

impl Default for Alive {
    fn default() -> Self {
        Self { boxes: [STILL; BOXES], cables: [0.0; CABLES], clock: 0.0, cells: [None; BOXES], walking: false }
    }
}

impl Alive {
    pub fn follow(&mut self, ctx: &Ctx) {
        let (dt, tel) = (ctx.dt, &ctx.tel.rig);
        if ctx.playing {
            // Starts over after an hour or so, before the steps get coarse.
            self.clock = (self.clock + dt) % 4096.0;
        }
        for (m, told) in self.boxes.iter_mut().zip(&tel.boxes) {
            let told = if ctx.playing { *told } else { string_engine::rig::BoxView { seconds: told.seconds, turn: m.turn, ..Default::default() } };
            m.input = fall(m.input, told.input, dt, FADE);
            m.output = fall(m.output, told.output, dt, FADE);
            m.held += (told.held.min(0.0) - m.held) * (1.0 - (-dt / 0.06).exp());
            if m.held > -0.02 {
                m.held = 0.0;
            }
            (m.turn, m.seconds, m.sounds) = (told.turn, told.seconds, ctx.playing);
            if ctx.playing {
                m.reel = (m.reel + dt) % 4096.0;
                m.trace.rotate_left(1);
                m.trace[TRACE - 1] = m.held;
            }
            m.shake = fall(m.shake, 0.55 * lit(told.output), dt, SHAKE);
        }
        for (light, peak) in self.cables.iter_mut().zip(tel.cables) {
            *light = fall(*light, if ctx.playing { lit(peak) } else { 0.0 }, dt, FADE);
        }
    }

    /// A kick from the window: seen at once, whatever the engine says to it.
    pub fn kick(&mut self, place: usize) {
        if let Some(m) = self.boxes.get_mut(place) {
            m.shake = 1.0;
        }
    }

    /// Lets the boxes walk to where they belong. New ones are there at once.
    pub fn walk(&mut self, to: &Cells, dt: f32) {
        self.walking = false;
        let share = 1.0 - (-dt / WALK).exp();
        for (at, to) in self.cells.iter_mut().zip(to) {
            *at = match (*at, *to) {
                (Some(a), Some(b)) if (a.0 - b.0).abs() + (a.1 - b.1).abs() > 0.01 && dt > 0.0 => {
                    self.walking = true;
                    Some((a.0 + share * (b.0 - a.0), a.1 + share * (b.1 - a.1)))
                }
                _ => *to,
            };
        }
    }

    /// Something has not come to rest yet.
    pub fn is_moving(&self) -> bool {
        let boxes = self.boxes.iter().any(|m| m.input > 0.0 || m.output > 0.0 || m.shake > 0.0 || m.held < 0.0);
        self.walking || boxes || self.cables.iter().any(|light| *light > 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_walk_to_their_places_and_new_ones_stand_there_at_once() {
        let mut alive = Alive::default();
        let mut to: Cells = [None; BOXES];
        to[0] = Some((1.0, 1.0));
        alive.walk(&to, 0.03);
        assert_eq!((alive.cells[0], alive.is_moving()), (to[0], false));
        (to[0], to[1]) = (Some((3.0, 1.0)), Some((2.0, 0.0)));
        alive.walk(&to, 0.03);
        assert!(alive.is_moving() && alive.cells[0].is_some_and(|at| at.0 > 1.0 && at.0 < 3.0));
        assert_eq!(alive.cells[1], to[1]);
        (0..40).for_each(|_| alive.walk(&to, 0.03));
        assert_eq!((alive.cells, alive.is_moving()), (to, false));
    }

    #[test]
    fn a_kick_shakes_and_comes_to_rest() {
        let mut m = 1.0;
        let mut frames = 0;
        while m > 0.0 {
            m = fall(m, 0.0, 1.0 / 30.0, SHAKE);
            frames += 1;
        }
        assert!((30..300).contains(&frames), "{frames}");
        assert!(lit(1.0) == 1.0 && lit(0.0) == 0.0 && lit(0.5) > 0.8);
    }
}
