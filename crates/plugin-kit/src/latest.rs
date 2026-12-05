//! The latest value of something the audio thread reports (telemetry), for the editor.

use std::sync::{Mutex, TryLockError};

/// Holds the latest copy of a value written by one thread and read by others.
///
/// Neither side ever waits on the other, so neither ever parks: the writer skips a write while a
/// reader is copying the value out (the next write goes through), and a reader that finds the
/// writer busy yields and tries again. Readers always see a value as a whole.
pub struct Latest<T: Copy> {
    value: Mutex<T>,
}

impl<T: Copy + Default> Default for Latest<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: Copy> Latest<T> {
    pub fn new(value: T) -> Self {
        Self { value: Mutex::new(value) }
    }

    /// Replaces the value, unless a reader holds it right now. Safe on the audio thread.
    pub fn store(&self, value: T) {
        match self.value.try_lock() {
            Ok(mut slot) => *slot = value,
            Err(TryLockError::Poisoned(poisoned)) => *poisoned.into_inner() = value,
            Err(TryLockError::WouldBlock) => {}
        }
    }

    pub fn load(&self) -> T {
        loop {
            match self.value.try_lock() {
                Ok(slot) => return *slot,
                Err(TryLockError::Poisoned(poisoned)) => return *poisoned.into_inner(),
                Err(TryLockError::WouldBlock) => std::thread::yield_now(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn readers_see_whole_values() {
        let cell = Arc::new(Latest::new([0u64; 16]));
        assert_eq!(cell.load(), [0; 16]);
        let writer = {
            let cell = Arc::clone(&cell);
            std::thread::spawn(move || {
                for n in 1..=100_000u64 {
                    cell.store([n; 16]);
                }
            })
        };
        for _ in 0..20_000 {
            let v = cell.load();
            assert!(v.iter().all(|x| *x == v[0]), "torn read {v:?}");
        }
        writer.join().unwrap();
        cell.store([7; 16]);
        assert_eq!(cell.load(), [7; 16], "an uncontended write always lands");
        assert_eq!(Latest::<u32>::default().load(), 0);
    }
}
