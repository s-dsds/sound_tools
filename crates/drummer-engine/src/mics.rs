//! Where everything stands, and what each microphone hears of it.
//!
//! The close microphones hear their own drum at once and some of their neighbours, late and softly. The pair above
//! hears everything: every piece at its own distance from each of the two, so later and softer the further away it is,
//! once directly and once from the floor. The pair across the room hears the sum of it from three and a half metres,
//! and then the room.

use crate::engine::Ramp;
use crate::pieces::{CRASHES, HATS, KICK, PIECES, SNARE, TOMS};
use amp_kit::{Room, RoomSettings};
use drum_synth::stand::{Heard, FRAMES};
use dsp_kit::filter::one_pole_coef;

/// Metres per second.
const SOUND: f64 = 343.0;

/// Where each piece stands, metres from the snare as the drummer sees it: to the right, away, up from the floor.
pub const PLACES: [[f64; 3]; PIECES] = [
    [0.22, 0.45, 0.30],
    [0.0, 0.0, 0.66],
    [0.12, 0.42, 0.82],
    [0.42, 0.44, 0.80],
    [0.74, 0.24, 0.68],
    [0.80, -0.12, 0.62],
    [-0.42, 0.10, 0.90],
    [-0.38, 0.62, 1.25],
    [0.92, 0.66, 1.30],
    [0.78, 0.40, 1.02],
    [0.16, 0.74, 1.15],
];
/// The pair above, left and right: as far from the snare as each other.
pub const OVER: [[f64; 3]; 2] = [[-0.62, 0.12, 1.95], [0.62, 0.12, 1.95]];
/// What the floor gives back, and Hz above which it does not.
const FLOOR: f32 = 0.42;
const FLOOR_TOP: f64 = 4200.0;

/// One foreign sound in a close microphone: who, how much in dB, how many milliseconds late.
type Foreign = (usize, f32, f64);
const IN_KICK: &[Foreign] = &[(SNARE, -30.0, 1.8)];
const IN_SNARE: &[Foreign] = &[(HATS, -20.0, 1.0), (TOMS, -24.0, 1.2), (KICK, -26.0, 2.0)];
const IN_HATS: &[Foreign] = &[(SNARE, -16.0, 1.0)];
const IN_TOMS: &[Foreign] = &[(KICK, -26.0, 1.5), (SNARE, -26.0, 1.8), (CRASHES, -22.0, 2.2), (CRASHES + 1, -22.0, 2.5)];

/// Where the close microphones sit between left (-1) and right in their own output: hats, then the toms.
const PAN_HATS: f32 = -0.45;
const PAN_TOMS: [f32; 4] = [-0.3, 0.05, 0.4, 0.65];

/// Seconds from the kit to the pair in the room, and Hz above which the air on the way takes it.
const TO_ROOM: f64 = 0.010;
const ROOM_TOP: f64 = 9000.0;
/// dB of the pair in the room, so that its fader at 0 is about as loud as the pair above.
const ROOM_TRIM: f32 = -5.0;
/// dB of the pair above: with its fader at 0 the snare is about as loud there as close by.
const OVER_TRIM: f32 = -5.0;

/// The microphones, each with an output of its own.
pub const CLOSE: usize = 4;
pub const OVERHEADS: usize = 4;
pub const ROOM: usize = 5;
pub const MICS: usize = 6;

/// Left and right gain with the power kept, 1 and 1 in the middle.
fn pan(at: f32) -> [f32; 2] {
    let turn = (0.5 + 0.5 * at) * std::f32::consts::FRAC_PI_2;
    [turn.cos(), turn.sin()].map(|g| g * std::f32::consts::SQRT_2)
}

/// What one piece said lately: close by, and to the left and right of the pair.
struct Line {
    past: [Vec<f32>; 3],
    /// Frames until nothing of it is left on the way.
    left: usize,
}

/// The way of one piece to one of the pair: direct and over the floor, frames late and how loud.
#[derive(Clone, Copy, Default)]
struct Way {
    direct: (usize, f32),
    floor: (usize, f32),
}

pub struct Mics {
    rate: f64,
    lines: Vec<Line>,
    mask: usize,
    at: usize,
    ways: [[Way; 2]; PIECES],
    /// Foreign sounds of kick, snare, hats, toms: who, gain, frames late.
    bleed: [Vec<(usize, f32, usize)>; CLOSE],
    pans: [[f32; 2]; PIECES],
    floor: [f32; 2],
    floor_coef: f32,
    /// The sum of the pairs on its way to the room.
    to_room: [Vec<f32>; 2],
    room_late: usize,
    air: [f32; 2],
    air_coef: f32,
    room: Room,
    /// Whether the room is worked out, whether anything went into it since the last look, and frames since it did.
    room_on: bool,
    loud: bool,
    quiet: usize,
}

impl Mics {
    pub fn new(rate: f64) -> Self {
        let size = ((0.024 * rate) as usize + 64).next_power_of_two();
        let frames = |seconds: f64| (seconds * rate).round() as usize;
        let far = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
        let near = far(PLACES[SNARE], OVER[0]);
        let ways = PLACES.map(|place| {
            OVER.map(|mic| {
                let (direct, floor) = (far(place, mic), far([place[0], place[1], -place[2]], mic));
                let way = |d: f64| (frames(d / SOUND), (near / d) as f32 * 10f32.powf(OVER_TRIM / 20.0));
                let floor = way(floor);
                Way { direct: way(direct), floor: (floor.0, floor.1 * FLOOR) }
            })
        });
        let bleed = [IN_KICK, IN_SNARE, IN_HATS, IN_TOMS]
            .map(|list| list.iter().map(|&(who, db, ms)| (who, 10f32.powf(db / 20.0), frames(ms / 1000.0).max(1))).collect());
        let mut pans = [[1.0; 2]; PIECES];
        pans[HATS] = pan(PAN_HATS);
        for (i, at) in PAN_TOMS.into_iter().enumerate() {
            pans[TOMS + i] = pan(at);
        }
        Self {
            rate,
            lines: (0..PIECES).map(|_| Line { past: [0; 3].map(|_| vec![0.0; size]), left: 0 }).collect(),
            mask: size - 1,
            at: 0,
            ways,
            bleed,
            pans,
            floor: [0.0; 2],
            floor_coef: one_pole_coef(FLOOR_TOP.min(0.4 * rate), rate),
            to_room: [vec![0.0; size], vec![0.0; size]],
            room_late: frames(TO_ROOM),
            air: [0.0; 2],
            air_coef: one_pole_coef(ROOM_TOP.min(0.4 * rate), rate),
            room: Room::new(rate),
            room_on: false,
            loud: false,
            quiet: usize::MAX,
        }
    }

    pub fn reset(&mut self) {
        for line in &mut self.lines {
            line.past.iter_mut().for_each(|x| x.fill(0.0));
            line.left = 0;
        }
        self.to_room.iter_mut().for_each(|x| x.fill(0.0));
        (self.at, self.floor, self.air) = (0, [0.0; 2], [0.0; 2]);
        self.room.reset();
        (self.room_on, self.loud, self.quiet) = (false, false, usize::MAX);
    }

    /// Once every [`FRAMES`] frames, before them.
    pub fn control(&mut self) {
        self.quiet = if std::mem::take(&mut self.loud) { 0 } else { self.quiet.saturating_add(FRAMES) };
        let on = self.quiet <= 2 * self.mask || self.room_on && !self.room.idle();
        if self.room_on && !on {
            self.room.reset();
        }
        self.room_on = on;
        for v in self.floor.iter_mut().chain(&mut self.air).filter(|v| v.abs() < 1e-15) {
            *v = 0.0;
        }
    }

    pub fn set_room(&mut self, size: f32, decay: f32) {
        // The middle of Mix: what comes straight from the kit and what the walls give, both whole.
        self.room.set(&RoomSettings { size, decay, tone: 0.55, distance: 0.55, mix: 0.5 });
    }

    /// The close sound of a piece some frames ago.
    pub fn past(&self, piece: usize, ago: usize, i: usize) -> f32 {
        self.lines[piece].past[0][(self.at + i).wrapping_sub(ago) & self.mask]
    }

    /// Whether a piece said anything lately.
    pub fn sounded(&self, piece: usize) -> bool {
        self.lines[piece].left > 0
    }

    /// Writes what a piece says in the `n` frames to come, or that it is silent.
    pub fn write(&mut self, piece: usize, n: usize, gain: Ramp, heard: Option<&Heard>) {
        let line = &mut self.lines[piece];
        if heard.is_none() && line.left == 0 {
            return;
        }
        line.left = if heard.is_some() { self.mask + 1 } else { line.left.saturating_sub(n) };
        for i in 0..n {
            let at = (self.at + i) & self.mask;
            let g = gain.at(i);
            let x = heard.map_or([0.0; 3], |h| [h.near[i] * g, h.left[i] * g, h.right[i] * g]);
            for (past, x) in line.past.iter_mut().zip(x) {
                past[at] = x;
            }
        }
    }

    /// Whether nothing is on its way any more.
    pub fn idle(&self) -> bool {
        self.lines.iter().all(|l| l.left == 0) && !self.room_on
    }

    /// What the microphones hear in the `n` frames that were just written, added to `out`: kick, snare, hats, toms,
    /// the pair above, the pair in the room, left and right. `bleed` is how much of the foreign sounds.
    /// Then time goes on.
    pub fn hear(&mut self, n: usize, bleed: Ramp, out: &mut [[[f32; FRAMES]; 2]; MICS]) {
        let mask = self.mask;
        let ring = |i: usize, late: usize| (self.at + i).wrapping_sub(late) & mask;
        let own: [&[usize]; CLOSE] = [&[KICK], &[SNARE], &[HATS], &[TOMS, TOMS + 1, TOMS + 2, TOMS + 3]];
        for (mic, pieces) in own.into_iter().enumerate() {
            for &piece in pieces.iter().filter(|p| self.lines[**p].left > 0) {
                let past = &self.lines[piece].past[0];
                for side in 0..2 {
                    let g = self.pans[piece][side];
                    (0..n).for_each(|i| out[mic][side][i] += g * past[ring(i, 0)]);
                }
            }
            for &(piece, gain, late) in self.bleed[mic].iter().filter(|b| self.lines[b.0].left > 0) {
                // The close sound of a cymbal is what a microphone at it would hear; there is none, but the toms' are near.
                let past = &self.lines[piece].past[0];
                for i in 0..n {
                    let x = gain * bleed.at(i) * past[ring(i, late)];
                    out[mic][0][i] += x;
                    out[mic][1][i] += x;
                }
            }
        }
        let (mut floor, mut sum) = ([[0.0f32; FRAMES]; 2], [[0.0f32; FRAMES]; 2]);
        for (piece, line) in self.lines.iter().enumerate().filter(|(_, l)| l.left > 0) {
            for side in 0..2 {
                let (past, way) = (&line.past[1 + side], self.ways[piece][side]);
                for i in 0..n {
                    out[OVERHEADS][side][i] += way.direct.1 * past[ring(i, way.direct.0)];
                    floor[side][i] += way.floor.1 * past[ring(i, way.floor.0)];
                    sum[side][i] += past[ring(i, 0)];
                }
            }
        }
        let trim = 10f32.powf(ROOM_TRIM / 20.0);
        let (mut far, mut loud) = ([[0.0f32; FRAMES]; 2], 0.0f32);
        for side in 0..2 {
            for i in 0..n {
                self.floor[side] += self.floor_coef * (floor[side][i] - self.floor[side]);
                out[OVERHEADS][side][i] += self.floor[side];
                let at = ring(i, 0);
                let x = self.to_room[side][ring(i, self.room_late)];
                self.to_room[side][at] = sum[side][i];
                self.air[side] += self.air_coef * (x - self.air[side]);
                far[side][i] = self.air[side] * trim;
                loud = loud.max(sum[side][i].abs()).max(x.abs());
            }
        }
        self.loud |= loud > 1e-7;
        if self.room_on {
            let [l, r] = &mut far;
            self.room.process(&mut l[..n], &mut r[..n]);
            for side in 0..2 {
                (0..n).for_each(|i| out[ROOM][side][i] += far[side][i]);
            }
        }
        self.at = self.at.wrapping_add(n);
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_snare_is_in_the_middle_and_everything_else_where_it_stands() {
        let mics = Mics::new(48_000.0);
        let way = |piece: usize| mics.ways[piece].map(|w| w.direct);
        assert_eq!(way(SNARE)[0], way(SNARE)[1]);
        let [l, r] = way(HATS);
        assert!(l.0 < r.0 && l.1 > r.1, "the hats are on the left: {l:?} {r:?}");
        let [l, r] = way(TOMS + 3);
        assert!(l.0 > r.0 && l.1 < r.1, "the floor tom is on the right: {l:?} {r:?}");
        assert!(mics.ways.iter().flatten().all(|w| w.floor.0 > w.direct.0 && w.floor.0 < mics.mask));
    }

    #[test]
    fn a_click_reaches_each_microphone_when_it_should() {
        let mut mics = Mics::new(48_000.0);
        mics.set_room(0.3, 0.3);
        let mut out = vec![[[0.0f32; 32]; 2]; 0];
        for b in 0..60 {
            let mut heard = Heard::SILENT;
            if b == 0 {
                (heard.near[0], heard.left[0], heard.right[0]) = (1.0, 1.0, 1.0);
            }
            mics.control();
            mics.write(SNARE, 32, Ramp::still(1.0), (b == 0).then_some(&heard));
            let mut block = [[[0.0f32; 32]; 2]; MICS];
            mics.hear(32, Ramp::still(1.0), &mut block);
            out.extend(block);
        }
        let first = |mic: usize| {
            let x: Vec<f32> = out.iter().skip(mic).step_by(MICS).flat_map(|b| b[0]).collect();
            x.iter().position(|v| v.abs() > 1e-3).unwrap()
        };
        assert_eq!([first(1), first(0), first(2)], [0, 86, 48], "snare, kick, hats");
        assert!((190..220).contains(&first(OVERHEADS)), "above after {}", first(OVERHEADS));
        assert!((478..486).contains(&first(ROOM)), "in the room after {}", first(ROOM));
    }
}
