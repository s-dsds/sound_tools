//! The sound and its undo history.
//!
//! Every change the user makes goes through [`Core::edit`], [`Core::param_edit`] or a load, and
//! becomes an undo step. A step remembers what to go back to: the sound without its parameter
//! values, and the values of just the parameters that changed. So undoing an edit leaves alone
//! whatever the host automated in the meantime.

use super::{lock, Core, PresetId};
use bass_engine::params::{self, Values};
use bass_engine::patch::TableRef;
use bass_engine::Patch;
use plugin_kit::Edit;
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Undo steps kept.
pub const HISTORY: usize = 64;
/// Changes of one parameter closer together than this are one undo step (a turn of the wheel).
const NUDGE: Duration = Duration::from_millis(400);
/// Most characters of a sound's name, category or macro name.
pub(super) const NAME_LEN: usize = 48;

/// What the sound was when it was loaded or saved.
pub(super) struct Origin {
    pub(super) preset: Option<PresetId>,
    doc: Arc<Patch>,
    values: Values,
}

/// The sound at some moment, apart from its parameter values.
#[derive(Clone)]
pub(super) struct State {
    /// Its `values` are the table's defaults, always: see [`Core::doc`].
    pub(super) doc: Arc<Patch>,
    pub(super) origin: Arc<Origin>,
    /// Which loaded sound this is an edit of: see [`Core::sound_id`].
    pub(super) sound: u64,
}

/// What an undo or redo goes back to.
struct Step {
    state: State,
    /// Parameter index and value.
    values: Vec<(usize, f64)>,
}

/// Changes being gathered into one step.
struct Gesture {
    before: Step,
    /// Opened by [`Core::begin_gesture`], until [`Core::end_gesture`].
    explicit: bool,
    /// Parameters the editor is dragging: the host heard their Begin and not yet their End.
    open: Vec<usize>,
}

pub(super) struct History {
    pub(super) state: State,
    /// Sounds loaded so far, for the next one's id.
    sounds: u64,
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    gesture: Option<Gesture>,
    /// The parameter the last step changed, if it changed just one, and when.
    nudged: Option<(usize, Instant)>,
}

/// Brings everything in range, names included.
pub(super) fn clean(patch: &mut Patch) {
    patch.sanitize();
    clean_name(&mut patch.name);
    clean_name(&mut patch.category);
    patch.macro_names.iter_mut().for_each(clean_name);
    for table in &mut patch.tables {
        if let TableRef::User(table) = table {
            // Another `Arc` would be another table to those that have built this one.
            if !is_clean(&table.name) {
                clean_name(&mut Arc::make_mut(table).name);
            }
        }
    }
}

/// Splits a patch into the shared part, with default values, and its values.
fn split(mut patch: Patch) -> (Patch, Values) {
    clean(&mut patch);
    let values = std::mem::replace(&mut patch.values, params::defaults());
    (patch, values)
}

fn is_clean(name: &str) -> bool {
    !name.chars().any(char::is_control) && name.chars().count() <= NAME_LEN
}

pub(super) fn clean_name(name: &mut String) {
    if !is_clean(name) {
        *name = name.chars().filter(|c| !c.is_control()).take(NAME_LEN).collect();
    }
}

fn same_table(a: &TableRef, b: &TableRef) -> bool {
    match (a, b) {
        // Comparing half a million samples can mostly be avoided.
        (TableRef::User(a), TableRef::User(b)) => Arc::ptr_eq(a, b) || a == b,
        _ => a == b,
    }
}

/// Whether two sounds are the same, leaving out their parameter values.
fn same(a: &Patch, b: &Patch) -> bool {
    std::ptr::eq(a, b)
        || a.name == b.name
            && a.category == b.category
            && a.lfos == b.lfos
            && a.wobble == b.wobble
            && a.steps == b.steps
            && a.slots == b.slots
            && a.macro_names == b.macro_names
            && a.fx_order == b.fx_order
            && a.tables.iter().zip(&b.tables).all(|(a, b)| same_table(a, b))
}

impl History {
    pub(super) fn new(patch: Patch, preset: Option<PresetId>) -> Self {
        let (doc, values) = split(patch);
        let doc = Arc::new(doc);
        let origin = Arc::new(Origin { preset, doc: Arc::clone(&doc), values });
        Self { state: State { doc, origin, sound: 0 }, sounds: 0, undo: VecDeque::new(), redo: Vec::new(), gesture: None, nudged: None }
    }

    /// The gesture being gathered, a new one if there is none.
    fn gather(&mut self) -> &mut Gesture {
        let state = &self.state;
        self.gesture.get_or_insert_with(|| Gesture { before: Step { state: state.clone(), values: Vec::new() }, explicit: false, open: Vec::new() })
    }

    /// Notes what parameter `index` was before the change about to be made.
    fn remember(&mut self, index: usize, value: f64) {
        let before = &mut self.gather().before.values;
        if !before.iter().any(|(i, _)| *i == index) {
            before.push((index, value));
        }
    }

    /// Makes the changes gathered an undo step, unless something still holds the gesture open.
    fn close(&mut self, core: &Core) {
        if self.gesture.as_ref().is_some_and(|g| g.explicit || !g.open.is_empty()) {
            return;
        }
        let Some(Gesture { mut before, .. }) = self.gesture.take() else { return };
        before.values.retain(|(i, v)| core.params.get(*i) != *v);
        let state_changed = !Arc::ptr_eq(&before.state.origin, &self.state.origin) || !same(&before.state.doc, &self.state.doc);
        if !state_changed && before.values.is_empty() {
            return;
        }
        let single = match before.values[..] {
            [(index, _)] if !state_changed => Some(index),
            _ => None,
        };
        let now = Instant::now();
        let nudge = self.redo.is_empty()
            && !self.undo.is_empty()
            && self.nudged.is_some_and(|(index, at)| Some(index) == single && now.duration_since(at) < NUDGE);
        self.nudged = single.map(|index| (index, now));
        self.redo.clear();
        if nudge {
            return;
        }
        self.undo.push_back(before);
        if self.undo.len() > HISTORY {
            self.undo.pop_front();
        }
    }
}

impl Core {
    // ---- reading ------------------------------------------------------------------------------

    /// Everything about the sound but its parameter values: tables, curves, wobble, steps, matrix,
    /// names, effect order. Cheap (a shared pointer): the editor can call it every frame.
    ///
    /// Its `values` field is NOT the sound's: read [`Core::params`], or use [`Core::patch`].
    pub fn doc(&self) -> Arc<Patch> {
        Arc::clone(&lock(&self.history).state.doc)
    }

    /// The complete sound, parameter values included. A copy.
    pub fn patch(&self) -> Patch {
        self.snapshot().0
    }

    /// The complete sound and its [`Core::sound_id`].
    pub(super) fn snapshot(&self) -> (Patch, u64) {
        self.read(&lock(&self.history))
    }

    /// The same with the history held. That is what keeps the values and the rest of the same
    /// sound: whoever loads another one holds it too.
    fn read(&self, history: &History) -> (Patch, u64) {
        let mut patch = Patch::clone(&history.state.doc);
        crate::params::read(&self.params, &mut patch.values);
        (patch, history.state.sound)
    }

    /// Whether the sound differs from the preset it came from (or from how it was last saved).
    /// Cheap enough to ask every frame.
    pub fn is_modified(&self) -> bool {
        let (state, moved) = {
            let history = lock(&self.history);
            let values = &history.state.origin.values;
            (history.state.clone(), values.iter().enumerate().any(|(i, v)| self.params.get(i) as f32 != *v))
        };
        moved || !same(&state.doc, &state.origin.doc)
    }

    /// The preset the sound came from, if it came from one.
    pub fn preset(&self) -> Option<PresetId> {
        lock(&self.history).state.origin.preset.clone()
    }

    /// Which sound this is: another number after a preset, the init sound, a resampled sound or a
    /// project was loaded, and after an undo or redo across such a load (back to a number it had
    /// before). Edits and saving keep it.
    pub fn sound_id(&self) -> u64 {
        lock(&self.history).state.sound
    }

    // ---- changing -----------------------------------------------------------------------------

    /// Changes the sound: `change` gets the complete patch and may touch anything in it. The
    /// result is sanitised, becomes one undo step (or part of the open gesture), and the audio
    /// thread and the host hear of it. A change that changes nothing does none of this.
    ///
    /// For a knob use [`Core::param_edit`]: a host records those, but only re-reads values changed
    /// here. `change` runs with the sound locked: it must not call back into the core.
    pub fn edit<R>(&self, change: impl FnOnce(&mut Patch) -> R) -> R {
        let mut history = lock(&self.history);
        let (result, changed) = self.edit_locked(&mut history, change);
        drop(history);
        if changed {
            self.after_change();
        }
        result
    }

    fn edit_locked<R>(&self, history: &mut History, change: impl FnOnce(&mut Patch) -> R) -> (R, bool) {
        let mut patch = self.read(history).0;
        let before = patch.values;
        let result = change(&mut patch);
        let changed = self.apply(history, patch, &before, None);
        if changed {
            self.state_dirty.store(true, Ordering::Release);
        }
        (result, changed)
    }

    /// Replaces the whole sound as one undo step, as if it were preset `preset`.
    pub(super) fn replace(&self, patch: Patch, preset: Option<PresetId>) {
        let mut history = lock(&self.history);
        self.replace_locked(&mut history, patch, preset);
        self.state_dirty.store(true, Ordering::Release);
        drop(history);
        self.after_change();
    }

    /// Replaces the sound with what the background made of sound `sound`: as [`Core::replace`],
    /// but only if that is still the sound, and see [`Core::apart`].
    pub(super) fn replace_made(&self, sound: u64, patch: Patch) -> bool {
        self.apart(sound, |history| {
            self.replace_locked(history, patch, None);
            self.state_dirty.store(true, Ordering::Release);
        })
    }

    /// [`Core::edit`] with something the background made for sound `sound`: only if that is still
    /// the sound, and see [`Core::apart`].
    pub(super) fn edit_made(&self, sound: u64, change: impl FnOnce(&mut Patch)) -> bool {
        self.apart(sound, |history| {
            self.edit_locked(history, change);
        })
    }

    /// Runs `work` if the sound is still `sound`. What it does is an undo step of its own even in
    /// the middle of a drag: the user did not do it with that drag. The drag goes on after it, as
    /// another step.
    fn apart(&self, sound: u64, work: impl FnOnce(&mut History)) -> bool {
        let mut history = lock(&self.history);
        if history.state.sound != sound {
            return false;
        }
        let held = history.gesture.as_mut().map(|g| (std::mem::take(&mut g.explicit), std::mem::take(&mut g.open)));
        history.close(self);
        work(&mut history);
        if let Some((explicit, open)) = held {
            let gesture = history.gather();
            (gesture.explicit, gesture.open) = (explicit, open);
        }
        drop(history);
        self.after_change();
        true
    }

    fn replace_locked(&self, history: &mut History, mut patch: Patch, preset: Option<PresetId>) {
        // A drag still open ends here: what follows is another sound.
        self.finish(history);
        // Now, so that the sound and its origin share their tables.
        clean(&mut patch);
        let (doc, values) = split(patch.clone());
        let origin = Origin { preset, doc: Arc::new(doc), values };
        let before = self.read(history).0.values;
        self.apply(history, patch, &before, Some(Arc::new(origin)));
    }

    /// Replaces the whole sound by the one of a project just opened, and forgets the history and
    /// what the background was still to do for the old one. The project does not need saving.
    pub(super) fn restore(&self, patch: Patch, preset: Option<PresetId>) {
        let mut history = lock(&self.history);
        self.replace_locked(&mut history, patch, preset);
        history.undo.clear();
        history.redo.clear();
        history.nudged = None;
        self.state_dirty.store(false, Ordering::Release);
        let sound = history.state.sound;
        drop(history);
        self.keep_jobs_of(sound);
        self.after_change();
    }

    /// Sound `sound` was written to preset `preset` as `written`, and belongs to it now. What
    /// changed since then counts as modified; if the sound is another one by now, nothing
    /// happens. Not an undo step.
    pub(super) fn mark_saved(&self, preset: PresetId, written: Patch, sound: u64) {
        let (written, values) = split(written);
        let written = Arc::new(written);
        {
            let mut history = lock(&self.history);
            let state = &mut history.state;
            if state.sound != sound {
                return;
            }
            let mut doc = Patch::clone(&state.doc);
            doc.name.clone_from(&written.name);
            doc.category.clone_from(&written.category);
            state.doc = if same(&doc, &written) { Arc::clone(&written) } else { Arc::new(doc) };
            state.origin = Arc::new(Origin { preset: Some(preset), doc: written, values });
        }
        self.state_dirty.store(true, Ordering::Release);
        self.after_change();
    }

    /// Preset `preset` is gone: the sound stays but no longer belongs to it.
    pub(super) fn forget_preset(&self, preset: &PresetId) {
        let mut history = lock(&self.history);
        let origin = &history.state.origin;
        if origin.preset.as_ref() == Some(preset) {
            let origin = Origin { preset: None, doc: Arc::clone(&origin.doc), values: origin.values };
            history.state.origin = Arc::new(origin);
        }
    }

    /// Makes `patch` the sound, noting for undo what it replaces. False if nothing changed.
    ///
    /// `before` is what the values were when `patch` was made. Only those that differ from it are
    /// set: the host may have automated others since, and that must not be undone.
    fn apply(&self, history: &mut History, patch: Patch, before: &Values, origin: Option<Arc<Origin>>) -> bool {
        let (doc, new) = split(patch);
        let changed: Vec<(usize, f64)> =
            new.iter().zip(before).enumerate().filter(|(_, (new, old))| new != old).map(|(i, (new, _))| (i, f64::from(*new))).collect();
        let doc_changed = !same(&doc, &history.state.doc);
        if !doc_changed && changed.is_empty() && origin.is_none() {
            return false;
        }
        history.gather();
        for (i, _) in &changed {
            history.remember(*i, self.params.get(*i));
        }
        if doc_changed {
            history.state.doc = Arc::new(doc);
        }
        if let Some(origin) = origin {
            history.state.origin = origin;
            history.sounds += 1;
            history.state.sound = history.sounds;
        }
        self.publish(&history.state.doc, doc_changed, &changed);
        history.close(self);
        true
    }

    /// What follows every change, once the sound is unlocked.
    fn after_change(&self) {
        self.notify_main_thread();
        self.touch();
    }

    /// Starts a gesture (dragging a point of a curve, say): everything until
    /// [`Core::end_gesture`] makes one undo step.
    pub fn begin_gesture(&self) {
        lock(&self.history).gather().explicit = true;
    }

    pub fn end_gesture(&self) {
        let mut history = lock(&self.history);
        if let Some(gesture) = &mut history.gesture {
            gesture.explicit = false;
        }
        history.close(self);
    }

    /// Closes whatever the editor left open, telling the host that the parameters were let go of.
    /// For a window that closes or hides in the middle of a drag.
    pub fn end_gestures(&self) {
        let mut history = lock(&self.history);
        self.finish(&mut history);
        drop(history);
        self.notify_host();
    }

    fn finish(&self, history: &mut History) {
        if let Some(gesture) = &mut history.gesture {
            gesture.explicit = false;
            for index in gesture.open.drain(..) {
                self.edits.push(&self.params, index, Edit::End);
            }
        }
        history.close(self);
    }

    fn notify_host(&self) {
        if let Some(notify) = lock(&self.host_notifier).as_ref() {
            notify();
        }
    }

    // ---- parameters ---------------------------------------------------------------------------

    /// A parameter change made in the editor, by table index: `Begin` when a control is grabbed,
    /// any number of `Value`s (plain units), `End` when it is let go. Heard at once, reported to
    /// the host as a gesture, and one undo step. Repeated begins and ends are ignored; a `Value`
    /// on its own is a step of its own. Several parameters dragged at once make one step.
    pub fn param_edit(&self, index: usize, edit: Edit) {
        if index >= self.params.len() {
            return;
        }
        {
            let mut history = lock(&self.history);
            let open = history.gesture.as_ref().is_some_and(|g| g.open.contains(&index));
            match edit {
                Edit::Begin if open => return,
                Edit::Begin => history.gather().open.push(index),
                Edit::Value(_) => history.remember(index, self.params.get(index)),
                Edit::End if !open => return,
                Edit::End => history.gather().open.retain(|i| *i != index),
            }
            self.edits.push(&self.params, index, edit);
            history.close(self);
        }
        self.notify_host();
        if index == crate::params::RATE_KEYS {
            self.notify_main_thread();
        }
    }

    /// Sets a parameter from the editor (a click on a switch, a turn of the wheel, a double click
    /// for the default) as one complete gesture.
    pub fn param_set(&self, index: usize, plain: f64) {
        self.param_edit(index, Edit::Begin);
        self.param_edit(index, Edit::Value(plain));
        self.param_edit(index, Edit::End);
    }

    // ---- undo ---------------------------------------------------------------------------------

    pub fn can_undo(&self) -> bool {
        !lock(&self.history).undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !lock(&self.history).redo.is_empty()
    }

    /// Goes back one step; false if there is none. A gesture still open is ended first.
    pub fn undo(&self) -> bool {
        self.step(true)
    }

    /// Goes forward again after an undo; false if there is nothing to redo.
    pub fn redo(&self) -> bool {
        self.step(false)
    }

    fn step(&self, back: bool) -> bool {
        {
            let mut history = lock(&self.history);
            self.finish(&mut history);
            let Some(target) = (if back { history.undo.pop_back() } else { history.redo.pop() }) else { return false };
            let current = Step {
                state: history.state.clone(),
                values: target.values.iter().map(|(i, _)| (*i, self.params.get(*i))).collect(),
            };
            let doc_changed = !same(&target.state.doc, &history.state.doc);
            history.state = target.state;
            history.nudged = None;
            if back {
                history.redo.push(current);
            } else {
                history.undo.push_back(current);
            }
            self.publish(&history.state.doc, doc_changed, &target.values);
            self.state_dirty.store(true, Ordering::Release);
        }
        self.after_change();
        true
    }
}
