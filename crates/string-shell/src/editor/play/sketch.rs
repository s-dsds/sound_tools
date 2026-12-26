//! How a note goes, worked out on a thread of its own: it takes some 30 ms, and a slider that is dragged
//! asks for it in every frame. Only the last question is answered.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use string_engine::look::{Look, NoteShape};
use string_engine::params::Values;
use string_engine::Kind;

#[derive(Default)]
struct Desk {
    wanted: Option<Box<Values>>,
    done: Option<NoteShape>,
    /// Something is being worked out.
    busy: bool,
    /// The window closes.
    over: bool,
}

type Shared = Arc<(Mutex<Desk>, Condvar)>;

pub struct Sketch {
    kind: Kind,
    shared: Shared,
    /// Begins with the first question: many a window never shows this page.
    thread: Option<JoinHandle<()>>,
    asked: Option<Box<Values>>,
    shape: Option<NoteShape>,
}

fn lock(shared: &Shared) -> MutexGuard<'_, Desk> {
    shared.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Sketch {
    pub fn new(kind: Kind) -> Self {
        Self { kind, shared: Shared::default(), thread: None, asked: None, shape: None }
    }

    /// The note with these values, or the last one there is while that is worked out.
    pub fn of(&mut self, values: &Values) -> Option<NoteShape> {
        if self.asked.as_deref() != Some(values) {
            self.asked = Some(Box::new(*values));
            lock(&self.shared).wanted = self.asked.clone();
            self.shared.1.notify_one();
            if self.thread.is_none() {
                let (kind, shared) = (self.kind, Arc::clone(&self.shared));
                self.thread = std::thread::Builder::new().name("note sketch".into()).spawn(move || work(kind, &shared)).ok();
            }
        }
        if let Some(shape) = lock(&self.shared).done.take() {
            self.shape = Some(shape);
        }
        self.shape
    }

    /// There will be another one soon, or there is.
    pub fn is_waiting(&self) -> bool {
        let desk = lock(&self.shared);
        self.thread.as_ref().is_some_and(|t| !t.is_finished()) && (desk.wanted.is_some() || desk.busy || desk.done.is_some())
    }
}

impl Drop for Sketch {
    fn drop(&mut self) {
        lock(&self.shared).over = true;
        self.shared.1.notify_one();
        if let Some(thread) = self.thread.take() {
            // The host may unload the plugin next: nothing of it may still run then.
            let _ = thread.join();
        }
    }
}

fn work(kind: Kind, shared: &Shared) {
    let mut look = Look::new(kind);
    loop {
        let mut desk = lock(shared);
        let values = loop {
            if desk.over {
                return;
            }
            match desk.wanted.take() {
                Some(values) => break values,
                None => desk = shared.1.wait(desk).unwrap_or_else(std::sync::PoisonError::into_inner),
            }
        };
        desk.busy = true;
        drop(desk);
        let shape = look.note(&values);
        let mut desk = lock(shared);
        (desk.done, desk.busy) = (Some(shape), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use string_engine::params::{defaults, hand, HAND};

    #[test]
    fn the_last_question_is_the_one_that_is_answered() {
        let kind = Kind::Wacka;
        let mut sketch = Sketch::new(kind);
        assert!(!sketch.is_waiting());
        let mut values = defaults(kind);
        for i in 0..20 {
            values[HAND.at(hand::LENGTH)] = 100.0 + 20.0 * i as f32;
            let _ = sketch.of(&values);
        }
        let end = Instant::now() + Duration::from_secs(20);
        while sketch.is_waiting() {
            assert!(Instant::now() < end);
            let _ = sketch.of(&values);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(sketch.of(&values), Some(Look::new(kind).note(&values)));
        assert!(!sketch.is_waiting(), "the same question again is no work");
    }
}
