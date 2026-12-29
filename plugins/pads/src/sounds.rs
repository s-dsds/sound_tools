//! The ready-made kits as a host sees them that lists them itself: the cards of the window, in their order. The user's
//! own kits are not among them: the window has no list of those either, it opens them as files from anywhere.

use crate::doc::Document;
use crate::MainThread;
use clack_plugin::prelude::{HostMainThreadHandle, PluginError};
use pads_engine::ReadyKit;
use plugin_kit::sounds::{Shelf, Sound, Sounds};
use std::sync::LazyLock;

/// The kits, and what the document is with each of them.
static KITS: LazyLock<Vec<(ReadyKit, Document)>> =
    LazyLock::new(|| pads_engine::kits::kits().into_iter().map(with_document).collect());

fn with_document(kit: ReadyKit) -> (ReadyKit, Document) {
    let doc = Document::from_ready(&kit);
    (kit, doc)
}

impl Sounds for MainThread<'_> {
    /// Place among the ready-made kits.
    type Id = usize;

    fn shelf(&self) -> &Shelf<usize> {
        &self.shelf
    }

    fn host(&self) -> HostMainThreadHandle<'_> {
        self.host
    }

    fn list(&self) -> Vec<Sound<usize>> {
        let sound = |(id, (kit, _)): (usize, &(ReadyKit, Document))| {
            Sound { id, name: kit.name.to_owned(), group: "Kits".to_owned(), user: false }
        };
        KITS.iter().enumerate().map(sound).collect()
    }

    /// The kit whose pads these are, as in the window; and if they were edited, the one that it is still called after.
    fn current(&self) -> Option<usize> {
        let doc = self.shared.core.doc();
        // Two kits may have the same drums and differ only in their bus: then the name says which.
        let same = |named: bool| KITS.iter().position(|(_, kit)| kit.pads == doc.pads && (!named || kit.kit_name == doc.kit_name));
        same(true).or_else(|| same(false)).or_else(|| KITS.iter().position(|(_, kit)| kit.kit_name == doc.kit_name))
    }

    /// Also if it is the current one: then its room and bus are put back, and nothing changes if they stand as they did.
    fn load(&self, id: &usize) -> Result<(), PluginError> {
        let (kit, _) = KITS.get(*id).ok_or(PluginError::Message("there is no such kit"))?;
        self.shared.core.take_ready_kit(Some(kit));
        Ok(())
    }
}
