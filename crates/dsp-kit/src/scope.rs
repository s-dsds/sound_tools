//! A min/max history of a tape's mono mix, for drawing it.
//!
//! Written by the audio thread, read by the UI thread through an `Arc<Scope>`; all atomics, no
//! locks. Bucket `b` covers tape positions `b * frames_per_bucket()..(b + 1) * frames_per_bucket()`
//! and the scope keeps the most recent `buckets()` of them in a ring. The bucket being filled is
//! visible too, with what it has so far.
//!
//! Each ring slot holds the bucket number next to the packed min and max, and is updated like a
//! sequence lock: the number is withdrawn before the slot is reused and published after, so a
//! reader can tell when what it read belongs to another bucket.

use std::sync::atomic::{fence, AtomicU64, Ordering};

/// Bucket number of a slot that holds nothing (or is being reused).
const EMPTY: u64 = u64::MAX;

pub struct Scope {
    frames_per_bucket: u32,
    /// Bucket number held by each slot.
    tags: Box<[AtomicU64]>,
    /// Min and max of each slot, as f32 bits: min in the high half, max in the low half.
    values: Box<[AtomicU64]>,
    head: AtomicU64,
}

impl Scope {
    /// A scope of `buckets` buckets of `frames_per_bucket` frames each (both at least 1).
    pub fn new(frames_per_bucket: u32, buckets: usize) -> Self {
        let buckets = buckets.max(1);
        Self {
            frames_per_bucket: frames_per_bucket.max(1),
            tags: (0..buckets).map(|_| AtomicU64::new(EMPTY)).collect(),
            values: (0..buckets).map(|_| AtomicU64::new(0)).collect(),
            head: AtomicU64::new(0),
        }
    }

    pub fn frames_per_bucket(&self) -> u32 {
        self.frames_per_bucket
    }

    /// How many buckets the ring keeps.
    pub fn buckets(&self) -> usize {
        self.tags.len()
    }

    /// Tape position written so far: one past the newest frame written.
    pub fn head(&self) -> u64 {
        self.head.load(Ordering::Acquire)
    }

    /// The bucket that tape position `position` falls into.
    pub fn bucket_of(&self, position: u64) -> u64 {
        position / u64::from(self.frames_per_bucket)
    }

    /// Min and max of the mono mix in `bucket` (so far, if it is still being filled). `None`
    /// if nothing was written to it yet or it has been overwritten.
    pub fn get(&self, bucket: u64) -> Option<(f32, f32)> {
        if bucket == EMPTY {
            return None;
        }
        let slot = (bucket % self.tags.len() as u64) as usize;
        if self.tags[slot].load(Ordering::Acquire) != bucket {
            return None;
        }
        let value = self.values[slot].load(Ordering::Relaxed);
        fence(Ordering::Acquire);
        if self.tags[slot].load(Ordering::Relaxed) != bucket {
            return None;
        }
        Some(unpack(value))
    }

    /// Records the frame at tape `position`. Audio thread only (one writer); positions are
    /// expected to increase, as a tape's do.
    #[inline]
    pub fn write(&self, position: u64, l: f32, r: f32) {
        let mono = 0.5 * (l + r);
        let mono = if mono.is_finite() { mono } else { 0.0 };
        let bucket = self.bucket_of(position);
        let slot = (bucket % self.tags.len() as u64) as usize;
        let (tag, value) = (&self.tags[slot], &self.values[slot]);
        if tag.load(Ordering::Relaxed) == bucket {
            let (lo, hi) = unpack(value.load(Ordering::Relaxed));
            value.store(pack(lo.min(mono), hi.max(mono)), Ordering::Relaxed);
        } else {
            tag.store(EMPTY, Ordering::Relaxed);
            fence(Ordering::Release);
            value.store(pack(mono, mono), Ordering::Relaxed);
            tag.store(bucket, Ordering::Release);
        }
        self.head.store(position.saturating_add(1), Ordering::Release);
    }

    /// Forgets everything, as when the tape is cleared.
    pub fn clear(&self) {
        for tag in self.tags.iter() {
            tag.store(EMPTY, Ordering::Relaxed);
        }
        self.head.store(0, Ordering::Release);
    }
}

fn pack(lo: f32, hi: f32) -> u64 {
    u64::from(lo.to_bits()) << 32 | u64::from(hi.to_bits())
}

fn unpack(v: u64) -> (f32, f32) {
    (f32::from_bits((v >> 32) as u32), f32::from_bits(v as u32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    #[test]
    fn buckets_hold_the_min_and_max_of_the_mono_mix() {
        let scope = Scope::new(4, 8);
        assert_eq!((scope.frames_per_bucket(), scope.buckets()), (4, 8));
        for (p, (l, r)) in [(0.5, 0.5), (-1.0, 0.0), (0.25, 0.75), (0.0, 0.0), (2.0, 2.0)].into_iter().enumerate() {
            scope.write(p as u64, l, r);
        }
        assert_eq!(scope.get(0), Some((-0.5, 0.5)));
        assert_eq!(scope.get(1), Some((2.0, 2.0)), "the bucket in progress shows what it has so far");
        assert_eq!(scope.head(), 5);
        assert_eq!(scope.bucket_of(5), 1);
        assert_eq!(scope.get(2), None, "not written yet");
    }

    #[test]
    fn overwritten_buckets_are_gone() {
        let scope = Scope::new(10, 5);
        for p in 0..100u64 {
            let v = (p / 10) as f32;
            scope.write(p, v, v);
        }
        for b in 0..5 {
            assert_eq!(scope.get(b), None, "bucket {b} was overwritten");
        }
        for b in 5..10 {
            assert_eq!(scope.get(b), Some((b as f32, b as f32)));
        }
        assert_eq!(scope.get(10), None);
        assert_eq!(scope.get(u64::MAX), None);
    }

    #[test]
    fn non_finite_input_is_drawn_as_silence() {
        let scope = Scope::new(2, 4);
        scope.write(0, f32::NAN, 0.0);
        scope.write(1, f32::INFINITY, 1.0);
        assert_eq!(scope.get(0), Some((0.0, 0.0)));
    }

    #[test]
    fn clear_forgets_everything() {
        let scope = Scope::new(4, 4);
        for p in 0..10 {
            scope.write(p, 1.0, 1.0);
        }
        scope.clear();
        assert_eq!(scope.head(), 0);
        assert!((0..4).all(|b| scope.get(b).is_none()));
        scope.write(0, -1.0, -1.0);
        assert_eq!(scope.get(0), Some((-1.0, -1.0)));
    }

    #[test]
    fn a_reader_on_another_thread_only_sees_whole_buckets_of_the_right_number() {
        // Every frame of bucket b is b, so any consistent read of bucket b is (b, b).
        let scope = Arc::new(Scope::new(3, 16));
        let started = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        let reader = {
            let (scope, started, done) = (Arc::clone(&scope), Arc::clone(&started), Arc::clone(&done));
            std::thread::spawn(move || {
                let mut seen = 0u64;
                started.store(true, Ordering::Relaxed);
                while !done.load(Ordering::Relaxed) {
                    let newest = scope.bucket_of(scope.head());
                    for b in newest.saturating_sub(20)..=newest + 1 {
                        if let Some((lo, hi)) = scope.get(b) {
                            assert_eq!((lo, hi), (b as f32, b as f32), "bucket {b}");
                            seen += 1;
                        }
                    }
                }
                seen
            })
        };
        while !started.load(Ordering::Relaxed) {
            std::hint::spin_loop();
        }
        for p in 0..300_000u64 {
            let v = (p / 3) as f32;
            scope.write(p, v, v);
        }
        done.store(true, Ordering::Relaxed);
        assert!(reader.join().unwrap() > 0);
    }
}
