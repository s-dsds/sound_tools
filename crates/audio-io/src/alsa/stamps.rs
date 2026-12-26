//! From the time of a sequencer queue to `CLOCK_MONOTONIC`.
//!
//! Our thread wakes up some time after an event came in, and reads several at once if it was kept
//! from running. Stamped by us, the events of a fast run would move together or apart. So the
//! kernel stamps them as they come in. Its queue counts from its own start, by a timer of its own,
//! so the two clocks have to be compared again and again.
//!
//! Measured here: the queue is steady to a few microseconds, but when the machine is busy and a
//! tick of its timer comes late, it falls behind by as much (up to 2 ms were seen), until the next
//! tick. Once it has started ticking it is never ahead.

/// The timer of a queue ticks a thousand times a second.
const TICK_NS: u64 = 1_000_000;
/// The lowest offset is looked for among those of the last one to two of these.
const WINDOW_NS: u64 = 1_000_000_000;

pub struct Offsets {
    /// The offset (what to add to the time of the queue) as it was seen last.
    latest: i64,
    lowest: i64,
    lowest_before: i64,
    window_ns: u64,
}

impl Offsets {
    pub fn new(offset: i64, now: u64) -> Self {
        Self { latest: offset, lowest: offset, lowest_before: offset, window_ns: now }
    }

    /// Notes the offset seen just now.
    pub fn note(&mut self, offset: i64, now: u64) {
        let age = now.saturating_sub(self.window_ns);
        if age >= WINDOW_NS {
            // After a long pause the last window is too old to count.
            self.lowest_before = if age < 2 * WINDOW_NS { self.lowest } else { offset };
            self.lowest = offset;
            self.window_ns = now;
        }
        self.lowest = self.lowest.min(offset);
        self.latest = offset;
    }

    /// When an event with this stamp came in, given that it was read at `arrival`.
    pub fn time(&self, stamp: u64, arrival: u64) -> u64 {
        let prompt = stamp.wrapping_add_signed(self.latest);
        let time = if arrival.saturating_sub(prompt) < TICK_NS {
            // Stamped a moment ago, within the same tick: if the queue is behind now, so is the stamp.
            prompt
        } else {
            // It waited. Most likely its tick was on time, whatever the present one is like.
            stamp.wrapping_add_signed(self.lowest.min(self.lowest_before))
        };
        // Nothing comes from the future: an event that did would hold up everything behind it.
        time.min(arrival)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;
    const OFFSET: i64 = 5_000 * MS as i64;
    const NOW: u64 = 9_000 * MS;

    /// The stamp of an event at `time`, on a queue that is this much behind.
    fn stamp(time: u64, behind: u64) -> u64 {
        time - OFFSET as u64 - behind
    }

    #[test]
    fn a_stamp_becomes_the_time_the_event_came_in() {
        let offsets = Offsets::new(OFFSET, NOW);
        assert_eq!(offsets.time(stamp(NOW, 0), NOW + 40_000), NOW);
        assert_eq!(offsets.time(stamp(NOW, 0), NOW + 30 * MS), NOW, "however late it is read");
    }

    #[test]
    fn nothing_comes_from_the_future() {
        // It would hold up everything behind it.
        assert_eq!(Offsets::new(OFFSET, NOW).time(stamp(NOW + 7_000, 0), NOW), NOW);
    }

    #[test]
    fn an_event_read_at_once_is_not_moved_by_a_late_tick() {
        let mut offsets = Offsets::new(OFFSET, NOW - 9 * MS);
        offsets.note(OFFSET + 700_000, NOW);
        assert_eq!(offsets.time(stamp(NOW - 40_000, 700_000), NOW), NOW - 40_000);
    }

    #[test]
    fn events_that_waited_are_not_moved_by_a_tick_that_is_late_now() {
        let mut offsets = Offsets::new(OFFSET, NOW - 9 * MS);
        offsets.note(OFFSET + 700_000, NOW);
        assert_eq!(offsets.time(stamp(NOW - 5 * MS, 0), NOW), NOW - 5 * MS);
    }

    #[test]
    fn a_start_in_a_late_tick_is_forgotten_at_the_next_look() {
        let mut offsets = Offsets::new(OFFSET + 700_000, NOW - 2 * MS);
        offsets.note(OFFSET, NOW);
        assert_eq!(offsets.time(stamp(NOW - 5 * MS, 0), NOW), NOW - 5 * MS);
    }

    #[test]
    fn a_clock_that_drifts_is_followed() {
        let mut offsets = Offsets::new(OFFSET, NOW);
        // A tenth of a millisecond per second, for a minute.
        for i in 1..=600 {
            offsets.note(OFFSET + 10_000 * i, NOW + 100 * MS * i as u64);
        }
        let (now, offset) = (NOW + 60_000 * MS, OFFSET as u64 + 6 * MS);
        let error = offsets.time(now - 5 * MS - offset, now).abs_diff(now - 5 * MS);
        assert!(error <= 200_000, "{error} ns");
        // And after an hour without an event, what was known before counts for nothing.
        let now = now + 3_600_000 * MS;
        offsets.note(OFFSET + 50 * MS as i64, now);
        assert_eq!(offsets.time(now - 5 * MS - OFFSET as u64 - 50 * MS, now), now - 5 * MS);
    }
}
