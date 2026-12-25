//! From the sound to the audio thread: programs are compiled and wavetables built here, never on
//! the audio thread, and never for long on the thread that asked.
//!
//! A program needs its wavetables, and building one takes a moment the first time. So a change
//! whose tables are all built is published at once, by whoever made it; otherwise a background
//! thread builds them and publishes. Until then the audio thread goes on with the old sound,
//! values included: a preset never plays with another one's tables.

use super::{lock, Core};
use bass_engine::patch::{TableRef, UserTable};
use bass_engine::{program, Engine, Patch, Program};
use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, TryLockError, Weak};
use wavetable::Wavetable;

/// The keys of the factory tables built so far, in the whole process (as the tables are shared).
static BUILT: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn is_built(key: &str) -> bool {
    lock(&BUILT).as_ref().is_some_and(|built| built.contains(key))
}

/// A table ready to play, built now if it is not yet. May take a moment.
fn make(table: &TableRef) -> Arc<Wavetable> {
    let made = program::table(table);
    if let TableRef::Factory(key) = table {
        // Also when there is no such table: there is nothing more to wait for then.
        lock(&BUILT).get_or_insert_with(HashSet::new).insert(key.clone());
    }
    made
}

/// Runs `work`; None if it panicked (a bug must not end the thread it runs on).
pub(super) fn guarded<T>(work: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok()
}

/// Compiles `patch`, building any table it still needs.
pub(super) fn build(patch: &Patch) -> Arc<Program> {
    patch.tables.iter().for_each(|table| drop(make(table)));
    Arc::new(Program::new(patch))
}

/// What the audio thread picks up before a block.
pub(super) struct Mail {
    /// A program it has not taken yet.
    program: Option<Arc<Program>>,
    /// The last program published, for an audio processor that starts later.
    current: Arc<Program>,
    /// The parameter values belong to a program still being made: go on with the old ones.
    hold: bool,
}

impl Mail {
    pub(super) fn new(program: Arc<Program>) -> Self {
        Self { program: None, current: program, hold: false }
    }
}

/// User tables kept ready to play. (An undo step further back builds its table again.)
const KEPT: usize = 8;

/// The user's tables ready to play and draw, and what the background thread is to build.
#[derive(Default)]
pub(super) struct Tables {
    /// The latest last.
    user: Vec<(Weak<UserTable>, Arc<Wavetable>)>,
    /// Tables only wanted for a drawing.
    wanted: Vec<TableRef>,
    busy: bool,
}

impl Tables {
    fn find(&self, table: &Arc<UserTable>) -> Option<Arc<Wavetable>> {
        self.user.iter().find(|(user, _)| std::ptr::eq(user.as_ptr(), Arc::as_ptr(table))).map(|(_, built)| Arc::clone(built))
    }

    fn keep(&mut self, table: &Arc<UserTable>, built: Arc<Wavetable>) {
        self.user.retain(|(user, _)| user.strong_count() > 0 && !std::ptr::eq(user.as_ptr(), Arc::as_ptr(table)));
        if self.user.len() >= KEPT {
            self.user.remove(0);
        }
        self.user.push((Arc::downgrade(table), built));
    }
}

fn worker(me: Weak<Core>) {
    while me.upgrade().is_some_and(|core| core.work_on_tables()) {}
}

impl Core {
    /// Hands the sound to the audio thread: the parameter `values` (index and value) and, if
    /// `doc_changed`, a program made from `doc`. The caller holds the history, which orders
    /// publications: the last one is always of the latest sound.
    pub(super) fn publish(&self, doc: &Patch, doc_changed: bool, values: &[(usize, f64)]) {
        let program = (doc_changed && self.tables_ready(doc)).then(|| build(doc));
        if let Some(program) = &program {
            // Kept before it can reach the audio thread; this also frees those it is done with.
            self.programs.keep(program);
        }
        let waits = doc_changed && program.is_none();
        {
            // The audio thread takes the program and the values under this lock, so it never
            // sees one without the other.
            let mut mail = lock(&self.mail);
            for &(i, v) in values {
                self.params.set(i, v);
            }
            if let Some(program) = program {
                mail.current = Arc::clone(&program);
                mail.program = Some(program);
                mail.hold = false;
            } else if waits {
                mail.hold = true;
            }
        }
        if !values.is_empty() {
            self.values_changed.store(true, Ordering::Release);
        }
        self.state_dirty.store(true, Ordering::Release);
        if waits {
            self.start_on_tables();
        }
    }

    /// Whether a program can be made from `doc` at once.
    fn tables_ready(&self, doc: &Patch) -> bool {
        doc.tables.iter().all(|table| match table {
            TableRef::Factory(key) => is_built(key),
            TableRef::User(user) => lock(&self.tables).find(user).is_some(),
        })
    }

    /// Builds every table `patch` needs, here and now.
    pub(super) fn warm(&self, patch: &Patch) {
        patch.tables.iter().for_each(|table| self.warm_table(table));
    }

    fn warm_table(&self, table: &TableRef) {
        let made = make(table);
        if let TableRef::User(user) = table {
            lock(&self.tables).keep(user, made);
        }
    }

    fn start_on_tables(&self) {
        if std::mem::replace(&mut lock(&self.tables).busy, true) {
            return;
        }
        if !self.spawn("growl-tables", worker) {
            lock(&self.tables).busy = false;
        }
    }

    /// Table thread: does the next piece of work; false when there is none left.
    fn work_on_tables(&self) -> bool {
        if self.stopping() {
            lock(&self.tables).busy = false;
            return false;
        }
        if self.is_settling() {
            if guarded(|| self.settle()).is_none() {
                // Better a wrong sound than a synth that no longer follows its knobs.
                lock(&self.mail).hold = false;
            }
            return true;
        }
        let wanted = {
            let mut tables = lock(&self.tables);
            let wanted = tables.wanted.pop();
            tables.busy = wanted.is_some();
            wanted
        };
        let Some(wanted) = wanted else {
            // A publication may have come between the two looks, and left the work to this thread.
            if self.is_settling() {
                self.start_on_tables();
            }
            return false;
        };
        guarded(|| self.warm_table(&wanted));
        self.touch();
        true
    }

    /// Finishes a publication that waits for its tables, here and now. An audio processor
    /// starting up calls it, so it never starts with an old sound.
    pub fn settle(&self) {
        if !self.is_settling() {
            return;
        }
        while self.is_settling() {
            let doc = self.doc();
            self.warm(&doc);
            // Ordered with other publications; the sound may have changed meanwhile.
            let history = lock(&self.history);
            let doc = Arc::clone(&history.state.doc);
            if self.tables_ready(&doc) {
                let program = build(&doc);
                self.programs.keep(&program);
                let mut mail = lock(&self.mail);
                mail.current = Arc::clone(&program);
                mail.program = Some(program);
                mail.hold = false;
            }
        }
        self.touch();
    }

    /// Whether the audio thread still plays an older sound, waiting for wavetables to be built.
    pub fn is_settling(&self) -> bool {
        lock(&self.mail).hold
    }

    /// The program an audio processor starts from.
    pub fn program(&self) -> Arc<Program> {
        let mut mail = lock(&self.mail);
        mail.program = None;
        Arc::clone(&mail.current)
    }

    /// Audio thread: brings `engine` up to date with the sound, program and values together.
    /// False if the values are to stay as they are until a new program is ready. Never waits: if
    /// the editor is publishing right now, the change arrives with the next block.
    pub fn refresh(&self, engine: &mut Engine) -> bool {
        let mut mail = match self.mail.try_lock() {
            Ok(mail) => mail,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return false,
        };
        if let Some(program) = mail.program.take() {
            // Never the last reference: every program stays in the core's `Retire` until nothing
            // else holds it.
            drop(engine.set_program(program));
        }
        if mail.hold {
            return false;
        }
        crate::params::read(&self.params, &mut engine.values);
        true
    }

    /// The wavetable oscillator `osc` (0..3) plays, for drawing. None while it is being built in
    /// the background; [`Core::revision`] changes when it is ready.
    pub fn wavetable(&self, osc: usize) -> Option<Arc<Wavetable>> {
        let doc = self.doc();
        self.table(doc.tables.get(osc)?)
    }

    /// Any wavetable, for drawing (in a menu of factory tables, say). As [`Core::wavetable`].
    pub fn table(&self, table: &TableRef) -> Option<Arc<Wavetable>> {
        match table {
            TableRef::Factory(key) if is_built(key) => return Some(make(table)),
            TableRef::Factory(_) => {}
            TableRef::User(user) => {
                if let Some(built) = lock(&self.tables).find(user) {
                    return Some(built);
                }
            }
        }
        {
            let mut tables = lock(&self.tables);
            let asked = |t: &TableRef| match (t, table) {
                (TableRef::User(a), TableRef::User(b)) => Arc::ptr_eq(a, b),
                (TableRef::Factory(a), TableRef::Factory(b)) => a == b,
                _ => false,
            };
            if !tables.wanted.iter().any(asked) {
                tables.wanted.push(table.clone());
            }
        }
        self.start_on_tables();
        None
    }
}
