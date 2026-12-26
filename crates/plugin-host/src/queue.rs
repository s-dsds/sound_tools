//! A queue of fixed size between threads, without locks.

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Slot<T> {
    /// Whose turn it is: `n` for the writer of entry `n`, `n + 1` for its reader.
    turn: AtomicUsize,
    value: UnsafeCell<MaybeUninit<T>>,
}

/// Any thread may push and pop. A full queue refuses; what then happens is up to the caller.
pub(crate) struct Queue<T> {
    slots: Box<[Slot<T>]>,
    head: AtomicUsize,
    tail: AtomicUsize,
}

// SAFETY: a value is written and read only by the thread whose turn it is.
unsafe impl<T: Copy + Send> Sync for Queue<T> {}
// SAFETY: as above.
unsafe impl<T: Copy + Send> Send for Queue<T> {}

impl<T: Copy> Queue<T> {
    /// `capacity` is a power of two, so that counting may wrap around.
    pub fn new(capacity: usize) -> Self {
        assert!(capacity.is_power_of_two() && capacity > 1);
        let slot = |n| Slot { turn: AtomicUsize::new(n), value: UnsafeCell::new(MaybeUninit::uninit()) };
        Self { slots: (0..capacity).map(slot).collect(), head: AtomicUsize::new(0), tail: AtomicUsize::new(0) }
    }

    fn slot(&self, n: usize) -> &Slot<T> {
        &self.slots[n & (self.slots.len() - 1)]
    }

    pub fn push(&self, value: T) -> Result<(), T> {
        let mut n = self.tail.load(Ordering::Relaxed);
        loop {
            let slot = self.slot(n);
            let turn = slot.turn.load(Ordering::Acquire);
            if turn == n {
                match self.tail.compare_exchange_weak(n, n.wrapping_add(1), Ordering::Relaxed, Ordering::Relaxed) {
                    Ok(_) => {
                        // SAFETY: this thread took entry `n`; readers wait for the turn to change.
                        unsafe { (*slot.value.get()).write(value) };
                        slot.turn.store(n.wrapping_add(1), Ordering::Release);
                        return Ok(());
                    }
                    Err(now) => n = now,
                }
            } else if (turn.wrapping_sub(n) as isize) < 0 {
                return Err(value);
            } else {
                n = self.tail.load(Ordering::Relaxed);
            }
        }
    }

    pub fn pop(&self) -> Option<T> {
        let mut n = self.head.load(Ordering::Relaxed);
        loop {
            let slot = self.slot(n);
            let ready = slot.turn.load(Ordering::Acquire).wrapping_sub(n.wrapping_add(1)) as isize;
            if ready == 0 {
                match self.head.compare_exchange_weak(n, n.wrapping_add(1), Ordering::Relaxed, Ordering::Relaxed) {
                    Ok(_) => {
                        // SAFETY: written before the turn changed, and this thread alone took entry `n`.
                        let value = unsafe { (*slot.value.get()).assume_init_read() };
                        slot.turn.store(n.wrapping_add(self.slots.len()), Ordering::Release);
                        return Some(value);
                    }
                    Err(now) => n = now,
                }
            } else if ready < 0 {
                return None;
            } else {
                n = self.head.load(Ordering::Relaxed);
            }
        }
    }

    /// How many entries there are, about.
    pub fn len(&self) -> usize {
        self.tail.load(Ordering::Relaxed).wrapping_sub(self.head.load(Ordering::Relaxed)).min(self.slots.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn capacity(&self) -> usize {
        self.slots.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_queue_refuses_and_keeps_what_it_has() {
        let queue = Queue::new(4);
        for i in 0..4 {
            assert_eq!(queue.push(i), Ok(()));
        }
        assert_eq!(queue.push(9), Err(9));
        assert_eq!(queue.len(), 4);
        assert_eq!(std::iter::from_fn(|| queue.pop()).collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert!(queue.is_empty());
        assert_eq!(queue.push(5), Ok(()));
        assert_eq!(queue.pop(), Some(5));
    }

    #[test]
    fn several_threads_can_push_and_nothing_gets_lost_or_mixed_up() {
        const EACH: u64 = 20_000;
        let queue = Queue::new(64);
        let mut last = [0u64; 3];
        std::thread::scope(|scope| {
            for thread in 0..3u64 {
                let queue = &queue;
                scope.spawn(move || {
                    for i in 1..=EACH {
                        while queue.push([thread, i, thread * i]).is_err() {
                            std::thread::yield_now();
                        }
                    }
                });
            }
            let mut seen = 0;
            while seen < 3 * EACH {
                let Some([thread, i, check]) = queue.pop() else {
                    std::thread::yield_now();
                    continue;
                };
                assert_eq!(check, thread * i);
                assert_eq!(i, last[thread as usize] + 1, "each thread's entries stay in order");
                last[thread as usize] = i;
                seen += 1;
            }
        });
        assert_eq!(last, [EACH; 3]);
    }
}
