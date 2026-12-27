//! The factory patches.

use crate::patch::Patch;
use std::sync::LazyLock;

static PATCHES: LazyLock<Vec<Patch>> = LazyLock::new(|| vec![Patch::init()]);

/// Every factory patch, the init patch first. Built on first use, not for the audio thread.
pub fn factory_patches() -> &'static [Patch] {
    &PATCHES
}
