//! The sound's name, where it came from, and undo.
//!
//! A step remembers what to go back to: the name, and the values of just the parameters the user
//! changed. So undoing an edit leaves alone what the host automated in the meantime.

use super::{lock, Core, SoundId};
use crate::params;
use plugin_kit::Edit;
use percussion_engine::params::Values;
use percussion_engine::Patch;
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// Undo steps kept.
pub const HISTORY: usize = 64;
/// Changes of one parameter closer together than this are one step (a turn of the wheel).
const NUDGE: Duration = Duration::from_millis(400);

/// What the sound is called and what it was when it was loaded or saved.
#[derive(Clone)]
struct Origin {
    name: String,
    group: String,
    id: Option<SoundId>,
    values: Values,
}

struct Step {
    origin: Origin,
    /// Parameter index and value.
    values: Vec<(usize, f64)>,
}

pub(super) struct History {
    origin: Origin,
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    /// What the parameters moved by the drag going on were before it, and those still held.
    moved: Vec<(usize, f64)>,
    open: Vec<usize>,
    nudged: Option<(usize, Instant)>,
}

impl History {
    pub(super) fn new(patch: &Patch, id: Option<SoundId>) -> Self {
        let origin = Origin { name: patch.name.clone(), group: patch.group.clone(), id, values: patch.values };
        Self { origin, undo: VecDeque::new(), redo: Vec::new(), moved: Vec::new(), open: Vec::new(), nudged: None }
    }

    fn push(&mut self, step: Step) {
        self.redo.clear();
        self.undo.push_back(step);
        if self.undo.len() > HISTORY {
            self.undo.pop_front();
        }
    }

    /// Makes what was moved a step, unless something is still held.
    fn close(&mut self, core: &Core) {
        if !self.open.is_empty() {
            return;
        }
        let mut values = std::mem::take(&mut self.moved);
        values.retain(|(i, v)| core.params.get(*i) != *v);
        if values.is_empty() {
            return;
        }
        let single = if let [(index, _)] = values[..] { Some(index) } else { None };
        let now = Instant::now();
        let again = self.redo.is_empty()
            && !self.undo.is_empty()
            && self.nudged.is_some_and(|(index, at)| Some(index) == single && now.duration_since(at) < NUDGE);
        self.nudged = single.map(|index| (index, now));
        if !again {
            let origin = self.origin.clone();
            self.push(Step { origin, values });
        }
    }
}

impl Core {
    /// The complete sound. A copy.
    pub fn patch(&self) -> Patch {
        let history = lock(&self.history);
        Patch { name: history.origin.name.clone(), group: history.origin.group.clone(), values: params::read(&self.params) }
    }

    pub fn name(&self) -> String {
        lock(&self.history).origin.name.clone()
    }

    /// The sound of the list this one came from.
    pub fn sound_id(&self) -> Option<SoundId> {
        lock(&self.history).origin.id.clone()
    }

    /// Whether the sound differs from the one it came from.
    pub fn is_modified(&self) -> bool {
        lock(&self.history).origin.values != params::read(&self.params)
    }

    /// A parameter change made in the editor: applies it, reports it to the host, and makes the
    /// whole drag one undo step.
    pub fn param_edit(&self, index: usize, edit: Edit) {
        {
            let mut history = lock(&self.history);
            match edit {
                Edit::Begin => history.open.push(index),
                Edit::Value(_) => {
                    if !history.moved.iter().any(|(i, _)| *i == index) {
                        history.moved.push((index, self.params.get(index)));
                    }
                }
                Edit::End => {}
            }
            self.edits.push(&self.params, index, edit);
            if edit == Edit::End {
                history.open.retain(|i| *i != index);
                history.close(self);
            }
        }
        if let Some(notify) = lock(&self.host_notifier).as_ref() {
            notify();
        }
    }

    /// Sets parameters from the editor as one complete gesture and one step.
    pub fn params_set(&self, values: &[(usize, f64)]) {
        values.iter().for_each(|(i, _)| self.param_edit(*i, Edit::Begin));
        values.iter().for_each(|(i, v)| self.param_edit(*i, Edit::Value(*v)));
        values.iter().for_each(|(i, _)| self.param_edit(*i, Edit::End));
    }

    pub fn param_set(&self, index: usize, plain: f64) {
        self.params_set(&[(index, plain)]);
    }

    /// Ends every drag, for a window that goes away in the middle of one.
    pub fn end_gestures(&self) {
        let open = lock(&self.history).open.clone();
        open.into_iter().for_each(|i| self.param_edit(i, Edit::End));
    }

    /// Replaces the whole sound as one step.
    pub fn load_patch(&self, patch: &Patch, id: Option<SoundId>) {
        self.end_gestures();
        let mut history = lock(&self.history);
        let origin = std::mem::replace(&mut history.origin, History::new(patch, id).origin);
        let values = self.replace(&patch.values);
        history.nudged = None;
        history.push(Step { origin, values });
        drop(history);
        self.replaced(true);
    }

    /// The same for a project just opened, which has no history and needs no saving.
    pub(super) fn restore(&self, patch: &Patch, id: Option<SoundId>) {
        self.end_gestures();
        let mut history = lock(&self.history);
        *history = History::new(patch, id);
        self.replace(&patch.values);
        self.state_dirty.store(false, Ordering::Release);
        drop(history);
        self.replaced(false);
    }

    /// Sets every value and tells which ones changed, and what they were.
    fn replace(&self, values: &Values) -> Vec<(usize, f64)> {
        let before: Vec<f64> = (0..values.len()).map(|i| self.params.get(i)).collect();
        values.iter().enumerate().for_each(|(i, v)| self.params.set(i, f64::from(*v)));
        before.into_iter().enumerate().filter(|(i, v)| self.params.get(*i) != *v).collect()
    }

    /// The sound as it is belongs to `id` now, under this name.
    pub(super) fn saved_as(&self, patch: &Patch, id: SoundId) {
        lock(&self.history).origin = History::new(patch, Some(id)).origin;
        self.replaced(true);
    }

    pub fn can_undo(&self) -> bool {
        !lock(&self.history).undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !lock(&self.history).redo.is_empty()
    }

    pub fn undo(&self) -> bool {
        self.travel(|h| h.undo.pop_back(), |h, step| h.redo.push(step))
    }

    pub fn redo(&self) -> bool {
        self.travel(|h| h.redo.pop(), |h, step| h.undo.push_back(step))
    }

    fn travel(&self, take: impl Fn(&mut History) -> Option<Step>, give: impl Fn(&mut History, Step)) -> bool {
        self.end_gestures();
        let mut history = lock(&self.history);
        let Some(step) = take(&mut history) else { return false };
        let values = step.values.iter().map(|(i, _)| (*i, self.params.get(*i))).collect();
        step.values.iter().for_each(|(i, v)| self.params.set(*i, *v));
        let origin = std::mem::replace(&mut history.origin, step.origin);
        history.nudged = None;
        give(&mut history, Step { origin, values });
        drop(history);
        self.replaced(true);
        true
    }
}
