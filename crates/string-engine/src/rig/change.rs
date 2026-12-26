//! Another rig while it plays.
//!
//! Devices own big buffers, so they are made where allocating does no harm, and handed over:
//!
//! ```ignore
//! // Anywhere but on the audio thread. `now` is the rig the engine got last.
//! let mut change = RigChange::new(&now, &patch.rig, &patch.values, sample_rate);
//! // On the audio thread, before each block, until it says true:
//! let done = engine.set_rig(&mut change);
//! // From then on, now and then: old devices that have faded out, to be dropped elsewhere.
//! while let Some(unit) = engine.retired() { ... }
//! ```
//!
//! Then the change goes back too, to be dropped: devices nobody needed may be in it.

use super::graph::{Rig, BOXES};
use super::place::dial;
use super::shelf::Unit;
use crate::params::{knobs, Values};

pub struct RigChange {
    pub rig: Rig,
    /// All values of the patch: which knob is what changes together with the devices.
    pub values: Values,
    /// The devices that are new at their places.
    pub(super) units: [Option<Unit>; BOXES],
    /// What the engine gives back.
    pub(super) old: [Option<Unit>; BOXES],
}

impl RigChange {
    /// From `now`, which is what the engine has, to `rig`. Allocates the devices that differ. Should the
    /// engine have others than `now` says, it keeps what fits, and a box without a device is a plain cable
    /// until the next change.
    pub fn new(now: &Rig, rig: &Rig, values: &Values, sample_rate: f64) -> Self {
        let (now, rig) = (now.sanitized(), rig.sanitized());
        let row = |rig: &Rig, i: usize| rig.boxes[i].map(|b| b.device);
        let knobs = knobs(values);
        let units = std::array::from_fn(|i| {
            let new = row(&rig, i)?;
            if row(&now, i) == Some(new) {
                return None;
            }
            let mut unit = Unit::new(new, sample_rate)?;
            dial(&mut unit, &knobs[i]);
            unit.warm();
            Some(unit)
        });
        Self { rig, values: *values, units, old: std::array::from_fn(|_| None) }
    }

    /// With every device, for an engine that has none of them.
    pub fn whole(rig: &Rig, values: &Values, sample_rate: f64) -> Self {
        Self::new(&Rig::EMPTY, rig, values, sample_rate)
    }

    /// How many devices it carries.
    pub fn units(&self) -> usize {
        self.units.iter().chain(&self.old).flatten().count()
    }
}
