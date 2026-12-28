//! New songs, and songs from and to their files.

use super::{rescue, sampler};
use crate::pool::fence::{self, shown};
use crate::pool::{self, bring, elsewhere, renders_folder, sounds_folder};
use crate::text::units::count;
use crate::Workspace;
use hum_song::{missing_samples, sample_path, was_aside, MachineKind, Problem, Song, Unknown, FILE_NAME};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) fn new(ws: &mut Workspace) {
    ws.replace(Song::new(), None);
    pool::end_session(ws);
    remember(ws);
}

/// Where the person has a song open is where assistants may save and open some as well.
fn remember(ws: &mut Workspace) {
    if !ws.places.fenced {
        ws.places.own = ws.path.clone();
    }
}

/// What there is to say about a song that was opened.
pub(crate) struct Opened {
    pub title: String,
    pub path: PathBuf,
    pub repairs: Vec<Problem>,
    /// What the file holds that is not in the song.
    pub unknown: Unknown,
    /// Name of the sample, and where its file should be.
    pub missing_sounds: Vec<(String, PathBuf)>,
    /// The same for sounds to which the song was not followed: see [`elsewhere`].
    pub left_out: Vec<(String, PathBuf)>,
    /// Name of the machine, and of its plugin.
    pub missing_plugins: Vec<(String, String)>,
    /// What it is, if it is a copy that was kept of something unsaved.
    pub rescued: Option<String>,
}

impl Opened {
    pub fn warnings(&self) -> Vec<String> {
        let sounds = self.missing_sounds.iter().map(|(name, path)| {
            format!("the file of sample \"{name}\" is missing: {}; it is silent until sample_load gives it another one", path.display())
        });
        let left_out = self.left_out.iter().map(|(name, path)| {
            let why = "neither with the song nor in a folder that is used for sounds";
            format!("the file of sample \"{name}\" lies elsewhere, {why}, and was not read: {}; it is silent until it is loaded by hand", shown(path))
        });
        let plugins = self.missing_plugins.iter().map(|(machine, plugin)| {
            format!("machine \"{machine}\" is silent: its plugin \"{plugin}\" is not installed; the song keeps all its settings")
        });
        let repairs = self.repairs.iter().map(|problem| format!("mended: {}; {}", problem.what, problem.fix));
        sounds.chain(left_out).chain(plugins).chain(repairs).collect()
    }

    pub fn line(&self) -> String {
        let mut line = format!("Opened \"{}\"", if self.title.is_empty() { name_of(&self.path) } else { self.title.clone() });
        let counts = [
            (self.missing_sounds.len(), "sound file", " missing"),
            (self.missing_plugins.len(), "plugin", " missing"),
            (self.repairs.len(), "thing", " mended"),
        ];
        counts.iter().filter(|(number, ..)| *number > 0).for_each(|(number, what, how)| line += &format!(", {}{how}", count(*number, what)));
        if !self.left_out.is_empty() {
            let more = self.left_out.len().saturating_sub(NAMED);
            let files: Vec<String> = self.left_out.iter().take(NAMED).map(|(_, file)| shown(file)).collect();
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            let not = if self.left_out.len() == 1 { "was not read, for it lies" } else { "were not read, for they lie" };
            let sounds = count(self.left_out.len(), "sound file");
            line += &format!(", {sounds} {not} neither with it nor in the folders you use: {}{more}", files.join(", "));
        }
        if !self.unknown.is_empty() {
            line += &format!(", but {}; the first save leaves that out and keeps this file beside the new one", self.unknown);
        }
        line += ".";
        self.rescued.iter().for_each(|told| line += &format!(" {told}"));
        line
    }
}

/// Files that are named in the line about a song that was opened.
const NAMED: usize = 3;

fn name_of(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Reads a song and makes it the open one. After an error the old one is still open.
pub(crate) fn open(ws: &mut Workspace, path: &Path) -> Result<Opened, String> {
    let path = std::path::absolute(path).map_err(|error| format!("Cannot open \"{}\": {error}.", path.display()))?;
    let path = if path.is_dir() { path.join(FILE_NAME) } else { path };
    fence::check_open(ws, &path, &fence::shown(&path))?;
    let loaded = hum_song::load(&path).map_err(|error| sentence(&error.to_string()))?;
    let mut song = loaded.song;
    let folder = path.parent().unwrap_or(Path::new(""));
    // Samplers know their files by the whole path, which is another one if the song was moved.
    let sounds = sounds_folder(&path);
    elsewhere::as_named(&mut song);
    let ours: Vec<PathBuf> = song.samples.iter().map(|sample| sample_path(&sample.file, folder)).collect();
    sampler::repoint(&mut song, |file| {
        let here = sounds.join(file.file_name()?);
        // Whether a file is there that the song is not followed to is not told, neither by opening nor by refusing.
        let is_away = elsewhere::follows(ws, &path, &here) && (!elsewhere::follows(ws, &path, file) || !file.exists());
        (is_away && (here.is_file() || ours.contains(&here))).then_some(here)
    });
    fence::check_opened(ws, &song, &path)?;
    let left_out = elsewhere::leave_out(ws, &mut song, &path);
    let name = |id| song.sample(id).map(|sample| sample.name.clone()).unwrap_or_default();
    let mut missing_sounds: Vec<(String, PathBuf)> = missing_samples(&song, folder).into_iter().map(|(id, path)| (name(id), path)).collect();
    for file in sampler::files(&song) {
        if !file.is_file() && !missing_sounds.iter().any(|(_, known)| *known == file) {
            missing_sounds.push((name_of(&file), file));
        }
    }
    let installed = ws.link().plugins();
    let missing_plugins = song.machines.iter().filter_map(|machine| match &machine.kind {
        MachineKind::Plugin(plugin) if !installed.iter().any(|p| p.format == plugin.format && p.id == plugin.id) => {
            Some((machine.name.clone(), if plugin.name.is_empty() { plugin.id.clone() } else { plugin.name.clone() }))
        }
        _ => None,
    });
    let missing_plugins = missing_plugins.collect();
    missing_sounds.retain(|(_, file)| was_aside(file).is_none());
    let opened = Opened {
        title: song.title.clone(),
        path: path.clone(),
        repairs: loaded.repairs,
        unknown: loaded.unknown,
        missing_sounds,
        left_out,
        missing_plugins,
        rescued: rescue::told(&path),
    };
    ws.replace(song, Some(path.clone()));
    ws.unknown_in = Some(path).filter(|_| !opened.unknown.is_empty());
    pool::end_session(ws);
    remember(ws);
    Ok(opened)
}

pub(crate) struct Saved {
    pub path: PathBuf,
    /// Sounds that were copied to the song.
    pub copied: usize,
    /// Names of samples whose files are not there.
    pub missing: Vec<String>,
    /// Where the file is now that held more than was understood.
    pub kept: Option<PathBuf>,
    /// Names of machines whose plugins could not save their sound.
    pub kept_back: Vec<String>,
    /// Of samples whose files an assistant may not copy: the song goes on naming them where they are.
    pub outside: Vec<String>,
    /// Of sounds that were not read when the song was opened, and are named as before.
    pub left_out: Vec<String>,
    /// The folder of its sounds and where that leads, if the next opening will not follow it.
    pub led_away: Option<(PathBuf, PathBuf)>,
}

impl Saved {
    pub fn line(&self) -> String {
        let mut line = format!("Saved as {}", self.path.display());
        if self.copied > 0 {
            line += &format!(", {} copied next to it", count(self.copied, "sound"));
        }
        if let Some(kept) = &self.kept {
            line += &format!("; the file as it was before is now \"{}\"", name_of(kept));
        }
        if !self.missing.is_empty() {
            line += &format!("; the sound files of these samples are missing: {}", self.missing.join(", "));
        }
        if !self.kept_back.is_empty() {
            let names = self.kept_back.join(", ");
            line += &format!("; the plugins of these machines could not save their sound, so the file has the one from before: {names}");
        }
        if !self.outside.is_empty() {
            let (what, whose) = if self.outside.len() == 1 { ("this sample was", "its file") } else { ("these samples were", "their files") };
            line += &format!("; {what} not copied, for assistants may not read {whose}: {}", self.outside.join(", "));
        }
        if !self.left_out.is_empty() {
            let what = if self.left_out.len() == 1 { "this sound lies elsewhere and was" } else { "these sounds lie elsewhere and were" };
            line += &format!("; {what} not copied: {}", self.left_out.join(", "));
        }
        line += ".";
        if let Some((folder, there)) = &self.led_away {
            line += &format!(
                " The sounds folder \"{}\" is a link to \"{}\", and when the song is opened again Hum does not follow it there, so its sounds \
                 will be silent: make it a real folder, or load a sound from the place it leads to on the files screen once, so that it is a \
                 folder you use.",
                shown(folder), shown(there)
            );
        }
        line
    }
}

/// The name of a song file: a folder stands for the usual file in it, and `.hum` may be left out.
pub(crate) fn song_file(path: &Path) -> PathBuf {
    if path.is_dir() {
        return path.join(FILE_NAME);
    }
    match path.extension() {
        Some(extension) if extension == "hum" => path.to_owned(),
        _ => {
            let mut name = path.file_name().unwrap_or_default().to_owned();
            name.push(".hum");
            path.with_file_name(name)
        }
    }
}

/// Writes the song, with the plugins as they are now, and brings its sounds along: see [`crate::pool`]. Until the
/// file is whole nothing in the open song changes, and an old file stays.
pub(crate) fn save(ws: &mut Workspace, path: Option<&Path>) -> Result<Saved, String> {
    let wanted = path.map(song_file).or_else(|| ws.file().map(Path::to_owned));
    let wanted = wanted.ok_or("The song has no file yet: say where to save it.")?;
    let path = std::path::absolute(&wanted).map_err(|error| format!("Cannot save \"{}\": {error}.", wanted.display()))?;
    fence::check_save(ws, &path)?;
    let written = write(ws, &path)?;
    if !written.moved.is_empty() {
        ws.edit("Sounds copied to the song", |song| written.settle(song))?;
    }
    if ws.path.as_ref() != Some(&path) {
        fence::leave_folders(ws);
        ws.path = Some(path.clone());
    }
    if written.kept.is_some() {
        ws.unknown_in = None;
    }
    pool::settled(ws);
    ws.mark_saved();
    remember(ws);
    let led_away = elsewhere::led_away(ws, &path);
    let Written { moved, missing, kept, outside, left_out, kept_back, .. } = written;
    Ok(Saved { path, copied: moved.len(), missing, kept, outside, left_out, kept_back, led_away })
}

/// What came along with a song that was written.
pub(super) struct Written {
    /// The folder that the song's files were counted from.
    base: PathBuf,
    /// Sounds that were copied: from where, and to where.
    moved: HashMap<PathBuf, PathBuf>,
    /// Names of samples whose files are not there.
    missing: Vec<String>,
    /// See [`Saved::kept`].
    kept: Option<PathBuf>,
    /// Of samples whose files stay where they are: see [`Saved::outside`].
    outside: Vec<String>,
    /// See [`Saved::left_out`].
    left_out: Vec<String>,
    /// See [`Saved::kept_back`].
    kept_back: Vec<String>,
}

impl Written {
    /// The song's sounds are the copies from here on.
    fn settle(&self, song: &mut Song) -> Result<(), String> {
        for sample in &mut song.samples {
            if let Some(new) = self.moved.get(&sample_path(&sample.file, &self.base)) {
                Arc::make_mut(sample).file = pool::text_of(new)?;
            }
        }
        sampler::repoint(song, |file| self.moved.get(file).cloned());
        Ok(())
    }
}

/// Writes the song to a file, with its sounds beside it. The open song and what is known of its file stay as they are.
pub(super) fn write(ws: &mut Workspace, path: &Path) -> Result<Written, String> {
    let folder = path.parent().ok_or("A song needs a folder to be in.")?.to_owned();
    std::fs::create_dir_all(&folder).map_err(|error| format!("Cannot make the folder \"{}\": {error}.", folder.display()))?;
    ws.capture_quietly();
    let not_captured = ws.link().not_captured();
    let kept_back = not_captured.iter().filter_map(|id| ws.song().machine(*id)).map(|machine| machine.name.clone()).collect();

    let mut song = Song::clone(ws.song());
    let sounds = sounds_folder(path);
    let old_sounds: Vec<PathBuf> = ws.path.iter().chain(&ws.places.home).map(|path| sounds_folder(path)).filter(|old| *old != sounds).collect();
    let cache = ws.places.cache.clone();
    // The song is opened again only with what lies in its own folders. A song that is kept in the cache is saved in need:
    // there may be no room to copy anything.
    let own = [sounds.clone(), renders_folder(&folder)];
    let in_cache = cache.as_ref().is_some_and(|cache| folder.starts_with(cache));
    let at_home = |file: &Path| {
        let of_another_song = old_sounds.iter().any(|old| file.starts_with(old));
        let of_no_song = cache.as_ref().is_some_and(|cache| file.starts_with(cache) && !folder.starts_with(cache));
        let is_kept = own.iter().any(|own| file.starts_with(own)) || in_cache && file.starts_with(&folder);
        is_kept && !of_another_song && !of_no_song
    };
    // Samples may share a file, and samplers play the files of samples and sometimes others.
    let base = ws.folder().unwrap_or(&folder).to_owned();
    let samples = song.samples.iter().map(|sample| (sample_path(&sample.file, &base), sample.name.clone()));
    let others = sampler::files(&song).into_iter().map(|file| (file.clone(), name_of(&file)));
    let (mut missing, mut outside, mut left_out): (Vec<String>, Vec<String>, Vec<(PathBuf, String)>) = Default::default();
    let mut moved: HashMap<PathBuf, PathBuf> = HashMap::new();
    for (file, name) in samples.chain(others) {
        if at_home(&file) || moved.contains_key(&file) {
            continue;
        }
        if was_aside(&file).is_some() {
            // A sampler may play the file of a sample.
            left_out.extend(Some((file, name)).filter(|(file, _)| !left_out.iter().any(|(known, _)| known == file)));
            continue;
        }
        if !fence::may_copy(ws, &file) {
            outside.extend(Some(name).filter(|name| !outside.contains(name)));
            continue;
        }
        if !file.is_file() {
            missing.extend(Some(name).filter(|name| !missing.contains(name)));
            continue;
        }
        std::fs::create_dir_all(&sounds).map_err(|error| format!("Cannot make the folder \"{}\": {error}.", sounds.display()))?;
        let copy = bring(&file, &sounds);
        let copy = copy.map_err(|error| format!("Cannot copy \"{}\" to the song: {error}. Not saved.", file.display()))?;
        moved.insert(file, copy);
    }
    let left_out = left_out.into_iter().map(|(_, name)| name).collect();
    let mut written = Written { base, moved, missing, kept: None, outside, left_out, kept_back };
    written.settle(&mut song)?;
    if !written.moved.is_empty() {
        // Before a song names them. What they were copied from may be deleted at any time after this.
        pool::settle_folder(&sounds);
    }
    written.kept = keep_unknown(ws, path)?;
    elsewhere::as_named(&mut song);
    hum_song::save(&song, path).map_err(|error| sentence(&error.to_string()))?;
    Ok(written)
}

/// Copies the file that is going to be written over, if it holds more than this Hum understood.
fn keep_unknown(ws: &Workspace, target: &Path) -> Result<Option<PathBuf>, String> {
    let Some(file) = ws.unknown_in.as_ref().filter(|file| is_same(file, target)) else { return Ok(None) };
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let copy = pool::free_file(target.parent().unwrap_or(Path::new("")), &format!("{name} as it was"), "hum");
    pool::copy_whole(file, &copy).map_err(|error| {
        format!("This file holds what is not known here, and it cannot be kept as \"{}\": {error}. Not saved.", copy.display())
    })?;
    Ok(Some(copy))
}

/// Two names of one file that is there.
fn is_same(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// hum-song's errors begin small and have no full stop.
pub(crate) fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    format!("{first}{}{}", letters.as_str(), if text.ends_with(['.', '!', '?']) { "" } else { "." })
}
