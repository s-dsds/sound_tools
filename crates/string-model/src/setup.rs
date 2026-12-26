//! How the neck is set up: how far the string is above the fingerboard, what it meets there, and
//! what Growl and a bare board make of it.

use crate::board::{Surface, PLACES};
use crate::pair::Pair;
use crate::string::StringVoice;

/// The settings of [`crate::StringSettings::growl`] that a [`BoardSpec`] describes; it goes evenly from one
/// to the next. Below the first the string only gets higher.
pub const GROWLS: [f64; 4] = [0.35, 0.5, 0.75, 1.0];

/// The fingerboard under a string.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoardSpec {
    /// Frets there are; 0 is a bare board.
    pub frets: u32,
    /// Metres from the bridge to the end of a bare board.
    pub end: f64,
    /// Height of the string over the line of the board at the bridge (m) and hollow of the neck in
    /// its middle, for the finger that brings the string down: it does not hit harder on a neck set
    /// up to growl.
    pub height: f64,
    pub relief: f64,
    /// Stiffness (N/m) and loss (Ns/m) of what the string hits.
    pub stiffness: f64,
    pub loss: f64,
    /// Nepers the finger takes at each round trip on a bare board, at least.
    pub flesh: f64,
    /// How it is set up at each of [`GROWLS`], as it is and with the frets out.
    pub growl: [Setup; 4],
    pub bare: [Setup; 4],
}

/// One set-up of the neck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    /// Height of the string over the line of the board at the bridge (m): the clearance grows evenly
    /// from the stop to there. The action at the octave is half of it, and the relief.
    pub height: f64,
    /// Hollow of the neck in its middle (m).
    pub relief: f64,
    /// Angle (rad) at which the string meets the board: with 0 only what swings straight towards it
    /// gets there, and a finger that plucks across the board leaves hardly any of that.
    pub lean: f64,
    /// How much lower the string is up the neck, 0..=1: with 1 half as high an octave up.
    pub climb: f64,
    /// How far from the stop (m, on the open string) it stays close to the board before it rises to
    /// its height: half as high there as on a straight line.
    pub hug: f64,
    /// Stiffness (N/m) and loss (Ns/m) of a contact at first, before it is as hard as the board.
    pub stiffness: f64,
    pub loss: f64,
}

impl Setup {
    /// From `self` to `o`, `u` 0..=1. What is felt as a ratio goes by ratios.
    fn mix(&self, o: &Setup, u: f64) -> Setup {
        let even = |a: f64, b: f64| a + (b - a) * u;
        let ratio = |a: f64, b: f64| a * (b / a).powf(u);
        Setup {
            height: ratio(self.height, o.height),
            relief: even(self.relief, o.relief),
            lean: even(self.lean, o.lean),
            climb: even(self.climb, o.climb),
            hug: even(self.hug, o.hug),
            stiffness: ratio(self.stiffness, o.stiffness),
            loss: even(self.loss, o.loss),
        }
    }

    fn clean(self) -> Self {
        let c = crate::clean;
        Setup {
            height: c(self.height, 0.0003, 0.1, 0.005),
            relief: c(self.relief, 0.0, 0.01, 0.0),
            lean: c(self.lean, -1.5, 1.5, 0.0),
            climb: c(self.climb, 0.0, 1.0, 0.0),
            hug: c(self.hug, 0.0, 1.0, 0.0),
            stiffness: c(self.stiffness, 10.0, 1e7, 3e5),
            loss: c(self.loss, 0.0, 1e3, 1.0),
        }
    }
}

impl BoardSpec {
    fn at(&self, growl: f64, bare: bool) -> Setup {
        let list = if bare && self.frets > 0 { &self.bare } else { &self.growl };
        let i = (1..GROWLS.len() - 1).find(|&i| growl < GROWLS[i]).unwrap_or(GROWLS.len() - 1);
        let u = (growl - GROWLS[i - 1]) / (GROWLS[i] - GROWLS[i - 1]);
        let mut s = list[i - 1].mix(&list[i], u.clamp(0.0, 1.0));
        // From here on out of reach.
        s.height *= 3.2f64.powf(2.0 * (GROWLS[0] - growl).max(0.0));
        s
    }

    pub(crate) fn clean(self) -> Self {
        let c = crate::clean;
        Self {
            frets: self.frets.min(36),
            end: c(self.end, 0.02, 1.5, 0.2),
            height: c(self.height, 0.0005, 0.1, 0.005),
            relief: c(self.relief, 0.0, 0.01, 0.0),
            stiffness: c(self.stiffness, 1e3, 1e7, 3e5),
            loss: c(self.loss, 0.0, 1e3, 1.0),
            flesh: c(self.flesh, 0.0, 1.0, 0.03),
            growl: self.growl.map(Setup::clean),
            bare: self.bare.map(Setup::clean),
        }
    }
}

impl StringVoice {
    /// Height of the string, as it is stopped now, over the board at `semitones` (m).
    pub(crate) fn height_at(&self, semitones: f64) -> f64 {
        // As set up normally: a hammer-on is not to be louder for a string that never buzzes.
        let b = &self.spec.board;
        self.clearance(self.spec.length * 2f64.powf(-semitones / 12.0), b.height, b.relief, 0.0)
    }

    /// Room under the string at `x` metres from the bridge.
    fn clearance(&self, x: f64, height: f64, relief: f64, hug: f64) -> f64 {
        let whole = self.spec.length;
        let l = self.length().max(x);
        let nut = if self.stop < 0.5 { 0.0005 * x / whole } else { 0.0 };
        let away = l - x;
        let height = height * away / (away + hug * l / whole).max(1e-9);
        height * (1.0 - x / l) + 4.0 * relief * (1.0 - x / l) * (x / whole) + nut
    }

    pub(crate) fn place_board(&mut self) {
        let length = self.spec.length;
        let (cells, free) = (self.cells, self.free);
        let edge = self.length() * 0.985;
        let s = self.spec.board.at(self.settings.growl, self.bare());
        let height = s.height * (self.length() / length).powf(s.climb);
        let mut places = [(0usize, 0.0f64); PLACES];
        let mut n = 0;
        let mut add = |x: f64, clear: f64| {
            let cell = (x * cells).round() as usize;
            if n < PLACES && x < edge && cell + 1 < free && cell >= 1 && (n == 0 || places[n - 1].0 < cell) {
                places[n] = (cell, clear);
                n += 1;
            }
        };
        if self.bare() {
            // Not evenly: a row of equal steps would have a pitch of its own.
            let b = &self.spec.board;
            let end = if b.frets == 0 { b.end } else { length * 2f64.powf(-f64::from(b.frets) / 12.0) };
            for i in 0..PLACES {
                let u = i as f64 / (PLACES - 1) as f64;
                let x = end + (length * 0.985 - end) * (u + 0.012 * (i as f64 * 2.4).sin());
                add(x, self.clearance(x, height, s.relief, s.hug));
            }
        } else {
            for fret in (1..=self.spec.board.frets).rev() {
                let x = length * 2f64.powf(-f64::from(fret) / 12.0);
                add(x, self.clearance(x, height, s.relief, s.hug));
            }
        }
        let b = &self.spec.board;
        let surface = Surface { stiffness: b.stiffness, loss: b.loss, skin: (s.stiffness, s.loss) };
        self.board.set_surface(&surface, self.per_newton, 1.0 / self.rate);
        let faces = Pair([s.lean.cos(), s.lean.sin()]);
        let before = self.waves.out(1);
        self.board.set_places(&mut self.waves, faces, places[..n].iter().copied());
        self.follow_shift(before);
    }

    /// Only a string that swings far enough can reach the board: |y|^2 <= 4 e k (N - k) for a mean
    /// square step e, k cells from one end and N - k from the other.
    pub(crate) fn watch_board(&mut self) {
        let n = self.half();
        // Towards the board, whichever way it faces; at the most, both directions at once.
        let (e, faces) = (self.energy.0, self.board.faces.0);
        let step = faces[0].abs() * e[0].sqrt() + faces[1].abs() * e[1].sqrt();
        let e = 4.0 * 1.6 * step * step;
        self.board.look_out(7.0 * step);
        self.board_on = self.board.touching()
            || self.thumb.on
            || (self.age as f64) < 4.0 * n
            || self.board.places().any(|(k, clear)| e * k as f64 * (n - k as f64) > clear * clear);
    }
}
