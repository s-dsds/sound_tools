//! A queue from one thread to one other that never waits: a ring of fixed size.

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

struct Ring<T> {
    slots: Box<[UnsafeCell<MaybeUninit<T>>]>,
    /// Counts of items taken and put, running on past the length, so that full and empty differ.
    taken: AtomicUsize,
    put: AtomicUsize,
    lost: AtomicU64,
    /// Nobody reads any more.
    closed: AtomicBool,
}

// SAFETY: a slot is only touched by the one writer while it lies outside `taken..put`, and only by the one reader
// while it lies inside; the counters hand it over. `T` is `Send`.
unsafe impl<T: Send> Sync for Ring<T> {}
// SAFETY: as above.
unsafe impl<T: Send> Send for Ring<T> {}

impl<T> Ring<T> {
    fn slot(&self, n: usize) -> *mut MaybeUninit<T> {
        self.slots[n & (self.slots.len() - 1)].get()
    }
}

impl<T> Drop for Ring<T> {
    fn drop(&mut self) {
        let put = *self.put.get_mut();
        let mut n = *self.taken.get_mut();
        while n != put {
            // SAFETY: inside `taken..put`, so it is filled; nobody else has the ring any more.
            unsafe { (*self.slot(n)).assume_init_drop() };
            n = n.wrapping_add(1);
        }
    }
}

pub(crate) struct Writer<T>(Arc<Ring<T>>);

pub(crate) struct Reader<T>(Arc<Ring<T>>);

/// Room for at least `capacity` items; the length is a power of two.
pub(crate) fn ring<T: Send>(capacity: usize) -> (Writer<T>, Reader<T>) {
    let length = capacity.clamp(1, 1 << 28).next_power_of_two();
    let ring = Arc::new(Ring {
        slots: (0..length).map(|_| UnsafeCell::new(MaybeUninit::uninit())).collect(),
        taken: AtomicUsize::new(0),
        put: AtomicUsize::new(0),
        lost: AtomicU64::new(0),
        closed: AtomicBool::new(false),
    });
    (Writer(ring.clone()), Reader(ring))
}

impl<T: Send> Writer<T> {
    /// How many items fit now. The reader can only make it more.
    pub fn free(&self) -> usize {
        let used = self.0.put.load(Ordering::Relaxed).wrapping_sub(self.0.taken.load(Ordering::Acquire));
        self.0.slots.len() - used
    }

    /// A full ring refuses and gives the item back.
    pub fn push(&mut self, item: T) -> Result<(), T> {
        if self.free() == 0 {
            return Err(item);
        }
        let put = self.0.put.load(Ordering::Relaxed);
        // SAFETY: the slot is outside `taken..put`, so the reader leaves it alone, and pushing takes `&mut self`.
        unsafe { (*self.0.slot(put)).write(item) };
        self.0.put.store(put.wrapping_add(1), Ordering::Release);
        Ok(())
    }

    /// Puts in as many as there is room for and counts the rest as lost.
    pub fn push_all(&mut self, items: impl ExactSizeIterator<Item = T>) {
        let fits = self.free().min(items.len());
        let lost = items.len() - fits;
        let put = self.0.put.load(Ordering::Relaxed);
        let mut n = put;
        for item in items.take(fits) {
            // SAFETY: as in `push`: at most `free` slots from `put` on.
            unsafe { (*self.0.slot(n)).write(item) };
            n = n.wrapping_add(1);
        }
        self.0.put.store(n, Ordering::Release);
        if lost > 0 {
            self.0.lost.fetch_add(lost as u64, Ordering::Relaxed);
        }
    }

    pub fn is_closed(&self) -> bool {
        self.0.closed.load(Ordering::Acquire)
    }

    pub fn len(&self) -> usize {
        self.0.slots.len() - self.free()
    }
}

impl<T: Send> Reader<T> {
    pub fn len(&self) -> usize {
        self.0.put.load(Ordering::Acquire).wrapping_sub(self.0.taken.load(Ordering::Relaxed))
    }

    pub fn peek(&self) -> Option<&T> {
        if self.len() == 0 {
            return None;
        }
        // SAFETY: inside `taken..put`: filled, and left alone by the writer until `pop`, which takes `&mut self`.
        Some(unsafe { (*self.0.slot(self.0.taken.load(Ordering::Relaxed))).assume_init_ref() })
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.len() == 0 {
            return None;
        }
        let taken = self.0.taken.load(Ordering::Relaxed);
        // SAFETY: inside `taken..put`; the counter moves on, so that the value is read out only once.
        let item = unsafe { (*self.0.slot(taken)).assume_init_read() };
        self.0.taken.store(taken.wrapping_add(1), Ordering::Release);
        Some(item)
    }

    /// Fills `into` as far as there are items, and returns how many that were.
    pub fn read(&mut self, into: &mut [T]) -> usize
    where
        T: Copy,
    {
        let count = self.len().min(into.len());
        let taken = self.0.taken.load(Ordering::Relaxed);
        for (i, item) in into[..count].iter_mut().enumerate() {
            // SAFETY: inside `taken..put`, and copied, so nothing is dropped twice.
            *item = unsafe { (*self.0.slot(taken.wrapping_add(i))).assume_init_read() };
        }
        self.0.taken.store(taken.wrapping_add(count), Ordering::Release);
        count
    }

    /// Items that found no room since the ring was made.
    pub fn lost(&self) -> u64 {
        self.0.lost.load(Ordering::Relaxed)
    }
}

impl<T> Drop for Reader<T> {
    fn drop(&mut self) {
        self.0.closed.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_ring_gives_the_item_back_and_keeps_the_order_of_what_it_has() {
        let (mut writer, mut reader) = ring(3);
        assert_eq!((0..6).map(|i| writer.push(i)).collect::<Vec<_>>(), [Ok(()), Ok(()), Ok(()), Ok(()), Err(4), Err(5)]);
        assert_eq!(reader.peek(), Some(&0));
        assert_eq!((reader.pop(), writer.free()), (Some(0), 1));
        writer.push(9).unwrap();
        assert_eq!(std::iter::from_fn(|| reader.pop()).collect::<Vec<_>>(), [1, 2, 3, 9]);
        assert_eq!(reader.peek(), None);
    }

    #[test]
    fn many_at_once_go_in_as_far_as_they_fit_and_the_rest_is_counted() {
        let (mut writer, mut reader) = ring(8);
        let mut into = [0; 5];
        for round in 0..10 {
            writer.push_all((0..6).map(|i| 10 * round + i));
            assert_eq!(reader.read(&mut into), 5);
            assert_eq!(into, [0, 1, 2, 3, 4].map(|i| 10 * round + i));
            assert_eq!(reader.pop(), Some(10 * round + 5));
        }
        writer.push_all(0..11);
        assert_eq!((reader.lost(), reader.len()), (3, 8));
        assert_eq!(reader.read(&mut [0; 20]), 8);
    }

    #[test]
    fn what_nobody_took_out_is_dropped_once_with_the_ring() {
        let item = Arc::new(());
        let (mut writer, mut reader) = ring(4);
        (0..3).for_each(|_| writer.push(item.clone()).unwrap());
        drop(reader.pop());
        assert_eq!(Arc::strong_count(&item), 3);
        assert!(!writer.is_closed());
        drop(reader);
        assert!(writer.is_closed());
        drop(writer);
        assert_eq!(Arc::strong_count(&item), 1);
    }

    #[test]
    fn nothing_is_lost_or_torn_between_two_threads() {
        const COUNT: u64 = 30_000;
        let (mut writer, mut reader) = ring::<[u64; 3]>(64);
        std::thread::scope(|scope| {
            scope.spawn(move || {
                for i in 0..COUNT {
                    while writer.push([i, i * 3, !i]).is_err() {
                        std::thread::yield_now();
                    }
                }
            });
            let mut next = 0;
            while next < COUNT {
                match reader.pop() {
                    Some(item) => {
                        assert_eq!(item, [next, next * 3, !next]);
                        next += 1;
                    }
                    None => std::thread::yield_now(),
                }
            }
        });
    }
}
