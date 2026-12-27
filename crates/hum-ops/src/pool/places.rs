//! The folders that the program tells the operations about. Nothing here looks up a user's folders by itself.

use crate::Workspace;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    /// Songs that were never saved keep their sounds in a folder under this one. Without it they can have none.
    pub cache: Option<PathBuf>,
    /// Folders with sound files: `sample_find` searches them, and assistants may load files from them, from the
    /// song's own folder and from nowhere else. The root folder in this list allows everything.
    pub samples: Vec<PathBuf>,
    /// Where paths of songs and renders begin that are not absolute, while the open song has no folder yet.
    pub songs: Option<PathBuf>,
    /// The folder of the open song while it was never saved.
    pub(super) session: Option<PathBuf>,
}

thread_local! {
    /// Belongs into the workspace, and is asked for as if it were there. A workspace never leaves its thread, so
    /// one for each thread is the same thing as long as a thread has one workspace.
    static PLACES: RefCell<Places> = RefCell::default();
}

pub fn places(_ws: &Workspace) -> Places {
    PLACES.with_borrow(Clone::clone)
}

/// For the program at its start, and for tests.
pub fn set_places(_ws: &mut Workspace, places: Places) {
    PLACES.set(places);
}

impl Places {
    pub fn new(cache: PathBuf) -> Self {
        Self { cache: Some(cache), ..Self::default() }
    }
}

/// The session folder of a song without a file; a name for it is chosen when it is first needed.
pub(super) fn session(ws: &mut Workspace) -> Result<PathBuf, String> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let mut places = places(ws);
    if let Some(session) = places.session {
        return Ok(session);
    }
    let Some(cache) = &places.cache else {
        return Err("The song has no file yet, so there is no folder for its sounds. Save it first, then try again.".to_owned());
    };
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
    let (process, count) = (std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    let session = cache.join(format!("unsaved-{seconds}-{process}-{count}"));
    places.session = Some(session.clone());
    set_places(ws, places);
    Ok(session)
}

/// Another song is open, or this one has a file now: the next unsaved one gets a folder of its own.
pub(crate) fn end_session(ws: &mut Workspace) {
    let mut places = places(ws);
    places.session = None;
    set_places(ws, places);
}
