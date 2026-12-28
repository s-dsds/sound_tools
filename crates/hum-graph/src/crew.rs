//! More threads for the nodes of a level. The audio thread gives a level out and works along; whoever is free takes
//! the next node that nobody took yet. So a worker that does not come, or comes late, costs nothing: the audio thread
//! ends up doing all nodes itself and waits for nobody. Only a node that a worker has taken must be waited for,
//! since a device cannot change hands in the middle of its block.
//!
//! Nothing here locks. A worker with nothing to do spins for a moment, because the next level is often near, and
//! then parks. It is woken by `unpark`, which on the systems this runs on is a swap and, only if the thread really
//! sleeps, one call that wakes it; neither waits for anybody. The audio thread never parks: while a worker is in
//! the last nodes of a level it spins, and now and then offers its core to a worker that may have lost its own.

use crate::denormal::NoDenormals;
use crate::run::{run_node, Bench, Scene};
use crate::Settings;
use std::any::Any;
use std::cell::UnsafeCell;
use std::hint::spin_loop;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::ptr::null_mut;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// More threads than this are of no use to any song.
const MOST: usize = 64;
/// How long a worker looks out for the next level before it parks: longer than the gaps between the levels of a
/// block, shorter than those between the blocks of a sound card.
const SPIN: Duration = Duration::from_micros(100);
/// The low bits of a ticket: how many nodes of the level nobody took yet. A level with more is given out in parts.
const LEFT: u64 = (1 << 24) - 1;

/// The workers of a graph. They start with it and end when this is dropped.
pub(crate) struct Crew {
    desk: Arc<Desk>,
    workers: Vec<JoinHandle<()>>,
    /// Counts what was given out.
    number: u64,
}

/// What the audio thread and the workers share.
struct Desk {
    /// The number of what is given out, and in the low bits how many of its nodes are still to be taken. Whoever
    /// takes one of them off in one step has the node that is this far from the end of the list, and with it the
    /// right to read `job`: it stays as it is until that node is counted in `done`.
    ticket: AtomicU64,
    /// Nodes of the job that workers have finished.
    done: AtomicUsize,
    job: UnsafeCell<Job>,
    /// Workers that are parked or about to be, by their numbers. A worker says it before each look at the ticket
    /// that may end in parking, and whoever wakes it takes it back.
    asleep: Box<[AtomicBool]>,
    quit: AtomicBool,
    /// What a device panicked with on a worker, for the audio thread to go down with as it would have alone.
    fell: AtomicPtr<Box<dyn Any + Send>>,
}

/// Nodes to run: the scene, and their places in it.
#[derive(Clone, Copy)]
struct Job {
    scene: *const Scene<'static>,
    nodes: *const usize,
    count: usize,
}

// SAFETY: `job` is written by the audio thread while no node of the last job is left to take and all that workers
// took are counted in `done`, and read by a worker between taking a node and counting it: never both at a time.
// What its pointers lead to stays until then (see `Crew::share`). The rest is atomic.
unsafe impl Sync for Desk {}
// SAFETY: as above; the thread that happens to drop the desk does not use the pointers.
unsafe impl Send for Desk {}

impl Crew {
    /// The workers that the settings ask for besides the audio thread, each with its own bench. None if that is
    /// none, or if the system gives no thread. Each calls `start` before anything else.
    pub fn new(settings: &Settings, start: Option<fn()>) -> Option<Self> {
        let wanted = settings.threads.clamp(1, MOST) - 1;
        if wanted == 0 {
            return None;
        }
        let desk = Arc::new(Desk {
            ticket: AtomicU64::new(0),
            done: AtomicUsize::new(0),
            job: UnsafeCell::new(Job { scene: std::ptr::null(), nodes: std::ptr::null(), count: 0 }),
            asleep: (0..wanted).map(|_| AtomicBool::new(false)).collect(),
            quit: AtomicBool::new(false),
            fell: AtomicPtr::new(null_mut()),
        });
        let mut workers = Vec::with_capacity(wanted);
        for number in 0..wanted {
            let (desk, bench) = (desk.clone(), Bench::new(settings));
            let thread = std::thread::Builder::new().name(format!("graph worker {}", number + 1));
            match thread.spawn(move || work(&desk, number, bench, start)) {
                Ok(worker) => workers.push(worker),
                Err(_) => break,
            }
        }
        if workers.is_empty() {
            return None;
        }
        Some(Self { desk, workers, number: 0 })
    }

    /// Runs the nodes of a level together with the workers, and returns when all of them have run. `helpers` is
    /// how many workers there is work for.
    ///
    /// # Safety
    /// As for [`run_node`], for all of `nodes` at once: none of them listens to another one, and everything they
    /// listen to has run in this piece.
    pub unsafe fn share(&mut self, scene: &Scene, nodes: &[usize], helpers: usize, bench: &mut Bench, clock: &mut Instant) {
        for nodes in nodes.chunks(LEFT as usize) {
            // SAFETY: a part of what the caller vouches for.
            unsafe { self.share_part(scene, nodes, helpers, bench, clock) };
        }
    }

    unsafe fn share_part(&mut self, scene: &Scene, nodes: &[usize], helpers: usize, bench: &mut Bench, clock: &mut Instant) {
        let desk = &*self.desk;
        self.number = self.number.wrapping_add(1);
        let ticket = self.number << LEFT.count_ones();
        let job = Job { scene: std::ptr::from_ref(scene).cast(), nodes: nodes.as_ptr(), count: nodes.len() };
        // SAFETY: the last ticket has no node left, and `Close` waited for all that workers took of it: nobody
        // reads the job now. Whoever reads it next has taken a node from the ticket that is stored after this.
        unsafe { *desk.job.get() = job };
        desk.done.store(0, SeqCst);
        // From here on the scene and the list must stay until every node that a worker takes is done: `Close`
        // waits for that, also when a device panics on this thread.
        let mut close = Close { desk, ticket, count: nodes.len(), mine: 0 };
        desk.ticket.store(ticket | nodes.len() as u64, SeqCst);
        self.wake(helpers);
        // Only this thread gives out tickets, so what it takes is of this one.
        while let Some(left) = desk.take() {
            close.mine += 1;
            let Some(&node) = nodes.get(nodes.len().wrapping_sub(left)) else { continue };
            // SAFETY: a place in the list is taken once, so this thread is alone with the node; the rest is the
            // caller's promise.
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
            // Taken back here, so that the next level counts this one as up and does not wake it once more. If the
            // worker finds nothing to do, it says it again.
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

/// Ends a job: nobody takes a node of it any more, and all that workers took are done.
struct Close<'a> {
    desk: &'a Desk,
    ticket: u64,
    count: usize,
    /// Nodes that the audio thread took itself.
    mine: usize,
}

impl Drop for Close<'_> {
    fn drop(&mut self) {
        // None is left, unless a device panicked on this thread.
        let left = (self.desk.ticket.swap(self.ticket, SeqCst) & LEFT) as usize;
        let theirs = self.count - left - self.mine;
        let mut turns = 0u32;
        // A worker that has taken a node will finish it, and nobody can do that in its place. Parking here would
        // put the audio thread at the mercy of a wake-up; spinning goes on the moment the worker is done. A worker
        // that took nothing is not waited for, wherever it is.
        while self.desk.done.load(SeqCst) != theirs {
            turns = turns.wrapping_add(1);
            if turns % 2048 == 0 {
                // The worker may have lost its core: it can have this one. A real-time thread only makes room for one
                // of its own priority, which is what the hook of `graph_with` is for.
                std::thread::yield_now();
            } else {
                spin_loop();
            }
        }
    }
}

impl Desk {
    /// Takes a node of the job that is out, if one is left, and returns how many were left with it: the node is
    /// that far from the end of the job's list.
    fn take(&self) -> Option<usize> {
        let mut ticket = self.ticket.load(SeqCst);
        loop {
            let left = ticket & LEFT;
            if left == 0 {
                return None;
            }
            match self.ticket.compare_exchange_weak(ticket, ticket - 1, SeqCst, SeqCst) {
                Ok(_) => return Some(left as usize),
                Err(now) => ticket = now,
            }
        }
    }

    /// Something is to be taken, or it is time to go.
    fn calls(&self) -> bool {
        self.ticket.load(SeqCst) & LEFT != 0 || self.quit.load(SeqCst)
    }

    /// Returns when there is a node to take, or when it is time to go.
    fn wait(&self, me: usize) {
        let started = Instant::now();
        while started.elapsed() < SPIN {
            for _ in 0..32 {
                if self.calls() {
                    return;
                }
                spin_loop();
            }
        }
        // No wake-up can be lost. Here `asleep` is said and then the ticket looked at; `share_part` puts the ticket
        // out and then looks at `asleep`. All of it is SeqCst, so there is one order of these steps for everybody. If
        // the look misses a ticket, that ticket came later, and what was said before the look came before it. Then
        // `wake` finds it said and unparks this thread, or it had taken it back for an earlier ticket, but after it
        // was said here, and unparked for that one. Either way the unpark comes after the last `park` returned: it
        // ends the next one, or is kept for it. `quit` is stored before an unpark that comes in any case.
        //
        // Said again before every look, not only the first: `wake` takes it back, and a worker that came too late
        // and found nothing would else sleep on as one that is up, whom nobody wakes any more.
        loop {
            self.asleep[me].store(true, SeqCst);
            if self.calls() {
                break;
            }
            std::thread::park();
        }
        self.asleep[me].store(false, SeqCst);
    }
}

/// What a worker does all its life.
fn work(desk: &Desk, me: usize, mut bench: Bench, start: Option<fn()>) {
    // Here and not by whoever made the thread: a priority is asked for by the thread that wants it.
    if let Some(start) = start {
        start();
    }
    // The same arithmetic as on the audio thread, or the sound would depend on who made it.
    let _guard = NoDenormals::begin();
    loop {
        desk.wait(me);
        if desk.quit.load(SeqCst) {
            return;
        }
        let mut clock = Instant::now();
        while let Some(left) = desk.take() {
            let node = AssertUnwindSafe(|| {
                // SAFETY: this thread took a node off the ticket, which was stored after the job was written; the
                // job is not written again before that node is counted in `done`, below.
                let job = unsafe { *desk.job.get() };
                debug_assert!(left <= job.count);
                // SAFETY: the scene and the list stay until the node is counted (see `Crew::share`), and the place
                // is one in the list that only this thread got. So it is alone with the node; that its sources
                // have run and are left alone is what `share` was promised.
                unsafe { run_node(&*job.scene, *job.nodes.add(job.count - left), &mut bench, &mut clock) };
            });
            if let Err(panic) = catch_unwind(node) {
                let before = desk.fell.swap(Box::into_raw(Box::new(panic)), SeqCst);
                if !before.is_null() {
                    // SAFETY: made by `Box::into_raw` right here on another worker; the swap gives it to one taker.
                    drop(unsafe { Box::from_raw(before) });
                }
            }
            desk.done.fetch_add(1, SeqCst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn soon(what: impl Fn() -> bool) -> bool {
        let started = Instant::now();
        while !what() {
            if started.elapsed() > Duration::from_secs(5) {
                return false;
            }
            std::thread::sleep(Duration::from_micros(100));
        }
        true
    }

    #[test]
    fn a_worker_that_is_woken_when_nothing_is_left_can_be_woken_again() {
        let crew = Crew::new(&Settings { threads: 2, ..Settings::new(48_000.0, 64) }, None).unwrap();
        let sleeps = || crew.desk.asleep[0].load(SeqCst);
        for round in 0..20 {
            assert!(soon(sleeps), "round {round}: it sleeps and does not say so");
            // As in a level that the audio thread has done by itself before the worker is up.
            crew.wake(1);
        }
    }
}
