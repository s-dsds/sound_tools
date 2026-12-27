//! The takes of a sound: the same playing, recorded another way. Whoever likes one stays in it: factory
//! sounds come in the take one is in, one's own as they were saved.

use super::history::{split, Origin};
use super::{lock, Core, PresetError, PresetId};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use string_engine::{factory_patches, factory_take, takes, Patch};

impl Core {
    /// Which take the sound is in, by its place in `Kind::takes`; None if there is no other one to go to.
    pub fn take(&self) -> Option<usize> {
        let doc = self.doc();
        let known = self.kind.takes().len() > 1 && takes::origin(&doc).is_some();
        known.then_some(usize::from(doc.take))
    }

    /// Goes to another take of the same sound while it plays, as one undo step: what has been changed by hand
    /// stays changed. False if there is nothing to change.
    ///
    /// A factory sound is then that of the other take, and no more modified than before; one's own is
    /// modified, as the file says something else.
    pub fn set_take(&self, take: usize) -> bool {
        let mut history = lock(&self.history);
        let patch = self.read(&history).0;
        let Some(other) = patch.in_take(take).filter(|_| usize::from(patch.take) != take) else { return false };
        self.liked.store(take, Ordering::Relaxed);
        // A drag still open ends here.
        self.finish(&mut history);
        let origin = Arc::clone(&history.state.origin);
        self.apply(&mut history, other, &patch.values, None);
        let mut was = Patch::clone(&origin.doc);
        was.values = origin.values;
        if let Some(was) = was.in_take(take).filter(|_| !matches!(origin.preset, Some(PresetId::User(_)))) {
            let (doc, values) = split(self.kind, was);
            history.state.origin = Arc::new(Origin { preset: origin.preset.clone(), doc: Arc::new(doc), values });
        }
        history.name_step("Take");
        history.close(self);
        self.state_dirty.store(true, Ordering::Release);
        drop(history);
        self.after_change();
        true
    }

    /// Loads factory sound `index` in take `take` as one undo step: a click on the preset by somebody who is in that
    /// take. The sound stays as it is if there is no such one.
    pub fn load_take(&self, index: usize, take: usize) -> Result<(), PresetError> {
        if index >= factory_patches(self.kind).len() || take >= self.kind.takes().len().max(1) {
            return Err(PresetError::NotFound);
        }
        self.liked.store(take, Ordering::Relaxed);
        self.replace(factory_take(self.kind, index, take).clone(), Some(PresetId::Factory(index)));
        Ok(())
    }

    /// The take that one is in, for the next sound.
    pub(super) fn liked(&self) -> usize {
        // One's own sounds are as they were saved: they do not say what is liked.
        if !matches!(self.preset(), Some(PresetId::User(_))) {
            self.liked.store(self.doc().take.into(), Ordering::Relaxed);
        }
        self.liked.load(Ordering::Relaxed)
    }

    /// Factory sound `index` in the take that one is in.
    pub(super) fn factory_sound(&self, index: usize) -> Option<Patch> {
        let take = self.liked();
        (index < factory_patches(self.kind).len()).then(|| factory_take(self.kind, index, take).clone())
    }
}
