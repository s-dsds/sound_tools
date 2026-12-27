//! The three instruments: what they are built of and how a breath reaches them.
//!
//! The figures of the tubes were found by search around the measured ones, for models that speak
//! at once and hold every note of their range at every pressure. All brass notes sound on the
//! second resonance of a tube cut to the note; the fourth, eighth... valve and partial of the real
//! instrument give the same resonances under the partials that sound, and which one the player is
//! on is heard only while the note changes (see `gesture`).

use crate::brass::{Lips, Tube};
use crate::params::{PLAYERS, SAX, TROMBONE, TRUMPET};
use crate::reed::Cone;
use crate::tuning;

/// How the parts of a breath grow from the softest (0) to the loudest (1): by equal ratios.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span(pub f64, pub f64);

impl Span {
    #[inline]
    pub fn at(self, breath: f64) -> f64 {
        self.0 * (self.1 / self.0).powf(breath)
    }
}

/// The part of an instrument that sounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Body {
    Brass {
        tube: Tube,
        lips: Lips,
        /// Natural frequency of the lips against the note.
        lip: f64,
        open: f64,
        /// How much earlier a wave of pressure 1 arrives at the bell, in seconds. For 5 kPa in
        /// 1.4 m of narrow tube the theory gives 0.17 ms; a trombone has twice that tube.
        steep: f64,
    },
    Reed {
        cone: Cone,
        /// Note whose whole length the missing tip would be, in Hz, and the largest share of the
        /// horn it may take: high notes are played with the horn longer than they need.
        tip_hz: f64,
        most: f64,
        open: Span,
        reed_hz: Span,
        walls_hz: Span,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instrument {
    /// Sounding range, as MIDI keys.
    pub low: u8,
    pub high: u8,
    pub body: Body,
    pub mouth: Span,
    /// How gently the lips close.
    pub gentle: Span,
    /// Loudness beyond what the model gives: from the softest breath to the loudest, in dB. A
    /// reed is held by the lip and closes at a lower pressure when played softly, and the model
    /// counts in that pressure.
    pub reach_db: f64,
    /// Brings the three to about the same level, in dB.
    pub level_db: f64,
    /// Where the bands of its mutes lie against a trumpet's.
    pub size: f32,
    /// How much a bend is made of separate notes (valves, keys) rather than one slide.
    pub stairs: f64,
    /// Its tuning table.
    pub tuning: &'static [tuning::Row],
}

const TRUMPET_LIPS: Lips = Lips { q: 11.9, pull: 9.24 };

static INSTRUMENTS: [Instrument; PLAYERS] = {
    let trumpet = Instrument {
        low: 52,
        high: 82,
        body: Body::Brass {
            tube: Tube { cup_hz: 982.0, cup_z: 1.01, throat: 0.41, bell_hz: 1660.0, keep: 0.937, walls_hz: 8054.0, turn: 0.65 },
            lips: TRUMPET_LIPS,
            lip: 0.65,
            open: 1.13,
            steep: 0.17e-3,
        },
        mouth: Span(0.2, 1.8),
        gentle: Span(1.0, 0.05),
        reach_db: 0.0,
        level_db: 0.0,
        size: 1.0,
        stairs: 0.7,
        tuning: &tuning::TRUMPET,
    };
    let trombone = Instrument {
        low: 40,
        high: 74,
        body: Body::Brass {
            tube: Tube { cup_hz: 718.0, cup_z: 1.01, throat: 0.41, bell_hz: 1000.0, keep: 0.937, walls_hz: 6500.0, turn: 0.65 },
            lips: TRUMPET_LIPS,
            lip: 0.65,
            open: 1.13,
            steep: 0.33e-3,
        },
        mouth: Span(0.3, 1.8),
        gentle: Span(0.7, 0.05),
        reach_db: 4.0,
        level_db: 0.0,
        size: 0.55,
        stairs: 0.0,
        tuning: &tuning::TROMBONE,
    };
    let sax = Instrument {
        low: 44,
        high: 76,
        body: Body::Reed {
            cone: Cone { holes_hz: 760.0, keep: 0.96, tip_hz: 3000.0 },
            tip_hz: 400.0,
            most: 0.3,
            open: Span(0.9, 1.4),
            reed_hz: Span(1500.0, 2600.0),
            walls_hz: Span(1000.0, 2200.0),
        },
        mouth: Span(0.44, 0.64),
        gentle: Span(1.0, 1.0),
        reach_db: 20.0,
        level_db: 0.0,
        size: 0.7,
        stairs: 0.8,
        tuning: &tuning::SAX,
    };
    let mut all = [trumpet; PLAYERS];
    all[TROMBONE] = trombone;
    all[SAX] = sax;
    all[TRUMPET] = trumpet;
    all
};

/// The instrument of player `who`.
pub fn of(who: usize) -> &'static Instrument {
    &INSTRUMENTS[who]
}

/// Share of the horn the missing tip of the cone takes at `hz`.
pub fn tip_share(hz: f64, tip_hz: f64, most: f64) -> f64 {
    let x = hz / tip_hz;
    let y = x / most;
    let y2 = y * y;
    x / (1.0 + y2 * y2).sqrt().sqrt()
}
