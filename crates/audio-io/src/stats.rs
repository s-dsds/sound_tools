//! How the output is doing, told by the audio thread without waiting for anybody.

use crate::clock::SECOND;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Shares of the time a block lasts: 1.0 means the callback needed all of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    /// Over about the last half second.
    pub average: f32,
    /// The highest since the start, or since it was reset.
    pub peak: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// How often the device ran dry.
    pub underruns: u64,
    pub load: Load,
    /// Blocks handed to the device so far.
    pub blocks: u64,
}

/// The seconds over which the load is averaged.
const MEMORY: f64 = 0.5;

/// Written by the audio thread alone, except for resetting the peak.
#[derive(Default)]
pub struct Meter {
    underruns: AtomicU64,
    blocks: AtomicU64,
    average: AtomicU32,
    peak: AtomicU32,
}

impl Meter {
    /// A callback took `spent_ns` for a block of `available_ns`.
    pub fn block(&self, spent_ns: f64, available_ns: f64) {
        let load = spent_ns / available_ns.max(1.0);
        let blocks = self.blocks.fetch_add(1, Ordering::Relaxed);
        let average = f64::from(f32::from_bits(self.average.load(Ordering::Relaxed)));
        let share = if blocks == 0 { 1.0 } else { 1.0 - (-available_ns / (MEMORY * SECOND)).exp() };
        self.average.store(((average + share * (load - average)) as f32).to_bits(), Ordering::Relaxed);
        // The bits of positive floats are in the same order as their values.
        self.peak.fetch_max((load.max(0.0) as f32).to_bits(), Ordering::Relaxed);
    }

    pub fn underrun(&self) {
        self.underruns.fetch_add(1, Ordering::Relaxed);
    }

    pub fn reset_peak(&self) {
        self.peak.store(0, Ordering::Relaxed);
    }

    pub fn read(&self) -> Stats {
        let number = |bits: &AtomicU32| f32::from_bits(bits.load(Ordering::Relaxed));
        Stats {
            underruns: self.underruns.load(Ordering::Relaxed),
            load: Load { average: number(&self.average), peak: number(&self.peak) },
            blocks: self.blocks.load(Ordering::Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_average_follows_and_the_peak_stays() {
        let meter = Meter::default();
        // Ten seconds at a quarter, with one block that took too long.
        for i in 0..1_000 {
            meter.block(if i == 100 { 12e6 } else { 2.5e6 }, 10e6);
        }
        let stats = meter.read();
        assert_eq!(stats.blocks, 1_000);
        assert!((stats.load.average - 0.25).abs() < 1e-3, "{stats:?}");
        assert_eq!(stats.load.peak, 1.2);
        meter.reset_peak();
        meter.block(5e6, 10e6);
        assert_eq!(meter.read().load.peak, 0.5);
    }

    #[test]
    fn the_first_block_sets_the_average() {
        let meter = Meter::default();
        meter.block(3e6, 10e6);
        assert!((meter.read().load.average - 0.3).abs() < 1e-6);
    }
}
