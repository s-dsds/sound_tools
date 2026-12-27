//! Waiting for what plugins do in the background.
//!
//! A sampler gets its state, starts to read its files on a thread of its own and says nothing about it: the plugin
//! standard has no word for "ready". Live, the sound arrives when it does. A render would begin without it, so it looks
//! at the threads that came with the plugins and waits until they have ended or gone to sleep.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const LOOK_EVERY: Duration = Duration::from_millis(5);
/// A thread that slept for this many looks in a row waits for something to do.
const ASLEEP: u32 = 8;

/// The threads of this process at one moment. Where the system does not tell there are none, and nothing is waited for.
pub(crate) struct Threads(HashSet<PathBuf>);

impl Threads {
    pub fn now() -> Self {
        let folder = std::fs::read_dir("/proc/self/task");
        Self(folder.into_iter().flatten().flatten().map(|entry| entry.path()).collect())
    }

    /// The threads that came after these.
    pub fn since(&self) -> Threads {
        Threads(Self::now().0.difference(&self.0).cloned().collect())
    }

    /// Waits until they are done, but not for longer than this. False if some are still at it.
    pub fn wait(mut self, longest: Duration) -> bool {
        let start = Instant::now();
        let mut quiet = 0;
        loop {
            self.0.retain(|thread| thread.exists());
            quiet = if self.0.iter().any(is_busy) { 0 } else { quiet + 1 };
            if self.0.is_empty() || quiet >= ASLEEP {
                return true;
            }
            if start.elapsed() > longest {
                return false;
            }
            std::thread::sleep(LOOK_EVERY);
        }
    }
}

/// It runs, or waits for the disk.
fn is_busy(thread: &PathBuf) -> bool {
    let stat = std::fs::read_to_string(thread.join("stat")).unwrap_or_default();
    // The state follows the name, which stands in brackets and may hold anything.
    stat.rsplit_once(") ").is_some_and(|(_, rest)| rest.starts_with(['R', 'D']))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    use std::sync::{mpsc, Arc};

    /// A thread with this name that does this once it is told to, and what is known of it and no other: tests run
    /// beside each other.
    fn started(name: &str, work: impl FnOnce() + Send + 'static) -> (Threads, mpsc::Sender<()>, std::thread::JoinHandle<()>) {
        let (send, receive) = mpsc::channel::<()>();
        let before = Threads::now();
        let work = move || {
            _ = receive.recv();
            work();
        };
        let handle = std::thread::Builder::new().name(name.to_owned()).spawn(work).unwrap();
        loop {
            // It gives itself its name as it starts.
            let mut threads = before.since();
            threads.0.retain(|thread| std::fs::read_to_string(thread.join("comm")).is_ok_and(|own| own.trim() == name));
            if !threads.0.is_empty() {
                return (threads, send, handle);
            }
        }
    }

    #[test]
    fn work_that_ends_is_waited_for() {
        let done = Arc::new(AtomicBool::new(false));
        let work = {
            let done = done.clone();
            move || {
                let start = Instant::now();
                while start.elapsed() < Duration::from_millis(150) {
                    std::hint::spin_loop();
                }
                done.store(true, SeqCst);
            }
        };
        let (threads, go, handle) = started("worker", work);
        go.send(()).unwrap();
        assert!(threads.wait(Duration::from_secs(60)));
        assert!(done.load(SeqCst));
        handle.join().unwrap();
    }

    #[test]
    fn a_thread_that_waits_for_work_is_not_waited_for() {
        let (threads, go, handle) = started("sleeper", || {});
        assert!(threads.wait(Duration::from_secs(600)));
        assert!(!handle.is_finished());
        drop(go);
        handle.join().unwrap();
    }

    #[test]
    fn a_thread_that_never_ends_costs_no_more_than_was_said() {
        let stop = Arc::new(AtomicBool::new(false));
        let work = {
            let stop = stop.clone();
            move || while !stop.load(SeqCst) {}
        };
        let (threads, go, handle) = started("endless", work);
        go.send(()).unwrap();
        assert!(!threads.wait(Duration::from_millis(100)));
        stop.store(true, SeqCst);
        handle.join().unwrap();
    }
}
