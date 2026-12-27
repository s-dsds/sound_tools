//! The values of a machine's own parameters, as the audio thread last heard of them.

use hum_song::Param;
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) struct Values(Box<[(u32, AtomicU64)]>);

impl Values {
    pub fn of(params: &[Param]) -> Self {
        Self(params.iter().map(|param| (param.id, AtomicU64::new(param.value.to_bits()))).collect())
    }

    /// Any thread. A parameter that is not there is passed over.
    pub fn set(&self, id: u32, value: f64) {
        if let Some((_, slot)) = self.0.iter().find(|(own, _)| *own == id) {
            slot.store(value.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn get(&self, id: u32) -> Option<f64> {
        self.0.iter().find(|(own, _)| *own == id).map(|(_, slot)| f64::from_bits(slot.load(Ordering::Relaxed)))
    }
}
