//! The user's own rigs: small files (`dsds.rig`) that any of the instruments can read, in one folder for
//! all of them.

use super::library::{file_name, read_file, stem, temp_beside, PresetError, MAX_FILES, UNTITLED};
use super::{lock, Core};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use string_engine::rig::Name;
use string_engine::Board;

const EXTENSION: &str = "rig";

/// One of them, as it is listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnRig {
    pub path: PathBuf,
    pub name: String,
}

fn is_rig_file(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// Reads one; without a name of its own it is called as its file.
fn read(path: &Path) -> Result<Board, PresetError> {
    let mut board = Board::from_json(&read_file(path)?).map_err(PresetError::Format)?;
    if board.rig.name.as_str().trim().is_empty() {
        board.rig.name = Name::new(&stem(path));
    }
    Ok(board)
}

/// Those in `folder`, by name.
pub(super) fn scan(folder: &Path, stop: &dyn Fn() -> bool) -> Vec<OwnRig> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    files.retain(|path| is_rig_file(path));
    files.sort();
    files.truncate(MAX_FILES);
    let read = |path: PathBuf| read(&path).ok().map(|board| OwnRig { name: board.rig.name.as_str().to_owned(), path });
    let mut rigs: Vec<OwnRig> = files.into_iter().take_while(|_| !stop()).filter_map(read).collect();
    rigs.sort_by_cached_key(|rig| rig.name.to_lowercase());
    rigs
}

impl Core {
    /// The user's rigs, by name. Cheap (a shared pointer).
    pub fn own_rigs(&self) -> Arc<Vec<OwnRig>> {
        Arc::clone(&lock(&self.library).rigs)
    }

    /// Where they are saved, if they can be.
    pub fn rig_folder(&self) -> Option<&Path> {
        self.rig_folder.as_deref()
    }

    /// Whether [`Core::save_rig`] would replace one of that name, so that the window can ask first.
    pub fn own_rig_exists(&self, name: &str) -> bool {
        let name = Name::new(name.trim());
        self.own_rigs().iter().any(|rig| rig.name == name.as_str())
    }

    /// Saves the rig with its knobs under a name (at most [`string_engine::rig::graph::NAME`] bytes of it
    /// count), replacing one of the same name.
    pub fn save_rig(&self, name: &str) -> Result<OwnRig, PresetError> {
        let folder = self.rig_folder.as_deref().ok_or(PresetError::NoFolder)?;
        let name = Name::new(name.trim());
        let name = if name.as_str().trim().is_empty() { Name::new(UNTITLED) } else { name };
        let path = self.path_for(folder, name.as_str()).ok_or(PresetError::NotFound)?;
        let mut board = self.board();
        board.rig.name = name;
        std::fs::create_dir_all(folder).map_err(PresetError::Io)?;
        // Through a temporary file, so a failed write leaves the old file whole.
        let temp = temp_beside(&path);
        std::fs::write(&temp, board.to_json()).and_then(|()| std::fs::rename(&temp, &path)).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            PresetError::Io(e)
        })?;
        let rig = OwnRig { path, name: name.as_str().to_owned() };
        self.relist_rig(&rig.path, Some(rig.clone()));
        // It is called so from now on in the sound too.
        self.edit_rig("Name rig", |b| b.rig.name = name);
        Ok(rig)
    }

    /// The file of the listed rig of that name, or a new one that overwrites nothing.
    fn path_for(&self, folder: &Path, name: &str) -> Option<PathBuf> {
        if let Some(rig) = self.own_rigs().iter().find(|rig| rig.name == name) {
            return Some(rig.path.clone());
        }
        let base = file_name(name);
        let numbered = |n: usize| if n == 1 { format!("{base}.{EXTENSION}") } else { format!("{base} {n}.{EXTENSION}") };
        (1..1000).map(|n| folder.join(numbered(n))).find(|path| path.symlink_metadata().is_err())
    }

    /// Reads a rig from a file, without touching the sound.
    pub fn read_rig(&self, path: &Path) -> Result<Board, PresetError> {
        read(path)
    }

    /// Deletes one of the user's rigs. A sound that has it keeps it.
    pub fn delete_rig(&self, path: &Path) -> Result<(), PresetError> {
        // Only what is listed is ours to delete.
        if !self.own_rigs().iter().any(|rig| rig.path == path) {
            return Err(PresetError::NotFound);
        }
        std::fs::remove_file(path).map_err(PresetError::Io)?;
        self.relist_rig(path, None);
        Ok(())
    }

    fn relist_rig(&self, path: &Path, rig: Option<OwnRig>) {
        {
            let mut library = lock(&self.library);
            // A scan that began before does not know of it.
            library.generation += 1;
            let mut rigs: Vec<OwnRig> = library.rigs.iter().filter(|rig| rig.path != path).cloned().collect();
            rigs.extend(rig);
            rigs.sort_by_cached_key(|rig| rig.name.to_lowercase());
            library.rigs = Arc::new(rigs);
        }
        self.touch();
    }
}
