//! Drum synthesis without samples.
//!
//! A [`Sound`] is one drum: a [`Model`] (what kind of drum) and its parameter values, described
//! by [`Spec`]s so editors can draw them and saved state can store them by key. A [`Voice`] plays
//! one hit of a sound. Everything is host- and UI-independent, renders offline, and nothing on
//! the audio path allocates, locks or panics.
//!
//! This file is the contract the kit engine is written against:
//! [`Model`], [`Sound`], [`Hit`], [`Voice`], [`factory_sounds`], [`factory_kit`], [`render`].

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
}

impl Model {
    pub const ALL: [Model; 7] =
        [Model::Kick, Model::Snare, Model::Tom, Model::Hat, Model::Cymbal, Model::Clap, Model::Perc];

    /// Position in [`Model::ALL`].
    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Model::Kick => "Kick",
            Model::Snare => "Snare",
            Model::Tom => "Tom",
            Model::Hat => "Hat",
            Model::Cymbal => "Cymbal",
            Model::Clap => "Clap",
            Model::Perc => "Perc",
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
        }
    }

    pub fn from_key(key: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.key() == key)
    }

    /// This model's parameters, at most [`SOUND_PARAMS`].
    pub fn specs(self) -> &'static [Spec] {
        // Placeholder table: the real models bring their own.
        &PLACEHOLDER_SPECS
    }

    /// Index of the spec with this key.
    pub fn index_of(self, key: &str) -> Option<usize> {
        self.specs().iter().position(|s| s.key == key)
    }
}

const PLACEHOLDER_SPECS: [Spec; 2] = [
    Spec {
        key: "tune",
        name: "Tune",
        min: -24.0,
        max: 24.0,
        default: 0.0,
        shape: Shape::Linear { decimals: 1, unit: "st" },
        hint: "Pitch of the drum.",
    },
    Spec {
        key: "decay",
        name: "Decay",
        min: 0.02,
        max: 4.0,
        default: 0.3,
        shape: Shape::Log { decimals: 2, unit: "s" },
        hint: "How long the drum rings.",
    },
];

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
/// model is its default.
pub fn factory_sounds() -> Vec<(&'static str, Sound)> {
    Model::ALL.into_iter().map(|m| (m.name(), Sound::new(m))).collect()
}

/// The sixteen sounds of the default kit with their names, laid out like a General MIDI drum
/// map from key 36: kick, side stick, snare, clap, second snare, floor tom, closed hat, floor
/// tom 2, pedal hat, low tom, open hat, mid tom, high-mid tom, crash, high tom, ride.
pub fn factory_kit() -> [(&'static str, Sound); 16] {
    use Model::*;
    let layout = [
        ("Kick", Kick, 0.0),
        ("Side stick", Perc, 0.0),
        ("Snare", Snare, 0.0),
        ("Clap", Clap, 0.0),
        ("Snare 2", Snare, 2.0),
        ("Floor tom", Tom, -7.0),
        ("Closed hat", Hat, 0.0),
        ("Floor tom 2", Tom, -4.0),
        ("Pedal hat", Hat, -2.0),
        ("Low tom", Tom, -2.0),
        ("Open hat", Hat, 0.0),
        ("Mid tom", Tom, 1.0),
        ("High-mid tom", Tom, 4.0),
        ("Crash", Cymbal, 0.0),
        ("High tom", Tom, 7.0),
        ("Ride", Cymbal, 2.0),
    ];
    layout.map(|(name, model, tune)| (name, Sound::new(model).with("tune", tune)))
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

/// Plays one hit of a sound. Create once (allocation happens here only), reuse for hit after hit.
pub struct Voice {
    sample_rate: f64,
    phase: f64,
    step: f64,
    level: f32,
    fall: f32,
    /// Extra per-frame gain while choking; 1 otherwise.
    choke: f32,
}

impl Voice {
    pub fn new(sample_rate: f64) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1000.0 { sample_rate } else { 48_000.0 };
        Self { sample_rate, phase: 0.0, step: 0.0, level: 0.0, fall: 0.0, choke: 1.0 }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// Starts a hit, replacing whatever was playing.
    pub fn start(&mut self, sound: &Sound, hit: Hit) {
        let sound = sound.sanitized();
        let base = match sound.model {
            Model::Kick => 55.0,
            Model::Snare => 190.0,
            Model::Tom => 120.0,
            Model::Hat => 8000.0,
            Model::Cymbal => 5000.0,
            Model::Clap => 1200.0,
            Model::Perc => 600.0,
        };
        let semitones = f64::from(sound.get("tune") + hit.tune);
        self.step = base * (semitones / 12.0).exp2() / self.sample_rate;
        self.phase = 0.0;
        self.level = hit.velocity.clamp(0.0, 1.0);
        let decay = f64::from(sound.get("decay")).max(0.005);
        self.fall = (-6.9 / (decay * self.sample_rate)).exp() as f32;
        self.choke = 1.0;
    }

    /// Writes the next frames of the hit (overwriting the buffers; silence once it is over).
    /// Both buffers must have the same length.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let v = (self.phase * std::f64::consts::TAU).sin() as f32 * self.level;
            self.phase = (self.phase + self.step).fract();
            self.level *= self.fall * self.choke;
            if self.level < 1e-6 {
                self.level = 0.0;
            }
            *l = v;
            *r = v;
        }
    }

    /// Fades the hit out over about `seconds` (a hand on the cymbal, a voice being stolen).
    pub fn choke(&mut self, seconds: f32) {
        let frames = (f64::from(seconds.max(0.0)) * self.sample_rate).max(1.0);
        self.choke = (-6.9 / frames).exp() as f32;
    }

    /// The key was released. Most drums ignore it.
    pub fn release(&mut self) {}

    /// Whether the hit is still sounding.
    pub fn active(&self) -> bool {
        self.level > 0.0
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
