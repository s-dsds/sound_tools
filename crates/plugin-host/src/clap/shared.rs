//! What the plugin's callbacks, the main thread and the audio thread have in common.

use super::poll::{LogLevel, ParamChange};
use super::watch::Watches;
use crate::queue::Queue;
use std::cell::Cell;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Mutex, MutexGuard};

pub(super) type Waker = Box<dyn Fn() + Send + Sync>;

/// A log message, cut to a fixed length so that the audio thread can send one.
#[derive(Clone, Copy)]
pub(super) struct LogLine {
    pub level: LogLevel,
    len: u8,
    text: [u8; 240],
}

impl LogLine {
    fn new(level: LogLevel, message: &str) -> Self {
        let mut line = Self { level, len: 0, text: [0; 240] };
        let len = (0..=message.len().min(line.text.len())).rev().find(|n| message.is_char_boundary(*n)).unwrap_or(0);
        line.text[..len].copy_from_slice(&message.as_bytes()[..len]);
        line.len = len as u8;
        line
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.text[..self.len.into()]).into_owned()
    }
}

/// Flags are raised where something happens and lowered where it is dealt with, mostly in `poll`.
pub(super) struct Shared {
    pub callback: AtomicBool,
    pub restart: AtomicBool,
    pub process: AtomicBool,
    pub flush: AtomicBool,

    pub params_rescan: AtomicU32,
    pub audio_ports_rescan: AtomicU32,
    pub note_ports_rescan: AtomicU32,
    pub note_names: AtomicBool,
    pub sounds: AtomicBool,
    pub state_dirty: AtomicBool,
    pub latency: AtomicBool,
    /// Parameter id and flags.
    pub cleared: Mutex<Vec<(u32, u32)>>,

    pub tail: AtomicU32,
    pub tail_changed: AtomicBool,

    /// Width in the lower half, height in the upper one; 0 if none is asked for.
    pub editor_size: AtomicU64,
    pub editor_hints: AtomicBool,
    pub editor_show: AtomicBool,
    pub editor_hide: AtomicBool,
    pub editor_closed: AtomicBool,

    pub watches: Mutex<Watches>,

    /// Values on their way to the plugin. When it is full the main thread keeps the rest and tries again.
    pub sets: Queue<(u32, f64)>,
    /// The main thread has such a rest.
    pub sets_waiting: AtomicBool,
    /// What the plugin did to its parameters. See [`report`](Self::report) for when it is full.
    pub moves: Queue<(u32, ParamChange)>,
    pub values_lost: AtomicBool,
    pub gestures_lost: AtomicBool,
    /// Messages that find no room are counted and dropped.
    pub logs: Queue<LogLine>,
    pub logs_lost: AtomicUsize,

    awake: AtomicBool,
    waker: AtomicPtr<Waker>,
    /// Another thread may still be inside a waker that was replaced, so they are all kept to the end.
    wakers: Mutex<Vec<usize>>,
    main_thread: usize,
}

impl Shared {
    /// On the thread that is to be the main thread.
    pub fn new() -> Self {
        let no = || AtomicBool::new(false);
        Self {
            callback: no(),
            restart: no(),
            process: no(),
            flush: no(),
            params_rescan: AtomicU32::new(0),
            audio_ports_rescan: AtomicU32::new(0),
            note_ports_rescan: AtomicU32::new(0),
            note_names: no(),
            sounds: no(),
            state_dirty: no(),
            latency: no(),
            cleared: Mutex::default(),
            tail: AtomicU32::new(0),
            tail_changed: no(),
            editor_size: AtomicU64::new(0),
            editor_hints: no(),
            editor_show: no(),
            editor_hide: no(),
            editor_closed: no(),
            watches: Mutex::default(),
            sets: Queue::new(1024),
            sets_waiting: no(),
            moves: Queue::new(4096),
            values_lost: no(),
            gestures_lost: no(),
            logs: Queue::new(64),
            logs_lost: AtomicUsize::new(0),
            awake: no(),
            waker: AtomicPtr::new(null_mut()),
            wakers: Mutex::default(),
            main_thread: this_thread(),
        }
    }

    pub fn set_waker(&self, waker: Waker) {
        let waker = Box::into_raw(Box::new(waker));
        lock(&self.wakers).push(waker as usize);
        self.waker.store(waker, SeqCst);
        // It may already have something to be woken for.
        if self.awake.load(SeqCst) {
            // SAFETY: as in `wake`.
            unsafe { (*waker)() };
        }
    }

    /// There is work for `poll`. Any thread.
    pub fn wake(&self) {
        if !self.awake.swap(true, SeqCst) {
            // SAFETY: null or a waker from `set_waker`, which lives as long as `self`.
            if let Some(waker) = unsafe { self.waker.load(SeqCst).as_ref() } {
                waker();
            }
        }
    }

    /// `poll` begins: from here on, news need a new call of the waker.
    pub fn sleep(&self) {
        self.awake.store(false, SeqCst);
    }

    pub fn raise(&self, flag: &AtomicBool) {
        flag.store(true, SeqCst);
        self.wake();
    }

    /// Passes on what the plugin did to a parameter. The last quarter of the queue is kept for gestures, so that
    /// their ends arrive; for lost values the main thread asks the plugin again.
    pub fn report(&self, id: u32, change: ParamChange) {
        let value = matches!(change, ParamChange::Value(_));
        if value && self.moves.len() >= self.moves.capacity() / 4 * 3 {
            self.values_lost.store(true, SeqCst);
        } else if self.moves.push((id, change)).is_err() {
            self.gestures_lost.store(true, SeqCst);
        }
        self.wake();
    }

    pub fn log(&self, level: LogLevel, message: &str) {
        if self.logs.push(LogLine::new(level, message)).is_err() {
            self.logs_lost.fetch_add(1, SeqCst);
        }
        self.wake();
    }

    /// While audio work is done on the main thread, as in an export, it counts as the audio thread.
    pub fn on_main_thread(&self) -> bool {
        this_thread() == self.main_thread && !on_audio_thread()
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        for waker in lock(&self.wakers).drain(..) {
            // SAFETY: made by `Box::into_raw` in `set_waker`, and nobody else has `self` any more.
            drop(unsafe { Box::from_raw(waker as *mut Waker) });
        }
    }
}

/// Only for things the audio thread never touches. A panic elsewhere is no reason to give up.
pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

thread_local! {
    /// How many pieces of audio work this thread is in. Its address tells threads apart, which works without
    /// allocating on threads that Rust did not start.
    static AUDIO_WORK: Cell<u32> = const { Cell::new(0) };
}

fn this_thread() -> usize {
    AUDIO_WORK.with(|work| work as *const _ as usize)
}

pub(super) fn on_audio_thread() -> bool {
    AUDIO_WORK.with(Cell::get) > 0
}

/// While this exists, the current thread is the audio thread as far as plugins are concerned.
pub(super) struct AudioWork(());

impl AudioWork {
    pub fn begin() -> Self {
        AUDIO_WORK.with(|work| work.set(work.get() + 1));
        Self(())
    }
}

impl Drop for AudioWork {
    fn drop(&mut self) {
        AUDIO_WORK.with(|work| work.set(work.get() - 1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn values_make_room_for_the_ends_of_gestures() {
        let shared = Shared::new();
        for i in 0..10_000 {
            shared.report(1, ParamChange::Value(i.into()));
        }
        assert!(shared.values_lost.load(SeqCst));
        shared.report(1, ParamChange::End);
        assert!(!shared.gestures_lost.load(SeqCst));
        assert_eq!(std::iter::from_fn(|| shared.moves.pop()).last(), Some((1, ParamChange::End)));
    }

    #[test]
    fn the_waker_is_called_once_for_all_that_happens_before_the_next_poll() {
        let (shared, calls) = (Shared::new(), Arc::new(AtomicUsize::new(0)));
        shared.wake();
        let count = |by| {
            let calls = calls.clone();
            Box::new(move || {
                calls.fetch_add(by, SeqCst);
            })
        };
        shared.set_waker(count(1));
        assert_eq!(calls.load(SeqCst), 1, "what happened before it was set counts");
        shared.wake();
        assert_eq!(calls.load(SeqCst), 1);
        shared.sleep();
        shared.wake();
        shared.wake();
        assert_eq!(calls.load(SeqCst), 2);
        shared.sleep();
        shared.set_waker(count(10));
        shared.wake();
        assert_eq!(calls.load(SeqCst), 12);
    }

    #[test]
    fn whichever_thread_does_audio_work_is_the_audio_thread_for_as_long_as_it_does_and_no_other_is() {
        let shared = Shared::new();
        assert!(shared.on_main_thread() && !on_audio_thread());
        // As when a plugin is processed by another thread in each block.
        for _ in 0..3 {
            std::thread::scope(|scope| {
                let worker = scope.spawn(|| {
                    assert!(!on_audio_thread() && !shared.on_main_thread());
                    let work = AudioWork::begin();
                    let during = (on_audio_thread(), shared.on_main_thread());
                    drop(work);
                    (during, on_audio_thread())
                });
                assert_eq!(worker.join().unwrap(), ((true, false), false));
            });
            assert!(shared.on_main_thread() && !on_audio_thread(), "what a worker does is not this thread's");
        }
        // An export on the main thread: it is the audio thread meanwhile.
        let work = AudioWork::begin();
        assert!(on_audio_thread() && !shared.on_main_thread());
        drop(work);
        assert!(shared.on_main_thread());
    }

    #[test]
    fn long_messages_are_cut_between_characters() {
        let line = LogLine::new(LogLevel::Info, &"é".repeat(200));
        assert_eq!(line.text(), "é".repeat(120));
        let line = LogLine::new(LogLevel::Info, &format!("a{}", "é".repeat(200)));
        assert_eq!(line.text(), format!("a{}", "é".repeat(119)));
    }
}
