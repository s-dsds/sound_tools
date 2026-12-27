//! The sound being edited: its name, what it was loaded from, and undo.
//!
//! A step remembers only the values that changed, so undoing leaves alone what the host automated
//! in the meantime.

use super::{library, lock, Core, PresetId};
use bubble_engine::params::PARAMS;
use bubble_engine::{Patch, Values};
use plugin_kit::Edit;
use std::sync::atomic::Ordering;

/// Undo steps kept.
pub const HISTORY: usize = 100;

#[derive(Clone, Debug, PartialEq)]
struct Name {
    name: String,
    category: String,
    preset: Option<PresetId>,
    /// As loaded or saved, to tell whether anything was changed since.
    origin: Values,
}

struct Step {
    /// What it was called, if that changed as well.
    name: Option<Name>,
    values: Vec<(usize, f64)>,
}

pub(super) struct Sound {
    name: Name,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Parameters in the hand, and what they were when they were taken.
    open: Vec<(usize, f64)>,
}

impl Sound {
    pub fn new(patch: &Patch, preset: Option<PresetId>) -> Self {
        let name = Name { name: patch.name.clone(), category: patch.category.clone(), preset, origin: patch.values };
        Self { name, undo: Vec::new(), redo: Vec::new(), open: Vec::new() }
    }

    fn push(&mut self, step: Step) {
        if self.undo.len() >= HISTORY {
            self.undo.remove(0);
        }
        self.undo.push(step);
        self.redo.clear();
    }
}

impl Core {
    /// The sound with its current values.
    pub fn patch(&self) -> Patch {
        let sound = lock(&self.sound);
        Patch { name: sound.name.name.clone(), category: sound.name.category.clone(), values: self.values() }
    }

    fn values(&self) -> Values {
        let mut values = [0.0; PARAMS];
        crate::params::read(&self.params, &mut values);
        values
    }

    /// Name and category, and whether the sound is still as it was loaded or saved.
    pub fn title(&self) -> (String, String, bool) {
        let values = self.values();
        let sound = lock(&self.sound);
        (sound.name.name.clone(), sound.name.category.clone(), sound.name.origin == values)
    }

    /// The preset the sound came from.
    pub fn preset(&self) -> Option<PresetId> {
        lock(&self.sound).name.preset.clone()
    }

    /// Changes a parameter from the editor: Begin, any number of values, End. All of it is one step
    /// for undo and one gesture for the host.
    pub fn param_edit(&self, index: usize, edit: Edit) {
        let before = self.params.get(index);
        self.edits.push(&self.params, index, edit);
        let mut stepped = false;
        {
            let mut sound = lock(&self.sound);
            match edit {
                Edit::Begin => sound.open.push((index, before)),
                Edit::Value(_) => {}
                Edit::End => {
                    if let Some(place) = sound.open.iter().position(|(i, _)| *i == index) {
                        let (_, old) = sound.open.remove(place);
                        if old != before {
                            sound.push(Step { name: None, values: vec![(index, old)] });
                            stepped = true;
                        }
                    }
                }
            }
        }
        if stepped {
            self.touch();
        }
        if let Some(notify) = lock(&self.host_notifier).as_ref() {
            notify();
        }
    }

    /// Sets a parameter from the editor in one go.
    pub fn param_set(&self, index: usize, value: f64) {
        self.param_edit(index, Edit::Begin);
        self.param_edit(index, Edit::Value(value));
        self.param_edit(index, Edit::End);
    }

    /// Ends whatever is in the hand: its window is gone.
    pub fn end_gestures(&self) {
        let open: Vec<usize> = lock(&self.sound).open.iter().map(|(i, _)| *i).collect();
        open.into_iter().for_each(|i| self.param_edit(i, Edit::End));
    }

    /// Sets every value at once, as far as the audio thread can see.
    pub(super) fn set_all(&self, values: &Values) {
        {
            let _changing = lock(&self.changing);
            for (i, v) in values.iter().enumerate() {
                self.params.set(i, f64::from(*v));
            }
        }
        self.tell_host();
    }

    fn tell_host(&self) {
        self.values_changed.store(true, Ordering::Release);
        self.state_dirty.store(true, Ordering::Release);
        // The host may only be told things on its main thread.
        if let Some(notify) = lock(&self.main_thread_notifier).as_ref() {
            notify();
        }
    }

    /// Loads a sound as one undo step.
    pub fn load_patch(&self, patch: &Patch, preset: Option<PresetId>) {
        self.end_gestures();
        {
            let mut sound = lock(&self.sound);
            let values = patch.values.iter().enumerate().map(|(i, v)| (i, self.params.get(i), f64::from(*v)));
            let changed = values.filter(|(_, old, new)| old != new).map(|(i, old, _)| (i, old)).collect();
            let name = Name { name: patch.name.clone(), category: patch.category.clone(), preset, origin: patch.values };
            let old = std::mem::replace(&mut sound.name, name);
            sound.push(Step { name: Some(old), values: changed });
        }
        self.set_all(&patch.values);
        self.touch();
    }

    /// The sound now is the preset saved as `patch`.
    pub(super) fn mark_saved(&self, patch: &Patch, id: PresetId) {
        lock(&self.sound).name =
            Name { name: patch.name.clone(), category: patch.category.clone(), preset: Some(id), origin: patch.values };
        self.tell_host();
        self.touch();
    }

    pub fn can_undo(&self) -> bool {
        !lock(&self.sound).undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !lock(&self.sound).redo.is_empty()
    }

    pub fn undo(&self) {
        self.go(true);
    }

    pub fn redo(&self) {
        self.go(false);
    }

    fn go(&self, back: bool) {
        self.end_gestures();
        {
            let mut sound = lock(&self.sound);
            let Some(step) = (if back { sound.undo.pop() } else { sound.redo.pop() }) else { return };
            let now = step.values.iter().map(|(i, _)| (*i, self.params.get(*i))).collect();
            let name = step.name.map(|name| std::mem::replace(&mut sound.name, name));
            let other = Step { name, values: now };
            if back { sound.redo.push(other) } else { sound.undo.push(other) }
            let _changing = lock(&self.changing);
            step.values.iter().for_each(|(i, v)| self.params.set(*i, *v));
        }
        self.tell_host();
        self.touch();
    }

    /// Loads the preset `by` places further in the list, round its ends.
    pub fn step_preset(&self, by: isize) {
        let list = self.presets();
        let here = self.preset().and_then(|id| list.iter().position(|p| p.id == id));
        let mut at = here.map_or(if by > 0 { -1 } else { 0 }, |i| i as isize);
        // A file that is gone or damaged is passed over.
        for _ in 0..list.len() {
            at = (at + by).rem_euclid(list.len() as isize);
            if self.load_preset(&list[at as usize].id).is_ok() {
                return;
            }
        }
    }

    /// Loads a preset as one undo step. On an error the sound stays as it is.
    pub fn load_preset(&self, id: &PresetId) -> Result<(), super::PresetError> {
        let patch = library::read(id)?;
        self.load_patch(&patch, Some(id.clone()));
        Ok(())
    }
}
