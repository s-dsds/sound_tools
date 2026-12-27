//! More threads for the nodes of a level. The audio thread gives a level out and works along; whoever is free takes
//! the next node that nobody took yet. So a worker that does not come costs nothing: the audio thread ends up doing
//! all nodes itself. Only a node that a worker has begun must be waited for, since a device cannot change hands in
//! the middle of its block.
//!
//! Nothing here locks. A worker with nothing to do spins for a moment, because the next level is often near, and
//! then parks. It is woken by `unpark`, which on the systems this runs on is a swap and, only if the thread really
//! sleeps, one call that wakes it; neither waits for anybody. The audio thread never parks: while it waits for the
//! last nodes of a level it spins, and now and then offers its core to a worker that may have lost its own.

use crate::denormal::NoDenormals;
use crate::run::{run_node, Bench, Scene};
use crate::Settings;
use std::any::Any;
use std::cell::UnsafeCell;
use std::hint::spin_loop;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::ptr::null_mut;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// More threads than this are of no use to any song.
const MOST: usize = 64;
/// How long a worker looks out for the next level before it parks: longer than the gaps between the levels of a
/// block, shorter than those between the blocks of a sound card.
const SPIN: Duration = Duration::from_micros(100);

/// The workers of a graph. They start with it and end when this is dropped.
pub(crate) struct Crew {
    desk: Arc<Desk>,
    workers: Vec<JoinHandle<()>>,
}

/// What the audio thread and the workers share.
struct Desk {
    /// Counts the levels that were given out. A worker that sees it move looks for work.
    calls: AtomicUsize,
    /// A level is given out, and `job` says which.
    open: AtomicBool,
    /// Workers that may be reading the job or running one of its nodes. A worker counts itself in before it looks
    /// at `open`, and the audio thread looks here after it has shut `open`: so one of the two sees the other.
    inside: AtomicUsize,
    /// The first node of the level that nobody took yet, as a place in the job's list.
    next: AtomicUsize,
    job: UnsafeCell<Job>,
    /// Workers that are parked or about to be, by their numbers.
    asleep: Box<[AtomicBool]>,
    quit: AtomicBool,
    /// What a device panicked with on a worker, for the audio thread to go down with as it would have alone.
    fell: AtomicPtr<Box<dyn Any + Send>>,
}

/// A level to run: the scene, and the places of the level's nodes in it.
#[derive(Clone, Copy)]
struct Job {
    scene: *const Scene<'static>,
    nodes: *const usize,
    count: usize,
}

// SAFETY: `job` is written by the audio thread while `open` is false and `inside` was seen at zero after that, and
// read by workers that counted themselves `inside` and then saw `open`: never both at a time. What its pointers
// lead to outlives the level (see `Crew::share`). The rest is atomic.
unsafe impl Sync for Desk {}
// SAFETY: as above; the pointers are not used by the thread that happens to drop the desk.
unsafe impl Send for Desk {}

impl Crew {
    /// The workers that the settings ask for besides the audio thread, each with its own bench. None if that is
    /// none, or if the system gives no thread.
    pub fn new(settings: &Settings) -> Option<Self> {
        let wanted = settings.threads.clamp(1, MOST) - 1;
        let desk = Arc::new(Desk {
            calls: AtomicUsize::new(0),
            open: AtomicBool::new(false),
            inside: AtomicUsize::new(0),
            next: AtomicUsize::new(0),
            job: UnsafeCell::new(Job { scene: std::ptr::null(), nodes: std::ptr::null(), count: 0 }),
            asleep: (0..wanted).map(|_| AtomicBool::new(false)).collect(),
            quit: AtomicBool::new(false),
            fell: AtomicPtr::new(null_mut()),
        });
        let mut workers = Vec::with_capacity(wanted);
        for number in 0..wanted {
            let (desk, bench) = (desk.clone(), Bench::new(settings));
            let thread = std::thread::Builder::new().name(format!("graph worker {}", number + 1));
            match thread.spawn(move || work(&desk, number, bench)) {
                Ok(worker) => workers.push(worker),
                Err(_) => break,
            }
        }
        (!workers.is_empty()).then_some(Self { desk, workers })
    }

    /// Runs the nodes of a level together with the workers, and returns when all of them have run. `helpers` is
    /// how many workers there is work for.
    ///
    /// # Safety
    /// As for [`run_node`], for all of `nodes` at once: none of them listens to another one, and everything they
    /// listen to has run in this piece.
    pub unsafe fn share(&mut self, scene: &Scene, nodes: &[usize], helpers: usize, bench: &mut Bench, clock: &mut Instant) {
        let desk = &*self.desk;
        let job = Job { scene: std::ptr::from_ref(scene).cast(), nodes: nodes.as_ptr(), count: nodes.len() };
        // SAFETY: no level is open, and since the last one was shut, `Close` saw nobody inside. A worker that comes
        // in now reads the job only after it sees `open`, which is set after this.
        unsafe { *desk.job.get() = job };
        desk.next.store(0, SeqCst);
        desk.open.store(true, SeqCst);
        // From here on the scene and the list must stay until nobody is inside: `Close` waits for that, also when
        // a device panics on this thread.
        let close = Close(desk);
        desk.calls.fetch_add(1, SeqCst);
        self.wake(helpers);
        while let Some(&node) = nodes.get(desk.next.fetch_add(1, SeqCst)) {
            // SAFETY: the counter gives every place in the list to one thread only, so this thread is alone with
            // the node; the rest is the caller's promise.
            unsafe { run_node(scene, node, bench, clock) };
        }
        drop(close);
        let fell = desk.fell.swap(null_mut(), SeqCst);
        if !fell.is_null() {
            // SAFETY: made by `Box::into_raw` in `work`, and the swap gives it to one taker.
            resume_unwind(*unsafe { Box::from_raw(fell) });
        }
    }

    /// Wakes parked workers until `helpers` are up, as far as there are any.
    fn wake(&self, helpers: usize) {
        let asleep = self.desk.asleep.iter().take(self.workers.len());
        let up = self.workers.len() - asleep.clone().filter(|asleep| asleep.load(SeqCst)).count();
        let mut more = helpers.saturating_sub(up);
        for (worker, asleep) in self.workers.iter().zip(asleep) {
            if more == 0 {
                break;
            }
            // Taken back here, so that the next level does not count on a worker that is still waking up.
            if asleep.swap(false, SeqCst) {
                worker.thread().unpark();
                more -= 1;
            }
        }
    }
}

impl Drop for Crew {
    fn drop(&mut self) {
        self.desk.quit.store(true, SeqCst);
        self.desk.calls.fetch_add(1, SeqCst);
        for worker in self.workers.drain(..) {
            worker.thread().unpark();
            // A worker does not panic: what its devices throw is caught and handed on.
            let _ = worker.join();
        }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let fell = *self.fell.get_mut();
        if !fell.is_null() {
            // SAFETY: made by `Box::into_raw` in `work`, and nobody else has the desk any more.
            drop(unsafe { Box::from_raw(fell) });
        }
    }
}

/// Shuts the level and waits until no worker is in it.
struct Close<'a>(&'a Desk);

impl Drop for Close<'_> {
    fn drop(&mut self) {
        self.0.open.store(false, SeqCst);
        let mut turns = 0u32;
        // Whoever is still inside has begun a node, or finds none left and goes. Parking here would put the audio
        // thread at the mercy of a wake-up; spinning goes on the moment the worker is done.
        while self.0.inside.load(SeqCst) != 0 {
            turns = turns.wrapping_add(1);
            if turns % 2048 == 0 {
                // The worker may have lost its core: it can have this one.
                std::thread::yield_now();
            } else {
                spin_loop();
            }
        }
    }
}

impl Desk {
    /// Returns when a level was given out since `seen`, or when it is time to go; with the new count.
    fn wait(&self, me: usize, seen: usize) -> usize {
        let news = || Some(self.calls.load(SeqCst)).filter(|calls| *calls != seen || self.quit.load(SeqCst));
        let started = Instant::now();
        while started.elapsed() < SPIN {
            for _ in 0..32 {
                if let Some(calls) = news() {
                    return calls;
                }
                spin_loop();
            }
        }
        // Said before the last look: whoever gives out a level after that look finds this and wakes the thread,
        // and a wake-up that comes before the thread parks is kept for it.
        self.asleep[me].store(true, SeqCst);
        let calls = loop {
            if let Some(calls) = news() {
                break calls;
            }
            std::thread::park();
        };
        self.asleep[me].store(false, SeqCst);
        calls
    }
}

/// What a worker does all its life.
fn work(desk: &Desk, me: usize, mut bench: Bench) {
    // The same arithmetic as on the audio thread, or the sound would depend on who made it.
    let _guard = NoDenormals::begin();
    let mut seen = 0;
    loop {
        seen = desk.wait(me, seen);
        if desk.quit.load(SeqCst) {
            return;
        }
        desk.inside.fetch_add(1, SeqCst);
        if desk.open.load(SeqCst) {
            let nodes = AssertUnwindSafe(|| {
                // SAFETY: this thread is counted `inside` and then saw `open`: the job was written before that, and
                // is not written again before this thread has counted itself out.
                let job = unsafe { *desk.job.get() };
                let mut clock = Instant::now();
                loop {
                    let at = desk.next.fetch_add(1, SeqCst);
                    if at >= job.count {
                        break;
                    }
                    // SAFETY: the scene and the list live until nobody is `inside` (see `Crew::share`), and `at`
                    // is within the list. The counter gives each place to one thread, so this one is alone with
                    // the node; that its sources have run and are left alone is what `share` was promised.
                    unsafe { run_node(&*job.scene, *job.nodes.add(at), &mut bench, &mut clock) };
                }
            });
            if let Err(panic) = catch_unwind(nodes) {
                let before = desk.fell.swap(Box::into_raw(Box::new(panic)), SeqCst);
                if !before.is_null() {
                    // SAFETY: made by `Box::into_raw` right here on another worker; the swap gives it to one taker.
                    drop(unsafe { Box::from_raw(before) });
                }
            }
        }
        desk.inside.fetch_sub(1, SeqCst);
    }
}
