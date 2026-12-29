//! What an editor may look at while the effect runs.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

/// After the last block. Peaks are amplitudes that fall slowly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    pub key_peak: f32,
    pub in_peak: f32,
    pub out_peak: f32,
    /// What the low and the high band are multiplied with now.
    pub gains: [f32; 2],
    /// Ducks since the start.
    pub ducks: u32,
    /// Beats per minute in the last block.
    pub tempo: f32,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self { key_peak: 0.0, in_peak: 0.0, out_peak: 0.0, gains: [1.0; 2], ducks: 0, tempo: 120.0 }
    }
}

/// Moments kept in the history, and how many there are in a second.
const MOMENTS: usize = 1024;
pub const PER_SECOND: f64 = 240.0;

/// One moment of the history: the highest samples of the key and of the input, and the lowest gains.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub key: f32,
    pub input: f32,
    pub gains: [f32; 2],
}

impl Default for Moment {
    fn default() -> Self {
        Self { key: 0.0, input: 0.0, gains: [1.0; 2] }
    }
}

/// The recent past of the levels. Written by the audio thread, read by anyone; both without waiting. A reader
/// may see the oldest entries replaced under its eyes: enough for a picture.
pub struct Watch {
    moments: Box<[[AtomicU32; 4]]>,
    past: AtomicU64,
}

impl Default for Watch {
    fn default() -> Self {
        Self { moments: (0..MOMENTS).map(|_| Default::default()).collect(), past: AtomicU64::new(0) }
    }
}

impl Watch {
    /// Moments past so far.
    pub fn past(&self) -> u64 {
        self.past.load(Relaxed)
    }

    /// Moment number `i`, if it is still kept.
    pub fn moment(&self, i: u64) -> Option<Moment> {
        let past = self.past();
        (i < past && i + MOMENTS as u64 > past).then(|| {
            let [key, input, low, high] = self.moments[i as usize % MOMENTS].each_ref().map(|v| f32::from_bits(v.load(Relaxed)));
            Moment { key, input, gains: [low, high] }
        })
    }

    /// Audio thread only.
    pub(crate) fn push(&self, m: &Moment) {
        let i = self.past.load(Relaxed);
        for (slot, v) in self.moments[i as usize % MOMENTS].iter().zip([m.key, m.input, m.gains[0], m.gains[1]]) {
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
        let w = Watch::default();
        assert_eq!(w.moment(0), None);
        for i in 0..1500 {
            w.push(&Moment { key: i as f32, ..Moment::default() });
        }
        assert_eq!(w.moment(1499), Some(Moment { key: 1499.0, input: 0.0, gains: [1.0; 2] }));
        assert_eq!((w.moment(1500), w.moment(400)), (None, None));
    }
}
