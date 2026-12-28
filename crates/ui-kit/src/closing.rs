//! A window that is gone once it is closed, its thread included.
//!
//! Often baseview (0.4.2, X11) does not wait for its thread when a window is closed. If the program ends while
//! that thread still puts OpenGL away, the two get in each other's way and the program crashes; and what a plugin lends
//! its editor must not be used any more when the host takes the plugin away.

use std::cell::RefCell;
use std::ops::Deref;
use std::sync::mpsc;
use std::time::Duration;

/// How long to wait for the thread. It takes some milliseconds.
const ENDING: Duration = Duration::from_secs(3);

thread_local! {
    /// Goes with the window's thread, after all that belongs to the window.
    static ALIVE: RefCell<Option<Alive>> = const { RefCell::new(None) };
}

/// Lives as long as the window's thread. Nothing is ever sent.
pub(crate) struct Alive(#[allow(dead_code)] mpsc::Sender<()>);

impl Alive {
    /// Called on the window's thread, if it has one of its own.
    pub(crate) fn stay(self) {
        ALIVE.set(Some(self));
    }
}

/// Waits when it is dropped, until the thread is at its end or for the time given.
pub(crate) struct Ending(mpsc::Receiver<()>, Duration);

impl Ending {
    pub(crate) fn new() -> (Alive, Self) {
        Self::within(ENDING)
    }

    fn within(most: Duration) -> (Alive, Self) {
        let (alive, thread) = mpsc::channel();
        (Alive(alive), Self(thread, most))
    }
}

impl Drop for Ending {
    fn drop(&mut self) {
        let _ = self.0.recv_timeout(self.1);
    }
}

/// An open window. Dropping it closes it, and comes back when its thread is at its end.
pub struct Window {
    // In this order: the window is closed first.
    window: baseview::Window,
    ending: Ending,
}

impl Window {
    pub(crate) fn new(window: baseview::Window, ending: Ending) -> Self {
        Self { window, ending }
    }

    /// Shows the window and waits until it is closed.
    pub fn run_until_closed(self) -> Result<(), baseview::Error> {
        let Self { window, ending } = self;
        let result = window.run_until_closed();
        drop(ending);
        result
    }
}

impl Deref for Window {
    type Target = baseview::Window;

    fn deref(&self) -> &baseview::Window {
        &self.window
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    #[test]
    fn closing_waits_until_the_thread_is_at_its_end() {
        let (alive, ending) = Ending::within(Duration::from_secs(60));
        let done = Arc::new(AtomicBool::new(false));
        let theirs = Arc::clone(&done);
        std::thread::spawn(move || {
            alive.stay();
            std::thread::sleep(Duration::from_millis(50));
            theirs.store(true, Ordering::SeqCst);
        });
        drop(ending);
        assert!(done.load(Ordering::SeqCst));
    }

    #[test]
    fn a_thread_that_never_ends_is_not_waited_for_for_ever() {
        let (_alive, ending) = Ending::within(Duration::from_millis(50));
        let begun = Instant::now();
        drop(ending);
        assert!(begun.elapsed() >= Duration::from_millis(50));
    }

    #[test]
    fn a_window_that_was_never_made_is_not_waited_for() {
        let (alive, ending) = Ending::within(Duration::from_secs(60));
        drop(alive);
        let begun = Instant::now();
        drop(ending);
        assert!(begun.elapsed() < Duration::from_secs(30));
    }
}
