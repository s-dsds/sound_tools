//! The folders that the program tells the operations about. Nothing here looks up a user's folders by itself.

use crate::Workspace;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// What the program sets in [`Workspace::places`] at its start.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    /// Songs that were never saved keep their sounds in a folder under this one. Without it they can have none.
    pub cache: Option<PathBuf>,
    /// Folders with sound files: `sample_find` searches them, and `sample_load` takes files from them, and from the
    /// open song. The root folder in this list allows everything. Songs that are opened are followed to sounds there too.
    pub samples: Vec<PathBuf>,
    /// The folders that the person uses, by which a song is opened the next time, if `samples` holds others: a command has
    /// there the folder that it was called in.
    pub used: Option<Vec<PathBuf>>,
    /// Where paths of songs and renders begin that are not absolute, while the open song has no folder yet.
    pub songs: Option<PathBuf>,
    /// The file that the open song is going to have: whoever runs a script says at its start where it is saved in the
    /// end. Until it is saved there, everything that is written for the song goes where this file will be.
    pub home: Option<PathBuf>,
    /// The folder for files of `render`, when it is not the one called "renders" next to the song.
    pub renders: Option<PathBuf>,
    /// Where a song is put aside that a tool closes with unsaved work of the user in it, in a folder of its own for
    /// each. Without it such a song cannot be closed by a tool.
    pub rescue: Option<PathBuf>,
    /// The call that is under way is an assistant's: see [`fence`](super::fence).
    pub(crate) fenced: bool,
    /// The song file that the person opened or saved last, whatever an assistant has opened since.
    pub(crate) own: Option<PathBuf>,
    /// The folders of the open song from before it had the file that it has now: its history knows them.
    pub(super) before: BTreeSet<PathBuf>,
    /// The folder of the open song while it was never saved.
    pub(super) session: Option<PathBuf>,
}

impl Places {
    pub fn new(cache: PathBuf) -> Self {
        Self { cache: Some(cache), ..Self::default() }
    }
}

/// How the names of session folders begin.
pub(super) const SESSION: &str = "unsaved-";

/// The session folder of a song without a file; a name for it is chosen when it is first needed.
pub(super) fn session(ws: &mut Workspace) -> Result<PathBuf, String> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    if let Some(session) = &ws.places.session {
        return Ok(session.clone());
    }
    let Some(cache) = &ws.places.cache else {
        return Err("The song has no file yet, so there is no folder for its sounds. Save it first, then try again.".to_owned());
    };
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
    let (process, count) = (std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    let session = cache.join(format!("{SESSION}{seconds}-{process}-{count}"));
    ws.places.session = Some(session.clone());
    Ok(session)
}

/// The song has a file now.
pub(crate) fn settled(ws: &mut Workspace) {
    (ws.places.home, ws.places.session) = (None, None);
}

/// Another song is open: the next unsaved one gets a folder of its own, and what this one had is not its.
pub(crate) fn end_session(ws: &mut Workspace) {
    ws.places.session = None;
    ws.places.before.clear();
}
