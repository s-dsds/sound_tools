//! A queue from one thread to one other that never waits: a ring of fixed size.

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

struct Ring<T> {
    slots: Box<[UnsafeCell<MaybeUninit<T>>]>,
    /// Counts of items taken and put, running on past the length, so full and empty differ.
    taken: AtomicUsize,
    put: AtomicUsize,
    dropped: AtomicU64,
}

// SAFETY: a slot is only touched by the one writer while it lies outside `taken..put`, and only
// by the one reader while it lies inside; the counters hand it over. `T` is `Send`.
unsafe impl<T: Send> Sync for Ring<T> {}

/// The end that puts things in.
pub struct Writer<T> {
    ring: Arc<Ring<T>>,
}

/// The end that takes things out.
pub struct Reader<T> {
    ring: Arc<Ring<T>>,
}

/// A queue with room for `capacity` items, rounded up to a power of two. `Copy`, so nothing has
/// to be freed when an item is taken or overwritten.
pub fn queue<T: Copy + Send>(capacity: usize) -> (Writer<T>, Reader<T>) {
    let length = capacity.clamp(1, 1 << 20).next_power_of_two();
    let ring = Arc::new(Ring {
        slots: (0..length).map(|_| UnsafeCell::new(MaybeUninit::uninit())).collect(),
        taken: AtomicUsize::new(0),
        put: AtomicUsize::new(0),
        dropped: AtomicU64::new(0),
    });
    (Writer { ring: Arc::clone(&ring) }, Reader { ring })
}

impl<T: Copy + Send> Writer<T> {
    /// Puts an item in. When the queue is full the new item is dropped and counted: what is
    /// already in it keeps its order, and the reader is never disturbed.
    pub fn push(&mut self, item: T) -> bool {
        let ring = &*self.ring;
        let put = ring.put.load(Ordering::Relaxed);
        // Acquire: the reader is done with the slot before we write to it again.
        if put.wrapping_sub(ring.taken.load(Ordering::Acquire)) >= ring.slots.len() {
            ring.dropped.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let slot = &ring.slots[put & (ring.slots.len() - 1)];
        // SAFETY: the slot is outside `taken..put`, so the reader does not look at it, and there is
        // no other writer: pushing takes `&mut self`.
        unsafe { (*slot.get()).write(item) };
        ring.put.store(put.wrapping_add(1), Ordering::Release);
        true
    }

    /// Counts items that were lost before they got here.
    pub fn count_lost(&mut self, items: u64) {
        self.ring.dropped.fetch_add(items, Ordering::Relaxed);
    }
}

impl<T: Copy + Send> Reader<T> {
    /// The next item, left where it is.
    pub fn peek(&self) -> Option<T> {
        let ring = &*self.ring;
        let taken = ring.taken.load(Ordering::Relaxed);
        if taken == ring.put.load(Ordering::Acquire) {
            return None;
        }
        let slot = &ring.slots[taken & (ring.slots.len() - 1)];
        // SAFETY: the slot is inside `taken..put`: the writer has filled it and leaves it alone.
        // `T` is `Copy`, so reading it twice is fine.
        Some(unsafe { (*slot.get()).assume_init() })
    }

    pub fn pop(&mut self) -> Option<T> {
        let item = self.peek()?;
        let taken = self.ring.taken.load(Ordering::Relaxed);
        self.ring.taken.store(taken.wrapping_add(1), Ordering::Release);
        Some(item)
    }

    /// How many items were lost because the queue was full.
    pub fn dropped(&self) -> u64 {
        self.ring.dropped.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_come_out_in_the_order_they_went_in() {
        let (mut writer, mut reader) = queue(4);
        assert_eq!(reader.pop(), None);
        for round in 0..100 {
            for i in 0..3 {
                assert!(writer.push(3 * round + i));
            }
            assert_eq!(reader.peek(), Some(3 * round), "peeking takes nothing");
            for i in 0..3 {
                assert_eq!(reader.pop(), Some(3 * round + i));
            }
            assert_eq!(reader.pop(), None);
        }
    }

    #[test]
    fn a_full_queue_keeps_what_it_has_and_counts_what_it_refuses() {
        let (mut writer, mut reader) = queue(3);
        let took: Vec<bool> = (0..6).map(|i| writer.push(i)).collect();
        assert_eq!(took, [true, true, true, true, false, false], "three are rounded up to four");
        writer.count_lost(1);
        assert_eq!(reader.dropped(), 3);
        assert_eq!(std::iter::from_fn(|| reader.pop()).collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert!(writer.push(9), "there is room again");
        assert_eq!(reader.pop(), Some(9));
    }

    #[test]
    fn nothing_is_lost_or_torn_between_two_threads() {
        const COUNT: u64 = 200_000;
        let (mut writer, mut reader) = queue::<[u64; 3]>(64);
        let sender = std::thread::spawn(move || {
            for i in 0..COUNT {
                while !writer.push([i, i * 3, !i]) {
                    std::thread::yield_now();
                }
            }
        });
        let mut next = 0;
        let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while next < COUNT && std::time::Instant::now() < end {
            match reader.pop() {
                Some(item) => {
                    assert_eq!(item, [next, next * 3, !next]);
                    next += 1;
                }
                None => std::thread::yield_now(),
            }
        }
        assert_eq!(next, COUNT);
        sender.join().unwrap();
    }
}
