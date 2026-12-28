//! The song file, `song.hum`: JSON that a person can read, with the patterns as lines of the notation.

use crate::layout::lay_out;
use crate::room::Sizes;
use crate::unknown::{self, Notes};
use crate::{Problem, SampleId, Song, Unknown, FORMAT};
use serde::Deserialize;
use std::fmt;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// The usual name of a song file, in a folder of its own.
pub const FILE_NAME: &str = "song.hum";

/// No song comes near this, however much its plugins keep in it.
const LARGEST: u64 = 1 << 30;

/// Why a song could not be read or written.
#[derive(Debug)]
pub enum FileError {
    /// What was tried, with which file.
    Io { what: String, error: io::Error },
    /// It has no `format`, or it is no JSON at all.
    NotASong(String),
    /// It was written by a later Hum, and cannot be understood.
    TooNew { format: u32 },
    /// It asks for more cells than there is room for.
    TooBig(String),
    /// Where reading stopped, both from 1.
    Broken { line: usize, column: usize, message: String },
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Io { what, error } => write!(f, "{what}: {error}"),
            Self::NotASong(why) => write!(f, "this is not a song of Hum: {why}"),
            Self::TooNew { format } => {
                write!(f, "the song has format {format}, but this Hum reads only up to {FORMAT}; a newer one is needed")
            }
            Self::TooBig(why) => write!(f, "the song is too big: {why}"),
            Self::Broken { line, column, message } => {
                write!(f, "the song file is damaged at line {line}, column {column}: {message}")
            }
        }
    }
}

impl std::error::Error for FileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { error, .. } => Some(error),
            _ => None,
        }
    }
}

/// A song that was read, and what had to be mended in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub song: Song,
    pub repairs: Vec<Problem>,
    /// What the file holds besides. The song is without it, and so is the next file that is saved.
    pub unknown: Unknown,
}

/// The song as the text of its file. With `folder`, the song's own, samples inside of it are named from there.
///
/// The file always holds a song that can be read again: what is broken in this one is mended in the file, as by
/// [`Song::repair`].
pub fn to_text(song: &Song, folder: Option<&Path>) -> String {
    let mut song = song.clone();
    song.repair();
    song.format = FORMAT;
    if let Some(folder) = folder {
        for sample in &mut song.samples {
            if let Some(inside) = inside(&sample.file, folder) {
                Arc::make_mut(sample).file = inside;
            }
        }
    }
    let compact = serde_json::to_string(&song).expect("a song is plain data with text for keys");
    lay_out(&compact)
}

/// Reads the text of a song file. What the text leaves out gets its usual value, and what is wrong is mended and
/// reported; so is what no part of a song asks for. A song of a later format is read if that can be done. With `folder`,
/// the names of samples become absolute.
pub fn from_text(text: &str, folder: Option<&Path>) -> Result<Loaded, FileError> {
    /// Read first: a song of a later format may be unreadable in every other way.
    #[derive(Deserialize)]
    struct Head {
        format: Option<serde_json::Value>,
    }
    let broken = |error: serde_json::Error| {
        let (line, column) = (error.line(), error.column());
        // The place is a part of the message as well.
        let message = error.to_string();
        let message = message.strip_suffix(&format!(" at line {line} column {column}")).unwrap_or(&message).to_owned();
        FileError::Broken { line, column, message }
    };
    let head: Head = match serde_json::from_str(text) {
        Ok(head) => head,
        Err(_) if !text.trim_start().starts_with('{') => return Err(FileError::NotASong("it is no JSON object".to_owned())),
        Err(error) => return Err(broken(error)),
    };
    let format = head.format.as_ref().and_then(serde_json::Value::as_u64);
    let newer = match format.map(|format| u32::try_from(format).unwrap_or(u32::MAX)) {
        None => return Err(FileError::NotASong("it has no \"format\" number".to_owned())),
        Some(0) => return Err(FileError::NotASong("its \"format\" is 0; the first was 1".to_owned())),
        Some(format) => Some(format).filter(|format| *format > FORMAT),
    };
    let unreadable = |error| newer.map_or_else(|| broken(error), |format| FileError::TooNew { format });
    serde_json::from_str::<Sizes>(text).map_err(unreadable)?.check().map_err(FileError::TooBig)?;
    let mut notes = Notes::default();
    let song = unknown::read(&mut serde_json::Deserializer::from_str(text), &mut notes);
    let mut song: Song = song.map_err(unreadable)?;
    let unknown = Unknown { format: newer, ..notes.unknown };
    song.format = FORMAT;
    let repairs = song.repair();
    if let Some(folder) = folder {
        for sample in &mut song.samples {
            let file = sample_path(&sample.file, folder);
            Arc::make_mut(sample).file = file.to_string_lossy().into_owned();
        }
    }
    Ok(Loaded { song, repairs, unknown })
}

/// A new file beside `target`, to be given its name once it is whole. Something may be there by any name: a link would be
/// written through and a pipe waited for, so only a file that was not there will do.
pub fn unfinished(target: &Path) -> io::Result<(PathBuf, File)> {
    let name = target.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let mut number = 0;
    loop {
        let path = target.with_file_name(format!(".{name}.{}-{number}.part", std::process::id()));
        match File::create_new(&path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && number < 1000 => number += 1,
            done => return done.map(|file| (path, file)),
        }
    }
}

/// Saves a song. The new file takes the place of the old one only when it is whole, so that a full disk or a crash
/// leaves the old one as it was.
pub fn save(song: &Song, path: &Path) -> Result<(), FileError> {
    let fail = |what: &str, path: &Path, error| FileError::Io { what: format!("{what} \"{}\"", path.display()), error };
    let path = std::path::absolute(path).map_err(|error| fail("cannot save", path, error))?;
    let text = to_text(song, path.parent());
    // A link stays a link: the file it leads to is replaced.
    let target = path.canonicalize().unwrap_or_else(|_| path.clone());
    let (temporary, mut file) = unfinished(&target).map_err(|error| fail("cannot save", &path, error))?;
    let written = (|| {
        file.write_all(text.as_bytes())?;
        if let Ok(old) = std::fs::metadata(&target) {
            file.set_permissions(old.permissions())?;
        }
        file.sync_all()?;
        std::fs::rename(&temporary, &target)?;
        // So that the new name is on the disk too. Where a file system cannot do that, the song is saved all the same.
        let _ = target.parent().map_or(Ok(()), |folder| std::fs::File::open(folder).and_then(|folder| folder.sync_all()));
        Ok(())
    })();
    written.map_err(|error| {
        // Nothing to be done if this fails too; the first error is the one to tell.
        let _ = std::fs::remove_file(&temporary);
        fail("cannot save", &path, error)
    })
}

/// Reads a song file; see [`from_text`].
pub fn load(path: &Path) -> Result<Loaded, FileError> {
    let fail = |error| FileError::Io { what: format!("cannot open \"{}\"", path.display()), error };
    let absolute = std::path::absolute(path).map_err(fail)?;
    // A device has no end, and a pipe lets one wait for ever.
    let about = std::fs::metadata(&absolute).map_err(fail)?;
    let odd = |why: &str| Err(fail(io::Error::new(io::ErrorKind::InvalidInput, why)));
    if !about.is_file() {
        return odd("this is no ordinary file");
    }
    if about.len() > LARGEST {
        return odd("it is too large for a song");
    }
    let bytes = std::fs::read(&absolute).map_err(fail)?;
    let text = String::from_utf8(bytes).map_err(|_| FileError::NotASong("it is not text".to_owned()))?;
    from_text(&text, absolute.parent())
}

/// A sample's name from inside the folder, if it lies there.
fn inside(file: &str, folder: &Path) -> Option<String> {
    let inside = Path::new(file).strip_prefix(folder).ok()?;
    let is_plain = inside.components().all(|part| matches!(part, Component::Normal(_)));
    inside.to_str().filter(|name| is_plain && !name.is_empty()).map(str::to_owned)
}

/// Where a sample's file is. Names that are not absolute count from the song's folder.
pub fn sample_path(file: &str, folder: &Path) -> PathBuf {
    folder.join(file)
}

/// The samples whose files are not there, and where they were looked for.
pub fn missing_samples(song: &Song, folder: &Path) -> Vec<(SampleId, PathBuf)> {
    let files = song.samples.iter().map(|sample| (sample.id, sample_path(&sample.file, folder)));
    files.filter(|(_, path)| !path.is_file()).collect()
}
