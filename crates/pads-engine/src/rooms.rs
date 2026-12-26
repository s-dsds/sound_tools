//! The two rooms a kit can stand in, on the send bus.
//!
//! * [`RoomKind::Smooth`]: the first one, [`crate::room`]: eight reflections a side and a dense tail.
//!   It suits a drum machine. The eight stand alone, which a snare that really cracks shows up.
//! * [`RoomKind::Wood`]: a crowd of reflections within the first hundredth of a second, each darker
//!   than the one before, as walls of wood give them; the rooms of [`amp_kit::Room`].
//!
//! Which one it is belongs to the kit. Kits from before there was a choice stand in the first.

use crate::nap::Nap;
use crate::room::{Room, RoomParams};
use amp_kit::RoomSettings;

/// What the room is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum RoomKind {
    #[default]
    Smooth,
    Wood,
}

impl RoomKind {
    /// Grows only at its end.
    pub const ALL: [RoomKind; 2] = [RoomKind::Smooth, RoomKind::Wood];

    pub fn name(self) -> &'static str {
        match self {
            RoomKind::Smooth => "Smooth",
            RoomKind::Wood => "Wood",
        }
    }

    /// Stable id for saved state.
    pub fn key(self) -> &'static str {
        match self {
            RoomKind::Smooth => "smooth",
            RoomKind::Wood => "wood",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }

    pub fn hint(self) -> &'static str {
        match self {
            RoomKind::Smooth => "An even, silky tail that starts at once: for drum machines and big spaces.",
            RoomKind::Wood => "Walls close by, hundreds of them within a blink: a real room for played drums.",
        }
    }
}

/// Brings the wooden room to the loudness of the first one with the same controls.
const WOOD_LEVEL: f32 = 1.75;
/// How far from the kit one listens: 0 is among the drums.
const DISTANCE: f32 = 0.4;
/// Seconds of silence after which nothing more can come: longer than its longest line.
const HOLD: f64 = 0.13;

struct Wood {
    room: amp_kit::Room,
    nap: Nap,
}

impl Wood {
    fn new(sample_rate: f64) -> Self {
        Self { room: amp_kit::Room::new(sample_rate), nap: Nap::new(HOLD, sample_rate) }
    }

    fn clear(&mut self) {
        self.nap.lie_down();
        self.room.reset();
    }

    /// As [`Room::process`].
    fn process(&mut self, input: [&[f32]; 2], output: [&mut [f32]; 2], p: &RoomParams) -> bool {
        let [l, r] = output;
        if self.nap.asleep() && input.iter().all(|x| x.iter().all(|v| *v == 0.0)) {
            return false;
        }
        l.copy_from_slice(input[0]);
        r.copy_from_slice(input[1]);
        self.room.set(&RoomSettings { size: p.size, decay: p.decay, tone: 1.0 - p.damp, distance: DISTANCE, mix: 1.0 });
        let room = &mut self.room;
        self.nap.through(l, r, |piece| match piece {
            Some((l, r)) => {
                room.process(l, r);
                l.iter_mut().chain(r).for_each(|v| *v *= WOOD_LEVEL);
            }
            None => room.reset(),
        })
    }
}

pub(crate) struct Rooms {
    smooth: Room,
    wood: Wood,
    kind: RoomKind,
    /// What the room that was left still says.
    spare: [Vec<f32>; 2],
    silence: Vec<f32>,
}

impl Rooms {
    pub fn new(sample_rate: f64, max_block: usize) -> Self {
        let buffer = || vec![0.0; max_block];
        Self {
            smooth: Room::new(sample_rate),
            wood: Wood::new(sample_rate),
            kind: RoomKind::default(),
            spare: [buffer(), buffer()],
            silence: buffer(),
        }
    }

    /// From now on this one hears the drums; the other one rings out.
    pub fn choose(&mut self, kind: RoomKind) {
        self.kind = kind;
    }

    /// Whether both are silent and have nothing left to ring.
    pub fn idle(&self) -> bool {
        self.smooth.idle() && self.wood.nap.asleep()
    }

    pub fn clear(&mut self) {
        self.smooth.clear();
        self.wood.clear();
    }

    /// Writes the answer to `input` into `output` (all four as long). False, with `output` of no
    /// use, when nothing rings and the input is silent.
    pub fn process(&mut self, input: [&[f32]; 2], output: [&mut [f32]; 2], p: &RoomParams) -> bool {
        let [l, r] = output;
        let n = l.len();
        let rang = match self.kind {
            RoomKind::Smooth => self.smooth.process(input, [&mut *l, &mut *r], p),
            RoomKind::Wood => self.wood.process(input, [&mut *l, &mut *r], p),
        };
        let [a, b] = &mut self.spare;
        let (a, b, none) = (&mut a[..n], &mut b[..n], &self.silence[..n]);
        let left = match self.kind {
            RoomKind::Smooth => self.wood.process([none, none], [&mut *a, &mut *b], p),
            RoomKind::Wood => self.smooth.process([none, none], [&mut *a, &mut *b], p),
        };
        if left {
            if !rang {
                l.fill(0.0);
                r.fill(0.0);
            }
            l.iter_mut().zip(a).for_each(|(l, a)| *l += *a);
            r.iter_mut().zip(b).for_each(|(r, b)| *r += *b);
        }
        rang || left
    }
}

#[cfg(test)]
mod tests;
