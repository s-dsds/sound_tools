//! What the strings are made of.

use crate::setup::{BoardSpec, Setup};

/// One string on its instrument.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StringSpec {
    /// Pitch of the open string.
    pub open_hz: f64,
    /// Metres from nut to bridge.
    pub length: f64,
    /// Kilograms per metre.
    pub mass: f64,
    /// Inharmonicity B of the open string: partial n lies at n f0 sqrt(1 + B n^2).
    pub stiffness: f64,
    /// Seconds for the lowest partials of the open string to fall 60 dB.
    pub sustain: f64,
    /// How much longer than that (or shorter) it rings towards the board and across it. A solid body
    /// gives way towards the board; the bridge of a double bass rocks across it, and the finger that stops
    /// the string there holds it by its flesh, while towards the board it lies on wood.
    pub sides: [f64; 2],
    /// Where partials fall 60 dB in one second by the loss of the highs alone (Hz); it grows with
    /// the square of the frequency.
    pub highs: f64,
    /// What friction between its windings, dirt and skin takes: one over the quality of its partials, so
    /// the higher they are the sooner they die: 60 dB in 2.2 / (`friction` f) seconds. The lowest three or so
    /// go by `sustain`. As specified it is a string that has been on for some months; a new one has a
    /// quarter of that, one that has been on for years four times as much (`StringSettings::bright`).
    pub friction: f64,
    /// What a stopping finger takes at each round trip, in nepers. A fret takes hardly anything.
    pub finger_loss: f64,
    /// Pull (N) of the strongest pluck.
    pub pull: f64,
    /// Cents the strongest pluck starts sharp.
    pub stretch: f64,
    /// How much the winding squeaks and scrapes, 0..=1.
    pub winding: f64,
    /// How smoothly it slides over frets, 0..=1: 0 jumps from one to the next, 1 is as on a bare
    /// board. It is the part of the way between two frets that the flesh takes to roll over one.
    pub smooth: f64,
    /// Seconds a fingertip of the left hand needs to bring the string down when it hammers softly;
    /// hard it takes a third of that. The harder a string is to press, the more the flesh gives way.
    pub landing: f64,
    pub board: BoardSpec,
}

/// `[height, relief]` in mm, `lean, climb, hug, stiffness, loss`: see [`Setup`].
const fn set_up(mm: [f64; 2], lean: f64, climb: f64, hug: f64, stiffness: f64, loss: f64) -> Setup {
    Setup { height: 1e-3 * mm[0], relief: 1e-3 * mm[1], lean, climb, hug, stiffness, loss }
}

// Heights are at the bridge. Over the end of an upright's board that is a fifth less, and there gut is
// set 5 to 8 mm high and steel 4 to 6; at the octave of a bass guitar it is the half, and 2 to 2.5 mm
// there are usual. The rest is chosen by what comes out: how the band from 300 Hz to 2.8 kHz grows over
// time and with the touch. The first of each list clears the board as a normal pluck goes.
const UPRIGHT_BOARD: BoardSpec = BoardSpec {
    frets: 0,
    end: 0.2,
    height: 0.0110,
    relief: 0.0012,
    stiffness: 2.5e5,
    loss: 6.0,
    flesh: 0.03,
    growl: STEEL_GROWL,
    bare: STEEL_GROWL,
};
const STEEL_GROWL: [Setup; 4] = [
    set_up([15.593, 1.2], 0.0, 0.0, 0.0, 2.5e5, 6.0),
    set_up([8.5, 0.4], 0.5, 0.4, 0.12, 1.5e4, 0.3),
    set_up([6.3, 0.3], 0.7, 0.5, 0.15, 1.5e4, 0.3),
    set_up([4.8, 0.3], 0.95, 0.5, 0.18, 1.5e4, 0.3),
];
/// Gut and nylon swing wider and are softer.
const GUT_GROWL: [Setup; 4] = [
    set_up([15.593, 1.2], 0.0, 0.0, 0.0, 2.5e5, 6.0),
    set_up([9.5, 0.4], 0.5, 0.4, 0.12, 6e3, 0.4),
    set_up([7.2, 0.3], 0.7, 0.5, 0.15, 6e3, 0.4),
    set_up([5.5, 0.3], 0.95, 0.5, 0.18, 6e3, 0.4),
];

const BASS_BOARD: BoardSpec = BoardSpec {
    frets: 20,
    end: 0.25,
    height: 0.0062,
    relief: 0.0003,
    stiffness: 6e5,
    loss: 1.2,
    flesh: 0.02,
    growl: ROUND_GROWL,
    bare: MWAH,
};
const ROUND_GROWL: [Setup; 4] = [
    set_up([8.789, 0.3], 0.0, 0.0, 0.0, 6e5, 1.2),
    set_up([6.0, 0.2], 0.25, 0.5, 0.10, 6e4, 0.5),
    set_up([5.0, 0.2], 0.32, 0.5, 0.13, 6e4, 0.5),
    set_up([4.3, 0.2], 0.37, 0.5, 0.15, 6e4, 0.5),
];
/// A smooth winding clanks less.
const FLAT_GROWL: [Setup; 4] = [
    set_up([8.789, 0.3], 0.0, 0.0, 0.0, 6e5, 1.2),
    set_up([6.0, 0.2], 0.23, 0.5, 0.12, 1.5e4, 0.5),
    set_up([5.2, 0.2], 0.28, 0.5, 0.14, 1.5e4, 0.5),
    set_up([4.6, 0.2], 0.33, 0.5, 0.15, 1.5e4, 0.5),
];
const MWAH: [Setup; 4] = [
    set_up([6.0, 0.0], 0.30, 1.0, 0.3, 1e3, 0.3),
    set_up([5.6, 0.0], 0.34, 1.0, 0.3, 1e3, 0.3),
    set_up([5.0, 0.0], 0.40, 1.0, 0.3, 1e3, 0.3),
    set_up([4.5, 0.0], 0.46, 1.0, 0.3, 1e3, 0.3),
];

const GUITAR_BOARD: BoardSpec = BoardSpec {
    frets: 21,
    end: 0.18,
    height: 0.0048,
    relief: 0.0002,
    stiffness: 5e5,
    loss: 0.3,
    flesh: 0.03,
    growl: GUITAR_GROWL,
    bare: GUITAR_GROWL,
};
const GUITAR_GROWL: [Setup; 4] = [
    set_up([6.804, 0.2], 0.0, 0.0, 0.0, 5e5, 0.3),
    set_up([4.8, 0.2], 0.0, 0.0, 0.0, 5e5, 0.3),
    set_up([2.147, 0.2], 0.0, 0.0, 0.0, 5e5, 0.3),
    set_up([0.96, 0.2], 0.0, 0.0, 0.0, 5e5, 0.3),
];

impl StringSpec {
    fn new(open_hz: f64, length: f64, tension: f64, board: BoardSpec) -> Self {
        let speed = 2.0 * length * open_hz;
        Self {
            open_hz,
            length,
            mass: tension / (speed * speed),
            stiffness: 1e-4,
            sustain: 6.0,
            sides: [0.62, 1.25],
            highs: 1500.0,
            friction: 0.001,
            finger_loss: 0.0,
            pull: 8.0,
            stretch: 20.0,
            winding: 0.5,
            smooth: 0.0,
            landing: 0.0022,
            board,
        }
    }

    /// Double bass, 1.05 m. `kind`: 0 steel, 1 gut, 2 nylon; `string` 0 is the low E.
    pub fn for_upright(kind: usize, string: usize) -> Self {
        let s = string.min(3);
        let hz = [41.203, 55.0, 73.416, 97.999][s];
        // Gut and nylon are thicker, and the finger rolls on them.
        let (growl, flesh) = if kind == 0 { (STEEL_GROWL, 0.018) } else { (GUT_GROWL, 0.028) };
        let board = BoardSpec { growl, bare: growl, flesh, ..UPRIGHT_BOARD };
        // Ropes of steel under 270-290 N; gut and nylon slacker and far stiffer for their weight.
        let (tension, stiffness, sustain, highs, winding) = match kind {
            0 => ([285.0, 285.0, 280.0, 275.0][s], [3.6e-4, 2.6e-4, 1.9e-4, 1.4e-4][s], [8.5, 8.0, 7.2, 6.5][s], 1050.0, 0.5),
            1 => ([235.0, 230.0, 225.0, 230.0][s], [4.5e-4, 5e-4, 9e-4, 6e-4][s], [3.0, 2.8, 2.5, 2.3][s], 560.0, 0.25),
            _ => ([250.0, 245.0, 240.0, 240.0][s], [4e-4, 3.6e-4, 3e-4, 2.6e-4][s], [4.2, 4.0, 3.7, 3.4][s], 720.0, 0.35),
        };
        Self {
            stiffness,
            sustain,
            highs,
            friction: [1.0 / 450.0, 1.0 / 140.0, 1.0 / 180.0][kind.min(2)],
            winding,
            sides: [2.2, 0.75],
            finger_loss: 0.018,
            landing: 0.0050,
            pull: 17.0,
            stretch: 24.0,
            ..Self::new(hz, 1.05, tension, board)
        }
    }

    /// Bass guitar, 34 inch. `kind`: 0 flatwound, 1 nickel, 2 tapewound, 3 steel; `string` 0 is
    /// the low E.
    pub fn for_bass(kind: usize, string: usize) -> Self {
        let s = string.min(3);
        let hz = [41.203, 55.0, 73.416, 97.999][s];
        // Decays of new round strings: Fleischer 2000 (loss factors 0.0005-0.001, so 20-50 s for
        // the open ones); flats and old strings die several times faster.
        let (tension, stiffness, sustain, highs, winding) = match kind {
            0 => ([215.0, 205.0, 215.0, 205.0][s], [1.6e-4, 1.1e-4, 9e-5, 7e-5][s], [9.0, 8.5, 8.0, 7.0][s], 950.0, 0.12),
            1 => ([180.0, 185.0, 195.0, 180.0][s], [1.3e-4, 9e-5, 7e-5, 6e-5][s], [16.0, 15.0, 14.0, 12.0][s], 2500.0, 0.7),
            2 => ([170.0, 170.0, 180.0, 170.0][s], [1.8e-4, 1.2e-4, 1e-4, 8e-5][s], [6.5, 6.0, 5.5, 5.0][s], 680.0, 0.06),
            _ => ([180.0, 190.0, 200.0, 185.0][s], [1.2e-4, 8e-5, 6.5e-5, 5.5e-5][s], [18.0, 17.0, 15.0, 13.0][s], 3400.0, 1.0),
        };
        // A finger covers some 15 mm of string, the frets are 25 to 40 mm apart: that much of the way
        // it hands the string over. On a smooth winding it does so without a catch.
        let (smooth, landing) = match kind {
            0 => (0.75, 0.0060),
            1 => (0.45, 0.0045),
            2 => (0.85, 0.0065),
            _ => (0.35, 0.0040),
        };
        Self {
            stiffness,
            sustain,
            highs,
            friction: [1.0 / 260.0, 1.0 / 650.0, 1.0 / 200.0, 1.0 / 850.0][kind.min(3)],
            winding,
            smooth,
            landing,
            finger_loss: 0.012,
            pull: 11.0,
            stretch: 22.0,
            ..Self::new(hz, 0.864, tension, BoardSpec { growl: if smooth > 0.6 { FLAT_GROWL } else { ROUND_GROWL }, ..BASS_BOARD })
        }
    }

    /// Electric guitar, 25.5 inch. `kind`: 0 nickel, 1 flatwound, 2 steel; `string` 0 is the low E.
    pub fn for_guitar(kind: usize, string: usize) -> Self {
        let s = string.min(5);
        let hz = [82.407, 110.0, 146.832, 195.998, 246.942, 329.628][s];
        // 10-46: B of the wound strings as measured by Zollner (1.1e-4, 6.5e-5, 4.5e-5), of the
        // plain ones from their gauge.
        let (tension, stiffness, sustain, highs, winding) = match kind {
            0 => ([78.0, 87.0, 82.0, 74.0, 68.5, 72.0][s], [1.1e-4, 6.5e-5, 4.5e-5, 1.1e-4, 4.5e-5, 2e-5][s], 1.0, 3900.0, 0.8),
            1 => ([105.0, 112.0, 116.0, 96.0, 84.0, 85.0][s], [1.7e-4, 1.1e-4, 8e-5, 6e-5, 6e-5, 2.6e-5][s], 0.6, 1700.0, 0.12),
            _ => ([79.0, 88.0, 83.0, 74.0, 68.5, 72.0][s], [1e-4, 6e-5, 4.2e-5, 1.1e-4, 4.5e-5, 2e-5][s], 1.15, 5200.0, 1.0),
        };
        // As for the bass, with a narrower finger and closer frets. A plain string has no winding.
        let smooth = match kind {
            0 => 0.35,
            1 => 0.7,
            _ => 0.3,
        };
        Self {
            stiffness,
            sustain: [13.0, 12.5, 11.5, 10.5, 9.0, 7.5][s] * sustain,
            highs,
            friction: if s < 3 { [1.0 / 500.0, 1.0 / 230.0, 1.0 / 700.0][kind.min(2)] } else { 1.0 / 1000.0 },
            winding: if s < 3 { winding } else { 0.04 },
            smooth: if s < 3 { smooth } else { 0.4 },
            finger_loss: 0.006,
            pull: [4.5, 4.5, 4.2, 3.6, 3.2, 3.0][s],
            stretch: 16.0,
            ..Self::new(hz, 0.648, tension, GUITAR_BOARD)
        }
    }

    pub(crate) fn clean(self) -> Self {
        let c = crate::clean;
        Self {
            open_hz: c(self.open_hz, 20.0, 1000.0, 100.0),
            length: c(self.length, 0.2, 2.0, 0.7),
            mass: c(self.mass, 1e-4, 0.2, 5e-3),
            stiffness: c(self.stiffness, 0.0, 2e-3, 1e-4),
            sustain: c(self.sustain, 0.05, 120.0, 6.0),
            sides: self.sides.map(|x| c(x, 0.1, 10.0, 1.0)),
            highs: c(self.highs, 100.0, 20_000.0, 1500.0),
            friction: c(self.friction, 0.0, 0.05, 0.001),
            finger_loss: c(self.finger_loss, 0.0, 1.0, 0.0),
            pull: c(self.pull, 0.0, 60.0, 5.0),
            stretch: c(self.stretch, 0.0, 100.0, 20.0),
            winding: c(self.winding, 0.0, 1.0, 0.5),
            smooth: c(self.smooth, 0.0, 1.0, 0.5),
            landing: c(self.landing, 0.0003, 0.03, 0.003),
            board: self.board.clean(),
        }
    }
}

/// What the string and its board are like, on top of the [`StringSpec`]. All 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StringSettings {
    /// How long the strings have been on: 0 for years, 0.5 as specified, for some months, 1 new. It is
    /// what the highs lose on their way; the onset is as bright on old ones, and over sooner.
    pub bright: f64,
    /// How long it rings; 0.5 is as specified.
    pub sustain: f64,
    /// How close it is to the fingerboard, and how the string leans on it. Up to 0.35 it meets the board
    /// only when it is dug into or slapped, 0.5 growls when played firmly, 1 at any touch.
    pub growl: f64,
    /// Frets taken out (instruments without frets have none anyway).
    pub fretless: bool,
    /// Squeaks and scrapes of the hands, those of every stroke too.
    pub noise: f64,
}

impl Default for StringSettings {
    fn default() -> Self {
        Self { bright: 0.5, sustain: 0.5, growl: 0.5, fretless: false, noise: 0.5 }
    }
}
