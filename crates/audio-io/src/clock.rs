//! The time of a block, smoothed.
//!
//! A thread wakes up a little late, and never by the same amount. Placing MIDI events by the raw
//! wake-up times would move them about by that amount, so the times go through a second order
//! delay-locked loop first (Fons Adriaensen, "Using a DLL to filter time", 2005).

use std::f64::consts::{SQRT_2, TAU};

pub(crate) const SECOND: f64 = 1e9;

/// `CLOCK_MONOTONIC` in nanoseconds: the clock of every time in this crate.
pub fn now_ns() -> u64 {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: the call only writes to the struct it is given. This clock exists on every system
    // we build for, so it cannot fail.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time) };
    time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
}

/// When a block starts, and which part of the output it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockTime {
    /// Frames handed out before this block since the output started.
    pub position: u64,
    /// When the device made room for this block, on `CLOCK_MONOTONIC`, smoothed. The sound itself
    /// is heard later, by what lies in the buffers after this point. Never runs backwards.
    pub start_ns: u64,
    /// The same as it was observed, before smoothing. For measuring; do not place events by it.
    pub observed_ns: u64,
    pub frames: u32,
    pub sample_rate: u32,
}

impl BlockTime {
    /// How long the block lasts, in nanoseconds.
    pub fn duration_ns(&self) -> f64 {
        f64::from(self.frames) * SECOND / f64::from(self.sample_rate.max(1))
    }
}

/// Bandwidth of the loop in Hz: wide at first to find the rate of the card quickly, then ever
/// narrower, to let less and less of the jitter through.
const WIDEST: f64 = 4.0;
const NARROWEST: f64 = 0.2;

/// Turns the observed start times of consecutive blocks into smooth ones.
pub struct Smoother {
    period: f64,
    jump: f64,
    /// Times are kept relative to this one: small numbers, so nothing is rounded.
    base: u64,
    /// When the next block should start, and how far apart blocks turned out to be.
    expected: f64,
    step: f64,
    /// Time since the loop was started, or `None` if the next block starts it.
    age: Option<f64>,
    last: u64,
}

impl Smoother {
    /// For blocks this many nanoseconds long. A time further than `jump_ns` from what was expected
    /// is not jitter: the loop starts over from it instead of gliding there.
    pub fn new(period_ns: f64, jump_ns: f64) -> Self {
        Self { period: period_ns, jump: jump_ns, base: 0, expected: 0.0, step: period_ns, age: None, last: 0 }
    }

    /// Starts over with the next time, as after an underrun.
    pub fn reset(&mut self) {
        self.age = None;
    }

    /// The smoothed start of the block that was observed to start at `observed_ns`.
    pub fn next(&mut self, observed_ns: u64) -> u64 {
        let error = observed_ns.wrapping_sub(self.base) as i64 as f64 - self.expected;
        let start = match self.age {
            Some(age) if error.abs() <= self.jump => {
                let bandwidth = (SECOND / age).clamp(NARROWEST, WIDEST);
                // Long blocks correct the loop rarely; more than this per correction would overshoot.
                let omega = (TAU * bandwidth * self.period / SECOND).min(0.5);
                let start = self.base.wrapping_add(self.expected.round() as i64 as u64);
                self.expected += self.step + SQRT_2 * omega * error;
                self.step += omega * omega * error;
                self.age = Some(age + self.period);
                start
            }
            _ => {
                self.base = observed_ns.max(self.last);
                self.expected = self.period;
                self.step = self.period;
                self.age = Some(self.period);
                self.base
            }
        };
        self.last = self.last.max(start);
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERIOD: f64 = 256.0 * SECOND / 48_000.0;
    const JUMP: f64 = 4.0 * PERIOD;
    /// A machine that has been up for a month.
    const BOOT: f64 = 2.6e15;

    /// Repeatable noise in 0..1.
    fn noise(state: &mut u64) -> f64 {
        *state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (*state >> 40) as f64 / (1u64 << 24) as f64
    }

    #[test]
    fn a_regular_clock_goes_through_unchanged() {
        let mut smoother = Smoother::new(PERIOD, JUMP);
        for i in 0..5_000 {
            let t = (BOOT + f64::from(i) * PERIOD) as u64;
            assert!(smoother.next(t).abs_diff(t) <= 2, "block {i}");
        }
    }

    #[test]
    fn late_wake_ups_do_not_show_in_the_smoothed_time() {
        let mut smoother = Smoother::new(PERIOD, JUMP);
        let mut seed = 1;
        let (mut before, mut after) = (0.0f64, 0.0f64);
        let mut last = 0u64;
        for i in 0..20_000 {
            let observed = (BOOT + f64::from(i) * PERIOD + 1e6 * noise(&mut seed)) as u64;
            let smooth = smoother.next(observed);
            // Once settled, one block after the other must be one period apart.
            if i > 4_000 {
                before = before.max((observed as f64 - BOOT - f64::from(i) * PERIOD - 5e5).abs());
                after = after.max(((smooth - last) as f64 - PERIOD).abs());
            }
            last = smooth;
        }
        assert!(before > 4e5, "the input was jittery: {before}");
        assert!(after < 1e4, "steps are off by {after} ns at most");
    }

    #[test]
    fn a_card_that_runs_a_little_fast_is_followed_without_lagging_behind() {
        let mut smoother = Smoother::new(PERIOD, JUMP);
        // 200 parts in a million, more than any card is off.
        let real = PERIOD * (1.0 - 2e-4);
        let mut error = 0.0;
        for i in 0..20_000 {
            let t = BOOT + f64::from(i) * real;
            error = smoother.next(t as u64) as f64 - t;
        }
        assert!(error.abs() < 1e3, "{error} ns");
    }

    #[test]
    fn a_gap_in_the_stream_starts_the_clock_over() {
        let mut smoother = Smoother::new(PERIOD, JUMP);
        for i in 0..1_000 {
            smoother.next((BOOT + f64::from(i) * PERIOD) as u64);
        }
        let later = (BOOT + 1_000.0 * PERIOD + SECOND) as u64;
        assert_eq!(smoother.next(later), later);
        assert!(smoother.next(later + PERIOD as u64).abs_diff(later + PERIOD as u64) <= 2);
        smoother.reset();
        let soon = later + 2 * PERIOD as u64 + 700_000;
        assert_eq!(smoother.next(soon), soon, "after a reset the next time is taken as it is");
    }

    #[test]
    fn the_time_never_runs_backwards() {
        let mut smoother = Smoother::new(PERIOD, JUMP);
        let mut seed = 7;
        let mut last = 0;
        for i in 0..3_000 {
            // Wild jumps in both directions, and resets.
            let wild = if i % 50 == 0 { (noise(&mut seed) - 0.5) * 20.0 * PERIOD } else { 0.0 };
            if i % 170 == 0 {
                smoother.reset();
            }
            let smooth = smoother.next((BOOT + f64::from(i) * PERIOD + wild) as u64);
            assert!(smooth >= last, "block {i}: {smooth} after {last}");
            last = smooth;
        }
    }

    #[test]
    fn long_blocks_do_not_make_the_loop_unstable() {
        // 8192 frames at 44.1 kHz.
        let period = 8192.0 * SECOND / 44_100.0;
        let mut smoother = Smoother::new(period, 4.0 * period);
        let mut seed = 3;
        for i in 0..2_000 {
            let t = BOOT + f64::from(i) * period;
            let smooth = smoother.next((t + 1e6 * noise(&mut seed)) as u64) as f64;
            assert!((smooth - t).abs() < 3e6, "block {i}: {}", smooth - t);
        }
    }

    #[test]
    fn the_clock_moves_forward() {
        let first = now_ns();
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(now_ns() - first >= 2_000_000);
    }
}
