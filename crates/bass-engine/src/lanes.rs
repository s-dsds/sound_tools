//! The ready-made wobble lanes, which the parameter "Wobble Lane" plays instead of the patch's
//! own: a song switches them on the fly, so that no two bars need to wobble alike.

use crate::params::{wobble, RATE_LABELS};
use crate::patch::{Wobble, WobbleShape, WobbleShape::*, WobbleStep};
use crate::program::Lane;
use std::sync::LazyLock;

/// Length, speed, shape; they open from 0 to 1.
type Step = (&'static str, &'static str, WobbleShape);

/// In the order of `wobble::LANES`, without "Own".
const STEPS: [&[Step]; wobble::LANES.len() - 1] = [
    // Two Halves
    &[("1/2", "1/2", Mouth), ("1/2", "1/4", Mouth)],
    // Quarters
    &[("1/4", "1/4", Down), ("1/4", "1/4", Down), ("1/4", "1/4", Down), ("1/4", "1/4", Down)],
    // Eighths
    &[("1/4", "1/8", Down)],
    // Triplets
    &[("1/4", "1/4T", Sine)],
    // Sixteenth burst
    &[("1/2", "1/2", Down), ("1/2", "1/16", Down)],
    // Call
    &[("1/4", "1/4", Up), ("1/4", "1/4", Closed), ("1/2", "1/8T", Sine)],
    // Answer
    &[("1/4", "1/4", Closed), ("1/4", "1/16", Up), ("1/2", "1/2", Mouth)],
    // Dotted
    &[("1/8.", "1/8.", Mouth), ("1/8.", "1/8.", Mouth), ("1/8", "1/8", Down)],
    // Speeding up
    &[("1/4", "1/4", Down), ("1/4", "1/8", Down), ("1/4", "1/16", Down), ("1/4", "1/32", Down)],
    // Slowing down
    &[("1/4", "1/32", Down), ("1/4", "1/16", Down), ("1/4", "1/8", Down), ("1/4", "1/4", Down)],
    // Gallop
    &[("1/8", "1/8", Down), ("1/16", "1/16", Down), ("1/16", "1/16", Down)],
    // Machine
    &[("1/1", "1/32", Square)],
    // Long Yoi
    &[("1/1", "1/1", Mouth)],
    // Off-beats
    &[("1/8", "1/8", Closed), ("1/8", "1/8", Down)],
    // Open
    &[("1/1", "1/1", Open)],
];
/// "Machine" never shuts all the way.
const MACHINE_LOW: f32 = 0.2;

static WOBBLES: LazyLock<Vec<Wobble>> = LazyLock::new(|| {
    let rate = |label: &str| RATE_LABELS.iter().position(|l| *l == label).unwrap_or_else(|| panic!("no rate {label:?}")) as u8;
    let step = |&(length, speed, shape): &Step| {
        let low = if shape == Square { MACHINE_LOW } else { 0.0 };
        WobbleStep { length: rate(length), rate: rate(speed), shape, low, high: 1.0 }
    };
    STEPS.iter().map(|steps| Wobble(steps.iter().map(step).collect())).collect()
});

static LANES: LazyLock<Vec<Lane>> = LazyLock::new(|| WOBBLES.iter().map(Lane::new).collect());

/// The pattern of a choice of "Wobble Lane"; None for the patch's own.
pub fn lane(choice: usize) -> Option<&'static Wobble> {
    WOBBLES.get(choice.checked_sub(1)?)
}

/// The same, ready to be played. Built by the first call: make that one off the audio thread.
pub(crate) fn built(choice: usize) -> Option<&'static Lane> {
    LANES.get(choice.checked_sub(1)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::RATE_BEATS;

    #[test]
    fn every_lane_fits_a_bar_a_whole_number_of_times() {
        assert_eq!(lane(0), None);
        assert_eq!(lane(wobble::LANES.len()), None);
        for (i, name) in wobble::LANES.iter().enumerate().skip(1) {
            let lane = lane(i).unwrap();
            let beats: f64 = lane.0.iter().map(|s| RATE_BEATS[usize::from(s.length)]).sum();
            assert_eq!((4.0 / beats).fract(), 0.0, "{name}: {beats} beats");
            let mut patch = crate::Patch::init();
            patch.wobble = lane.clone();
            patch.sanitize();
            assert_eq!(&patch.wobble, lane, "{name}");
        }
        assert_eq!(lane(12).unwrap().0[0].low, 0.2);
    }
}
