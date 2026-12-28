//! The fence for assistants: which files a call through the window's door may read and write.
//!
//! The person at the window and on the command line may name any place. A call of an assistant runs in
//! [`Workspace::behind_fence`], and then the folders below are all there is. Paths are judged by where they lead, with
//! links followed, and before anything is said about whether they are there.

use super::{renders_folder, sounds_folder, states};
use crate::deed::sampler;
use crate::Workspace;
use hum_song::{sample_path, Sample, Song};
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Where a path leads, with links followed and '..' resolved. Of one that does not exist yet, the part that does
/// decides. None for a link that leads nowhere, and for '..' behind something that is not there.
pub(crate) fn real(path: &Path) -> Option<PathBuf> {
    let (mut there, mut rest) = (path.to_owned(), Vec::new());
    loop {
        if let Ok(found) = there.canonicalize() {
            return Some(rest.iter().rev().fold(found, |path, name| path.join(name)));
        }
        if fs::symlink_metadata(&there).is_ok() {
            return None;
        }
        rest.push(there.file_name()?.to_owned());
        there = there.parent()?.to_owned();
    }
}

/// Whether each `..` in a path goes up from a place that is known to be there: from one of the folders, from what lies
/// open in it, or from what it lies in. From any other one the answer would tell whether that is a folder.
fn goes_known_ways(path: &Path, folders: &[PathBuf]) -> bool {
    let is_known = |here: &Path| folders.iter().any(|folder| folder.starts_with(here) || here.strip_prefix(folder).is_ok_and(is_shown));
    let mut here = PathBuf::new();
    path.components().all(|part| {
        if part != Component::ParentDir {
            here.push(part);
            return true;
        }
        let known = is_known(&here);
        here.pop();
        known
    })
}

fn is_shown(inside: &Path) -> bool {
    !inside.iter().any(|name| name.to_string_lossy().starts_with('.'))
}

pub(super) fn is_inside(path: &Path, folder: &Path) -> bool {
    real(path).zip(real(folder)).is_some_and(|(path, folder)| path.starts_with(folder))
}

/// Whether a folder, there or not yet, is where its name says: in `home`, and no link. A link to a neighbour, or to
/// `home` itself, would make files the song's own that are not.
fn is_in_place(folder: &Path, home: &Path) -> bool {
    let place = real(home).zip(folder.file_name()).map(|(home, name)| home.join(name));
    place.is_some() && real(folder) == place
}

fn kept_in(folder: PathBuf, home: &Path) -> Option<PathBuf> {
    is_in_place(&folder, home).then_some(folder)
}

pub(super) fn own_folders(song: &Path) -> Vec<PathBuf> {
    let home = song.parent().unwrap_or(song);
    [sounds_folder(song), renders_folder(home)].into_iter().filter_map(|folder| kept_in(folder, home)).collect()
}

/// The folders of the open song: of its sounds and of its renders.
fn song_folders(ws: &Workspace) -> Vec<PathBuf> {
    let places = &ws.places;
    match ws.file() {
        Some(file) => own_folders(file).into_iter().chain(places.renders.clone()).collect(),
        None => {
            let renders = places.songs.as_ref().and_then(|songs| kept_in(renders_folder(songs), songs));
            places.session.iter().cloned().chain(renders).chain(places.renders.clone()).collect()
        }
    }
}

/// Where an assistant may read sound files.
pub(crate) fn readable(ws: &Workspace) -> Vec<PathBuf> {
    let mut folders = song_folders(ws);
    folders.extend(ws.places.samples.iter().filter(|folder| !folders.contains(folder)).cloned().collect::<Vec<_>>());
    folders
}

/// Whether a file lies in a sample folder. What is hidden there is not meant: people open and save things in their
/// home folder, which then is one of these.
pub(super) fn in_samples(ws: &Workspace, path: &Path) -> bool {
    in_open(&ws.places.samples, path)
}

/// The same for any folders.
pub(super) fn in_open(folders: &[PathBuf], path: &Path) -> bool {
    let Some(path) = real(path) else { return false };
    folders.iter().filter_map(|folder| real(folder)).any(|folder| path.strip_prefix(folder).is_ok_and(is_shown))
}

/// Whether an assistant may read this file: it lies in one of its folders.
pub(crate) fn may_read(ws: &Workspace, path: &Path) -> bool {
    song_folders(ws).iter().any(|folder| is_inside(path, folder)) || in_samples(ws, path)
}

/// Whether the folder may be searched. Asked before it is looked for, so that a hidden one is as good as none.
pub(crate) fn may_search(ws: &Workspace, folder: &Path) -> bool {
    !ws.places.fenced || goes_known_ways(folder, &ws.places.samples) && may_read(ws, folder)
}

/// Behind the fence: the sound file that is meant by a name, as it was named and as it is with links followed. A name
/// that is not absolute counts from any of the folders.
pub(crate) fn sound_file(ws: &Workspace, name: &str) -> Result<(PathBuf, PathBuf), String> {
    check_name(ws, name)?;
    let (folders, path) = (readable(ws), Path::new(name));
    let home = ws.file().and_then(Path::parent).into_iter();
    let mut all: Vec<PathBuf> = match path.is_absolute() {
        true => vec![path.to_owned()],
        false => home.chain(folders.iter().map(|folder| &**folder)).map(|folder| folder.join(path)).collect(),
    };
    let known: Vec<PathBuf> = folders.iter().cloned().chain(ws.file().and_then(Path::parent).map(Path::to_owned)).collect();
    all.retain(|path| goes_known_ways(path, &known) && may_read(ws, path));
    let there = listed(&folders);
    if all.is_empty() {
        return Err(format!(
            "\"{name}\" is outside the folders that sounds may come from ({there}). Ask the user to add its folder to the sample folders, or to \
             load the file by hand."
        ));
    }
    let found = all.into_iter().find_map(|path| real(&path).filter(|found| found.is_file()).map(|found| (path, found)));
    found.ok_or_else(|| format!("There is no file \"{name}\" in the folders that sounds may come from ({there}). sample_find searches them."))
}

/// Behind the fence: refuses line breaks and other signs that nobody types. Such a name could pass for several lines
/// where names are listed.
pub(crate) fn check_name(ws: &Workspace, name: &str) -> Result<(), String> {
    if ws.places.fenced && name.contains(char::is_control) {
        let name = name.replace(char::is_control, "?");
        return Err(format!("\"{name}\" is no name for a file: it has a line break or another control character in it."));
    }
    Ok(())
}

/// The open song is about to have another file. An undo leads back to its sounds where they are now.
pub(crate) fn leave_folders(ws: &mut Workspace) {
    let now = song_folders(ws);
    ws.places.before.extend(now);
}

/// Whether the open song may go on using this file. An undo leads back to where its sounds were under another name, or
/// before it had one.
fn may_keep(ws: &Workspace, path: &Path) -> bool {
    may_read(ws, path) || ws.places.before.iter().any(|folder| is_inside(path, folder))
}

/// Behind the fence: whether the file of a sample of the song may be read.
pub(crate) fn check_sample(ws: &Workspace, sample: &Sample) -> Result<(), String> {
    let path = sample_path(&sample.file, ws.folder().unwrap_or(Path::new("")));
    if !ws.places.fenced || may_keep(ws, &path) {
        return Ok(());
    }
    Err(format!(
        "The file of sample \"{}\" lies outside the folders that assistants may read sounds from ({}). Ask the user to load it into the song.",
        sample.name, listed(&readable(ws))
    ))
}

/// Whether a file that the song uses may be copied to it.
pub(crate) fn may_copy(ws: &Workspace, path: &Path) -> bool {
    !ws.places.fenced || may_keep(ws, path)
}

/// Behind the fence: whether a song may be opened from there that uses these files. To open it is to read them.
pub(crate) fn check_opened(ws: &Workspace, song: &Song, path: &Path) -> Result<(), String> {
    if !ws.places.fenced {
        return Ok(());
    }
    let (folder, own) = (path.parent().unwrap_or(Path::new("")), own_folders(path));
    // What a plugin reads by itself is asked for as well, and what cannot be asked is not opened.
    if let Some(machine) = song.machines.iter().find(|machine| sampler::is_sampler(machine) && sampler::read(machine).is_err()) {
        return Err(states::cannot_look_into(machine));
    }
    let samples = song.samples.iter().map(|sample| sample_path(&sample.file, folder));
    let mut files = samples.chain(sampler::files(song)).chain(states::files(song)?);
    let is_fine = |file: &PathBuf| in_samples(ws, file) || own.iter().any(|own| is_inside(file, own));
    match files.find(|file| !is_fine(file)) {
        None => Ok(()),
        Some(file) => Err(format!(
            "This song uses the file \"{}\", which lies outside its own folders and the sample folders. Only the user can open it, in Hum.",
            file.display()
        )),
    }
}

/// Where an assistant may open and save songs: Hum's folder for songs, and the folder of the song that the person
/// opened or saved.
fn song_places(ws: &Workspace) -> Vec<PathBuf> {
    let own = ws.places.own.as_deref().and_then(Path::parent).map(Path::to_owned);
    ws.places.songs.iter().cloned().chain(own).collect()
}

/// Behind the fence: whether a song may be opened or saved (`what`) by this name, which stands for `path`. To be asked
/// before the disk is, whether that is a folder, and answered in the words of the name.
pub(crate) fn check_song(ws: &Workspace, path: &Path, name: &str, what: &str) -> Result<(), String> {
    let folders = song_places(ws);
    if !ws.places.fenced || goes_known_ways(path, &folders) && folders.iter().any(|folder| is_inside(path, folder)) {
        return Ok(());
    }
    Err(only_in(&folders, name, what))
}

fn only_in(folders: &[PathBuf], name: &str, what: &str) -> String {
    let there = match folders.is_empty() {
        true => "nowhere, for Hum has no folder for songs".to_owned(),
        false => format!("only in {}", listed(folders)),
    };
    let name = name.replace(char::is_control, "?");
    format!("An assistant can {what} songs {there}, not at \"{name}\" or where that leads. The user can {what} it anywhere, in Hum.")
}

/// Behind the fence: whether a song may be opened from this file.
pub(crate) fn check_open(ws: &Workspace, path: &Path, name: &str) -> Result<(), String> {
    check_song(ws, path, name, "open")?;
    // What is wrong with a file of another kind would tell what is in it. The answer is that for a link to nowhere.
    match ws.places.fenced && real(path).is_none_or(|real| real.extension() != Some("hum".as_ref())) {
        true => Err(only_in(&song_places(ws), name, "open")),
        false => Ok(()),
    }
}

/// Behind the fence: whether the open song may be saved in this file.
pub(crate) fn check_save(ws: &Workspace, path: &Path) -> Result<(), String> {
    if !ws.places.fenced {
        return Ok(());
    }
    if ws.path.as_deref() == Some(path) {
        // The person may have opened a link; it is saved to where it leads.
        if real(path).as_deref().and_then(Path::parent) != path.parent().and_then(real).as_deref() {
            let path = shown(path);
            return Err(format!("\"{path}\" is a link to a song elsewhere, where an assistant does not save. The user can save it in Hum. Under another name you can."));
        }
        return check_sounds(ws, path);
    }
    check_song(ws, path, &shown(path), "save")?;
    if ws.path.as_deref().and_then(real).is_some_and(|open| Some(open) == real(path)) {
        return check_sounds(ws, path);
    }
    if fs::symlink_metadata(path).is_ok() {
        return Err(format!("\"{}\" is the file of another song, which an assistant never writes over. Choose another name.", shown(path)));
    }
    // Whatever lies in them would be the song's from now on, and open to the assistant.
    let home = path.parent().unwrap_or(path);
    let known = song_places(ws).iter().any(|folder| real(folder) == real(home));
    let mut taken = vec![sounds_folder(path)];
    taken.extend((!known).then(|| renders_folder(home)));
    if let Some(folder) = taken.into_iter().find(|folder| fs::symlink_metadata(folder).is_ok()) {
        return Err(format!("There is a folder \"{}\" already, which is not this song's. Choose another name or another folder.", shown(&folder)));
    }
    Ok(())
}

/// Behind the fence: whether the folder for sounds of that song is where it seems to be.
pub(crate) fn check_sounds(ws: &Workspace, song: &Path) -> Result<(), String> {
    let (sounds, home) = (sounds_folder(song), song.parent().unwrap_or(song));
    if !ws.places.fenced || is_in_place(&sounds, home) {
        return Ok(());
    }
    Err(led_away(&sounds))
}

fn led_away(folder: &Path) -> String {
    format!("The folder \"{}\" is a link to another place, and an assistant uses only one that lies beside the song itself.", shown(folder))
}

/// Behind the fence: whether the folder for renders is where it seems to be. To be asked before a name is chosen in it:
/// a number behind the name, too, would tell what is there.
pub(crate) fn check_renders(ws: &Workspace, renders: &Path) -> Result<(), String> {
    let is_theirs = |folder: &PathBuf| folder == renders || renders.parent() == Some(folder) && is_in_place(renders, folder);
    if !ws.places.fenced || song_folders(ws).iter().any(is_theirs) {
        return Ok(());
    }
    Err(led_away(renders))
}

/// Behind the fence: whether a render may be written to, or read from, this file. Renders go into their folder only.
pub(crate) fn check_render(ws: &Workspace, renders: &Path, path: &Path) -> Result<(), String> {
    check_renders(ws, renders)?;
    if !ws.places.fenced || is_inside(path, renders) {
        return Ok(());
    }
    Err(format!(
        "An assistant's renders are written to {} and nowhere else, not to \"{}\". A plain name like \"mix.wav\" is enough.",
        renders.display(), shown(path)
    ))
}

/// A path for a message: in one line, whatever is in it.
pub(crate) fn shown(path: &Path) -> String {
    path.display().to_string().replace(char::is_control, "?")
}

pub(crate) fn listed(folders: &[PathBuf]) -> String {
    match folders {
        [] => "none is set".to_owned(),
        folders => folders.iter().map(|folder| folder.display().to_string()).collect::<Vec<_>>().join(", "),
    }
}
