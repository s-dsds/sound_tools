//! Drum synthesis without samples.
//!
//! A [`Sound`] is one drum: a [`Model`] (what kind of drum) and its parameter values, described
//! by [`Spec`]s so editors can draw them and saved state can store them by key. A [`Voice`] plays
//! one hit of a sound. Everything is host- and UI-independent, renders offline, and nothing on
//! the audio path allocates, locks or panics.
//!
//! This file is the contract the kit engine is written against:
//! [`Model`], [`Family`], [`Sound`], [`Hit`], [`Voice`], [`factory_sounds`], [`kits`], [`factory_kit`],
//! [`render`].
//!
//! There are three families of models. The played ones (`played`) are the drum itself: heads, air, shell,
//! wires and bronze as modes with their real masses, struck by a stick, a beater, a brush or a foot that
//! is a mass on a spring and is pushed back, heard by a close microphone and a pair above. How long a
//! stick stays, how the pitch falls after a hard blow, how wires chatter and how a crash opens up come out
//! of that by themselves.
//!
//! The synthetic ones are the older, and a drum machine: banks of decaying modes struck by short pulses
//! and bursts of noise, plus filtered noise for what is noisy in the real thing (snare wires, cymbal
//! wash, the air of a clap), and a little saturation. In both, velocity changes the timbre as well as
//! the level, and a hit's variation makes each one slightly different (but for the club kick, which is
//! always the same). See each model's module for how it
//! is put together.
//!
//! The club ones (`club`) are no drum at all but the parts of a finished sample: a sine that falls onto its
//! note, a body, noise that stays before it falls, a click, and a clean bend at the end that makes them
//! dense.
//!
//! [`analysis`] has the measurements the tests and the tuning tools use.

pub mod analysis;
mod clap;
mod club;
mod cymbal;
mod dsp;
mod factory;
mod hat;
mod kick;
mod perc;
mod plate;
mod played;
mod skin;
mod snare;
mod tom;
mod voice;

use std::sync::OnceLock;

pub use played::stand;
pub use voice::Voice;
pub use dsp_kit::spec::{Shape, Spec};

/// Most parameters a model has.
pub const SOUND_PARAMS: usize = 16;

/// What kind of drum a sound is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Model {
    Kick,
    Snare,
    Tom,
    /// Hi-hat: closed, open or pedal depending on its settings.
    Hat,
    /// Crash, ride and the like.
    Cymbal,
    Clap,
    /// Tuned percussion from a few modes: rim, sidestick, cowbell, woodblock, conga.
    Perc,
    /// A bass drum and the beater that hits it.
    PlayedKick,
    /// A snare drum: a stick or brushes, two heads, a shell, and wires that lie on the lower head.
    PlayedSnare,
    /// Toms and timbales.
    PlayedTom,
    /// Two cymbals that touch, played with a stick or the foot.
    PlayedHat,
    /// Crashes, rides, splashes.
    PlayedCymbal,
    /// Side stick, rim, sticks, clave, woodblock, cowbell, hands.
    Stick,
    /// Skins played with the hand: congas, bongos, low drums.
    HandDrum,
    /// A sine that falls onto its note, and a click: the same to the last bit at every hit.
    ClubKick,
    /// A tuned body and a bright layer that stays before it falls.
    ClubSnare,
    /// Hats and shakers with nothing under them.
    ClubHat,
    /// Rides and crashes.
    ClubRide,
    ClubClap,
}

/// The ways the models are made.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Family {
    /// Models of the drum, of what hits it and of what hears it.
    Played,
    /// Resonances struck by pulses, and shaped noise: a good drum machine.
    Synth,
    /// The layers of a finished sample, clean and dense: for the club music of today.
    Club,
}

impl Family {
    pub const ALL: [Family; 3] = [Family::Played, Family::Synth, Family::Club];

    pub fn name(self) -> &'static str {
        match self {
            Family::Played => "Played",
            Family::Synth => "Synth",
            Family::Club => "Club",
        }
    }
}

impl Model {
    /// Every model. Grows only at its end: saved state and hosts may count on the order.
    pub const ALL: [Model; 19] = [
        Model::Kick,
        Model::Snare,
        Model::Tom,
        Model::Hat,
        Model::Cymbal,
        Model::Clap,
        Model::Perc,
        Model::PlayedKick,
        Model::PlayedSnare,
        Model::PlayedTom,
        Model::PlayedHat,
        Model::PlayedCymbal,
        Model::Stick,
        Model::HandDrum,
        Model::ClubKick,
        Model::ClubSnare,
        Model::ClubHat,
        Model::ClubRide,
        Model::ClubClap,
    ];

    /// How it is made.
    pub fn family(self) -> Family {
        match self {
            Model::Kick | Model::Snare | Model::Tom | Model::Hat | Model::Cymbal | Model::Clap | Model::Perc => Family::Synth,
            Model::ClubKick | Model::ClubSnare | Model::ClubHat | Model::ClubRide | Model::ClubClap => Family::Club,
            _ => Family::Played,
        }
    }

    /// Whether every hit is the same whatever the variation: a kick that a bass is cut to fit.
    pub fn is_exact(self) -> bool {
        self == Model::ClubKick
    }

    /// The models of one family, in the order of [`Model::ALL`].
    pub fn of(family: Family) -> impl Iterator<Item = Model> {
        Model::ALL.into_iter().filter(move |m| m.family() == family)
    }

    /// Position in [`Model::ALL`].
    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Model::Kick => "Synth kick",
            Model::Snare => "Synth snare",
            Model::Tom => "Synth tom",
            Model::Hat => "Synth hat",
            Model::Cymbal => "Synth cymbal",
            Model::Clap => "Synth clap",
            Model::Perc => "Synth perc",
            Model::PlayedKick => "Kick",
            Model::PlayedSnare => "Snare",
            Model::PlayedTom => "Tom",
            Model::PlayedHat => "Hi-hat",
            Model::PlayedCymbal => "Cymbal",
            Model::Stick => "Stick",
            Model::HandDrum => "Hand drum",
            Model::ClubKick => "Club kick",
            Model::ClubSnare => "Club snare",
            Model::ClubHat => "Club hat",
            Model::ClubRide => "Club ride",
            Model::ClubClap => "Club clap",
        }
    }

    /// Stable lowercase id for saved state.
    pub fn key(self) -> &'static str {
        match self {
            Model::Kick => "kick",
            Model::Snare => "snare",
            Model::Tom => "tom",
            Model::Hat => "hat",
            Model::Cymbal => "cymbal",
            Model::Clap => "clap",
            Model::Perc => "perc",
            Model::PlayedKick => "played_kick",
            Model::PlayedSnare => "played_snare",
            Model::PlayedTom => "played_tom",
            Model::PlayedHat => "played_hat",
            Model::PlayedCymbal => "played_cymbal",
            Model::Stick => "stick",
            Model::HandDrum => "hand_drum",
            Model::ClubKick => "club_kick",
            Model::ClubSnare => "club_snare",
            Model::ClubHat => "club_hat",
            Model::ClubRide => "club_ride",
            Model::ClubClap => "club_clap",
        }
    }

    pub fn from_key(key: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.key() == key)
    }

    /// This model's parameters, at most [`SOUND_PARAMS`]. The first is always "tune", in
    /// semitones.
    pub fn specs(self) -> &'static [Spec] {
        match self {
            Model::Kick => &kick::SPECS,
            Model::Snare => &snare::SPECS,
            Model::Tom => &tom::SPECS,
            Model::Hat => &hat::SPECS,
            Model::Cymbal => &cymbal::SPECS,
            Model::Clap => &clap::SPECS,
            Model::Perc => &perc::SPECS,
            Model::PlayedKick => &played::specs::KICK,
            Model::PlayedSnare => &played::specs::SNARE,
            Model::PlayedTom => &played::specs::TOM,
            Model::PlayedHat => &played::specs::HAT,
            Model::PlayedCymbal => &played::specs::CYMBAL,
            Model::Stick => &played::specs::STICK,
            Model::HandDrum => &played::specs::HAND,
            Model::ClubKick => &club::specs::KICK,
            Model::ClubSnare => &club::specs::SNARE,
            Model::ClubHat => &club::specs::HAT,
            Model::ClubRide => &club::specs::RIDE,
            Model::ClubClap => &club::specs::CLAP,
        }
    }

    /// Index of the spec with this key.
    pub fn index_of(self, key: &str) -> Option<usize> {
        self.specs().iter().position(|s| s.key == key)
    }

    /// Indices of the specs that are ring or decay times.
    fn decay_times(self) -> &'static [usize] {
        match self {
            Model::Kick => kick::DECAY_TIMES,
            Model::Snare => snare::DECAY_TIMES,
            Model::Tom => tom::DECAY_TIMES,
            Model::Hat => hat::DECAY_TIMES,
            Model::Cymbal => cymbal::DECAY_TIMES,
            Model::Clap => clap::DECAY_TIMES,
            Model::Perc => perc::DECAY_TIMES,
            Model::PlayedKick => &[played::specs::kick::DECAY],
            Model::PlayedSnare => &[played::specs::snare::DECAY],
            Model::PlayedTom => &[played::specs::tom::DECAY],
            Model::PlayedHat => &[played::specs::hat::DECAY],
            Model::PlayedCymbal => &[played::specs::cymbal::DECAY],
            Model::Stick => &[played::specs::stick::DECAY],
            Model::HandDrum => &[played::specs::hand::DECAY],
            Model::ClubKick => club::specs::kick::DECAY_TIMES,
            Model::ClubSnare => club::specs::snare::DECAY_TIMES,
            Model::ClubHat => club::specs::hat::DECAY_TIMES,
            Model::ClubRide => club::specs::ride::DECAY_TIMES,
            Model::ClubClap => club::specs::clap::DECAY_TIMES,
        }
    }
}

/// One drum: a model and its parameter values, by spec index, in plain units.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sound {
    pub model: Model,
    pub values: [f32; SOUND_PARAMS],
}

impl Sound {
    /// The model with every parameter at its default.
    pub fn new(model: Model) -> Self {
        let mut values = [0.0; SOUND_PARAMS];
        for (value, spec) in values.iter_mut().zip(model.specs()) {
            *value = spec.default;
        }
        Self { model, values }
    }

    /// The same sound with one parameter changed. Unknown keys are ignored.
    pub fn with(mut self, key: &str, value: f32) -> Self {
        if let Some(i) = self.model.index_of(key) {
            self.values[i] = self.model.specs()[i].sanitize(value);
        }
        self
    }

    /// The same sound ringing longer or shorter: every parameter that is a ring or decay time
    /// (each model's Decay, and the snare's Snare decay as well) multiplied by `scale`, then
    /// brought into its range. Scale 1 returns the sound unchanged, and so does a scale that is
    /// negative, infinite or not a number; 0 gives the shortest the sound can be. For a kit's per-pad
    /// Decay control, so the sound keeps its own decay as the starting point.
    pub fn with_decay_scaled(mut self, scale: f32) -> Self {
        if scale == 1.0 || !(scale >= 0.0 && scale.is_finite()) {
            return self;
        }
        let specs = self.model.specs();
        for &i in self.model.decay_times() {
            self.values[i] = specs[i].sanitize(self.values[i] * scale);
        }
        self
    }

    /// Value of the parameter with this key; 0 for unknown keys.
    pub fn get(&self, key: &str) -> f32 {
        self.model.index_of(key).map_or(0.0, |i| self.values[i])
    }

    /// The same sound with every value brought into its range.
    pub fn sanitized(&self) -> Self {
        let mut out = *self;
        let specs = self.model.specs();
        for (i, value) in out.values.iter_mut().enumerate() {
            *value = specs.get(i).map_or(0.0, |s| s.sanitize(*value));
        }
        out
    }
}

/// Named ready-made sounds, grouped by model in [`Model::ALL`] order. The first sound of each
/// model is its default. No two have the same name.
pub fn factory_sounds() -> Vec<(&'static str, Sound)> {
    factory::sounds()
}

/// The sixteen sounds of the default kit with their names, laid out like a General MIDI drum
/// map from key 36: kick, side stick, snare, clap, second snare, floor tom, closed hat, floor
/// tom 2, pedal hat, low tom, open hat, mid tom, high-mid tom, crash, high tom, ride. It is the
/// first of [`kits`].
pub fn factory_kit() -> [(&'static str, Sound); 16] {
    played::factory::kit()
}

/// A ready-made kit: sixteen named sounds in the layout of [`factory_kit`].
#[derive(Clone, Debug, PartialEq)]
pub struct KitSounds {
    pub name: &'static str,
    /// One sentence about it.
    pub about: &'static str,
    pub sounds: [(&'static str, Sound); 16],
}

/// The ready-made kits: Dry Seventies (the default), One Drop, Break Room, Walking Brushes,
/// Two-Tone, Synthetic (the kit of the first drum synth), and the club kits: Modern Bass, Half-Time and
/// Hard Dance. Grows only at its end. Made on the first call, which
/// allocates nothing but should not be on the audio thread.
pub fn kits() -> &'static [KitSounds] {
    static KITS: OnceLock<Vec<KitSounds>> = OnceLock::new();
    KITS.get_or_init(|| [played::factory::kits(), club::factory::kits()].concat())
}

/// How one hit is played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// 0..=1. Harder hits are louder, brighter and, for skins, bend the pitch more.
    pub velocity: f32,
    /// Semitones added to the sound's own tuning.
    pub tune: f32,
    /// 0..=1: how much this hit differs from the last one (a drummer never hits twice the same).
    pub vary: f32,
    /// Picks the variation; the same seed gives the same hit.
    pub seed: u32,
}

impl Default for Hit {
    fn default() -> Self {
        Self { velocity: 1.0, tune: 0.0, vary: 0.0, seed: 0 }
    }
}

/// Renders one hit offline as (left, right), stopping once it is over or after `max_seconds`.
/// For previews, drawings and tests; allocates.
pub fn render(sound: &Sound, hit: Hit, sample_rate: f64, max_seconds: f64) -> (Vec<f32>, Vec<f32>) {
    let mut voice = Voice::new(sample_rate);
    voice.start(sound, hit);
    let limit = (max_seconds.max(0.0) * voice.sample_rate()) as usize;
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut block = ([0.0f32; 256], [0.0f32; 256]);
    while voice.active() && left.len() < limit {
        let n = (limit - left.len()).min(256);
        voice.render(&mut block.0[..n], &mut block.1[..n]);
        left.extend_from_slice(&block.0[..n]);
        right.extend_from_slice(&block.1[..n]);
    }
    (left, right)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hit_sounds_then_ends_and_a_choke_ends_it_sooner() {
        for model in Model::ALL {
            let sound = Sound::new(model);
            let (left, right) = render(&sound, Hit::default(), 48_000.0, 10.0);
            assert!(left.iter().any(|v| v.abs() > 0.1), "{model:?} is silent");
            assert!(left.len() < 480_000, "{model:?} never ends");
            assert_eq!(left.len(), right.len());
            let mut voice = Voice::new(48_000.0);
            voice.start(&sound, Hit::default());
            voice.choke(0.005);
            let mut frames = 0;
            let mut block = ([0.0f32; 64], [0.0f32; 64]);
            while voice.active() {
                voice.render(&mut block.0, &mut block.1);
                frames += 64;
            }
            assert!(frames < 2400, "{model:?} took {frames} frames to choke");
        }
    }

    #[test]
    fn models_round_trip_through_their_keys() {
        for (i, model) in Model::ALL.into_iter().enumerate() {
            assert_eq!(model.index(), i);
            assert_eq!(Model::from_key(model.key()), Some(model));
            assert!(model.specs().len() <= SOUND_PARAMS);
        }
        assert_eq!(Model::from_key("gong"), None);
    }
}
