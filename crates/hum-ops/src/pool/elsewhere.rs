//! How far a song file is taken at its word: which of the sound files that it names are read when it is opened.
//!
//! Songs come from strangers. One that names a private file would have it played, copied to the song by the next save,
//! and so shown to whoever may read the song's sounds. Therefore, whoever opens it, a song is followed only to its own
//! sounds and renders and into the folders that the person uses. Links are followed before that is judged. The other
//! files are set aside: they get names under which nothing can be read, and the file of the song goes on saying what it
//! said.

use super::fence::{in_open, is_inside, own_folders, real};
use super::places::SESSION;
use super::sounds_folder;
use crate::deed::sampler;
use crate::Workspace;
use hum_song::{sample_path, set_aside, was_aside, Song};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Whether a song in this file is followed to that sound. What Hum saves lies in the song's own folders; only when a
/// window was lost and the disk was full, a song may lie where its session kept its sounds.
pub(crate) fn follows(ws: &Workspace, song: &Path, sound: &Path) -> bool {
    is_followed(&ws.places.samples, song, sound)
}

/// The same for a person who uses these folders.
fn is_followed(used: &[PathBuf], song: &Path, sound: &Path) -> bool {
    let home = song.parent().and_then(real);
    let in_session = || {
        let inside = home.as_ref().zip(real(sound)).and_then(|(home, sound)| sound.strip_prefix(home).ok().map(Path::to_owned));
        inside.is_some_and(|inside| inside.iter().next().is_some_and(|first| first.to_string_lossy().starts_with(SESSION)))
    };
    own_folders(song).iter().any(|own| is_inside(sound, own)) || in_open(used, sound) || in_session()
}

/// The folder for sounds of the open song, saved in this file, and where it leads, if the song has sounds there and is
/// not followed to them when it is opened the next time.
pub(crate) fn led_away(ws: &Workspace, path: &Path) -> Option<(PathBuf, PathBuf)> {
    let (sounds, song) = (sounds_folder(path), ws.song());
    let used = ws.places.used.as_ref().unwrap_or(&ws.places.samples);
    if is_followed(used, path, &sounds) {
        return None;
    }
    let samples = song.samples.iter().map(|sample| sample_path(&sample.file, ws.folder().unwrap_or(Path::new(""))));
    let has_some = samples.chain(sampler::files(song)).any(|file| file.starts_with(&sounds));
    real(&sounds).filter(|_| has_some).map(|there| (sounds, there))
}

/// Gives the files other names for which `change` has one, in samples and samplers. `folder` is the song's.
fn rename(song: &mut Song, folder: &Path, change: impl Fn(&Path) -> Option<PathBuf>) {
    for sample in &mut song.samples {
        if let Some(new) = change(&sample_path(&sample.file, folder)) {
            Arc::make_mut(sample).file = new.to_string_lossy().into_owned();
        }
    }
    sampler::repoint(song, change);
}

/// Sets aside what a song that is being opened from `path` shall not be followed to. Gives a name for each, and the
/// file that the song named.
pub(crate) fn leave_out(ws: &Workspace, song: &mut Song, path: &Path) -> Vec<(String, PathBuf)> {
    let folder = path.parent().unwrap_or(Path::new(""));
    rename(song, folder, |file| (!follows(ws, path, file)).then(|| set_aside(file)));
    let mut left: Vec<(String, PathBuf)> = Vec::new();
    let samples = song.samples.iter().map(|sample| (sample.name.clone(), sample_path(&sample.file, folder)));
    let others = sampler::files(song).into_iter().map(|file| (file.file_name().unwrap_or_default().to_string_lossy().into_owned(), file));
    for (name, file) in samples.chain(others) {
        if let Some(file) = was_aside(&file).filter(|file| !left.iter().any(|(_, known)| known == file)) {
            left.push((name, file));
        }
    }
    left
}

/// The song as its file says it: what was set aside has its own name again.
pub(crate) fn as_named(song: &mut Song) {
    rename(song, Path::new(""), was_aside);
}
