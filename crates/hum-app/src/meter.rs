//! The level that the top line shows.

/// How fast the shown level falls after a peak, in decibels a second.
const FALL: f64 = 36.0;
/// Quieter than this is shown as nothing.
const SILENCE: f32 = 0.001;

/// Holds peaks long enough to be seen.
#[derive(Default)]
pub struct Meter {
    pub level: (f32, f32),
    at: f64,
}

impl Meter {
    /// The peaks since the last time, and the program's clock.
    pub fn feed(&mut self, peak: (f32, f32), now: f64) {
        let kept = 10f64.powf(-FALL * (now - self.at).max(0.0) / 20.0) as f32;
        let fall = |shown: f32, peak: f32| {
            let level = (shown * kept).max(if peak.is_finite() { peak.abs() } else { 0.0 });
            if level < SILENCE { 0.0 } else { level }
        };
        self.level = (fall(self.level.0, peak.0), fall(self.level.1, peak.1));
        self.at = now;
    }

    /// The level in whole decibels: a smaller change is not worth a new picture.
    pub fn steps(&self) -> (i32, i32) {
        let step = |level: f32| if level > 0.0 { (20.0 * level.log10()).round() as i32 } else { i32::MIN };
        (step(self.level.0), step(self.level.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_peak_is_shown_at_once_and_falls_slowly_to_nothing() {
        let mut meter = Meter::default();
        meter.feed((0.5, 0.0), 10.0);
        assert_eq!(meter.level, (0.5, 0.0));
        meter.feed((0.0, 0.0), 10.5);
        assert_eq!(meter.steps().0, -6 - 18, "half a second of falling");
        meter.feed((0.0, 0.0), 13.0);
        assert_eq!(meter.level, (0.0, 0.0));
        assert_eq!(meter.steps(), (i32::MIN, i32::MIN));
    }

    #[test]
    fn a_broken_sample_does_not_stay_in_the_meter() {
        let mut meter = Meter::default();
        meter.feed((f32::NAN, f32::INFINITY), 1.0);
        assert_eq!(meter.level, (0.0, 0.0));
    }
}
