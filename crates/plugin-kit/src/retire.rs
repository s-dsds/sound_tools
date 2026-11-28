//! Keeps the audio thread from ever freeing memory.
//!
//! Large shared objects (samples, compiled programs) are handed to the audio thread as `Arc`s.
//! If the audio thread dropped the last reference it would call the allocator, so the non-audio
//! side keeps one extra reference here until the audio thread has let go of its own.

use std::sync::{Arc, Mutex};

pub struct Retire<T> {
    held: Mutex<Vec<Arc<T>>>,
}

impl<T> Default for Retire<T> {
    fn default() -> Self {
        Self { held: Mutex::new(Vec::new()) }
    }
}

impl<T> Retire<T> {
    /// Registers a value that is about to be sent to the audio thread, and frees every earlier
    /// value the audio thread no longer uses. Call from a non-audio thread, before sending.
    pub fn keep(&self, value: &Arc<T>) {
        if let Ok(mut held) = self.held.lock() {
            held.retain(|v| Arc::strong_count(v) > 1);
            held.push(Arc::clone(value));
        }
    }

    /// Frees whatever is no longer referenced anywhere else.
    pub fn collect(&self) {
        if let Ok(mut held) = self.held.lock() {
            held.retain(|v| Arc::strong_count(v) > 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Weak;

    #[test]
    fn frees_only_once_nobody_else_holds_it() {
        let retire = Retire::default();
        let a = Arc::new(1);
        let weak: Weak<i32> = Arc::downgrade(&a);
        retire.keep(&a);
        let audio_copy = Arc::clone(&a);
        drop(a);
        retire.collect();
        assert!(weak.upgrade().is_some(), "audio thread still holds it");
        drop(audio_copy); // not the last reference: no deallocation here
        assert!(weak.upgrade().is_some());
        retire.keep(&Arc::new(2));
        assert!(weak.upgrade().is_none());
    }
}
