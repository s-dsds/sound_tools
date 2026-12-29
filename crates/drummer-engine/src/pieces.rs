//! What the parameters make of the eleven pieces, and how a blow changes with its force: where the stick lands,
//! how much of it the hoop gets, tip or shoulder. A drummer does not play louder with the same stroke.

use crate::params::{self as p, Values};
use drum_synth::{Model, Sound};

/// The pieces that stand, in the order of [`crate::mics::PLACES`].
pub const KICK: usize = 0;
pub const SNARE: usize = 1;
pub const TOMS: usize = 2;
pub const HATS: usize = 6;
pub const CRASHES: usize = 7;
pub const RIDE: usize = 9;
pub const SPLASH: usize = 10;
pub const PIECES: usize = 11;

/// Inches across the four toms, from high to low.
const TOM_SIZES: [f32; 4] = [10.0, 12.0, 14.0, 16.0];

/// dB that bring each piece to its place in a kit whose levels are all 0.
pub const TRIMS: [f32; PIECES] = [5.0, -2.5, -2.0, -1.0, 0.0, 2.5, -5.0, 0.0, 1.0, 0.0, 0.0];

/// Positions of the values that a stroke changes, looked up once.
#[derive(Clone, Copy)]
struct At {
    snare_rim: usize,
    snare_place: usize,
    tom_place: usize,
    hat_edge: usize,
    cymbal_place: usize,
    cymbal_tip: usize,
}

/// The sounds of all pieces, as the parameters set them.
#[derive(Clone)]
pub struct Kit {
    pub kick: Sound,
    pub snare: Sound,
    pub stick: Sound,
    pub toms: [Sound; 4],
    pub hats: Sound,
    pub crashes: [Sound; 2],
    pub ride: Sound,
    pub splash: Sound,
    rim: f32,
    tip: f32,
    at: At,
}

fn make(model: Model, values: &[(&str, f32)]) -> Sound {
    values.iter().fold(Sound::new(model), |sound, (key, value)| sound.with(key, *value))
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Kit {
    pub fn new(v: &Values) -> Self {
        // How long metal rings under so much tape, seconds.
        let ring = |longest: f32, damping: f32| longest * (-3.2 * damping).exp();
        let cymbals = v[p::CYMBALS_DAMPING];
        let crash = |size: f32, longest: f32| {
            make(
                Model::PlayedCymbal,
                &[
                    ("tune", v[p::CYMBALS_TUNE]), ("size", size), ("decay", ring(longest, cymbals)), ("weight", v[p::CRASH_WEIGHT]),
                    ("place", 0.0), ("tip", 0.1), ("bloom", v[p::CYMBALS_BLOOM]), ("tone", v[p::CRASH_TONE]),
                ],
            )
        };
        let kick = make(
            Model::PlayedKick,
            &[
                ("size", v[p::KICK_SIZE]), ("tune", v[p::KICK_TUNE]), ("muffle", v[p::KICK_DAMPING]), ("decay", v[p::KICK_RING]),
                ("front", v[p::KICK_FRONT]), ("beater", v[p::KICK_BEATER]), ("bury", v[p::KICK_BURY]), ("slap", v[p::KICK_SLAP]),
                ("bend", v[p::KICK_BEND]), ("place", 0.12),
            ],
        );
        let snare = make(
            Model::PlayedSnare,
            &[
                ("depth", v[p::SNARE_DEPTH]), ("tune", v[p::SNARE_TUNE]), ("muffle", v[p::SNARE_DAMPING]), ("decay", v[p::SNARE_RING]),
                ("shell", v[p::SNARE_SHELL]), ("bottom", v[p::SNARE_BOTTOM]), ("wires", v[p::WIRES]), ("strainer", v[p::STRAINER]),
                ("bend", v[p::SNARE_BEND]), ("tip", v[p::TIP]),
            ],
        );
        let tom = |inches: f32| {
            let size = inches + v[p::TOMS_SIZE];
            make(
                Model::PlayedTom,
                &[
                    ("size", size), ("tune", v[p::TOMS_TUNE]), ("muffle", v[p::TOMS_DAMPING]),
                    ("decay", v[p::TOMS_RING] * (size / 13.0).powf(0.8)), ("bottom", v[p::TOMS_BOTTOM]), ("bend", v[p::TOMS_BEND]),
                    ("tip", v[p::TIP]),
                ],
            )
        };
        let hats = make(
            Model::PlayedHat,
            &[
                ("tune", v[p::HATS_TUNE]), ("decay", ring(8.0, v[p::HATS_DAMPING])), ("weight", v[p::HATS_WEIGHT]),
                ("tone", v[p::HATS_TONE]), ("sizzle", v[p::HATS_SIZZLE]), ("tip", v[p::TIP]),
            ],
        );
        let ride = make(
            Model::PlayedCymbal,
            &[
                ("tune", v[p::CYMBALS_TUNE]), ("size", v[p::RIDE_SIZE]), ("decay", ring(12.0, cymbals)), ("weight", v[p::RIDE_WEIGHT]),
                ("bloom", 0.2), ("tone", v[p::RIDE_TONE]),
            ],
        );
        let splash = crash(10.0, 2.0).with("weight", 0.15).with("bloom", 0.5);
        let of = |model: Model, key: &str| model.index_of(key).unwrap_or(0);
        let at = At {
            snare_rim: of(Model::PlayedSnare, "rim"),
            snare_place: of(Model::PlayedSnare, "place"),
            tom_place: of(Model::PlayedTom, "place"),
            hat_edge: of(Model::PlayedHat, "edge"),
            cymbal_place: of(Model::PlayedCymbal, "place"),
            cymbal_tip: of(Model::PlayedCymbal, "tip"),
        };
        Self {
            kick,
            snare,
            stick: make(Model::Stick, &[("tune", 0.5 * v[p::SNARE_TUNE]), ("hollow", 0.6)]),
            toms: TOM_SIZES.map(tom),
            hats,
            crashes: [crash(v[p::CRASH_SIZE], 4.0), crash(v[p::CRASH_SIZE] + 1.5, 4.8)],
            ride,
            splash,
            rim: v[p::RIM],
            tip: v[p::TIP],
            at,
        }
    }

    /// A stroke on the snare: a ghost note is dropped nearer to the edge, a backbeat goes to the middle and, from
    /// some force on, over the hoop. `rim` is what a rim shot asks for.
    pub fn snare_at(&self, velocity: f32, rim: Option<f32>, aside: f32) -> Sound {
        let mut sound = self.snare;
        sound.values[self.at.snare_place] = mix(0.30, 0.12, smooth(0.05, 0.85, velocity)) + aside / 0.178;
        sound.values[self.at.snare_rim] = rim.unwrap_or(self.rim * smooth(0.55, 0.95, velocity));
        sound
    }

    /// What a rim shot has of the hoop: a good deal more than the hardest backbeat of the kit, but not so much that its
    /// click alone says how loud the kit can be.
    pub fn rim_shot(&self) -> f32 {
        (0.18 + 1.25 * self.rim).min(0.36)
    }

    /// dB by which a stroke of this force is brighter than its modes make it.
    pub fn bright(velocity: f32) -> f32 {
        9.0 * (velocity - 0.15).max(0.0) + 4.0 * smooth(0.1, 0.7, velocity)
    }

    pub fn tom_at(&self, n: usize, velocity: f32, aside: f32) -> Sound {
        let mut sound = self.toms[n.min(3)];
        sound.values[self.at.tom_place] = mix(0.45, 0.32, velocity) + aside / 0.15;
        sound
    }

    /// The tip on top of the closed pair for quiet strokes, more and more of the shoulder on the edge for loud ones;
    /// `edge` says how far out it is played besides.
    pub fn hats_at(&self, velocity: f32, edge: f32, aside: f32) -> Sound {
        let mut sound = self.hats;
        sound.values[self.at.hat_edge] = mix(0.25, 0.42, velocity) + edge + aside / 0.065;
        sound
    }

    /// The ride: 0 on its edge, half way out, or 1 on the bell.
    pub fn ride_at(&self, place: f32, aside: f32) -> Sound {
        let mut sound = self.ride;
        sound.values[self.at.cymbal_place] = place + aside / 0.22;
        // The shoulder for the bell and the edge, the tip in between.
        let tip = if (0.2..0.8).contains(&place) { 0.35 + 0.65 * self.tip } else { 0.2 };
        sound.values[self.at.cymbal_tip] = tip;
        sound
    }
}
