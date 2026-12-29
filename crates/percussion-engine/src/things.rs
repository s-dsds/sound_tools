//! Solid things that are struck: a cowbell, the shell of a timbale, a triangle, a woodblock, a clave. Each is the notes of
//! its parts, moved more or less by a blow at one place or another, and stays: struck again it goes on from what rings.

use crate::bank::{Struck, Tap, FRAMES, LANES};
use crate::rng::{scramble, Rng};
use crate::skin::Blow;

/// Hz, seconds, and how loud it is after a blow at each of two places.
type Note = (f64, f64, [f32; 2]);

pub struct Thing {
    notes: &'static [Note],
    /// Seconds the stick touches it at full force.
    press: f32,
    edge: f32,
    force: f32,
    /// Seconds in which everything falls by 60 dB under a hand.
    hand: f32,
    /// How far a blow lands from the last one, against its notes: 0 never.
    wander: f32,
}

pub const COWBELL: Thing = Thing {
    // Two bent sheets of steel. The two lowest notes are its name; the mouth has them, the neck has what is over them.
    notes: &[
        (561.0, 0.30, [1.0, 0.28]),
        (846.0, 0.36, [0.95, 0.50]),
        (1318.0, 0.21, [0.34, 0.42]),
        (1744.0, 0.18, [0.20, 0.55]),
        (2017.0, 0.19, [0.30, 0.22]),
        (2533.0, 0.16, [0.24, 0.42]),
        (3142.0, 0.14, [0.16, 0.22]),
        (3388.0, 0.12, [0.18, 0.12]),
        (4021.0, 0.11, [0.13, 0.20]),
        (4690.0, 0.09, [0.12, 0.10]),
        (5477.0, 0.08, [0.10, 0.12]),
        (6330.0, 0.06, [0.07, 0.07]),
        (7410.0, 0.05, [0.06, 0.05]),
        (9120.0, 0.04, [0.04, 0.03]),
        (712.0, 0.05, [0.35, 0.10]),
    ],
    press: 0.30e-3,
    edge: 0.18,
    force: 0.23,
    hand: 0.10,
    wander: 0.35,
};

pub const SHELL: Thing = Thing {
    // Thin steel bent round, struck on its side with the shoulder of a stick.
    notes: &[
        (902.0, 0.06, [0.5, 0.5]),
        (1571.0, 0.09, [0.7, 0.7]),
        (2236.0, 0.11, [0.9, 0.9]),
        (2968.0, 0.11, [0.9, 0.9]),
        (3719.0, 0.10, [0.75, 0.75]),
        (4634.0, 0.08, [0.6, 0.6]),
        (5847.0, 0.07, [0.45, 0.45]),
        (7391.0, 0.05, [0.3, 0.3]),
        (9450.0, 0.04, [0.2, 0.2]),
        (486.0, 0.05, [0.4, 0.4]),
    ],
    press: 0.24e-3,
    edge: 0.15,
    force: 0.15,
    hand: 0.05,
    wander: 0.5,
};

pub const TRIANGLE: Thing = Thing {
    // A bent steel rod swings in its own plane and across it at nearly the same pitch: every note twice.
    notes: &[
        (1304.0, 2.5, [0.30, 0.30]),
        (1311.0, 2.3, [0.18, 0.18]),
        (2167.0, 2.4, [0.35, 0.35]),
        (3249.0, 2.2, [0.55, 0.55]),
        (3266.0, 2.1, [0.35, 0.35]),
        (4538.0, 2.0, [0.80, 0.80]),
        (4557.0, 1.9, [0.50, 0.50]),
        (6035.0, 1.7, [0.90, 0.90]),
        (6063.0, 1.6, [0.55, 0.55]),
        (7731.0, 1.4, [0.80, 0.80]),
        (9630.0, 1.1, [0.65, 0.65]),
        (9671.0, 1.0, [0.40, 0.40]),
        (11_720.0, 0.9, [0.45, 0.45]),
        (14_010.0, 0.7, [0.30, 0.30]),
        (16_480.0, 0.5, [0.15, 0.15]),
    ],
    press: 0.14e-3,
    edge: 0.15,
    force: 0.075,
    hand: 0.14,
    wander: 0.5,
};

pub const WOODBLOCK: Thing = Thing {
    // A slot of air under a lip of wood.
    notes: &[
        (1015.0, 0.075, [1.0, 1.0]),
        (868.0, 0.05, [0.55, 0.55]),
        (1874.0, 0.04, [0.32, 0.32]),
        (2698.0, 0.032, [0.28, 0.28]),
        (3975.0, 0.020, [0.18, 0.18]),
        (5630.0, 0.013, [0.12, 0.12]),
        (8100.0, 0.008, [0.07, 0.07]),
    ],
    press: 0.55e-3,
    edge: 0.12,
    force: 0.42,
    hand: 0.05,
    wander: 0.35,
};

pub const CLAVE: Thing = Thing {
    // A short bar of very hard wood over a hollow hand; the overtones of a bar are 2.76 and 5.4.
    notes: &[
        (2380.0, 0.095, [1.0, 1.0]),
        (2496.0, 0.05, [0.25, 0.25]),
        (6545.0, 0.022, [0.16, 0.16]),
        (12_800.0, 0.008, [0.06, 0.06]),
        (1190.0, 0.02, [0.35, 0.35]),
    ],
    press: 0.26e-3,
    edge: 0.05,
    force: 0.36,
    hand: 0.05,
    wander: 0.2,
};

/// What a thing is set to: pitch in semitones, and how long it rings against its own time.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Setting {
    pub tune: f32,
    pub ring: f32,
}

pub struct Solid {
    thing: &'static Thing,
    rate: f64,
    modes: Struck,
    setting: Option<Setting>,
    held: bool,
    /// How fast the hand takes what rings, per second.
    taking: f32,
}

impl Solid {
    pub fn new(thing: &'static Thing, rate: f64) -> Self {
        Self { thing, rate, modes: Struck::new(thing.notes.len().div_ceil(LANES)), setting: None, held: false, taking: 0.0 }
    }

    pub fn rest(&mut self) {
        self.modes.rest();
        (self.setting, self.held, self.taking) = (None, false, 0.0);
    }

    /// Strikes it at one of its two places; `held` if a hand lies on it from now on.
    pub fn strike(&mut self, to: Setting, place: usize, held: bool, blow: &Blow) {
        let t = self.thing;
        if self.setting != Some(to) {
            self.setting = Some(to);
            let pitch = (f64::from(to.tune) / 12.0).exp2();
            for (l, &(hz, seconds, _)) in t.notes.iter().enumerate() {
                self.modes.groups[l / LANES].tune(l % LANES, hz * pitch, seconds * f64::from(to.ring), self.rate);
            }
        }
        let mut rng = Rng::new(blow.seed);
        let v = blow.velocity.clamp(0.02, 1.0);
        let press = t.press * v.powf(-0.65) * (1.0 + 0.25 * blow.vary * rng.both());
        let mut tap = Tap::new(0.0, press, t.edge * (0.2 + v), self.rate);
        for (l, (_, _, loud)) in t.notes.iter().enumerate() {
            let way = if scramble(l as u32 + 5) & 1 == 0 { 1.0 } else { -1.0 };
            let here = 1.0 + t.wander * blow.vary * rng.both();
            tap.gains[l / LANES][l % LANES] = t.force * v.powf(1.35) * way * here * loud[place.min(1)];
        }
        self.modes.tap(tap);
        self.held = held;
    }

    /// A hand closes on it.
    pub fn hold(&mut self) {
        self.held = true;
    }

    /// Once every [`FRAMES`] frames.
    pub fn control(&mut self) {
        self.modes.look();
        if self.modes.awake() == 0 {
            self.taking = if self.held { 6.91 / self.thing.hand } else { 0.0 };
            return;
        }
        let to = if self.held { 6.91 / self.thing.hand } else { 0.0 };
        self.taking += (to - self.taking) * (1.0 - (-(FRAMES as f32) / (0.004 * self.rate as f32)).exp());
        self.modes.steer(0.0, self.taking / self.rate as f32);
    }

    pub fn struck(&mut self) -> &mut Struck {
        &mut self.modes
    }

    pub fn awake(&self) -> usize {
        self.modes.awake()
    }
}
