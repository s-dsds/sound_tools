//! A queue from one thread to one other that never waits: a ring of fixed size.

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

struct Ring<T> {
    slots: Box<[UnsafeCell<MaybeUninit<T>>]>,
    /// Counts of items taken and put. They run on past the length, so that full and empty differ.
    taken: AtomicUsize,
    put: AtomicUsize,
}

// SAFETY: a slot is touched only by the one writer while it lies outside `taken..put`, and only by the one reader while
// it lies inside; the counters hand it over.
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
        let (mut n, put) = (*self.taken.get_mut(), *self.put.get_mut());
        while n != put {
            // SAFETY: inside `taken..put`, so it is filled, and nobody else has the ring any more.
            unsafe { (*self.slot(n)).assume_init_drop() };
            n = n.wrapping_add(1);
        }
    }
}

pub(crate) struct Writer<T>(Arc<Ring<T>>);

pub(crate) struct Reader<T>(Arc<Ring<T>>);

/// Room for at least `capacity` items; the length is a power of two.
pub(crate) fn ring<T: Send>(capacity: usize) -> (Writer<T>, Reader<T>) {
    let length = capacity.max(1).next_power_of_two();
    let slots = (0..length).map(|_| UnsafeCell::new(MaybeUninit::uninit())).collect();
    let ring = Arc::new(Ring { slots, taken: AtomicUsize::new(0), put: AtomicUsize::new(0) });
    (Writer(ring.clone()), Reader(ring))
}

impl<T: Send> Writer<T> {
    /// How many items fit now. The reader can only make it more.
    pub fn free(&self) -> usize {
        let used = self.0.put.load(Ordering::Relaxed).wrapping_sub(self.0.taken.load(Ordering::Acquire));
        self.0.slots.len() - used
    }

    /// A full ring refuses, and gives the item back.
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
}

impl<T: Send> Reader<T> {
    pub fn pop(&mut self) -> Option<T> {
        let taken = self.0.taken.load(Ordering::Relaxed);
        if self.0.put.load(Ordering::Acquire) == taken {
            return None;
        }
        // SAFETY: inside `taken..put`, so it is filled; the writer leaves it alone until `taken` has moved on.
        let item = unsafe { (*self.0.slot(taken)).assume_init_read() };
        self.0.taken.store(taken.wrapping_add(1), Ordering::Release);
        Some(item)
    }

    /// The next item, left where it is.
    pub fn peek(&self) -> Option<&T> {
        let taken = self.0.taken.load(Ordering::Relaxed);
        if self.0.put.load(Ordering::Acquire) == taken {
            return None;
        }
        // SAFETY: as in `pop`; only this reader moves `taken`, and it takes `&mut self` for that.
        Some(unsafe { (*self.0.slot(taken)).assume_init_ref() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_come_out_in_order_and_a_full_ring_gives_them_back() {
        let (mut writer, mut reader) = ring(3);
        for round in 0..5 {
            for n in 0..4 {
                assert_eq!(writer.push(Box::new(10 * round + n)), Ok(()));
            }
            assert_eq!(writer.push(Box::new(99)), Err(Box::new(99)));
            assert_eq!(reader.peek(), Some(&Box::new(10 * round)));
            assert_eq!(std::iter::from_fn(|| reader.pop()).map(|n| *n).collect::<Vec<_>>(), [0, 1, 2, 3].map(|n| 10 * round + n));
            assert_eq!(writer.free(), 4);
        }
    }

    #[test]
    fn everything_sent_from_one_thread_arrives_on_the_other() {
        let (mut writer, mut reader) = ring(8);
        let sender = std::thread::spawn(move || {
            for n in 0..10_000u32 {
                let mut item = Box::new(n);
                while let Err(back) = writer.push(item) {
                    item = back;
                    std::thread::yield_now();
                }
            }
        });
        let mut expected = 0;
        while expected < 10_000 {
            match reader.pop() {
                Some(item) => {
                    assert_eq!(*item, expected);
                    expected += 1;
                }
                None => std::thread::yield_now(),
            }
        }
        sender.join().unwrap();
    }

    #[test]
    fn what_nobody_took_is_freed_with_the_ring() {
        let item = Arc::new(());
        let (mut writer, mut reader) = ring(4);
        (0..3).for_each(|_| writer.push(item.clone()).unwrap());
        drop(reader.pop());
        drop((writer, reader));
        assert_eq!(Arc::strong_count(&item), 1);
    }
}
