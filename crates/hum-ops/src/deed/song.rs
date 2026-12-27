//! New songs, and songs from and to their files.

use crate::pool::{self, bring, sounds_folder};
use crate::Workspace;
use hum_song::{missing_samples, sample_path, MachineKind, Problem, Song, FILE_NAME};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) fn new(ws: &mut Workspace) {
    ws.replace(Song::new(), None);
    pool::end_session(ws);
}

/// What there is to say about a song that was opened.
pub(crate) struct Opened {
    pub title: String,
    pub path: PathBuf,
    pub repairs: Vec<Problem>,
    /// Name of the sample, and where its file should be.
    pub missing_sounds: Vec<(String, PathBuf)>,
    /// Name of the machine, and of its plugin.
    pub missing_plugins: Vec<(String, String)>,
}

impl Opened {
    pub fn warnings(&self) -> Vec<String> {
        let sounds = self.missing_sounds.iter().map(|(name, path)| {
            format!("the file of sample \"{name}\" is missing: {}; it is silent until sample_load gives it another one", path.display())
        });
        let plugins = self.missing_plugins.iter().map(|(machine, plugin)| {
            format!("machine \"{machine}\" is silent: its plugin \"{plugin}\" is not installed; the song keeps all its settings")
        });
        let repairs = self.repairs.iter().map(|problem| format!("mended: {}; {}", problem.what, problem.fix));
        sounds.chain(plugins).chain(repairs).collect()
    }

    pub fn line(&self) -> String {
        let mut line = format!("Opened \"{}\"", if self.title.is_empty() { name_of(&self.path) } else { self.title.clone() });
        let counts = [
            (self.missing_sounds.len(), "sound files missing"),
            (self.missing_plugins.len(), "plugins missing"),
            (self.repairs.len(), "things mended"),
        ];
        counts.iter().filter(|(count, _)| *count > 0).for_each(|(count, what)| line += &format!(", {count} {what}"));
        line + "."
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Reads a song and makes it the open one. After an error the old one is still open.
pub(crate) fn open(ws: &mut Workspace, path: &Path) -> Result<Opened, String> {
    let path = std::path::absolute(path).map_err(|error| format!("Cannot open \"{}\": {error}.", path.display()))?;
    let path = if path.is_dir() { path.join(FILE_NAME) } else { path };
    let loaded = hum_song::load(&path).map_err(|error| sentence(&error.to_string()))?;
    let song = loaded.song;
    let folder = path.parent().unwrap_or(Path::new(""));
    let name = |id| song.sample(id).map(|sample| sample.name.clone()).unwrap_or_default();
    let missing_sounds = missing_samples(&song, folder).into_iter().map(|(id, path)| (name(id), path)).collect();
    let installed = ws.link().plugins();
    let missing_plugins = song.machines.iter().filter_map(|machine| match &machine.kind {
        MachineKind::Plugin(plugin) if !installed.iter().any(|p| p.format == plugin.format && p.id == plugin.id) => {
            Some((machine.name.clone(), if plugin.name.is_empty() { plugin.id.clone() } else { plugin.name.clone() }))
        }
        _ => None,
    });
    let missing_plugins = missing_plugins.collect();
    let opened = Opened { title: song.title.clone(), path: path.clone(), repairs: loaded.repairs, missing_sounds, missing_plugins };
    ws.replace(song, Some(path));
    pool::end_session(ws);
    Ok(opened)
}

pub(crate) struct Saved {
    pub path: PathBuf,
    /// Sounds that were copied to the song.
    pub copied: usize,
    /// Names of samples whose files are not there.
    pub missing: Vec<String>,
}

impl Saved {
    pub fn line(&self) -> String {
        let mut line = format!("Saved as {}", self.path.display());
        if self.copied > 0 {
            line += &format!(", {} sounds copied next to it", self.copied);
        }
        if !self.missing.is_empty() {
            line += &format!("; the sound files of these samples are missing: {}", self.missing.join(", "));
        }
        line + "."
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
    let wanted = path.map(song_file).or_else(|| ws.path.clone());
    let wanted = wanted.ok_or("The song has no file yet: say where to save it.")?;
    let path = std::path::absolute(&wanted).map_err(|error| format!("Cannot save \"{}\": {error}.", wanted.display()))?;
    let folder = path.parent().ok_or("A song needs a folder to be in.")?.to_owned();
    std::fs::create_dir_all(&folder).map_err(|error| format!("Cannot make the folder \"{}\": {error}.", folder.display()))?;
    ws.capture_quietly();

    let mut song = Song::clone(ws.song());
    let sounds = sounds_folder(&path);
    let (old_folder, old_sounds) = (ws.folder().map(Path::to_owned), ws.path.as_deref().map(sounds_folder));
    let cache = pool::places(ws).cache;
    let mut missing = Vec::new();
    // Samples may share a file.
    let mut moved: HashMap<PathBuf, String> = HashMap::new();
    for sample in &mut song.samples {
        let file = sample_path(&sample.file, old_folder.as_deref().unwrap_or(&folder));
        let of_another_song = old_sounds.as_ref().is_some_and(|old| *old != sounds && file.starts_with(old));
        let of_no_song = cache.as_ref().is_some_and(|cache| file.starts_with(cache) && !folder.starts_with(cache));
        if file.starts_with(&folder) && !of_another_song && !of_no_song {
            continue;
        }
        if !file.is_file() {
            missing.push(sample.name.clone());
            continue;
        }
        if !moved.contains_key(&file) {
            std::fs::create_dir_all(&sounds).map_err(|error| format!("Cannot make the folder \"{}\": {error}.", sounds.display()))?;
            let copy = bring(&file, &sounds);
            let copy = copy.map_err(|error| format!("Cannot copy \"{}\" to the song: {error}. Not saved.", file.display()))?;
            moved.insert(file.clone(), pool::text_of(&copy)?);
        }
        Arc::make_mut(sample).file = moved[&file].clone();
    }
    hum_song::save(&song, &path).map_err(|error| sentence(&error.to_string()))?;
    if !moved.is_empty() {
        let samples = song.samples;
        ws.edit("Sounds copied to the song", |song| Ok(song.samples = samples))?;
    }
    if ws.path.as_ref() != Some(&path) {
        ws.path = Some(path.clone());
        pool::end_session(ws);
    }
    ws.mark_saved();
    Ok(Saved { path, copied: moved.len(), missing })
}

/// hum-song's errors begin small and have no full stop.
pub(crate) fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    format!("{first}{}{}", letters.as_str(), if text.ends_with(['.', '!', '?']) { "" } else { "." })
}
