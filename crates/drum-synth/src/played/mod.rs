//! Drums that are hit: models of the drum, of what hits it and of what hears it.
//!
//! * [`contact`]: the stick or beater, a mass on a spring that hardens, against a drum that moves.
//! * [`bank`]: the modes of whatever rings; [`skin_table`], [`heads`]: which modes a drum has.
//! * [`drum`]: the blow, two heads, the hoop, tension that follows the swing, and [`wires`], which are
//!   thrown off the lower head and hit it when they come back.
//! * [`mics`]: a close microphone and a pair above the kit.
//! * [`stand`]: the same drums when they stay: struck again while they ring, with a foot that moves.
//! * One file per model says what its controls mean in metres, kilograms and newtons.
//!
//! Everything is in SI units until the microphones, so that the balance between the thump of the low
//! modes, the crack and the rattle is the drum's and not ours.

mod bank;
mod bronze;
mod brush;
mod carry;
mod contact;
mod cymbal;
mod drum;
pub(crate) mod factory;
mod hand;
mod hat;
mod heads;
mod kick;
mod lanes;
mod mics;
mod skin_table;
mod snare;
pub(crate) mod specs;
pub mod stand;
mod stick;
mod stretch;
mod tom;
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
    /// Set if the drum stays from blow to blow.
    stay: Option<Stay>,
    /// How loud a drum that stays has been since it was struck.
    loud: f32,
    /// What it gave lately: squares of what is heard, frame by frame.
    given: f32,
    /// Whether all modes are worked out for as long as the drum is heard at all.
    keeps: bool,
}

/// What modes that nobody can hear any more are at most, as a sum over a group.
const FAINT: f32 = 2.0e-6;
/// How loud a drum that stays must be against the loudest it has been since the blow, and how much of the energy it
/// gave within the last second a group of modes must still have to give, to be worked out.
const HUSHED: f32 = 6.0e-6;
const SPENT: f32 = 4.0e-11;

/// What a drum that stays is told apart by: from this is drawn what is the drum's and not the blow's.
#[derive(Clone, Copy)]
pub(crate) struct Stay {
    pub which: u32,
    /// dB more of what is above some 8 kHz (cymbals).
    pub air: f32,
}

impl Rig {
    pub fn new(sample_rate: f64) -> Self {
        // Built here so that no hit has to wait for it.
        skin_table::SkinTable::get();
        bronze::prepare();
        Self {
            sample_rate,
            bank: bank::Bank::new(sample_rate),
            wires: wires::Wires::new(sample_rate),
            mics: mics::Mics::new(sample_rate),
            stay: None,
            loud: 0.0,
            given: 0.0,
            keeps: false,
        }
    }

    /// Leaves out of `groups` those that nobody hears any more. `keep`: what something that lies on them leaves of
    /// their swing in a frame.
    pub fn shed(&mut self, groups: &mut std::ops::Range<usize>, keep: f32) {
        let spent = SPENT * self.given;
        match self.stay {
            None => self.bank.shed(groups, |g, _| g.loud() <= FAINT),
            Some(_) if self.keeps => {}
            Some(_) => self.bank.shed(groups, |g, r| g.loud() <= FAINT || g.to_give(r, keep) < spent),
        }
    }

    /// Whether a drum that stays and can get this loud is still heard.
    pub fn heard(&mut self, level: f32) -> bool {
        self.loud = self.loud.max(level);
        let block = crate::dsp::BLOCK as f32;
        self.given += (0.5 * (level / 3.0).powi(2) - self.given / self.sample_rate as f32) * block;
        level > if self.keeps { crate::dsp::SILENCE } else { (HUSHED * self.loud).max(crate::dsp::SILENCE) }
    }
}

/// A hit of a played model.
pub(crate) enum Played {
    Drum(drum::Drum),
    Hat(hat::Hat),
    Cymbal(cymbal::Cymbal),
    Knock(stick::Knock),
}

impl Played {
    pub fn start(rig: &mut Rig, model: Model, v: &[f32; SOUND_PARAMS], strike: &Strike) -> Self {
        rig.bank.clear();
        let mut rng = strike.rng;
        let rng = &mut rng;
        match model {
            Model::PlayedKick => Played::Drum(kick::start(rig, v, strike, rng)),
            Model::PlayedHat => Played::Hat(hat::start(rig, v, strike, rng)),
            Model::PlayedCymbal => Played::Cymbal(cymbal::start(rig, v, strike, rng)),
            Model::PlayedTom => Played::Drum(tom::start(rig, v, strike, rng)),
            Model::HandDrum => Played::Drum(hand::start(rig, v, strike, rng)),
            Model::Stick => Played::Knock(stick::start(rig, v, strike, rng)),
            _ => Played::Drum(snare::start(rig, v, strike, rng)),
        }
    }

    pub fn control(&mut self, rig: &mut Rig) -> f32 {
        match self {
            Played::Drum(d) => d.control(rig),
            Played::Hat(d) => d.control(rig),
            Played::Cymbal(d) => d.control(rig),
            Played::Knock(d) => d.control(rig),
        }
    }

    pub fn run(&mut self, rig: &mut Rig, left: &mut [f32], right: &mut [f32]) {
        match self {
            Played::Drum(d) => d.run(rig, left, right),
            Played::Hat(d) => d.run(rig, left, right),
            Played::Cymbal(d) => d.run(rig, left, right),
            Played::Knock(d) => d.run(rig, left, right),
        }
    }
}

/// How fast the stick lands: from a touch to `top` metres per second.
fn speed(strike: &Strike, top: f32) -> f32 {
    top * (0.03 + 0.97 * strike.velocity.powf(1.15)) * (1.0 + 0.1 * strike.var(Var::Brightness))
}

/// Where it lands: `place` (0 to 1) give or take a finger's width, and which way round.
fn aim(strike: &Strike, place: f32, rng: &mut Rng) -> (f32, f32) {
    let out = (place + 0.07 * strike.var(Var::Position)).abs().min(0.97);
    (out, 0.5 * strike.vary * rng.noise())
}

/// How firmly the stick is held for this stroke, up to 1: a soft one is let fall and lands on more of
/// its rounded tip.
fn firm(strike: &Strike) -> f32 {
    blend(0.2, 1.0, strike.velocity)
}

/// Gains of the close and the far microphones, which hear pascals: `trim` dB make a hard hit of the
/// model peak around -6 dBFS. The Level control comes last, in the voice.
fn gains(trim: f32) -> (f32, f32) {
    let g = crate::dsp::db(trim);
    (g * 0.004, g * 0.05)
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
