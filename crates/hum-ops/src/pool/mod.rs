//! The pool on disk: where the sounds of a song live, and how they come and go.
//!
//! **Where.** A song file keeps its sounds in one folder next to it: `samples` for a file with the usual name
//! `song.hum`, which has a folder of its own, and `NAME-samples` for any other `NAME.hum`, so that several songs can
//! share a folder. A song that was never saved keeps its sounds in a session folder, `unsaved-...` under the cache
//! folder that the program gives in [`Places`], which is `Workspace::places`. In memory the names of all files are absolute; hum-song writes those
//! inside the song's folder relative to it.
//!
//! **Files are never changed and never deleted.** An edit writes a new file under a new name and points the sample at
//! it, so an undo only has to point back. An undone import or edit leaves its file; tidying up is for a later tool.
//!
//! **A song carries its sounds.** Importing copies the file in. Saving copies whatever does not lie with the song
//! yet: the session's sounds at the first save, everything when it is saved under another name.
//!
//! **A song is not followed to sounds elsewhere.** What a song file names outside of its own folders and of those that
//! the person uses is not read when the song is opened, nor copied when it is saved: `elsewhere.rs`.
//!
//! **Assistants stay behind a fence.** The person may name any place. A call that runs in `Workspace::behind_fence`
//! reads only the open song's sounds and renders and the sample folders, and writes only there and in the folder for
//! songs: `fence.rs` has the rule, and docs/hum-assistants.md tells it to people.

pub(crate) mod elsewhere;
pub(crate) mod fence;
mod files;
mod places;
mod sounds;
mod states;
#[cfg(test)]
pub(crate) mod stage;

pub use files::{bring, free_file, sounds_folder};
pub(crate) use files::{copy_whole, plain_name, settle_folder};
pub(crate) use places::{end_session, settled};
pub use places::Places;
pub(crate) use sounds::{check_over, keep, replace, text_of, write_file, Progress};
pub use sounds::{add_sample, free_sample_name, import, marks_of, open, read_file, record, store, write, Import};

use crate::Workspace;
use std::path::{Path, PathBuf};

/// Where renders go, next to the song files in a folder.
pub(crate) fn renders_folder(home: &Path) -> PathBuf {
    home.join("renders")
}

/// The folder for new sounds of the open song, made if it is not there.
pub fn folder(ws: &mut Workspace) -> Result<PathBuf, String> {
    let folder = match ws.file() {
        Some(path) => {
            fence::check_sounds(ws, path)?;
            sounds_folder(path)
        }
        None => places::session(ws)?,
    };
    std::fs::create_dir_all(&folder).map_err(|error| format!("cannot make the folder \"{}\": {error}", folder.display()))?;
    Ok(folder)
}
