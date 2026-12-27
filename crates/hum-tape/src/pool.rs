//! Fixed blocks of memory that hold pieces of files. One thread fills them, any thread reads them, nobody waits.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Frames in a block.
pub(crate) const BLOCK: usize = 8192;
/// Samples in a block: two channels, one behind the other.
const SAMPLES: usize = 2 * BLOCK;
pub(crate) const BLOCK_BYTES: usize = SAMPLES * size_of::<f32>();

/// In `Slot::state`: the block is being filled. The other bits count its readers.
const FILLING: u32 = 1 << 31;

struct Slot {
    state: AtomicU32,
    /// What the block holds, 0 for nothing. Changes only while it is being filled.
    key: AtomicU64,
    /// When it was last wanted.
    used: AtomicU64,
}

pub(crate) struct Pool {
    slots: Box<[Slot]>,
    samples: *mut [f32],
}

// SAFETY: the samples of a block are written only by who has set `FILLING`, which works only while nobody reads, and
// read only by who is counted as a reader while `FILLING` is not set.
unsafe impl Send for Pool {}
// SAFETY: as above.
unsafe impl Sync for Pool {}

impl Pool {
    pub fn new(blocks: usize) -> Self {
        let slot = || Slot { state: AtomicU32::new(0), key: AtomicU64::new(0), used: AtomicU64::new(0) };
        // Zeros straight from the system: a block costs no memory until it is filled for the first time.
        let samples = Box::into_raw(vec![0.0f32; blocks * SAMPLES].into_boxed_slice());
        Self { slots: (0..blocks).map(|_| slot()).collect(), samples }
    }

    /// Whether the block holds this, for now.
    pub fn holds(&self, slot: usize, key: u64) -> bool {
        self.slots.get(slot).is_some_and(|slot| slot.key.load(Ordering::Acquire) == key)
    }

    /// Notes that the block is still of use at the time `now`.
    pub fn touch(&self, slot: usize, now: u64) {
        self.slots[slot].used.fetch_max(now, Ordering::Relaxed);
    }

    /// Hands the two channels to `take` if the block holds `key`. Any thread; does not wait.
    pub fn read(&self, slot: usize, key: u64, take: impl FnOnce([&[f32]; 2])) -> bool {
        let Some(state) = self.slots.get(slot).map(|slot| &slot.state) else { return false };
        let before = state.fetch_add(1, Ordering::Acquire);
        let holds = before & FILLING == 0 && self.holds(slot, key);
        if holds {
            // SAFETY: in bounds. While this thread is counted as a reader, nobody can begin to fill the block.
            let samples = unsafe { std::slice::from_raw_parts(self.samples.cast::<f32>().add(slot * SAMPLES), SAMPLES) };
            let (left, right) = samples.split_at(BLOCK);
            take([left, right]);
        }
        state.fetch_sub(1, Ordering::Release);
        holds
    }

    /// The block that has been of no use for the longest time, to be filled; none that was wanted at `since` or later.
    pub fn claim(&self, since: u64) -> Option<Filling<'_>> {
        // Someone may be reading the oldest one right now. Then another try finds it, or the next oldest.
        for _ in 0..8 {
            let used = self.slots.iter().map(|slot| slot.used.load(Ordering::Relaxed)).enumerate();
            let (slot, _) = used.min_by_key(|(_, used)| *used).filter(|(_, used)| *used < since)?;
            let state = &self.slots[slot].state;
            if state.compare_exchange(0, FILLING, Ordering::Acquire, Ordering::Relaxed).is_ok() {
                self.slots[slot].key.store(0, Ordering::Relaxed);
                return Some(Filling { pool: self, slot });
            }
            std::thread::yield_now();
        }
        None
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        // SAFETY: came out of a box and is freed only here.
        drop(unsafe { Box::from_raw(self.samples) });
    }
}

/// A block that belongs to one thread until it is dropped.
pub(crate) struct Filling<'a> {
    pool: &'a Pool,
    slot: usize,
}

impl Filling<'_> {
    pub fn channels(&mut self) -> [&mut [f32]; 2] {
        // SAFETY: in bounds, and `FILLING` keeps everyone else out for as long as `self` lives.
        let samples =
            unsafe { std::slice::from_raw_parts_mut(self.pool.samples.cast::<f32>().add(self.slot * SAMPLES), SAMPLES) };
        let (left, right) = samples.split_at_mut(BLOCK);
        [left, right]
    }

    /// The block now holds `key`. Returns its number.
    pub fn finish(self, key: u64, now: u64) -> usize {
        self.pool.slots[self.slot].used.store(now, Ordering::Relaxed);
        self.pool.slots[self.slot].key.store(key, Ordering::Release);
        self.slot
    }
}

impl Drop for Filling<'_> {
    fn drop(&mut self) {
        // Readers that came by in the meantime are still counted.
        self.pool.slots[self.slot].state.fetch_and(!FILLING, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn fill(pool: &Pool, key: u64, now: u64) -> Option<usize> {
        let mut block = pool.claim(now)?;
        for channel in block.channels() {
            channel.fill(key as f32);
        }
        Some(block.finish(key, now))
    }

    #[test]
    fn the_block_unused_for_longest_goes_first_and_wanted_ones_stay() {
        let pool = Pool::new(2);
        let (a, b) = (fill(&pool, 1, 10).unwrap(), fill(&pool, 2, 11).unwrap());
        assert_ne!(a, b);
        pool.touch(a, 20);
        assert_eq!(fill(&pool, 3, 21), Some(b));
        assert!(pool.holds(a, 1) && pool.holds(b, 3) && !pool.holds(b, 2));
        assert!(pool.claim(20).is_none(), "both were wanted at 20 or later");
    }

    #[test]
    fn a_block_that_is_being_read_is_not_filled() {
        let pool = Pool::new(1);
        let slot = fill(&pool, 7, 1).unwrap();
        assert!(pool.read(slot, 7, |_| assert!(pool.claim(100).is_none())));
        assert!(pool.claim(100).is_some());
        assert!(!pool.read(slot, 7, |_| panic!("the block was given up")));
    }

    #[test]
    fn readers_never_see_a_block_change_under_them() {
        let pool = Pool::new(3);
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| {
                    let mut seen = 0;
                    while !done.load(Ordering::Relaxed) || seen == 0 {
                        for slot in 0..3 {
                            let key = pool.slots[slot].key.load(Ordering::Relaxed);
                            let whole = |channel: &[f32]| channel.iter().all(|x| *x == key as f32);
                            let read = |channels: [&[f32]; 2]| assert!(channels.into_iter().all(whole));
                            seen += usize::from(key != 0 && pool.read(slot, key, read));
                        }
                    }
                });
            }
            let mut filled = 0;
            for key in 1..3000 {
                filled += usize::from(fill(&pool, key, key).is_some());
            }
            // Readers may get in the way now and then, but not always.
            while filled < 100 {
                filled += usize::from(fill(&pool, 5000, 5000 + filled as u64).is_some());
            }
            done.store(true, Ordering::Relaxed);
        });
    }
}
