//! What an editor may look at while the effect runs.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

/// The meters after the last block. Peaks are amplitudes that fall slowly; loudness is short-term, in LUFS;
/// reductions are 0 dB or more.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    pub in_peak: [f32; 2],
    pub out_peak: [f32; 2],
    pub in_loudness: f32,
    pub out_loudness: f32,
    /// What the compressor's detector hears, dB.
    pub comp_level: f32,
    pub comp_reduction: f32,
    pub limit_reduction: f32,
    /// What the shaper and the tamer do now, dB up or down.
    pub shape_gain: f32,
    pub tamer_gain: f32,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self {
            in_peak: [0.0; 2],
            out_peak: [0.0; 2],
            in_loudness: -120.0,
            out_loudness: -120.0,
            comp_level: -120.0,
            comp_reduction: 0.0,
            limit_reduction: 0.0,
            shape_gain: 0.0,
            tamer_gain: 0.0,
        }
    }
}

/// Samples kept for the spectrum.
const SAMPLES: usize = 1 << 15;
/// Moments kept in the history, and how many there are in a second.
const MOMENTS: usize = 1024;
pub const PER_SECOND: f64 = 120.0;

/// One moment of the history.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moment {
    /// The highest true peak on its way into the limiter (its drive included), as an amplitude; while the
    /// limiter is off, the highest sample of the output.
    pub peak: f32,
    /// The most the limiter held back, dB.
    pub limit: f32,
    /// The most the compressor held back, dB.
    pub comp: f32,
}

/// The last sound that came out and the recent past of the levels. Written by the audio thread, read by
/// anyone; both without waiting. A reader may see the oldest entries replaced under its eyes: enough for a
/// picture.
pub struct Watch {
    sample_rate: f64,
    samples: Box<[AtomicU32]>,
    written: AtomicU64,
    moments: Box<[[AtomicU32; 3]]>,
    past: AtomicU64,
}

impl Watch {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            samples: (0..SAMPLES).map(|_| AtomicU32::new(0)).collect(),
            written: AtomicU64::new(0),
            moments: (0..MOMENTS).map(|_| Default::default()).collect(),
            past: AtomicU64::new(0),
        }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// Frames written so far.
    pub fn written(&self) -> u64 {
        self.written.load(Relaxed)
    }

    /// The last `out.len()` samples of what came out (both channels together), oldest first.
    pub fn samples(&self, out: &mut [f32]) {
        let start = self.written().wrapping_sub(out.len() as u64);
        for (i, out) in out.iter_mut().enumerate() {
            *out = f32::from_bits(self.samples[start.wrapping_add(i as u64) as usize % SAMPLES].load(Relaxed));
        }
    }

    /// Moments past so far.
    pub fn past(&self) -> u64 {
        self.past.load(Relaxed)
    }

    /// Moment number `i`, if it is still kept.
    pub fn moment(&self, i: u64) -> Option<Moment> {
        let past = self.past();
        (i < past && i + MOMENTS as u64 > past).then(|| {
            let [peak, limit, comp] = self.moments[i as usize % MOMENTS].each_ref().map(|v| f32::from_bits(v.load(Relaxed)));
            Moment { peak, limit, comp }
        })
    }

    /// Audio thread only.
    pub(crate) fn sample(&self, i: u64, x: f32) {
        self.samples[i as usize % SAMPLES].store(x.to_bits(), Relaxed);
    }

    pub(crate) fn publish(&self, written: u64) {
        self.written.store(written, Relaxed);
    }

    pub(crate) fn push(&self, m: &Moment) {
        let i = self.past.load(Relaxed);
        for (slot, v) in self.moments[i as usize % MOMENTS].iter().zip([m.peak, m.limit, m.comp]) {
            slot.store(v.to_bits(), Relaxed);
        }
        self.past.store(i + 1, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_past_is_kept_for_a_while_and_in_order() {
        let w = Watch::new(48_000.0);
        assert_eq!(w.moment(0), None);
        for i in 0..1500 {
            w.push(&Moment { peak: i as f32, limit: 1.0, comp: 2.0 });
        }
        assert_eq!(w.moment(1499), Some(Moment { peak: 1499.0, limit: 1.0, comp: 2.0 }));
        assert_eq!((w.moment(1500), w.moment(400)), (None, None));
        for i in 0..40_000 {
            w.sample(i, i as f32);
        }
        w.publish(40_000);
        let mut last = [0.0; 3];
        w.samples(&mut last);
        assert_eq!(last, [39_997.0, 39_998.0, 39_999.0]);
    }
}
