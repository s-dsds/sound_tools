//! The wood: the soundboard, which every string pulls at, and the thump of keys and hammers.
//!
//! Most of the sound of a partial comes straight through ([`heard`]): how well the board radiates its frequency,
//! with bumps and dips that are the same for every key. The rest rings through [`Board`], some eighty
//! modes of the wood that answer the attack and not only the note.

use crate::keybed::chance;
use crate::lanes::{Ring, LANES, V};
use crate::strings::STEP;
use std::f64::consts::TAU;

const GROUPS: usize = 12;
const MODES: usize = GROUPS * LANES;
/// The last ones are the case and the keys: knocked on, never pulled at by a string.
const WOOD: usize = 8;
/// Places along the bridge.
const PLACES: usize = 3;

/// A smooth bump-and-dip line over the frequency, about -1..=1, another for every `salt`.
fn uneven(hz: f64, salt: u32) -> f64 {
    const PERIODS: [f64; 6] = [97.0, 171.0, 263.0, 431.0, 797.0, 1777.0];
    let sum: f64 = PERIODS.iter().enumerate().map(|(i, p)| (TAU * (hz / p + 0.5 * chance(i as u32, salt))).sin()).sum();
    sum / 6f64.sqrt()
}

/// How far the bumps and dips take a partial at `hz` above the smooth line, both sides together.
pub fn bump(hz: f64) -> f64 {
    1.0 + 0.09 * uneven(hz, 40) + 0.12 * (uneven(hz, 41) + uneven(hz, 42))
}

/// How loud a partial at `hz` of `key` is heard on the left and on the right.
pub fn heard(hz: f64, key: f64, size: f64) -> [f64; 2] {
    // Small boards do not move the air down there; no board does much above a few kHz.
    let low = 95.0 * 0.62f64.powf(size);
    let bottom = (hz / low).powi(2) / (1.0 + (hz / low).powi(2));
    let top = (hz / 600.0).min(2.0).powf(0.4) / (1.0 + (hz / 4200.0).powi(2)).sqrt();
    let place = ((key - 62.0) / 46.0).clamp(-1.0, 1.0);
    [(1.0, 41), (-1.0, 42)].map(|(side, salt)| {
        let near = 1.0 - 0.45 * side * place;
        bottom * top * near * (1.0 + 0.09 * uneven(hz, 40) + 0.24 * uneven(hz, salt)).max(0.2)
    })
}

#[derive(Clone, Copy, Default)]
struct Group {
    ring: Ring,
    from: [V; PLACES],
    knock: V,
    left: V,
    right: V,
}

/// What pulls at the board and knocks on it, frame by frame.
#[derive(Clone, Copy, Default)]
pub struct Pull {
    pub places: [[f32; STEP]; PLACES],
    pub knock: [f32; STEP],
}

impl Pull {
    /// Adds the pull of a key, which lies between two of the places.
    pub fn add(&mut self, key: u8, pull: &[f32; STEP]) {
        let along = ((f32::from(key) - 30.0) / 35.0).clamp(0.0, 1.999);
        let (at, part) = (along as usize, along.fract());
        for i in 0..STEP {
            self.places[at][i] += (1.0 - part) * pull[i];
            self.places[at + 1][i] += part * pull[i];
        }
    }
}

pub struct Board {
    rate: f64,
    size: f64,
    groups: [Group; GROUPS],
    awake: bool,
}

/// Pitch and time to fall by 60 dB of every mode of the wood.
fn wood(size: f64) -> [(f64, f64); MODES] {
    let mut hz = 72.0 * 0.72f64.powf(size);
    std::array::from_fn(|i| {
        let id = i as u32;
        if i >= MODES - WOOD {
            // Keys and case.
            let k = (i + WOOD - MODES) as f64;
            return (82.0 * 1.27f64.powf(k) * (1.0 + 0.05 * chance(id, 60)), 0.045);
        }
        let here = hz;
        hz += (34.0 + 0.004 * hz) * (1.0 + 0.45 * chance(id, 61)) * 0.86f64.powf(size);
        (here, 0.42 * (here / 100.0).powf(-0.45) * (1.0 + 0.25 * chance(id, 62)))
    })
}

impl Board {
    pub fn new(rate: f64) -> Self {
        let mut board = Self { rate, size: -1.0, groups: [Group::default(); GROUPS], awake: false };
        board.resize(0.0);
        board
    }

    /// Another board, which goes on ringing as this one does.
    pub fn resize(&mut self, size: f64) {
        if size == self.size {
            return;
        }
        self.size = size;
        for (i, (hz, t60)) in wood(size).into_iter().enumerate() {
            let (g, l, id) = (&mut self.groups[i / LANES], i % LANES, i as u32);
            let loss = 6.907_755 / t60;
            let keep = (-loss / self.rate).exp();
            let (s, c) = (TAU * hz.min(0.45 * self.rate) / self.rate).sin_cos();
            (g.ring.cos.0[l], g.ring.sin.0[l]) = ((keep * c) as f32, (keep * s) as f32);
            let case = i >= MODES - WOOD;
            for (p, from) in g.from.iter_mut().enumerate() {
                // A string holds a steady note at a mode for as long as it likes: by the loss it comes out the same.
                from.0[l] = if case { 0.0 } else { (loss / self.rate * chance(id, 70 + p as u32)) as f32 };
            }
            let deep = (hz / 300.0).min(1.0) / (1.0 + (hz / 1500.0).powi(2));
            g.knock.0[l] = (TAU * hz / self.rate * if case { 1.0 } else { 0.5 * deep } * chance(id, 75)) as f32;
            let loud = 1.9 / (1.0 + (hz / 1500.0).powi(2)).sqrt();
            for (side, salt) in [(&mut g.left, 76), (&mut g.right, 77)] {
                side.0[l] = (loud * (0.8 * chance(id, 78) + 0.6 * chance(id, salt))) as f32;
            }
        }
    }

    pub fn clear(&mut self) {
        self.groups.iter_mut().for_each(|g| g.ring.still());
        self.awake = false;
    }

    pub fn is_silent(&self) -> bool {
        !self.awake
    }

    /// Adds what the wood makes of it to both sides.
    pub fn render(&mut self, pull: &Pull, left: &mut [f32; STEP], right: &mut [f32; STEP]) {
        let pulled = pull.places.iter().chain([&pull.knock]).flatten().any(|x| x.abs() > 1e-9);
        if !pulled && !self.awake {
            return;
        }
        let mut sum = [[V::ZERO; 2]; STEP];
        let mut most = 0.0f32;
        for g in &mut self.groups {
            let mut ring = g.ring;
            for (i, s) in sum.iter_mut().enumerate() {
                let [a, b, c] = [0, 1, 2].map(|p| g.from[p] * V::all(pull.places[p][i]));
                ring.re = ring.re + a + b + c + g.knock * V::all(pull.knock[i]);
                ring.turn();
                // The displaced half of the turn: a push is not heard before it has moved something.
                s[0] = s[0] + ring.im * g.left;
                s[1] = s[1] + ring.im * g.right;
            }
            g.ring = ring;
            most = most.max(ring.most(&V::all(1.0)));
        }
        for (i, s) in sum.iter().enumerate() {
            left[i] += s[0].sum();
            right[i] += s[1].sum();
        }
        self.awake = pulled || most > 1e-14;
        if !self.awake {
            self.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_modes_of_the_wood_fill_its_range() {
        for size in [0.0, 1.0] {
            let all = wood(size);
            let board = &all[..MODES - WOOD];
            println!("{size}: {:.0} to {:.0} Hz", board[0].0, board[board.len() - 1].0);
            assert!((40.0..90.0).contains(&board[0].0) && (2500.0..5500.0).contains(&board[board.len() - 1].0));
            assert!(board.windows(2).all(|w| (10.0..100.0).contains(&(w[1].0 - w[0].0))));
            assert!(all.iter().all(|m| (0.03..0.8).contains(&m.1)));
        }
    }

    #[test]
    fn a_knock_rings_out() {
        let mut board = Board::new(48_000.0);
        let mut pull = Pull::default();
        pull.knock[0] = 1.0;
        let (mut l, mut r) = ([0.0; STEP], [0.0; STEP]);
        board.render(&pull, &mut l, &mut r);
        assert!(!board.is_silent());
        for _ in 0..12_000 {
            board.render(&Pull::default(), &mut [0.0; STEP], &mut [0.0; STEP]);
        }
        assert!(board.is_silent());
    }
}
