//! The tone controls of the amps, as circuits.

use crate::circuit::{Linear, Net, GND, IN};
use crate::AmpModel;

/// Where the knobs stand, 0..=1 each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Knobs {
    pub bass: f64,
    pub mid: f64,
    pub treble: f64,
}

/// An audio pot: a tenth of its track at noon.
fn audio(x: f64) -> f64 {
    (81f64.powf(x) - 1.0) / 80.0
}

/// A gentler one, for the treble: a quarter of its track at noon.
fn half_audio(x: f64) -> f64 {
    (9f64.powf(x) - 1.0) / 8.0
}

/// Parts of the usual stack: treble cap and pot, slope resistor, bass cap and pot, mid cap and pot.
struct Parts {
    source: f64,
    slope: f64,
    treble: (f64, f64),
    bass: (f64, f64),
    mid: (f64, f64),
}

const PF: f64 = 1e-12;
const NF: f64 = 1e-9;

fn usual(p: &Parts, k: &Knobs, sr: f64) -> Linear {
    // 0: fed by the tube before, 1: top of the treble pot, 2: its wiper and the way out,
    // 3: its foot and the top of the bass pot, 4: after the slope resistor, 5: top of the mid pot,
    // 6: its wiper.
    let treble = half_audio(k.treble);
    let mut net = Net::new(sr);
    net.r(IN, 0, p.source).r(0, 4, p.slope).c(0, 1, p.treble.0);
    net.r(1, 2, (1.0 - treble) * p.treble.1).r(2, 3, treble * p.treble.1).r(2, GND, 1e6);
    net.c(4, 3, p.bass.0).r(3, 5, audio(k.bass) * p.bass.1);
    net.r(5, 6, (1.0 - k.mid) * p.mid.1).r(6, GND, k.mid * p.mid.1).c(4, 6, p.mid.0);
    net.solve(2)
}

/// Baxandall's passive one, as in many bass amps: bass and treble that keep out of each other's
/// way, and nothing in between.
fn two_knobs(k: &Knobs, sr: f64) -> Linear {
    // 0: fed, 1..=3: top, wiper, foot of the bass pot, 4 and 6: top and foot of the treble pot,
    // 5: its wiper and the way out.
    let mut net = Net::new(sr);
    // The ends of these pots are far more than anybody wants.
    let (bass, treble) = (audio(0.12 + 0.76 * k.bass), audio(0.12 + 0.76 * k.treble));
    net.r(IN, 0, 1e3).r(0, 1, 100e3).r(1, 2, (1.0 - bass) * 1e6).c(1, 2, 2.2 * NF);
    net.r(2, 3, bass * 1e6).c(2, 3, 22.0 * NF).r(3, GND, 10e3);
    net.c(0, 4, 330.0 * PF).r(4, 5, (1.0 - treble) * 1e6).r(5, 6, treble * 1e6).c(6, GND, 3.3 * NF);
    net.r(2, 5, 100e3).r(5, GND, 2.2e6);
    net.solve(5)
}

/// The network of `model`, with the frequencies it runs at. Output for an input of 1 is well under
/// 1: [`loss`] says how far.
pub(crate) fn stack(model: AmpModel, k: &Knobs, sr: f64) -> Linear {
    // Values from the published schematics (AB763, 5F6-A, JTM45), rounded to what is in the
    // drawer. The first is fed by a plate through 38 kilohms, the next two by cathode followers.
    // Those of the transistor amp are chosen for even, useful ranges.
    let parts = match model {
        AmpModel::BlackPanel => {
            Parts { source: 38e3, slope: 100e3, treble: (250.0 * PF, 250e3), bass: (100.0 * NF, 250e3), mid: (47.0 * NF, 10e3) }
        }
        AmpModel::Tweed => {
            Parts { source: 1.3e3, slope: 56e3, treble: (250.0 * PF, 250e3), bass: (20.0 * NF, 1e6), mid: (20.0 * NF, 25e3) }
        }
        AmpModel::British => {
            Parts { source: 1.3e3, slope: 33e3, treble: (470.0 * PF, 220e3), bass: (22.0 * NF, 1e6), mid: (22.0 * NF, 25e3) }
        }
        AmpModel::SolidState => {
            Parts { source: 600.0, slope: 56e3, treble: (330.0 * PF, 250e3), bass: (100.0 * NF, 250e3), mid: (47.0 * NF, 15e3) }
        }
        // The small ones let more of the middle through; the bass one has its dip lower.
        AmpModel::JazzCombo => {
            Parts { source: 38e3, slope: 100e3, treble: (180.0 * PF, 250e3), bass: (68.0 * NF, 250e3), mid: (33.0 * NF, 50e3) }
        }
        AmpModel::Chime => {
            Parts { source: 1.3e3, slope: 100e3, treble: (100.0 * PF, 1e6), bass: (22.0 * NF, 1e6), mid: (22.0 * NF, 25e3) }
        }
        AmpModel::BassHouse => {
            Parts { source: 1.3e3, slope: 56e3, treble: (470.0 * PF, 250e3), bass: (100.0 * NF, 1e6), mid: (47.0 * NF, 25e3) }
        }
        AmpModel::FlipTop | AmpModel::BassTower => return two_knobs(k, sr),
    };
    usual(&parts, k, sr)
}

/// What the network takes away from a guitar or bass with all knobs in the middle, as a gain:
/// the average over the octaves where most of the sound is.
pub(crate) fn loss(model: AmpModel, sr: f64) -> f64 {
    let net = stack(model, &Knobs { bass: 0.5, mid: 0.5, treble: 0.5 }, sr);
    let sum: f64 = (0..=20).map(|i| net.gain(80.0 * (0.25 * f64::from(i)).exp2(), sr).ln()).sum();
    (sum / 21.0).exp()
}
