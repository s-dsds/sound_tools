//! A song that was kept because what was not saved of it would have been lost: a note beside it says that it is a copy,
//! and of what.

use super::song::write;
use crate::Workspace;
use hum_song::FILE_NAME;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const NOTE: &str = "rescued-from.txt";
/// In bytes. A note has a sentence and the name of a file.
const LONGEST: u64 = 16 << 10;
const LOST: &str = "This song had changes that were not saved when the window of Hum was lost, and was kept here.";
const CLOSED: &str = "This song had changes that were not saved when an assistant opened another one, and was kept here.";
/// Before the name of the file, on a line of its own.
const FROM: &str = "It came from: ";

/// Writes the note into the folder of the copy. `from` is the song's own file, if it had one.
pub fn mark_rescued(folder: &Path, from: Option<&Path>) -> io::Result<()> {
    note(folder, LOST, from)
}

fn note(folder: &Path, why: &str, from: Option<&Path>) -> io::Result<()> {
    let from = from.map_or(String::new(), |from| format!("{FROM}{}\n", from.display()));
    std::fs::write(folder.join(NOTE), format!("{why}\n{from}"))
}

/// What to tell of a song that is opened, if it is such a copy. Anybody's folder may hold something of that name: a pipe
/// would be waited for, and a link lead to a file that is none of the song's.
pub(super) fn told(song: &Path) -> Option<String> {
    let note = song.with_file_name(NOTE);
    std::fs::symlink_metadata(&note).ok().filter(|about| about.is_file() && about.len() <= LONGEST)?;
    let text = std::fs::read_to_string(note).ok()?;
    let from = text.lines().find_map(|line| line.strip_prefix(FROM));
    let from = from.map_or("it was never saved before".to_owned(), |from| format!("it came from {from}"));
    let closed = text.starts_with(CLOSED);
    let why = if closed { "kept when an assistant opened another song" } else { "rescued when the window was lost" };
    Some(format!("This is the copy that was {why}; {from}."))
}

/// Before a tool closes the song: what the user did to it and did not save is written into a folder of its own, for
/// there is no way back to it. Gives the song file that was made, or none if nothing of the user's would be lost.
pub(crate) fn put_aside(ws: &mut Workspace) -> Result<Option<PathBuf>, String> {
    if !ws.has_unsaved_of_user() {
        return Ok(None);
    }
    let place = ws.places.rescue.clone().ok_or("There is no folder for it.")?;
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
    let names = std::iter::once(seconds.to_string()).chain((2..).map(|number| format!("{seconds}-{number}")));
    let folder = names.map(|name| place.join(name)).find(|folder| !folder.exists()).ok_or("There is no folder for it.")?;
    let file = folder.join(FILE_NAME);
    let from = ws.path.clone();
    let written = write(ws, &file).and_then(|_| {
        note(&folder, CLOSED, from.as_deref()).map_err(|error| format!("Cannot write into \"{}\": {error}.", folder.display()))
    });
    if let Err(why) = written {
        forget_aside(&file);
        return Err(why);
    }
    Ok(Some(file))
}

/// The song is open after all, so its copy goes again.
pub(crate) fn forget_aside(file: &Path) {
    if let Some(folder) = file.parent() {
        let _ = std::fs::remove_dir_all(folder);
    }
}
