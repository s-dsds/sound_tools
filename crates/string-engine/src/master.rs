//! What stays outside of the rig: how loud the instrument goes in, the weight under it, volume, width and
//! the ceiling.

use crate::kind::Kind;
use crate::params::{self, master, pickup, Block, Values, MASTER, PICKUP};
use crate::rig::{Stereo, INPUTS};
use crate::voices::Heard;
use amp_kit::{Weight, WeightSettings};
use bass_fx::{Output, OutputSettings};

/// How loud the instrument goes into the rig, and how loud all of it comes out, so that the four are
/// alike. Found by measuring: see `examples/instrument-probe`.
#[derive(Clone, Copy, Debug)]
pub struct Trim {
    pub cable: f32,
    pub out: f32,
}

pub const fn trim(kind: Kind) -> Trim {
    match kind {
        Kind::Upright => Trim { cable: 1.2, out: 1.2 },
        Kind::Offbeat => Trim { cable: 0.86, out: 1.25 },
        Kind::Wacka => Trim { cable: 0.67, out: 2.75 },
        Kind::Roots => Trim { cable: 1.6, out: 1.05 },
        // Has no master.
        Kind::Dubwise => Trim { cable: 1.0, out: 1.0 },
    }
}

/// What the parameters say about it.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub weight: f32,
    pub output: OutputSettings,
    /// The noise of the pickups.
    pub hum: f32,
    /// Everything goes into the echoes.
    pub throw: bool,
}

impl Settings {
    pub fn new(kind: Kind, values: &Values) -> Self {
        let table = params::table(kind);
        let get = |block: &Block, offset: usize| {
            let i = block.at(offset);
            table[i].spec.sanitize(values[i])
        };
        Self {
            weight: get(&MASTER, master::WEIGHT),
            output: OutputSettings {
                volume: get(&MASTER, master::VOLUME),
                width: get(&MASTER, master::WIDTH),
                clip: get(&MASTER, master::CLIP),
            },
            hum: if kind == Kind::Upright { 0.0 } else { get(&PICKUP, pickup::HUM) },
            throw: get(&params::RIG, params::rig::THROW) >= 0.5,
        }
    }
}

pub struct Master {
    trim: Trim,
    weight: Weight,
    output: Output,
}

impl Master {
    pub fn new(kind: Kind, sample_rate: f64) -> Self {
        Self { trim: trim(kind), weight: Weight::new(sample_rate), output: Output::new(sample_rate) }
    }

    /// The instrument as it goes into the rig: its cable, and its microphones alone.
    pub fn inputs(&self, heard: &Heard) -> [Stereo; INPUTS] {
        let gain = self.trim.cable;
        let (cable, side) = (&heard.cable, &heard.side);
        [
            [std::array::from_fn(|i| (cable[i] + side[i]) * gain), std::array::from_fn(|i| (cable[i] - side[i]) * gain)],
            heard.mics.map(|x| x.map(|x| x * gain)),
        ]
    }

    /// `pitch`: the lowest string that sounds, in Hz.
    pub fn process(&mut self, s: &Settings, pitch: f32, out: &mut Stereo) {
        let [l, r] = out;
        self.weight.set(&WeightSettings { amount: s.weight, pitch });
        self.weight.process(l, r);
        l.iter_mut().chain(r.iter_mut()).for_each(|x| *x *= self.trim.out);
        self.output.set(&s.output);
        self.output.process(l, r);
    }

    pub fn reset(&mut self) {
        self.weight.reset();
        self.output.reset();
    }

    pub fn idle(&self) -> bool {
        self.weight.idle() && self.output.idle()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonsense_becomes_settings() {
        for kind in Kind::INSTRUMENTS {
            for v in [f32::NAN, f32::INFINITY, -1e30] {
                let s = Settings::new(kind, &[v; params::PARAMS]);
                assert!(s.output.volume.is_finite() && s.weight.is_finite() && s.hum.is_finite());
            }
        }
    }
}
