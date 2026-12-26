//! The sound and its undo history.
//!
//! Every change the user makes goes through [`Core::edit`], [`Core::edit_rig`], [`Core::param_edit`]
//! or a load, and becomes an undo step. A step remembers what to go back to: the sound without its
//! parameter values, and the values of just the parameters that changed. So undoing an edit leaves
//! alone whatever the host automated in the meantime.
//!
//! The knobs of a box belong to the device that stands there. When another one takes its place, the
//! step keeps all of them, also those that happen to have the same value: by the time of the undo
//! they are turned for something else.

use super::{lock, Core, PresetId};
use plugin_kit::Edit;
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use string_engine::params::{self, box_at, boxed, Values};
use string_engine::patch::Groove;
use string_engine::rig::{BOXES, KNOBS};
use string_engine::{Board, Kind, Patch, Rig};

/// Undo steps kept.
pub const HISTORY: usize = 64;
/// Changes of one thing closer together than this are one undo step (a turn of the wheel).
const NUDGE: Duration = Duration::from_millis(400);

/// The one thing a small change is of. Such changes of the same thing in quick succession make
/// one undo step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nudge {
    /// A parameter, by index.
    Param(usize),
    /// How many steps the pattern in a slot has.
    Length { slot: usize },
    /// A step of the pattern in a slot.
    Step { slot: usize, step: usize },
    /// A cable of the rig, by its place in the list.
    Cable(usize),
    /// Where boxes of the rig stand.
    Boxes,
    /// Where the wheel (0) or the pressure (1) takes what it moves in the rig.
    Hand(usize),
}
/// Most characters of a sound's name or category.
pub(super) const NAME_LEN: usize = 48;

/// What the sound was when it was loaded or saved.
pub(super) struct Origin {
    pub(super) preset: Option<PresetId>,
    pub(super) doc: Arc<Patch>,
    pub(super) values: Values,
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
    /// What was done from here on, for the hint of the undo button; empty if nobody said.
    label: &'static str,
}

/// Changes being gathered into one step.
struct Gesture {
    before: Step,
    /// Opened by [`Core::begin_gesture`], until [`Core::end_gesture`].
    explicit: bool,
    /// What it is all about, if [`Core::nudge`] made it.
    nudge: Option<Nudge>,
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
    /// The one thing the last step changed, if it was just one, and when.
    nudged: Option<(Nudge, Instant)>,
}

/// Brings everything in range, names included. What the instrument does not have stays as the
/// table says, which leaves the sound alone.
pub(super) fn clean(kind: Kind, patch: &mut Patch) {
    patch.kind = kind;
    for (i, (value, p)) in patch.values.iter_mut().zip(params::table(kind)).enumerate() {
        *value = if crate::params::shows(kind, i) { p.spec.sanitize(*value) } else { p.spec.default };
    }
    patch.grooves = patch.grooves.map(Groove::sanitized);
    // Only if it has to be: a patch forgets what has been said to its rig when it gets another one.
    let board = patch.board();
    let tidy = board.sanitized();
    if tidy != board {
        patch.set_board(&tidy);
    }
    clean_name(&mut patch.name);
    clean_name(&mut patch.category);
}

/// Splits a patch into the shared part, with default values, and its values.
pub(super) fn split(kind: Kind, mut patch: Patch) -> (Patch, Values) {
    clean(kind, &mut patch);
    let values = std::mem::replace(&mut patch.values, params::defaults(kind));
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

/// Whether two sounds are the same, leaving out their parameter values.
fn same(a: &Patch, b: &Patch) -> bool {
    std::ptr::eq(a, b) || a.name == b.name && a.category == b.category && a.take == b.take && a.origin == b.origin && a.rig == b.rig && a.grooves == b.grooves
}

/// Whether the same device stands at a place, or nothing in both.
fn same_box(a: &Rig, b: &Rig, place: usize) -> bool {
    a.boxes[place].map(|b| b.device) == b.boxes[place].map(|b| b.device)
}

impl History {
    pub(super) fn new(patch: Patch, preset: Option<PresetId>) -> Self {
        let (doc, values) = split(patch.kind, patch);
        let doc = Arc::new(doc);
        let origin = Arc::new(Origin { preset, doc: Arc::clone(&doc), values });
        Self {
            state: State { doc, origin, sound: 0 }, sounds: 0, undo: VecDeque::new(), redo: Vec::new(), gesture: None,
            nudged: None,
        }
    }

    /// The gesture being gathered, a new one if there is none.
    fn gather(&mut self) -> &mut Gesture {
        let state = &self.state;
        self.gesture.get_or_insert_with(|| Gesture {
            before: Step { state: state.clone(), values: Vec::new(), label: "" }, explicit: false, nudge: None, open: Vec::new(),
        })
    }

    /// Notes what parameter `index` was before the change about to be made.
    fn remember(&mut self, index: usize, value: f64) {
        let before = &mut self.gather().before.values;
        if !before.iter().any(|(i, _)| *i == index) {
            before.push((index, value));
        }
    }

    /// What the step being gathered is called, if nobody said yet.
    pub(super) fn name_step(&mut self, label: &'static str) {
        if let Some(gesture) = self.gesture.as_mut().filter(|g| g.before.label.is_empty()) {
            gesture.before.label = label;
        }
    }

    /// Makes the changes gathered an undo step, unless something still holds the gesture open.
    pub(super) fn close(&mut self, core: &Core) {
        if self.gesture.as_ref().is_some_and(|g| g.explicit || !g.open.is_empty()) {
            return;
        }
        let Some(Gesture { mut before, nudge, .. }) = self.gesture.take() else { return };
        let (was, is) = (before.state.doc.rig, self.state.doc.rig);
        let moved = |i: usize| boxed(i).is_some_and(|(place, _)| !same_box(&was, &is, place));
        before.values.retain(|(i, v)| core.params.get(*i) != *v || moved(*i));
        let state_changed = !Arc::ptr_eq(&before.state.origin, &self.state.origin) || !same(&before.state.doc, &self.state.doc);
        if !state_changed && before.values.is_empty() {
            return;
        }
        let single = match before.values[..] {
            [(index, _)] if !state_changed => Some(Nudge::Param(index)),
            [] => nudge,
            _ => None,
        };
        let now = Instant::now();
        let more = self.redo.is_empty()
            && !self.undo.is_empty()
            && self.nudged.is_some_and(|(last, at)| Some(last) == single && now.duration_since(at) < NUDGE);
        self.nudged = single.map(|what| (what, now));
        self.redo.clear();
        if more {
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

    /// Everything about the sound but its parameter values: the rig, patterns and names. Cheap (a
    /// shared pointer): the editor can call it every frame.
    ///
    /// Its `values` field is NOT the sound's: read [`Core::params`], or use [`Core::patch`].
    pub fn doc(&self) -> Arc<Patch> {
        Arc::clone(&lock(&self.history).state.doc)
    }

    /// The complete sound, parameter values included. A copy.
    pub fn patch(&self) -> Patch {
        self.snapshot().0
    }

    /// The rig with its knobs as they stand now. A copy, cheap enough for every frame.
    pub fn board(&self) -> Board {
        self.patch().board()
    }

    /// The complete sound and its [`Core::sound_id`].
    pub(super) fn snapshot(&self) -> (Patch, u64) {
        self.read(&lock(&self.history))
    }

    /// The same with the history held. That is what keeps the values and the rest of the same
    /// sound: whoever loads another one holds it too.
    pub(super) fn read(&self, history: &History) -> (Patch, u64) {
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

    /// Which sound this is: another number after a preset, the init sound or a project
    /// was loaded, and after an undo or redo across such a load (back to a number it had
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
        self.edit_as(None, "", change)
    }

    /// Changes the rig: `change` gets it with its knobs, may do anything to it, and what makes no sense
    /// is cleared away afterwards. Otherwise as [`Core::edit`]: one undo step, or part of the gesture
    /// that is open ([`Core::begin_gesture`]), heard at once and told to the host. `label` says what it
    /// was, for the undo button: "Remove box".
    ///
    /// Turning a knob of a box is no change of the rig: that is [`Core::param_edit`], as for any knob.
    pub fn edit_rig<R>(&self, label: &'static str, change: impl FnOnce(&mut Board) -> R) -> R {
        self.edit_rig_as(None, label, change)
    }

    /// The same for a small change of `what` alone, as [`Core::nudge`].
    pub fn nudge_rig<R>(&self, what: Nudge, label: &'static str, change: impl FnOnce(&mut Board) -> R) -> R {
        self.edit_rig_as(Some(what), label, change)
    }

    fn edit_rig_as<R>(&self, what: Option<Nudge>, label: &'static str, change: impl FnOnce(&mut Board) -> R) -> R {
        self.edit_as(what, label, |patch| {
            let before = patch.board();
            let mut board = before;
            let result = change(&mut board);
            if board != before {
                patch.set_board(&board);
            }
            result
        })
    }

    /// The same for a small change of `what` alone, such as a notch of the wheel: several in a
    /// row are one undo step.
    pub fn nudge<R>(&self, what: Nudge, change: impl FnOnce(&mut Patch) -> R) -> R {
        self.edit_as(Some(what), "", change)
    }

    fn edit_as<R>(&self, what: Option<Nudge>, label: &'static str, change: impl FnOnce(&mut Patch) -> R) -> R {
        let mut history = lock(&self.history);
        // Inside a gesture it is a part of that like any other.
        if what.is_some() && history.gesture.is_none() {
            history.gather().nudge = what;
        }
        let (result, changed) = self.edit_locked(&mut history, change);
        if changed {
            history.name_step(label);
        }
        // One that changed nothing leaves nothing open.
        history.close(self);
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

    fn replace_locked(&self, history: &mut History, patch: Patch, preset: Option<PresetId>) {
        // A drag still open ends here: what follows is another sound.
        self.finish(history);
        let (doc, values) = split(self.kind, patch.clone());
        let origin = Origin { preset, doc: Arc::new(doc), values };
        let before = self.read(history).0.values;
        self.apply(history, patch, &before, Some(Arc::new(origin)));
        history.close(self);
    }

    /// Replaces the whole sound by the one of a project just opened, and forgets the history. The
    /// project does not need saving.
    pub(super) fn restore(&self, patch: Patch, preset: Option<PresetId>) {
        let mut history = lock(&self.history);
        self.replace_locked(&mut history, patch, preset);
        history.undo.clear();
        history.redo.clear();
        history.nudged = None;
        self.state_dirty.store(false, Ordering::Release);
        drop(history);
        self.after_change();
    }

    /// Sound `sound` was written to preset `preset` as `written`, and belongs to it now. What
    /// changed since then counts as modified; if the sound is another one by now, nothing
    /// happens. Not an undo step.
    pub(super) fn mark_saved(&self, preset: PresetId, written: Patch, sound: u64) {
        let (written, values) = split(self.kind, written);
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

    /// Makes `patch` the sound, noting for undo what it replaces; the caller closes the step. False if
    /// nothing changed.
    ///
    /// `before` is what the values were when `patch` was made. Only those that differ from it are
    /// set: the host may have automated others since, and that must not be undone.
    pub(super) fn apply(&self, history: &mut History, patch: Patch, before: &Values, origin: Option<Arc<Origin>>) -> bool {
        let (doc, new) = split(self.kind, patch);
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
        let was = Arc::clone(&history.state.doc);
        for place in (0..BOXES).filter(|place| !same_box(&was.rig, &doc.rig, *place)) {
            for i in (0..=KNOBS).map(|k| box_at(place, k)) {
                history.remember(i, self.params.get(i));
            }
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
        true
    }

    /// What follows every change, once the sound is unlocked.
    pub(super) fn after_change(&self) {
        self.notify_main_thread();
        self.touch();
    }

    /// Starts a gesture (drawing velocities, say): everything until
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

    pub(super) fn finish(&self, history: &mut History) {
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
        if !self.in_use(index) && !matches!(edit, Edit::End) {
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
        if index == crate::params::RIGHT_KEYS {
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

    /// What an undo takes back, if whoever did it said so: "Remove box".
    pub fn undo_label(&self) -> Option<&'static str> {
        lock(&self.history).undo.back().map(|step| step.label).filter(|label| !label.is_empty())
    }

    /// What a redo does again.
    pub fn redo_label(&self) -> Option<&'static str> {
        lock(&self.history).redo.last().map(|step| step.label).filter(|label| !label.is_empty())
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
                label: target.label,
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
