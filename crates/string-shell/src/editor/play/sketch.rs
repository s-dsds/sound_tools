//! How a note goes, and what the low end of a bass does to it, worked out on a thread of its own: it takes
//! some 30 ms, and a slider that is dragged asks for it in every frame. Only the last question is answered.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use string_engine::look::{self, BoxView, Look, NoteShape, WeightView};
use string_engine::params::{body, pickup, Values, BODY, PICKUP};
use string_engine::Kind;

/// What Weight does, and the box that is heard, if there is one.
#[derive(Clone, Debug, PartialEq)]
pub struct LowEnd {
    pub weight: &'static WeightView,
    pub body: Option<BoxView>,
}

#[derive(Default)]
struct Desk {
    wanted: Option<Box<Values>>,
    done: Option<NoteShape>,
    low: Option<LowEnd>,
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
    low: Option<LowEnd>,
}

fn lock(shared: &Shared) -> MutexGuard<'_, Desk> {
    shared.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Sketch {
    pub fn new(kind: Kind) -> Self {
        Self { kind, shared: Shared::default(), thread: None, asked: None, shape: None, low: None }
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
        let mut desk = lock(&self.shared);
        self.shape = desk.done.take().or(self.shape);
        if let Some(low) = desk.low.take() {
            self.low = Some(low);
        }
        self.shape
    }

    /// The low end of a bass with the values asked for last, or the one before that.
    pub fn low(&self) -> Option<&LowEnd> {
        self.low.as_ref()
    }

    /// There will be another one soon, or there is.
    pub fn is_waiting(&self) -> bool {
        let desk = lock(&self.shared);
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
            && (desk.wanted.is_some() || desk.busy || desk.done.is_some() || desk.low.is_some())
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

/// What a box sounds like depends on these.
fn boxed(values: &Values) -> [f32; 4] {
    [BODY.at(body::SIZE), BODY.at(body::WOOD), BODY.at(body::AIR), PICKUP.at(pickup::SELECT)].map(|i| values[i])
}

fn work(kind: Kind, shared: &Shared) {
    let (mut look, mut drawn) = (None, None);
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
        // The low end comes first, as it takes the shorter time.
        if !kind.is_guitar() && drawn != Some(boxed(&values)) {
            drawn = Some(boxed(&values));
            let low = LowEnd { weight: look::weight(), body: BoxView::new(kind, &values) };
            lock(shared).low = Some(low);
        }
        let shape = look.get_or_insert_with(|| Look::new(kind)).note(&values);
        let mut desk = lock(shared);
        (desk.done, desk.busy) = (Some(shape), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use string_engine::params::{defaults, hand, HAND};

    /// Asks until there is nothing more to wait for.
    fn answer(sketch: &mut Sketch, values: &Values) -> Option<NoteShape> {
        let end = Instant::now() + Duration::from_secs(20);
        let mut shape = sketch.of(values);
        while sketch.is_waiting() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(1));
            shape = sketch.of(values);
        }
        shape
    }

    #[test]
    fn the_box_of_a_bass_comes_with_the_note_if_it_is_heard() {
        for kind in Kind::INSTRUMENTS {
            let mut sketch = Sketch::new(kind);
            let mut values = defaults(kind);
            for (size, select) in [(0.5, 0.0), (0.9, 0.0), (0.9, 4.0)] {
                (values[BODY.at(body::SIZE)], values[PICKUP.at(pickup::SELECT)]) = (size, select);
                answer(&mut sketch, &values);
                let body = BoxView::new(kind, &values);
                assert_eq!(body.is_some(), kind == Kind::Upright || kind == Kind::Roots && select == 4.0);
                let low = LowEnd { weight: look::weight(), body };
                assert!(sketch.low() == Some(&low).filter(|_| !kind.is_guitar()), "{kind:?} {size}");
            }
        }
    }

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
        assert_eq!(answer(&mut sketch, &values), Some(Look::new(kind).note(&values)));
        assert!(!sketch.is_waiting(), "the same question again is no work");
    }
}
