//! The instruments: what they are built of and how a breath reaches them.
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

    /// The same where there may be nothing at all.
    #[inline]
    pub fn or_none(self, breath: f64) -> f64 {
        if self.0 > 0.0 { self.at(breath) } else { 0.0 }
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
        /// Semitones its notes lie above a tenor's.
        shift: f64,
        /// How much earlier a wave of pressure 1 leaves the horn, in seconds: more in a loud note,
        /// whose real pressure is higher than the model's. 0 in the first one.
        steep: Span,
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
    /// Mean level of its notes in dB at breaths 0, 1/4, 1/2, 3/4 and 1, as the model gives it.
    pub speaks_db: [f32; tuning::BREATHS],
    /// Where the noise of its breath lies.
    pub breath_hz: f64,
    /// What becomes of the tone behind the model; None: nothing.
    pub voice: Option<Voice>,
}

/// What of the tone is made behind the model: a shelf that rises with the breath, two bands where
/// every note is stronger, and an end to the top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voice {
    /// A wave front in air is never quite steep: friction and the way to the listener take the
    /// top. From here on 12 dB per octave go.
    pub top_hz: f64,
    /// Turning point, and how much there is above it in dB, from soft to loud.
    pub shelf_hz: f64,
    pub shelf_db: (f32, f32),
    /// Middle, sharpness and height in dB.
    pub formants: [(f64, f64, f32); 2],
}

const PLAIN: Voice = Voice { top_hz: 6000.0, shelf_hz: 1000.0, shelf_db: (0.0, 0.0), formants: [(1000.0, 1.0, 0.0); 2] };

/// How the instruments are built, as the section's parameters say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Make {
    /// Lips that touch gently, and noise that is breath.
    pub clean: bool,
    /// The open saxophone, and which one of [`SIZES`].
    pub open: bool,
    pub size: usize,
}

/// Tenor, alto, baritone.
pub const SIZES: usize = 3;

/// About the same for every saxophone.
const SAX_SPEAKS: [f32; tuning::BREATHS] = [-19.1, -17.3, -15.8, -14.7, -14.2];

const TRUMPET_LIPS: Lips = Lips { q: 11.9, pull: 9.24, give: 0.0 };
/// The same without the noise of touching.
const CLEAN_LIPS: Lips = Lips { give: 0.6, ..TRUMPET_LIPS };

const INSTRUMENTS: [Instrument; PLAYERS] = {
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
        speaks_db: [-33.5, -25.6, -20.1, -14.8, -10.0],
        breath_hz: 2600.0,
        voice: None,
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
        speaks_db: [-26.7, -21.8, -17.4, -13.4, -9.7],
        breath_hz: 1600.0,
        voice: None,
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
            shift: 0.0,
            steep: Span(0.0, 0.0),
        },
        mouth: Span(0.44, 0.64),
        gentle: Span(1.0, 1.0),
        reach_db: 20.0,
        level_db: 0.0,
        size: 0.7,
        stairs: 0.8,
        tuning: &tuning::SAX,
        speaks_db: SAX_SPEAKS,
        breath_hz: 2200.0,
        voice: None,
    };
    let mut all = [trumpet; PLAYERS];
    all[TROMBONE] = trombone;
    all[SAX] = sax;
    all[TRUMPET] = trumpet;
    all
};

/// Brass whose lips touch gently.
const fn clean(mut what: Instrument, top_hz: f64, tuning: &'static [tuning::Row], speaks_db: [f32; tuning::BREATHS]) -> Instrument {
    if let Body::Brass { tube, lip, open, steep, .. } = what.body {
        what.body = Body::Brass { tube, lips: CLEAN_LIPS, lip, open, steep };
    }
    what.tuning = tuning;
    what.speaks_db = speaks_db;
    what.voice = Some(Voice { top_hz, ..PLAIN });
    what
}

/// A saxophone that opens up: `scale` is how much higher than a tenor's everything in it lies.
const fn open_sax(low: u8, high: u8, scale: f64, shift: f64, tuning: &'static [tuning::Row]) -> Instrument {
    Instrument {
        low,
        high,
        body: Body::Reed {
            cone: Cone { holes_hz: 950.0 * scale, keep: 0.96, tip_hz: 3000.0 * scale },
            tip_hz: 400.0 * scale,
            most: if scale < 1.0 { 0.3 } else { 0.28 },
            open: Span(0.9, 1.4),
            reed_hz: Span(1550.0 * scale, 3200.0 * scale),
            walls_hz: Span(1000.0 * scale, 2200.0 * scale),
            shift,
            steep: Span(0.1e-3 / scale, 0.6e-3 / scale),
        },
        // The voice makes the loud notes louder by itself.
        reach_db: 12.0,
        level_db: -5.6,
        size: 0.7 * scale as f32,
        tuning,
        breath_hz: if scale > 1.0 { 3000.0 } else { 2200.0 * scale },
        voice: Some(Voice {
            top_hz: if scale > 1.0 { 6800.0 } else { 6000.0 },
            shelf_hz: 1300.0 * scale,
            shelf_db: (-4.0, 8.0),
            formants: [(1250.0 * scale, 1.2, 4.0), (2900.0 * scale, 1.5, 3.0)],
        }),
        ..INSTRUMENTS[SAX]
    }
}

static BEFORE: [Instrument; PLAYERS] = INSTRUMENTS;
static CLEAN: [Instrument; 2] = [
    clean(INSTRUMENTS[TRUMPET], 6000.0, &tuning::TRUMPET_CLEAN, [-33.5, -25.6, -20.1, -14.8, -10.0]),
    clean(INSTRUMENTS[TROMBONE], 4800.0, &tuning::TROMBONE_CLEAN, [-26.7, -21.8, -17.4, -13.4, -9.7]),
];
static OPEN: [Instrument; SIZES] = [
    open_sax(44, 76, 1.0, 0.0, &tuning::TENOR_OPEN),
    open_sax(49, 81, 1.4, 5.8, &tuning::ALTO_OPEN),
    open_sax(36, 69, 0.7, -6.2, &tuning::BARITONE_OPEN),
];

/// The instrument of player `who` as it was first built.
pub fn of(who: usize) -> &'static Instrument {
    &BEFORE[who]
}

/// The instrument of player `who`, built as `make` says.
pub fn made(who: usize, make: Make) -> &'static Instrument {
    match who {
        SAX if make.open => &OPEN[make.size.min(SIZES - 1)],
        SAX => of(SAX),
        _ if make.clean => &CLEAN[who],
        _ => of(who),
    }
}

/// Share of the horn the missing tip of the cone takes at `hz`.
pub fn tip_share(hz: f64, tip_hz: f64, most: f64) -> f64 {
    let x = hz / tip_hz;
    let y = x / most;
    let y2 = y * y;
    x / (1.0 + y2 * y2).sqrt().sqrt()
}
