//! Drums that are hit: models of the drum, of what hits it and of what hears it.
//!
//! * [`contact`]: the stick or beater, a mass on a spring that hardens, against a drum that moves.
//! * [`bank`]: the modes of whatever rings; [`skin_table`], [`heads`]: which modes a drum has.
//! * [`drum`]: the blow, two heads, the hoop, tension that follows the swing, and [`wires`], which are
//!   thrown off the lower head and hit it when they come back.
//! * [`mics`]: a close microphone and a pair above the kit.
//! * One file per model says what its controls mean in metres, kilograms and newtons.
//!
//! Everything is in SI units until the microphones, so that the balance between the thump of the low
//! modes, the crack and the rattle is the drum's and not ours.

mod bank;
mod contact;
mod drum;
pub(crate) mod factory;
mod heads;
mod kick;
mod mics;
mod skin_table;
mod snare;
pub(crate) mod specs;
mod wires;

use crate::dsp::Rng;
use crate::voice::{Strike, Var};
use crate::{Model, SOUND_PARAMS};

/// The large parts, made once per voice.
pub(crate) struct Rig {
    sample_rate: f64,
    bank: bank::Bank,
    wires: wires::Wires,
    mics: mics::Mics,
}

impl Rig {
    pub fn new(sample_rate: f64) -> Self {
        // Built here so that no hit has to wait for it.
        skin_table::SkinTable::get();
        Self {
            sample_rate,
            bank: bank::Bank::new(sample_rate),
            wires: wires::Wires::new(sample_rate),
            mics: mics::Mics::new(sample_rate),
        }
    }
}

/// A hit of a played model.
pub(crate) enum Played {
    Drum(drum::Drum),
}

impl Played {
    pub fn start(rig: &mut Rig, model: Model, v: &[f32; SOUND_PARAMS], strike: &Strike) -> Self {
        rig.bank.clear();
        let mut rng = strike.rng;
        Played::Drum(match model {
            Model::PlayedKick => kick::start(rig, v, strike, &mut rng),
            _ => snare::start(rig, v, strike, &mut rng),
        })
    }

    pub fn control(&mut self, rig: &mut Rig) -> f32 {
        match self {
            Played::Drum(d) => d.control(rig),
        }
    }

    pub fn run(&mut self, rig: &mut Rig, left: &mut [f32], right: &mut [f32]) {
        match self {
            Played::Drum(d) => d.run(rig, left, right),
        }
    }
}

/// How fast the stick lands: from a touch to `top` metres per second.
fn speed(strike: &Strike, top: f32) -> f32 {
    top * (0.015 + 0.985 * strike.velocity.powf(1.6)) * (1.0 + 0.1 * strike.var(Var::Brightness))
}

/// Where it lands: `place` (0 to 1) give or take a finger's width, and which way round.
fn aim(strike: &Strike, place: f32, rng: &mut Rng) -> (f32, f32) {
    let out = (place + 0.07 * strike.var(Var::Position)).abs().min(0.97);
    (out, 0.5 * strike.vary * rng.noise())
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    crate::dsp::lerp(a, b, t)
}

/// Between two positive values by equal ratios.
fn blend(a: f32, b: f32, t: f32) -> f32 {
    crate::dsp::lerp_log(a, b, t)
}

#[cfg(test)]
mod look {
    use super::*;
    use crate::dsp::hash;
    use crate::Sound;

    /// Prints the modes of a drum: `cargo test -p drum-synth look -- --nocapture --ignored`.
    #[test]
    #[ignore]
    fn at_the_modes() {
        let name = std::env::var("DRUM").unwrap_or("Seventies snare".into());
        let sound = crate::factory_sounds().into_iter().find(|s| s.0 == name).unwrap().1;
        let _ = Sound::new(sound.model);
        let mut rig = Rig::new(48_000.0);
        let strike = Strike::plain(1.0);
        let _ = hash(1);
        Played::start(&mut rig, sound.model, &sound.values, &strike);
        for (hz, t, w) in rig.bank.list() {
            println!("{hz:8.1} Hz {t:7.3} s  at {:8.2} tap {:8.2} near {:8.4} left {:8.4} right {:8.4}", w[0], w[1], w[2], w[3], w[4]);
        }
    }
}
