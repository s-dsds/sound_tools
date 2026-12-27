//! A queue of fixed size between threads, without locks.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

struct Slot {
    /// Whose turn it is: `n` for the writer of entry `n`, `n + 1` for its reader.
    turn: AtomicUsize,
    value: AtomicU64,
}

/// Any thread may push and pop. A full queue refuses.
pub(crate) struct Queue {
    slots: Box<[Slot]>,
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl Queue {
    /// `capacity` is a power of two, so that counting may wrap around.
    pub fn new(capacity: usize) -> Self {
        assert!(capacity.is_power_of_two() && capacity > 1);
        let slot = |n| Slot { turn: AtomicUsize::new(n), value: AtomicU64::new(0) };
        Self { slots: (0..capacity).map(slot).collect(), head: AtomicUsize::new(0), tail: AtomicUsize::new(0) }
    }

    fn slot(&self, n: usize) -> &Slot {
        &self.slots[n & (self.slots.len() - 1)]
    }

    /// False if there is no room.
    pub fn push(&self, value: u64) -> bool {
        let mut n = self.tail.load(Ordering::Relaxed);
        loop {
            let slot = self.slot(n);
            let turn = slot.turn.load(Ordering::Acquire);
            if turn == n {
                match self.tail.compare_exchange_weak(n, n.wrapping_add(1), Ordering::Relaxed, Ordering::Relaxed) {
                    Ok(_) => {
                        slot.value.store(value, Ordering::Relaxed);
                        slot.turn.store(n.wrapping_add(1), Ordering::Release);
                        return true;
                    }
                    Err(now) => n = now,
                }
            } else if (turn.wrapping_sub(n) as isize) < 0 {
                return false;
            } else {
                n = self.tail.load(Ordering::Relaxed);
            }
        }
    }

    pub fn pop(&self) -> Option<u64> {
        let mut n = self.head.load(Ordering::Relaxed);
        loop {
            let slot = self.slot(n);
            let ready = slot.turn.load(Ordering::Acquire).wrapping_sub(n.wrapping_add(1)) as isize;
            if ready == 0 {
                match self.head.compare_exchange_weak(n, n.wrapping_add(1), Ordering::Relaxed, Ordering::Relaxed) {
                    Ok(_) => {
                        let value = slot.value.load(Ordering::Relaxed);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_queue_refuses_and_keeps_what_it_has() {
        let queue = Queue::new(4);
        assert!((0..4).all(|i| queue.push(i)));
        assert!(!queue.push(9));
        assert_eq!(std::iter::from_fn(|| queue.pop()).collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert!(queue.push(5));
        assert_eq!((queue.pop(), queue.pop()), (Some(5), None));
    }

    #[test]
    fn two_threads_push_and_nothing_gets_lost() {
        let queue = Queue::new(16);
        std::thread::scope(|scope| {
            for thread in 0..2u64 {
                let queue = &queue;
                scope.spawn(move || {
                    for i in 0..10_000 {
                        while !queue.push(thread << 32 | i) {
                            std::thread::yield_now();
                        }
                    }
                });
            }
            let mut next = [0; 2];
            while next != [10_000; 2] {
                let Some(value) = queue.pop() else {
                    std::thread::yield_now();
                    continue;
                };
                let thread = (value >> 32) as usize;
                assert_eq!(value & 0xffff_ffff, next[thread], "each thread's entries stay in order");
                next[thread] += 1;
            }
        });
    }
}
