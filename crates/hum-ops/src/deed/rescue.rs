//! A song that was kept when the window was lost: a note beside it says that it is a copy, and of what.

use std::io;
use std::path::Path;

const NOTE: &str = "rescued-from.txt";
/// In bytes. A note has a sentence and the name of a file.
const LONGEST: u64 = 16 << 10;
/// Before the name of the file, on a line of its own.
const FROM: &str = "It came from: ";

/// Writes the note into the folder of the copy. `from` is the song's own file, if it had one.
pub fn mark_rescued(folder: &Path, from: Option<&Path>) -> io::Result<()> {
    let mut text = "This song had changes that were not saved when the window of Hum was lost, and was kept here.\n".to_owned();
    if let Some(from) = from {
        text += &format!("{FROM}{}\n", from.display());
    }
    std::fs::write(folder.join(NOTE), text)
}

/// What to tell of a song that is opened, if it is such a copy. Anybody's folder may hold something of that name: a pipe
/// would be waited for, and a link lead to a file that is none of the song's.
pub(super) fn told(song: &Path) -> Option<String> {
    let note = song.with_file_name(NOTE);
    std::fs::symlink_metadata(&note).ok().filter(|about| about.is_file() && about.len() <= LONGEST)?;
    let text = std::fs::read_to_string(note).ok()?;
    let from = text.lines().find_map(|line| line.strip_prefix(FROM));
    let from = from.map_or("it was never saved before".to_owned(), |from| format!("it came from {from}"));
    Some(format!("This is the copy that was rescued when the window was lost; {from}."))
}
