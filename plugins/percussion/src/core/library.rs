//! The sounds to choose from: the factory's, and the user's own files in a folder.

use super::{lock, Core, MAX_STATE_BYTES};
use percussion_engine::presets;
use percussion_engine::{Patch, PatchError};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// Extension of sound files.
pub const EXTENSION: &str = "percussion";
/// The group the user's own sounds are listed in.
pub const YOURS: &str = "Yours";
/// Most files listed, to survive a folder that is something else entirely.
const MAX_FILES: usize = 2000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SoundId {
    /// Index in `percussion_engine::presets::factory()`.
    Factory(usize),
    /// A file.
    File(PathBuf),
}

/// A line of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub id: SoundId,
    pub name: String,
    pub group: String,
}

/// A sound could not be written, read or deleted.
#[derive(Debug)]
pub enum SaveError {
    Io(std::io::Error),
    Format(PatchError),
    /// There is no folder for sounds, or the sound is not the user's.
    NotYours,
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Format(e) => write!(f, "{e}"),
            Self::NotYours => f.write_str("not a sound of your own"),
        }
    }
}

impl std::error::Error for SaveError {}

/// Where the user's sounds are: `$XDG_DATA_HOME/dsds/percussion`, or `~/.local/share/dsds/percussion`.
pub fn user_folder() -> Option<PathBuf> {
    let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let data = absolute("XDG_DATA_HOME").or_else(|| absolute("HOME").map(|home| home.join(".local/share")))?;
    Some(data.join("dsds").join("percussion"))
}

fn read_file(path: &Path) -> Result<Patch, SaveError> {
    // A pipe or device would keep us waiting forever.
    if !std::fs::metadata(path).map_err(SaveError::Io)?.is_file() {
        return Err(SaveError::NotYours);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(MAX_STATE_BYTES).read_to_end(&mut bytes)).map_err(SaveError::Io)?;
    Patch::from_json(&bytes).map_err(SaveError::Format)
}

fn files(folder: &Path) -> Vec<Sound> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let paths = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == EXTENSION));
    let mut sounds: Vec<Sound> = paths
        .take(MAX_FILES)
        .filter_map(|path| Some(Sound { name: read_file(&path).ok()?.name, id: SoundId::File(path), group: YOURS.to_owned() }))
        .collect();
    sounds.sort_by_cached_key(|s| s.name.to_lowercase());
    sounds
}

impl Core {
    /// All sounds, the factory's group by group, then the user's.
    pub fn sounds(&self) -> Arc<Vec<Sound>> {
        Arc::clone(&lock(&self.library))
    }

    /// Reads the user's folder again.
    pub fn rescan(&self) {
        let factory = presets::factory().iter().enumerate();
        let mut sounds: Vec<Sound> =
            factory.map(|(i, p)| Sound { id: SoundId::Factory(i), name: p.name.clone(), group: p.group.clone() }).collect();
        sounds.extend(self.folder.as_deref().map(files).unwrap_or_default());
        let changed = {
            let mut library = lock(&self.library);
            let changed = **library != sounds;
            *library = Arc::new(sounds);
            changed
        };
        if changed {
            self.sounds_changed.store(true, Ordering::Release);
            if let Some(notify) = lock(&self.main_thread_notifier).as_ref() {
                notify();
            }
        }
        self.touch();
    }

    /// The sound with this name in this group.
    pub(super) fn find(&self, name: &str, group: &str) -> Option<SoundId> {
        self.sounds().iter().find(|s| s.name == name && s.group == group).map(|s| s.id.clone())
    }

    pub fn load_sound(&self, id: &SoundId) -> Result<(), SaveError> {
        let patch = match id {
            SoundId::Factory(i) => presets::factory().get(*i).ok_or(SaveError::NotYours)?.clone(),
            SoundId::File(path) => Patch { group: YOURS.to_owned(), ..read_file(path)? },
        };
        self.load_patch(&patch, Some(id.clone()));
        Ok(())
    }

    /// The sound `by` places further down the list, around its ends.
    pub fn step_sound(&self, by: isize) {
        let sounds = self.sounds();
        let now = self.sound_id().and_then(|id| sounds.iter().position(|s| s.id == id));
        let next = match now {
            Some(i) => (i as isize + by).rem_euclid(sounds.len().max(1) as isize) as usize,
            None => 0,
        };
        if let Some(sound) = sounds.get(next) {
            // A file deleted in the meantime: the sound stays.
            let _ = self.load_sound(&sound.id);
        }
    }

    /// Writes the sound to the user's folder under `name`, over an older one of that name.
    pub fn save_sound(&self, name: &str) -> Result<SoundId, SaveError> {
        let folder = self.folder.as_deref().ok_or(SaveError::NotYours)?;
        let mut patch = Patch { name: name.to_owned(), group: YOURS.to_owned(), ..self.patch() };
        patch.sanitize();
        // The name inside the file is the real one; the file's own must only be possible everywhere.
        let file: String = patch.name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect();
        let path = folder.join(format!("{file}.{EXTENSION}"));
        std::fs::create_dir_all(folder).map_err(SaveError::Io)?;
        // Written beside it first: a full disk must not cost the older sound.
        let part = path.with_extension("part");
        std::fs::write(&part, patch.to_json()).and_then(|()| std::fs::rename(&part, &path)).map_err(SaveError::Io)?;
        let id = SoundId::File(path);
        self.saved_as(&patch, id.clone());
        self.rescan();
        Ok(id)
    }

    /// Deletes one of the user's own.
    pub fn delete_sound(&self, id: &SoundId) -> Result<(), SaveError> {
        let SoundId::File(path) = id else { return Err(SaveError::NotYours) };
        if !self.sounds().iter().any(|s| s.id == *id) {
            return Err(SaveError::NotYours);
        }
        std::fs::remove_file(path).map_err(SaveError::Io)?;
        self.rescan();
        Ok(())
    }
}
