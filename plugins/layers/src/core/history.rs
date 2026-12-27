//! The instrument and its undo history: every change goes through [`Core::edit`].

use super::{lock, Core, News};
use layers_engine::{Instrument, Layer, Program, LAYERS};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

/// Undo steps kept.
pub const HISTORY: usize = 64;

/// What undo or redo goes back to.
struct Step {
    instrument: Arc<Instrument>,
    /// The parameters with it, where the change was a preset, which sets them too.
    params: Option<BTreeMap<String, f64>>,
}

#[derive(Default)]
pub(super) struct History {
    now: Arc<Instrument>,
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    /// While a gesture is open: whether it has pushed its undo step yet.
    gesture: Option<bool>,
}

impl History {
    /// Starts anew with `instrument`.
    pub(super) fn restart(&mut self, instrument: Instrument) {
        *self = Self { now: Arc::new(instrument), ..Self::default() };
    }

    fn commit(&mut self, next: Instrument, params: Option<BTreeMap<String, f64>>) {
        let previous = std::mem::replace(&mut self.now, Arc::new(next));
        let push = self.gesture != Some(true);
        if let Some(pushed) = &mut self.gesture {
            *pushed = true;
        }
        if push {
            self.undo.push_back(Step { instrument: previous, params });
            if self.undo.len() > HISTORY {
                self.undo.pop_front();
            }
        }
        self.redo.clear();
    }
}

impl Core {
    /// The instrument as it is now. Cheap (a shared pointer): the editor can call it every frame.
    pub fn instrument(&self) -> Arc<Instrument> {
        Arc::clone(&lock(&self.history).now)
    }

    /// Changes the instrument, then makes everything follow: the change is brought into range, becomes
    /// an undo step (one per gesture, see [`Core::begin_gesture`]), goes to the audio thread, new files
    /// start loading and the host learns that the project changed. An edit that changes nothing does
    /// none of this.
    ///
    /// `change` runs with the instrument locked: it must not call back into the core.
    pub fn edit<R>(&self, change: impl FnOnce(&mut Instrument) -> R) -> R {
        let result = {
            let mut history = lock(&self.history);
            let mut next = Instrument::clone(&history.now);
            let result = change(&mut next);
            next.sanitize();
            if next == *history.now {
                return result;
            }
            history.commit(next, None);
            result
        };
        self.instrument_changed();
        self.tell(News { dirty: true, ..News::default() });
        result
    }

    /// Changes one layer; nothing if there is no such layer.
    pub fn edit_layer(&self, layer: usize, change: impl FnOnce(&mut Layer)) {
        self.edit(|i| {
            if let Some(layer) = i.layers.get_mut(layer) {
                change(layer);
            }
        });
    }

    /// Adds a layer and shows it; its index, or None if there are [`LAYERS`] already. An instrument without
    /// a name is called after its first.
    pub fn add_layer(&self, layer: Layer) -> Option<usize> {
        let at = self.edit(|i| {
            (i.layers.len() < LAYERS).then(|| {
                if i.name.is_empty() && i.layers.is_empty() {
                    i.name = layer.label();
                }
                i.layers.push(layer);
                i.layers.len() - 1
            })
        })?;
        self.set_view(|v| v.layer = at);
        Some(at)
    }

    /// Replaces the instrument, and the parameters if there are any, as one undo step.
    pub(super) fn replace(&self, mut instrument: Instrument, params: Option<BTreeMap<String, f64>>) {
        instrument.sanitize();
        let before = params.as_ref().map(|_| self.param_values());
        {
            let mut history = lock(&self.history);
            history.gesture = None;
            history.commit(instrument, before);
        }
        self.set_view(|v| v.layer = 0);
        self.instrument_changed();
        self.set_params(params);
    }

    fn set_params(&self, params: Option<BTreeMap<String, f64>>) {
        if let Some(params) = &params {
            self.params.load(params);
        }
        self.tell(News { dirty: true, values: params.is_some(), ..News::default() });
    }

    /// Starts a gesture (a drag): the edits until [`Core::end_gesture`] make one undo step.
    pub fn begin_gesture(&self) {
        lock(&self.history).gesture.get_or_insert(false);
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

    /// Goes back one step; false if there is none.
    pub fn undo(&self) -> bool {
        self.step(true)
    }

    /// Goes forward again after an undo; false if there is nothing to redo.
    pub fn redo(&self) -> bool {
        self.step(false)
    }

    fn step(&self, back: bool) -> bool {
        let params = {
            let mut history = lock(&self.history);
            history.gesture = None;
            let Some(target) = (if back { history.undo.pop_back() } else { history.redo.pop() }) else { return false };
            let instrument = std::mem::replace(&mut history.now, target.instrument);
            let step = Step { instrument, params: target.params.as_ref().map(|_| self.param_values()) };
            if back {
                history.redo.push(step);
            } else {
                history.undo.push_back(step);
            }
            target.params
        };
        self.instrument_changed();
        self.set_params(params);
        true
    }

    /// Everything that follows a change of the instrument.
    pub(super) fn instrument_changed(&self) {
        self.load_missing();
        self.republish();
        self.collect_garbage();
        self.touch();
    }

    /// Builds the program from the latest instrument and sounds and hands it to the audio thread. The
    /// program's lock orders publications: whichever thread comes last publishes the latest.
    pub(super) fn republish(&self) {
        let key_names = {
            let mut current = lock(&self.program);
            let instrument = self.instrument();
            let samples = lock(&self.sounds).samples(&instrument);
            let program = Arc::new(Program::new(Instrument::clone(&instrument), samples));
            // Kept before it can reach the audio thread.
            self.programs.keep(&program);
            *current = Arc::clone(&program);
            *lock(&self.pending) = Some(program);
            self.name_keys(&instrument)
        };
        if key_names {
            self.tell(News { key_names, ..News::default() });
        }
    }
}
