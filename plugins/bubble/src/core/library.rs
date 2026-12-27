//! The presets: the factory's, and the user's own files in a folder.

use super::{lock, Core, MAX_BYTES};
use bubble_engine::patch::{clean_name, EXTENSION};
use bubble_engine::{factory, Patch, PatchError};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Most files looked at, to survive a folder that is something else entirely.
const MAX_FILES: usize = 2000;

/// Which preset.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PresetId {
    /// Its place in `bubble_engine::factory()`.
    Factory(usize),
    /// A file.
    User(PathBuf),
}

/// A line of the preset browser.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub id: PresetId,
    pub name: String,
    pub category: String,
}

/// A preset could not be written, read or deleted.
#[derive(Debug)]
pub enum PresetError {
    Io(std::io::Error),
    Format(PatchError),
    /// The user has no folder for presets.
    NoFolder,
    /// There is none, or it is the factory's and cannot be deleted.
    NotFound,
}

impl std::fmt::Display for PresetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Format(e) => write!(f, "{e}"),
            Self::NoFolder => f.write_str("there is no folder for presets"),
            Self::NotFound => f.write_str("there is no such preset"),
        }
    }
}

impl std::error::Error for PresetError {}

/// Where the user's presets are: `$XDG_DATA_HOME/dsds/bubble`, or `~/.local/share/dsds/bubble`.
pub fn user_folder() -> Option<PathBuf> {
    let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let data = absolute("XDG_DATA_HOME").or_else(|| absolute("HOME").map(|home| home.join(".local/share")))?;
    Some(data.join("dsds").join("bubble"))
}

/// The complete list: the factory's, then the user's by category and name.
pub(super) fn with_user(mut user: Vec<Preset>) -> Vec<Preset> {
    user.sort_by_cached_key(|p| (p.category.to_lowercase(), p.name.to_lowercase()));
    let line = |(i, p): (usize, &bubble_engine::Preset)| {
        let bubble_engine::Patch { name, category, .. } = p.patch.clone();
        Preset { id: PresetId::Factory(i), name, category }
    };
    factory().iter().enumerate().map(line).chain(user).collect()
}

/// The factory preset called what `patch` is called.
pub(super) fn factory_id(patch: &Patch) -> Option<PresetId> {
    let same = |p: &bubble_engine::Preset| p.patch.name == patch.name && p.patch.category == patch.category;
    factory().iter().position(same).map(PresetId::Factory)
}

pub(super) fn read(id: &PresetId) -> Result<Patch, PresetError> {
    let path = match id {
        PresetId::Factory(i) => return factory().get(*i).map(|p| p.patch.clone()).ok_or(PresetError::NotFound),
        PresetId::User(path) => path,
    };
    // A pipe or device would keep the thread waiting forever.
    if !std::fs::metadata(path).map_err(PresetError::Io)?.is_file() {
        return Err(PresetError::NotFound);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(MAX_BYTES).read_to_end(&mut bytes)).map_err(PresetError::Io)?;
    Patch::from_json(&bytes).map_err(PresetError::Format)
}

/// A file name for a preset called `name`: whatever a file system might refuse or take for a path
/// becomes "_".
fn file_name(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    let safe = safe.trim_matches(|c: char| c == '.' || c.is_whitespace());
    format!("{}.{EXTENSION}", if safe.is_empty() { "Untitled" } else { safe })
}

impl Core {
    /// Every preset. Cheap (a shared pointer).
    pub fn presets(&self) -> Arc<Vec<Preset>> {
        Arc::clone(&lock(&self.presets))
    }

    /// Reads the user's folder if nobody has yet.
    pub fn read_presets_once(&self) {
        if !self.presets_read.load(Ordering::Acquire) {
            self.rescan_presets();
        }
    }

    /// Reads the user's folder again. The window does it when it opens.
    pub fn rescan_presets(&self) {
        self.presets_read.store(true, Ordering::Release);
        let Some(entries) = self.folder.as_deref().and_then(|f| std::fs::read_dir(f).ok()) else { return };
        let ours = |p: &PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
        let files = entries.flatten().map(|e| e.path()).filter(ours).take(MAX_FILES);
        let line = |path: PathBuf| {
            let id = PresetId::User(path);
            read(&id).ok().map(|patch| Preset { id, name: patch.name, category: patch.category })
        };
        let list = with_user(files.filter_map(line).collect());
        let changed = {
            let mut presets = lock(&self.presets);
            let changed = **presets != list;
            *presets = Arc::new(list);
            changed
        };
        if changed {
            self.presets_changed.store(true, Ordering::Release);
            if let Some(notify) = lock(&self.main_thread_notifier).as_ref() {
                notify();
            }
        }
        self.touch();
    }

    /// Whether [`Core::save_preset`] would replace a file.
    pub fn preset_exists(&self, name: &str) -> bool {
        self.folder.as_deref().is_some_and(|f| f.join(file_name(&clean_name(name))).exists())
    }

    /// Saves the sound as the user's preset `name`, replacing one whose file has the same name.
    pub fn save_preset(&self, name: &str) -> Result<PresetId, PresetError> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let folder = self.folder.as_deref().ok_or(PresetError::NoFolder)?;
        let mut patch = self.patch();
        patch.name = clean_name(name);
        if patch.name.is_empty() {
            patch.name = "Untitled".into();
        }
        patch.category = "User".into();
        let path = folder.join(file_name(&patch.name));
        std::fs::create_dir_all(folder).map_err(PresetError::Io)?;
        // Through a temporary file, so a failed write leaves the old one whole.
        let temp = folder.join(format!(".{}-{}.tmp", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        std::fs::write(&temp, patch.to_json()).and_then(|()| std::fs::rename(&temp, &path)).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            PresetError::Io(e)
        })?;
        let id = PresetId::User(path);
        self.mark_saved(&patch, id.clone());
        self.rescan_presets();
        Ok(id)
    }

    /// Deletes one of the user's presets. The sound playing stays, even if it came from it.
    pub fn delete_preset(&self, id: &PresetId) -> Result<(), PresetError> {
        // Only what the list has: a file from elsewhere is not ours to delete.
        let listed = self.presets().iter().any(|p| p.id == *id);
        match id {
            PresetId::User(path) if listed && inside(path, self.folder.as_deref()) => {
                std::fs::remove_file(path).map_err(PresetError::Io)?;
            }
            _ => return Err(PresetError::NotFound),
        }
        self.rescan_presets();
        Ok(())
    }
}

fn inside(path: &Path, folder: Option<&Path>) -> bool {
    path.parent().is_some_and(|p| Some(p) == folder)
}
