//! What the audio thread measures and the main thread reads, without either waiting for the other.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

/// The greatest level on both sides since the last look.
#[derive(Default)]
pub(crate) struct Peaks([AtomicU32; 2]);

impl Peaks {
    pub fn see(&self, peaks: [f32; 2]) {
        for (highest, peak) in self.0.iter().zip(peaks) {
            // Numbers from 0 up have the same order as their bits. Looking first is cheaper than always writing.
            if peak.to_bits() > highest.load(Relaxed) {
                highest.fetch_max(peak.to_bits(), Relaxed);
            }
        }
    }

    pub fn take(&self) -> [f32; 2] {
        [&self.0[0], &self.0[1]].map(|highest| f32::from_bits(highest.swap(0, Relaxed)))
    }
}

/// How long something took, compared to how long the sound lasts that it made. 1 is all the time there is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    pub average: f32,
    /// Of the slowest block.
    pub worst: f32,
}

/// Time spent since the last look.
#[derive(Default)]
pub(crate) struct Busy {
    nanos: AtomicU64,
    frames: AtomicU64,
    /// Nanoseconds per frame, as the bits of an `f32`.
    worst: AtomicU32,
}

impl Busy {
    pub fn add(&self, spent: Duration, frames: usize) {
        let nanos = spent.as_nanos() as u64;
        self.nanos.fetch_add(nanos, Relaxed);
        self.frames.fetch_add(frames as u64, Relaxed);
        self.worst.fetch_max((nanos as f32 / frames.max(1) as f32).to_bits(), Relaxed);
    }

    pub fn take(&self, sample_rate: f64) -> Load {
        let (nanos, frames) = (self.nanos.swap(0, Relaxed), self.frames.swap(0, Relaxed));
        let worst = f32::from_bits(self.worst.swap(0, Relaxed));
        let per_frame = nanos as f64 / frames.max(1) as f64;
        Load { average: (per_frame * sample_rate / 1e9) as f32, worst: (f64::from(worst) * sample_rate / 1e9) as f32 }
    }
}

pub(crate) struct NodeMeter {
    /// For each output port.
    pub outputs: Box<[Peaks]>,
    pub busy: Busy,
    /// The device could not process its last block.
    pub failing: AtomicBool,
}

impl NodeMeter {
    pub fn new(outputs: usize) -> Self {
        Self { outputs: (0..outputs).map(|_| Peaks::default()).collect(), busy: Busy::default(), failing: AtomicBool::new(false) }
    }
}

/// Of the whole graph.
#[derive(Default)]
pub(crate) struct Shared {
    pub busy: Busy,
    /// Events for or from devices that found no room in a list.
    pub lost_events: AtomicU64,
    /// Messages for the main thread that found no room.
    pub lost_messages: AtomicU64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_peak_stays_until_somebody_looks_and_each_side_is_its_own() {
        let peaks = Peaks::default();
        [[0.1, 0.9], [2.5, 0.2], [0.3, 0.0]].into_iter().for_each(|p| peaks.see(p));
        assert_eq!(peaks.take(), [2.5, 0.9]);
        assert_eq!(peaks.take(), [0.0, 0.0]);
    }

    #[test]
    fn a_load_of_one_is_as_long_as_the_sound() {
        let busy = Busy::default();
        // 480 frames are 10 ms at 48 kHz.
        busy.add(Duration::from_millis(1), 480);
        busy.add(Duration::from_millis(3), 480);
        let load = busy.take(48_000.0);
        assert!((load.average - 0.2).abs() < 1e-6 && (load.worst - 0.3).abs() < 1e-6, "{load:?}");
        assert_eq!(busy.take(48_000.0), Load::default());
    }
}
