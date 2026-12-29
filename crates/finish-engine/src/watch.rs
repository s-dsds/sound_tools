//! What an editor may look at while the effect runs.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

/// The meters after the last block. Peaks are amplitudes that fall slowly; loudness is in LUFS, -120 for
/// silence; reductions are 0 dB or more.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    pub in_peak: [f32; 2],
    pub out_peak: [f32; 2],
    /// Between the samples too: of what goes into the limiter, and of what comes out in the end.
    pub pushed: f32,
    pub true_peak: f32,
    /// The highest true peak that came out since the start.
    pub top: f32,
    pub in_loudness: f32,
    /// Of the last three seconds, the loudest three seconds, and all since the start.
    pub loudness: f32,
    pub loudest: f32,
    pub all: f32,
    /// What each band is lifted (over 0) or held down, and its level, dB.
    pub moved: [f32; 3],
    pub levels: [f32; 3],
    /// Share of the frames that the clipper cut in the last seconds.
    pub clipped: f32,
    pub reduction: f32,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self {
            in_peak: [0.0; 2],
            out_peak: [0.0; 2],
            pushed: 0.0,
            true_peak: 0.0,
            top: 0.0,
            in_loudness: -120.0,
            loudness: -120.0,
            loudest: -120.0,
            all: -120.0,
            moved: [0.0; 3],
            levels: [-200.0; 3],
            clipped: 0.0,
            reduction: 0.0,
        }
    }
}

/// Samples kept for the spectra.
const SAMPLES: usize = 1 << 15;

/// The last sound that came in and that went out, both channels together. Written by the audio thread, read
/// by anyone; both without waiting. A reader may see the oldest samples replaced under its eyes: enough for
/// a picture.
pub struct Watch {
    sample_rate: f64,
    ends: [Box<[AtomicU32]>; 2],
    written: AtomicU64,
}

impl Watch {
    pub fn new(sample_rate: f64) -> Self {
        let ring = || (0..SAMPLES).map(|_| AtomicU32::new(0)).collect();
        Self { sample_rate, ends: [ring(), ring()], written: AtomicU64::new(0) }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// Frames written so far.
    pub fn written(&self) -> u64 {
        self.written.load(Relaxed)
    }

    /// The last `out.len()` samples of the input (0) or the output (1), oldest first.
    pub fn samples(&self, end: usize, out: &mut [f32]) {
        let start = self.written().wrapping_sub(out.len() as u64);
        for (i, out) in out.iter_mut().enumerate() {
            *out = f32::from_bits(self.ends[end][start.wrapping_add(i as u64) as usize % SAMPLES].load(Relaxed));
        }
    }

    /// Audio thread only.
    pub(crate) fn sample(&self, i: u64, came: f32, went: f32) {
        self.ends[0][i as usize % SAMPLES].store(came.to_bits(), Relaxed);
        self.ends[1][i as usize % SAMPLES].store(went.to_bits(), Relaxed);
    }

    pub(crate) fn publish(&self, written: u64) {
        self.written.store(written, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_samples_are_kept_in_order() {
        let w = Watch::new(48_000.0);
        for i in 0..40_000 {
            w.sample(i, i as f32, -(i as f32));
        }
        w.publish(40_000);
        let mut last = [0.0; 2];
        w.samples(0, &mut last);
        assert_eq!(last, [39_998.0, 39_999.0]);
        w.samples(1, &mut last);
        assert_eq!(last, [-39_998.0, -39_999.0]);
    }
}
