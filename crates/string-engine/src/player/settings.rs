//! What the player reads from the parameters, clean and in units of its own.

use super::action::Tool;
use crate::kind::Kind;
use crate::params::{self, bass, chord, foot, groove, hand, play, Block, Values};
use crate::params::{BASS, CHORD, FOOT, GROOVE, HAND, PLAY};
use dsp_kit::rates::RATE_BEATS;

/// What overlapping notes do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Legato { Off, Hammer, Slide, ByInterval }

/// What keys mean on a guitar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyMode { AsPlayed, OneFinger, InKey, Single }

/// What the right hand keys do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightMode { Off, Strokes, Patterns }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction { Alternate, ByBeat, Down, Up }

/// What moves the wah pedal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion { Pedal, Touch, Beat, Strokes, Groove }

/// Positions in `params::play::TARGETS` the player itself moves; the others are the rig's.
pub mod target {
    pub const VIBRATO: usize = 1;
    pub const WAH: usize = 2;
    pub const MUTE: usize = 3;
    pub const DIG: usize = 5;
}

/// Times in seconds, parts 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub style: u8,
    pub latch: bool,
    pub touch: bool,
    /// Under and over these velocities the touch picks another style.
    pub borders: (f32, f32),
    pub velocity: f32,
    pub legato: Legato,
    pub slide: f32,
    pub vibrato: f32,
    pub vib_rate: f32,
    /// Positions in `params::play::TARGETS`.
    pub wheel: usize,
    pub press: usize,
    pub bend: f32,
    pub human: f32,
    pub noise: f32,
    pub neck: i8,
    /// The second right hand of the electric bass, and what it holds for the style Pick.
    pub slap: bool,
    pub plastic: bool,
    /// How much of their force dead strokes keep under a soft touch.
    pub dead: f32,
    pub right: RightMode,
    pub several: bool,
    /// The chord one key stands for, in `chords::ALL`.
    pub quality: u8,
    pub keys: KeyMode,
    pub key: u8,
    pub scale: usize,
    /// First string of the set, and the one after its last.
    pub strings: (usize, usize),
    pub strum: f32,
    pub direction: Direction,
    pub accent: f32,
    pub place: f32,
    pub hard: f32,
    pub dig: f32,
    pub mute: f32,
    pub chop: f32,
    pub release: f32,
    pub wah: bool,
    pub motion: Motion,
    pub pedal: f32,
    pub depth: f32,
    /// Beats of one rock of the pedal.
    pub rock: f64,
    pub foot: f32,
    pub groove: bool,
    pub slot: u8,
    pub key_sync: bool,
    pub speed: f64,
    pub swing: f64,
    /// Seconds, negative is early.
    pub feel: f64,
    pub ghosts: f32,
    pub vary: f32,
    pub seed: u32,
}

impl Settings {
    pub fn new(kind: Kind, values: &Values) -> Self {
        let table = params::table(kind);
        let get = |block: &Block, offset: usize| {
            let i = block.at(offset);
            table[i].spec.sanitize(values[i])
        };
        let on = |block: &Block, offset: usize| get(block, offset) >= 0.5;
        let guitar = kind.is_guitar();
        let ms = |block: &Block, offset: usize| get(block, offset) * 0.001;
        Self {
            style: get(&PLAY, play::STYLE) as u8,
            latch: on(&PLAY, play::LATCH),
            touch: on(&PLAY, play::TOUCH),
            borders: (get(&PLAY, play::SOFT), get(&PLAY, play::HARD)),
            velocity: get(&PLAY, play::VELOCITY),
            legato: match get(&PLAY, play::LEGATO) as u8 {
                0 => Legato::Off,
                1 => Legato::Hammer,
                2 => Legato::Slide,
                _ => Legato::ByInterval,
            },
            slide: ms(&PLAY, play::SLIDE),
            vibrato: get(&PLAY, play::VIBRATO),
            vib_rate: get(&PLAY, play::VIB_RATE),
            wheel: get(&PLAY, play::WHEEL) as usize,
            press: get(&PLAY, play::PRESS) as usize,
            bend: get(&PLAY, play::BEND),
            human: get(&PLAY, play::HUMAN),
            noise: get(&PLAY, play::NOISE),
            neck: get(&PLAY, play::NECK) as i8,
            slap: kind == Kind::Roots && on(&PLAY, play::HAND),
            plastic: kind == Kind::Roots && on(&PLAY, play::PICK),
            dead: get(&PLAY, play::DEAD),
            right: match get(&PLAY, play::RIGHT_KEYS) as u8 {
                0 => RightMode::Off,
                1 => RightMode::Strokes,
                _ => RightMode::Patterns,
            },
            several: !guitar && on(&BASS, bass::VOICES),
            quality: if guitar { get(&CHORD, chord::QUALITY) } else { get(&BASS, bass::CHORD) } as u8,
            keys: match get(&CHORD, chord::KEYS) as u8 {
                0 => KeyMode::AsPlayed,
                1 => KeyMode::OneFinger,
                2 => KeyMode::InKey,
                _ => KeyMode::Single,
            },
            key: get(&CHORD, chord::KEY) as u8,
            scale: get(&CHORD, chord::SCALE) as usize,
            strings: match get(&CHORD, chord::STRINGS) as u8 {
                0 => (3, 6),
                1 => (2, 6),
                2 => (1, 5),
                3 => (0, 4),
                _ => (0, 6),
            },
            strum: ms(&CHORD, chord::STRUM),
            direction: match get(&CHORD, chord::DIRECTION) as u8 {
                0 => Direction::Alternate,
                1 => Direction::ByBeat,
                2 => Direction::Down,
                _ => Direction::Up,
            },
            accent: get(&CHORD, chord::ACCENT),
            place: get(&HAND, hand::PLACE),
            hard: get(&HAND, hand::HARD),
            dig: get(&HAND, hand::DIG),
            mute: get(&HAND, hand::MUTE),
            chop: ms(&HAND, hand::LENGTH),
            release: ms(&HAND, hand::RELEASE),
            // Whether there is a wah to stand on is a matter of the rig: see `Player::stand_on`.
            wah: false,
            motion: match get(&FOOT, foot::MOTION) as u8 {
                0 => Motion::Pedal,
                1 => Motion::Touch,
                2 => Motion::Beat,
                3 => Motion::Strokes,
                _ => Motion::Groove,
            },
            pedal: 0.4,
            depth: get(&FOOT, foot::DEPTH),
            rock: RATE_BEATS[(get(&FOOT, foot::RATE) as usize).min(RATE_BEATS.len() - 1)],
            foot: ms(&FOOT, foot::SPEED),
            groove: on(&GROOVE, groove::ON),
            slot: get(&GROOVE, groove::SLOT) as u8,
            key_sync: on(&GROOVE, groove::SYNC),
            speed: [0.5, 1.0, 2.0][(get(&GROOVE, groove::SPEED) as usize).min(2)],
            swing: get(&GROOVE, groove::SWING).into(),
            feel: f64::from(get(&GROOVE, groove::FEEL)) * 0.001,
            ghosts: get(&GROOVE, groove::GHOSTS),
            vary: get(&GROOVE, groove::VARY),
            seed: get(&GROOVE, groove::SEED) as u32,
        }
    }

    /// Where the right hand strikes a string stopped at `fret`, in metres from the bridge; `place`
    /// 0..=1 as the parameter.
    pub fn metres(&self, kind: Kind, place: f32, fret: f32) -> f32 {
        // Over the end of the neck, and as close to the bridge as a hand gets.
        let (far, near): (f32, f32) = match kind {
            Kind::Upright => (0.42, 0.09),
            Kind::Roots => (0.30, 0.045),
            _ => (0.24, 0.03),
        };
        let place = far * (near / far).powf(place.clamp(0.0, 1.0));
        // High up the neck little is left to strike: never past the middle of it.
        let swings = kind.scale_length() as f32 * 2f32.powf(-fret.max(0.0) / 12.0);
        place.min(0.5 * swings)
    }

    /// How hard the string is struck, 0..=1: Dig, and the touch.
    pub fn strength(&self, dig: f32, level: f32) -> f32 {
        (0.2 + 0.7 * dig.clamp(0.0, 1.0)) * 10f32.powf(TOUCH / 20.0 * (level.clamp(0.0, 1.0) - USUAL))
    }

    /// What a velocity is worth, 0..=1, for how much the touch may say.
    pub fn level(&self, velocity: f32) -> f32 {
        (USUAL + (velocity - USUAL) * self.velocity).clamp(0.0, 1.0)
    }

    /// The same for a stroke in this manner: dead ones may keep their force.
    pub fn level_of(&self, m: &super::styles::Manner, velocity: f32) -> f32 {
        let level = self.level(velocity);
        if m.ghost { level + self.dead * (KEPT - level).max(0.0) } else { level }
    }

    /// How stiff the tool is.
    pub fn hardness(&self, tool: Tool, add: f32, level: f32) -> f32 {
        // Flesh stays flesh: the knob moves it less than it moves a pick.
        let reach = if matches!(tool, Tool::Thumb) { 0.6 } else { 1.0 };
        ((self.hard + add) * reach + 0.7 * (level - USUAL)).clamp(0.0, 1.0)
    }
}

/// The velocity most notes have; there touch changes nothing.
pub const USUAL: f32 = 0.78;
/// The force that dead strokes can keep: that of a firm note.
const KEPT: f32 = 0.88;
/// Decibels between the softest and the hardest pull. A softer one is darker too, so more is heard.
const TOUCH: f32 = 30.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::Patch;

    #[test]
    fn nonsense_is_put_right() {
        for kind in Kind::INSTRUMENTS {
            for nonsense in [f32::NAN, f32::INFINITY, -1e30, 1e30] {
                let s = Settings::new(kind, &[nonsense; params::PARAMS]);
                assert!(s.strum > 0.0 && s.chop > 0.0 && s.rock > 0.0 && s.release.is_finite() && s.feel.abs() <= 0.041);
                assert!((s.quality as usize) < chord::QUALITIES.len() && s.seed >= 1);
            }
        }
    }

    #[test]
    fn the_hand_strikes_the_part_that_swings() {
        for kind in Kind::INSTRUMENTS {
            let s = Settings::new(kind, &Patch::init(kind).values);
            for fret in -4..=i32::from(kind.frets()) {
                let swings = kind.scale_length() as f32 * 2f32.powf(-fret as f32 / 12.0);
                let places = [-0.3, 0.0, 0.5, 1.0, 1.4].map(|p| s.metres(kind, p, fret as f32));
                assert!(places.iter().all(|p| *p > 0.02 && *p < 0.6 * swings), "{kind:?} {fret}: {places:?}");
                assert!(places.windows(2).all(|w| w[1] <= w[0]), "further along the knob is nearer to the bridge");
            }
        }
    }

    #[test]
    fn touch_changes_nothing_when_velocity_is_down() {
        let patch = Patch::init(Kind::Roots).with("play_velocity", 0.0);
        let s = Settings::new(Kind::Roots, &patch.values);
        assert_eq!(s.level(0.1), s.level(1.0));
        let s = Settings::new(Kind::Roots, &Patch::init(Kind::Roots).values);
        assert!(s.strength(s.dig, s.level(1.0)) > 1.5 * s.strength(s.dig, s.level(0.4)));
    }
}
