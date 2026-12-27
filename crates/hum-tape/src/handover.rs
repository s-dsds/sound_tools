//! Lists of clips on their way from the main thread to the audio thread and back.

use crate::clip::Prepared;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering};

pub(crate) struct ClipList {
    pub clips: Vec<Prepared>,
    /// The next one on the way back.
    next: *mut ClipList,
}

// SAFETY: `next` is only followed by who owns the whole chain.
unsafe impl Send for ClipList {}

impl ClipList {
    pub fn new(clips: Vec<Prepared>) -> Box<Self> {
        Box::new(Self { clips, next: null_mut() })
    }
}

/// What the two sides share. There is nothing in here that can be full: of the lists on the way in only the newest
/// counts, and those on the way back form a chain.
#[derive(Default)]
pub(crate) struct Handover {
    incoming: AtomicPtr<ClipList>,
    back: AtomicPtr<ClipList>,
    pub missed: AtomicU64,
    pub refused: AtomicU64,
}

impl Handover {
    /// Main thread. Drops the list before if nobody took it.
    pub fn send(&self, list: Box<ClipList>) {
        let before = self.incoming.swap(Box::into_raw(list), Ordering::AcqRel);
        if !before.is_null() {
            // SAFETY: came out of a box, and the swap made this the only pointer to it.
            drop(unsafe { Box::from_raw(before) });
        }
    }

    /// Audio thread.
    pub fn take(&self) -> Option<Box<ClipList>> {
        let list = self.incoming.swap(null_mut(), Ordering::AcqRel);
        // SAFETY: as in `send`.
        (!list.is_null()).then(|| unsafe { Box::from_raw(list) })
    }

    /// Audio thread. Tries again only when the main thread has emptied the chain at that very moment.
    pub fn give_back(&self, mut list: Box<ClipList>) {
        list.next = self.back.load(Ordering::Relaxed);
        let list = Box::into_raw(list);
        // SAFETY: `list` came out of a box, and is known to nobody else until the exchange has worked.
        while let Err(now) = self.back.compare_exchange(unsafe { (*list).next }, list, Ordering::Release, Ordering::Relaxed) {
            // SAFETY: as above.
            unsafe { (*list).next = now };
        }
    }

    /// Main thread: drops all that came back. Returns how many.
    pub fn collect(&self) -> usize {
        let mut next = self.back.swap(null_mut(), Ordering::Acquire);
        let mut count = 0;
        while !next.is_null() {
            // SAFETY: the swap took the whole chain, whose parts all came out of boxes.
            let list = unsafe { Box::from_raw(next) };
            next = list.next;
            count += 1;
        }
        count
    }
}

impl Drop for Handover {
    fn drop(&mut self) {
        drop(self.take());
        self.collect();
    }
}
