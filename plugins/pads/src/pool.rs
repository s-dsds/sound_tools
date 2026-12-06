//! The decoded samples the kit plays, by file path.
//!
//! Plain data: the [`core`](crate::core) decides what goes in and out, and decodes the files on
//! background threads.

use sample_kit::{Peaks, SampleData};
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where a file is in its loading.
#[derive(Clone)]
pub enum SampleStatus {
    /// Being decoded in the background; layers playing it are silent until it is ready.
    Loading,
    /// Decoded, with its drawing pyramid.
    Ready { data: Arc<SampleData>, peaks: Arc<Peaks> },
    /// Could not be decoded (missing, unreadable, not audio); layers playing it stay silent. The
    /// message says why, in plain words.
    Failed(String),
}

impl SampleStatus {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready { .. })
    }

    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    /// The decoded audio, once ready.
    pub fn data(&self) -> Option<&Arc<SampleData>> {
        match self {
            Self::Ready { data, .. } => Some(data),
            _ => None,
        }
    }
}

impl fmt::Debug for SampleStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Loading => f.write_str("Loading"),
            Self::Ready { data, .. } => write!(f, "Ready({} frames at {} Hz)", data.frames(), data.sample_rate()),
            Self::Failed(why) => f.debug_tuple("Failed").field(why).finish(),
        }
    }
}

/// Every file the kit (or its undo history) refers to, decoded or on its way.
#[derive(Default)]
pub struct SamplePool {
    entries: HashMap<PathBuf, SampleStatus>,
}

impl SamplePool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, path: &Path) -> Option<&SampleStatus> {
        self.entries.get(path)
    }

    /// The decoded audio of `path`, if it is ready.
    pub fn data(&self, path: &Path) -> Option<Arc<SampleData>> {
        self.entries.get(path).and_then(SampleStatus::data).cloned()
    }

    /// Sets the status of `path`, returning the one it replaces.
    pub fn insert(&mut self, path: PathBuf, status: SampleStatus) -> Option<SampleStatus> {
        self.entries.insert(path, status)
    }

    pub fn remove(&mut self, path: &Path) -> Option<SampleStatus> {
        self.entries.remove(path)
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.entries.contains_key(path)
    }

    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.entries.keys().map(PathBuf::as_path)
    }

    /// Whether any file is still being decoded.
    pub fn is_loading(&self) -> bool {
        self.entries.values().any(SampleStatus::is_loading)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
