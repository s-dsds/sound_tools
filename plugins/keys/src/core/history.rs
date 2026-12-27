//! The sound and its undo history.
//!
//! A sound is its parameter values and its name. Every change the user makes goes through
//! [`Core::param_edit`] or a load, and becomes an undo step. A step remembers what to go back to: the name
//! and where the sound came from, and the values of just the parameters that changed. So undoing leaves
//! alone whatever the host automated in the meantime.

use super::{lock, Core, PresetId};
use keys_engine::params::Values;
use keys_engine::Patch;
use plugin_kit::Edit;
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Undo steps kept.
pub const HISTORY: usize = 64;
/// Changes of one parameter closer together than this are one undo step (a turn of the wheel).
const NUDGE: Duration = Duration::from_millis(400);
/// Most characters of a sound's name or category.
pub(super) const NAME_LEN: usize = 48;

/// What the sound was when it was loaded or saved.
struct Origin {
    preset: Option<PresetId>,
    values: Values,
}

/// The sound at some moment, apart from its parameter values.
#[derive(Clone)]
struct State {
    name: String,
    category: String,
    origin: Arc<Origin>,
    /// Which loaded sound this is an edit of: see [`Core::sound_id`].
    sound: u64,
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
    /// Parameters the editor is dragging: the host heard their Begin and not yet their End.
    open: Vec<usize>,
}

pub(super) struct History {
    state: State,
    /// Sounds loaded so far, for the next one's id.
    sounds: u64,
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    gesture: Option<Gesture>,
    /// The parameter the last step changed, if it changed just one, and when.
    nudged: Option<(usize, Instant)>,
}

/// Brings everything in range, names included.
fn clean(patch: &mut Patch) {
    patch.sanitize();
    clean_name(&mut patch.name);
    clean_name(&mut patch.category);
}

pub(super) fn clean_name(name: &mut String) {
    if name.chars().any(char::is_control) || name.chars().count() > NAME_LEN {
        *name = name.chars().filter(|c| !c.is_control()).take(NAME_LEN).collect();
    }
}

impl History {
    pub(super) fn new(patch: Patch, preset: Option<PresetId>) -> Self {
        let origin = Arc::new(Origin { preset, values: patch.values });
        let state = State { name: patch.name, category: patch.category, origin, sound: 0 };
        Self { state, sounds: 0, undo: VecDeque::new(), redo: Vec::new(), gesture: None, nudged: None }
    }

    /// The gesture being gathered, a new one if there is none.
    fn gather(&mut self) -> &mut Gesture {
        let state = &self.state;
        self.gesture.get_or_insert_with(|| Gesture { before: Step { state: state.clone(), values: Vec::new() }, open: Vec::new() })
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
        if self.gesture.as_ref().is_some_and(|g| !g.open.is_empty()) {
            return;
        }
        let Some(Gesture { mut before, .. }) = self.gesture.take() else { return };
        before.values.retain(|(i, v)| core.params.get(*i) != *v);
        let loaded = !Arc::ptr_eq(&before.state.origin, &self.state.origin);
        if !loaded && before.values.is_empty() {
            return;
        }
        let single = match before.values[..] {
            [(index, _)] if !loaded => Some(index),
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

    /// Name and category of the sound.
    pub fn title(&self) -> (String, String) {
        let history = lock(&self.history);
        (history.state.name.clone(), history.state.category.clone())
    }

    /// The complete sound. A copy.
    pub fn patch(&self) -> Patch {
        self.snapshot().0
    }

    /// The complete sound and its [`Core::sound_id`]. The history is held meanwhile: whoever loads another
    /// sound holds it too, so name and values belong together.
    pub(super) fn snapshot(&self) -> (Patch, u64) {
        let history = lock(&self.history);
        let mut patch = Patch::named(&history.state.name, &history.state.category);
        crate::params::read(&self.params, &mut patch.values);
        (patch, history.state.sound)
    }

    /// Whether the sound differs from the preset it came from (or from how it was last saved). Cheap
    /// enough to ask every frame.
    pub fn is_modified(&self) -> bool {
        let origin = Arc::clone(&lock(&self.history).state.origin);
        origin.values.iter().enumerate().any(|(i, v)| self.params.get(i) as f32 != *v)
    }

    /// The preset the sound came from, if it came from one.
    pub fn preset(&self) -> Option<PresetId> {
        lock(&self.history).state.origin.preset.clone()
    }

    /// Which sound this is: another number after a preset or a project was loaded, and after an undo or
    /// redo across such a load (back to a number it had before). Edits and saving keep it.
    pub fn sound_id(&self) -> u64 {
        lock(&self.history).state.sound
    }

    // ---- changing -----------------------------------------------------------------------------

    /// Replaces the whole sound as one undo step, as if it were preset `preset`.
    pub(super) fn replace(&self, patch: Patch, preset: Option<PresetId>) {
        let mut history = lock(&self.history);
        self.replace_locked(&mut history, patch, preset);
        self.state_dirty.store(true, Ordering::Release);
        drop(history);
        self.after_change();
    }

    fn replace_locked(&self, history: &mut History, mut patch: Patch, preset: Option<PresetId>) {
        // A drag still open ends here: what follows is another sound.
        self.finish(history);
        clean(&mut patch);
        let changed: Vec<(usize, f64)> =
            patch.values.iter().enumerate().map(|(i, v)| (i, f64::from(*v))).filter(|(i, v)| self.params.get(*i) != *v).collect();
        history.gather();
        for (i, _) in &changed {
            history.remember(*i, self.params.get(*i));
        }
        history.sounds += 1;
        let origin = Arc::new(Origin { preset, values: patch.values });
        history.state = State { name: patch.name, category: patch.category, origin, sound: history.sounds };
        self.publish(&changed);
        history.close(self);
    }

    /// Replaces the whole sound by the one of a project just opened, and forgets the history. The project
    /// does not need saving.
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

    /// Sound `sound` was written to preset `preset` as `written`, and belongs to it now. What changed since
    /// then counts as modified; if the sound is another one by now, nothing happens. Not an undo step.
    pub(super) fn mark_saved(&self, preset: PresetId, written: Patch, sound: u64) {
        {
            let mut history = lock(&self.history);
            let state = &mut history.state;
            if state.sound != sound {
                return;
            }
            (state.name, state.category) = (written.name, written.category);
            state.origin = Arc::new(Origin { preset: Some(preset), values: written.values });
        }
        self.state_dirty.store(true, Ordering::Release);
        self.after_change();
    }

    /// Preset `preset` is gone: the sound stays but no longer belongs to it.
    pub(super) fn forget_preset(&self, preset: &PresetId) {
        let mut history = lock(&self.history);
        let origin = &history.state.origin;
        if origin.preset.as_ref() == Some(preset) {
            history.state.origin = Arc::new(Origin { preset: None, values: origin.values });
        }
    }

    /// What follows every change, once the sound is unlocked.
    fn after_change(&self) {
        self.notify_main_thread();
        self.touch();
    }

    /// Closes whatever the editor left open, telling the host that the parameters were let go of. For a
    /// window that closes or hides in the middle of a drag.
    pub fn end_gestures(&self) {
        let mut history = lock(&self.history);
        self.finish(&mut history);
        drop(history);
        self.notify_host();
    }

    fn finish(&self, history: &mut History) {
        if let Some(gesture) = &mut history.gesture {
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

    /// A parameter change made in the editor, by table index: `Begin` when a control is grabbed, any number
    /// of `Value`s (plain units), `End` when it is let go. Heard at once, reported to the host as a gesture,
    /// and one undo step. Repeated begins and ends are ignored; a `Value` on its own is a step of its own.
    /// Several parameters dragged at once make one step.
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
    }

    /// Sets a parameter from the editor (a click on a switch, a turn of the wheel, a double click for the
    /// default) as one complete gesture.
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
            let values = target.values.iter().map(|(i, _)| (*i, self.params.get(*i))).collect();
            let current = Step { state: std::mem::replace(&mut history.state, target.state), values };
            history.nudged = None;
            if back {
                history.redo.push(current);
            } else {
                history.undo.push_back(current);
            }
            self.publish(&target.values);
            self.state_dirty.store(true, Ordering::Release);
        }
        self.after_change();
        true
    }
}
