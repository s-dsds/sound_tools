//! The document and its undo history: every change goes through [`Core::edit`].

use super::{lock, Core};
use crate::doc::{self, Document, View};
use crate::params;
use pads_engine::ReadyKit;
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// Undo steps kept.
pub const HISTORY: usize = 64;

/// Values of the parameters in [`params::BUS`].
type Bus = [f64; params::BUS.len()];

/// A document undo or redo goes back to.
pub(super) struct Step {
    pub(super) doc: Arc<Document>,
    /// What the main bus was set to with it, where the change was a ready-made kit, which sets that too.
    bus: Option<Bus>,
}

/// The document and its undo history.
pub(super) struct History {
    pub(super) doc: Arc<Document>,
    pub(super) undo: VecDeque<Step>,
    pub(super) redo: Vec<Step>,
    /// While a gesture is open: whether it has pushed its undo step yet.
    pub(super) gesture: Option<bool>,
}

/// What an edit changed.
enum Change {
    Nothing,
    /// Only the [`View`].
    View,
    /// The kit or its keys; `forget` when samples may have stopped being used.
    Kit { forget: bool },
}

impl History {
    fn commit(&mut self, next: Document) -> Change {
        if next == *self.doc {
            return Change::Nothing;
        }
        if next.same_kit(&self.doc) {
            self.doc = Arc::new(next);
            return Change::View;
        }
        let paths_changed = next.sample_paths() != self.doc.sample_paths();
        let previous = std::mem::replace(&mut self.doc, Arc::new(next));
        let push = match &mut self.gesture {
            Some(true) => false,
            Some(pushed) => {
                *pushed = true;
                true
            }
            None => true,
        };
        let mut trimmed = false;
        if push {
            self.undo.push_back(Step { doc: previous, bus: None });
            if self.undo.len() > HISTORY {
                self.undo.pop_front();
                trimmed = true;
            }
        }
        let had_redo = !self.redo.is_empty();
        self.redo.clear();
        Change::Kit { forget: paths_changed || trimmed || had_redo }
    }

    /// Every document kept: the current one and those undo and redo go back to.
    pub(super) fn all(&self) -> impl Iterator<Item = &Arc<Document>> {
        std::iter::once(&self.doc).chain(self.undo.iter().chain(&self.redo).map(|s| &s.doc))
    }
}

/// `doc` with `view` instead of its own.
fn with_view(doc: &Document, view: View) -> Arc<Document> {
    let mut doc = doc.clone();
    doc.view = view;
    doc.sanitize();
    Arc::new(doc)
}

impl Core {
    /// The document as it is now. Cheap (a shared pointer): the editor can call it every frame.
    pub fn doc(&self) -> Arc<Document> {
        Arc::clone(&lock(&self.history).doc)
    }

    /// Changes the document, then makes everything follow: the change is sanitised, becomes an
    /// undo step (one per gesture, see [`Core::begin_gesture`]), the kit is rebuilt and handed to
    /// the audio thread, new sample files start loading, the host learns that the project changed
    /// and what the keys are called. An edit that changes nothing does none of this, and one that
    /// changes only the [`View`] only redraws the editor.
    ///
    /// `change` runs with the document locked: it must not call back into the core.
    pub fn edit<R>(&self, change: impl FnOnce(&mut Document) -> R) -> R {
        let (result, outcome) = {
            let mut history = lock(&self.history);
            let mut next = Document::clone(&history.doc);
            let result = change(&mut next);
            next.sanitize();
            (result, history.commit(next))
        };
        match outcome {
            Change::Nothing => {}
            Change::View => self.touch(),
            Change::Kit { forget } => {
                // Only a change of files can change what the history holds on to.
                let trimmed = forget && self.trim_history();
                self.document_changed(forget || trimmed);
                self.mark_dirty();
            }
        }
        result
    }

    /// Changes the editor conveniences only: no undo step, nothing for the host.
    pub fn set_view(&self, change: impl FnOnce(&mut View)) {
        self.edit(|doc| change(&mut doc.view));
    }

    /// Starts a gesture (a knob drag): the edits until [`Core::end_gesture`] make one undo step.
    pub fn begin_gesture(&self) {
        let mut history = lock(&self.history);
        if history.gesture.is_none() {
            history.gesture = Some(false);
        }
    }

    pub fn end_gesture(&self) {
        lock(&self.history).gesture = None;
    }

    pub fn can_undo(&self) -> bool {
        !lock(&self.history).undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !lock(&self.history).redo.is_empty()
    }

    /// Goes back one step; false if there is none. The [`View`] stays as it is.
    pub fn undo(&self) -> bool {
        self.step(true)
    }

    /// Goes forward again after an undo; false if there is nothing to redo.
    pub fn redo(&self) -> bool {
        self.step(false)
    }

    fn step(&self, back: bool) -> bool {
        let bus = {
            let mut history = lock(&self.history);
            history.gesture = None;
            let target = if back { history.undo.pop_back() } else { history.redo.pop() };
            let Some(target) = target else { return false };
            let view = history.doc.view.clone();
            let current = std::mem::replace(&mut history.doc, with_view(&target.doc, view));
            let current = Step { doc: current, bus: target.bus.map(|_| self.bus()) };
            if back {
                history.redo.push(current);
            } else {
                history.undo.push_back(current);
            }
            target.bus
        };
        // Undo and redo only move documents between the stacks: every sample they use is still
        // in use.
        self.document_changed(false);
        self.mark_dirty();
        if let Some(bus) = bus {
            self.set_bus(bus);
        }
        true
    }

    /// Replaces the kit with a ready-made one, its room and bus settings too, or with an empty one,
    /// as one undo step that brings all of it back. The keys, the view, the volume and the trims stay.
    pub fn take_ready_kit(&self, ready: Option<&ReadyKit>) {
        let before = self.bus();
        self.end_gesture();
        let was = self.doc();
        // An empty kit wants nothing: it stands where the last one stood.
        let kit = ready.map_or_else(|| Document { room: was.room, ..Document::empty() }, Document::from_ready);
        self.edit(|doc| doc.take_kit(kit));
        let Some(ready) = ready else { return };
        if !Arc::ptr_eq(&was, &self.doc()) {
            if let Some(step) = lock(&self.history).undo.back_mut().filter(|s| Arc::ptr_eq(&s.doc, &was)) {
                step.bus = Some(before);
            }
        }
        self.set_bus(params::bus_values(&ready.bus));
    }

    fn bus(&self) -> Bus {
        params::BUS.map(|i| self.params.get(i))
    }

    /// Sets the parameters of the main bus from the editor, those that change.
    fn set_bus(&self, values: Bus) {
        for (i, v) in params::BUS.into_iter().zip(values) {
            if self.params.get(i) != v {
                self.param_set(i, v);
            }
        }
    }

    /// Forgets every undo and redo step.
    pub fn clear_history(&self) {
        {
            let mut history = lock(&self.history);
            history.undo.clear();
            history.redo.clear();
            history.gesture = None;
        }
        self.forget_unused_samples();
        self.collect_garbage();
        self.touch();
    }

    /// Everything that follows a change of the kit or its keys.
    pub(super) fn document_changed(&self, forget: bool) {
        let doc = self.doc();
        self.load_missing(&doc);
        if forget {
            self.forget_unused_samples();
        }
        self.republish();
        self.collect_garbage();
        self.touch();
    }

    /// Builds the kit from the latest document and samples and hands it to the audio thread,
    /// with the keys it sits on. The kit lock orders publications, so whichever thread publishes
    /// last publishes the latest document: kit, base key and key names always agree.
    pub(super) fn republish(&self) {
        let names_changed = {
            let mut current = lock(&self.kit);
            let doc = self.doc();
            let kit = Arc::new(doc::build_kit(&doc, &lock(&self.pool)));
            // Kept before it can reach the audio thread; this also frees the kits it is done with.
            self.kits.keep(&kit);
            *current = Arc::clone(&kit);
            *lock(&self.pending_kit) = Some(kit);
            self.base_key.store(doc.base_key, Ordering::Relaxed);
            self.set_key_names(doc.key_names())
        };
        if names_changed {
            self.notify_main_thread();
        }
    }

    fn mark_dirty(&self) {
        self.state_dirty.store(true, Ordering::Release);
        self.notify_main_thread();
    }

    /// True once after the kit changed; the caller then tells the host that the project needs
    /// saving.
    pub fn take_state_dirty(&self) -> bool {
        self.state_dirty.swap(false, Ordering::AcqRel)
    }

}
