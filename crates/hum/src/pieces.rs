//! What the commands without a window are made of: where plugins are, an engine without a sound card, the open song
//! around it.

use crate::command::{complain, Args, Opt, Stop};
use hum_engine::{Engine, Plugins};
use hum_link::{Happened, Link};
use hum_ops::pool::Places;
use hum_ops::{perform, Deed, Workspace};
use hum_view_misc::Settings;
use plugin_host::ChildScan;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A plugin file is looked into by this program started anew with this word and the file, so that a plugin that
/// crashes takes nothing along. Not for people, so no help mentions it.
pub const SCAN: &str = "--scan-plugin-file";

/// Frames per second, whatever the sound card is set to: a script gives the same files on every computer.
pub const RATE: u32 = 48_000;

pub const PLUGINS: Opt = Opt {
    many: true,
    ..Opt::value("--plugins", "DIR", "look for plugins in this folder, and only in those given like this")
};

pub const SONG: Opt = Opt::value("--song", "DIR", "the song to work on: its folder, or its file; without it, an empty song");

/// Where plugins are looked for. The names are absolute, for a song remembers the files of its plugins.
pub fn plugin_folders(args: &Args) -> Vec<PathBuf> {
    let given: Vec<PathBuf> = args.values(PLUGINS.name).map(PathBuf::from).collect();
    let folders = if !given.is_empty() {
        given
    } else if let Some(named) = std::env::var_os("HUM_PLUGINS").filter(|named| !named.is_empty()) {
        std::env::split_paths(&named).filter(|path| !path.as_os_str().is_empty()).collect()
    } else {
        Settings::load(&Settings::path()).plugin_folders.into_iter().chain(Plugins::default().folders).collect()
    };
    folders.into_iter().map(|folder| std::path::absolute(&folder).unwrap_or(folder)).collect()
}

/// What there is to know about plugins, for an [`Engine`].
fn plugins(args: &Args) -> Plugins {
    for folder in args.values(PLUGINS.name).filter(|folder| !Path::new(folder).is_dir()) {
        complain(&format!("note: there is no folder \"{}\" to look for plugins in.", folder.to_string_lossy()));
    }
    let mut plugins = Plugins { folders: plugin_folders(args), ..Plugins::default() };
    if let Ok(program) = std::env::current_exe() {
        plugins.scan = Some(ChildScan { program, args: vec![SCAN.into()], timeout: Duration::from_secs(20) });
    }
    plugins.catalog = catalog(&plugins.folders);
    plugins
}

/// The file that remembers what was found in these folders. A list for each set of folders: one that is updated
/// for other folders forgets what it knew.
fn catalog(folders: &[PathBuf]) -> Option<PathBuf> {
    let mut hasher = DefaultHasher::new();
    folders.hash(&mut hasher);
    let cache = cache()?;
    std::fs::create_dir_all(&cache).ok()?;
    Some(cache.join(format!("plugins-{:016x}.json", hasher.finish())))
}

/// Hum's folder for what can be made anew.
fn cache() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
    let base = base.or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))?;
    Some(base.join("hum"))
}

/// An engine that knows only the plugins that were there the last time: nothing was looked for yet.
pub fn unready_engine(args: &Args, rate: u32) -> Engine {
    Engine::new(plugins(args), rate)
}

/// An engine that knows what is installed, and what is wrong with files that hold no plugin. No sound card is opened,
/// ever. With `again`, files that failed in an earlier run are looked into again.
pub fn engine(args: &Args, rate: u32, again: bool) -> Result<(Engine, Vec<String>), Stop> {
    let mut engine = Engine::new(Plugins { again, ..plugins(args) }, rate);
    engine.rescan().map_err(|why| format!("could not look for plugins: {why}."))?;
    let mut news = Vec::new();
    engine.happened(&mut news);
    let wrong = news.into_iter().filter_map(|one| if let Happened::Message(why) = one { Some(why) } else { None });
    Ok((engine, wrong.collect()))
}

/// The open song of a command, and the folder for the sounds of a song that has no file, which goes with it.
pub struct Open {
    pub ws: Workspace,
    _sounds: Scratch,
}

/// A song on an engine without a sound card: the one that is named, or an empty one. Names of files that are not
/// absolute count from `base`, as long as the song has no folder of its own.
pub fn workspace(args: &Args, song: Option<&Path>, base: &Path, rate: u32) -> Result<Open, Stop> {
    // Files that hold no plugin are of interest to "hum plugins" alone.
    let (engine, _) = engine(args, rate, false)?;
    let mut ws = Workspace::new(Box::new(engine));
    let sounds = settle_places(&mut ws, base)?;
    if let Some(song) = song {
        open(&mut ws, song)?;
    }
    Ok(Open { ws, _sounds: sounds })
}

impl Open {
    /// The song is going to be saved there at the end: a folder, or a `.hum` file.
    pub fn is_for(&mut self, place: &Path) -> Result<(), Stop> {
        let mut file = whole(place)?;
        if file.extension().is_none_or(|extension| extension != "hum") {
            file.push(hum_song::FILE_NAME);
        }
        self.ws.places.home = Some(file);
        Ok(())
    }

    /// Files of the tool `render` go there.
    pub fn renders_to(&mut self, folder: &Path) -> Result<(), Stop> {
        self.ws.places.renders = Some(whole(folder)?);
        Ok(())
    }
}

fn whole(path: &Path) -> Result<PathBuf, Stop> {
    std::path::absolute(path).map_err(|error| Stop::Failed(format!("\"{}\" is no folder: {error}.", path.display())))
}

/// A folder that is deleted with everything in it when this goes.
pub struct Scratch(Option<PathBuf>);

impl Scratch {
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self(folder)
    }

    /// Lets the folder stay for good.
    pub fn leave(mut self) {
        self.0 = None;
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // Mostly it was never made.
        if let Some(folder) = &self.0 {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

/// Tells the operations their folders. What an unsaved song keeps on disk is worth nothing once the command has
/// ended, so it lies in a folder of this process, that lives as long as the answer.
pub fn settle_places(ws: &mut Workspace, base: &Path) -> Result<Scratch, Stop> {
    let base = whole(base)?;
    let sounds = settle(ws, vec![base.clone()], Some(base));
    ws.places.used = Some(Settings::load(&Settings::path()).folders);
    Ok(sounds)
}

/// The same for the window, where the folder that Hum was started in means nothing: it is mostly the user's home, and
/// assistants shall not find it open. The [`Door`](crate::window) names the folders of samples. `songs` is where they
/// save a song that has no file yet; it is made when it is first needed.
pub fn settle_window(ws: &mut Workspace, songs: Option<PathBuf>) -> Scratch {
    settle(ws, Vec::new(), songs)
}

fn settle(ws: &mut Workspace, samples: Vec<PathBuf>, songs: Option<PathBuf>) -> Scratch {
    let sounds = cache().map(|cache| free_folder(&cache, &format!("command-{}", std::process::id())));
    let mut places = Places::default();
    (places.cache, places.samples, places.songs) = (sounds.clone(), samples, songs);
    ws.places = places;
    Scratch::new(sounds)
}

/// A folder that is not there yet. One of an earlier process with the same number may have been left for its user.
fn free_folder(cache: &Path, name: &str) -> PathBuf {
    let names = std::iter::once(name.to_owned()).chain((2..).map(|number| format!("{name}-{number}")));
    names.map(|name| cache.join(name)).find(|folder| !folder.exists()).expect("the numbers do not end")
}

/// Opens a song and tells on standard error what is missing in it. It is followed to sounds in the folders of the settings, as
/// in the window, and not in the one that the command was called in: that is mostly the user's home.
pub fn open(ws: &mut Workspace, song: &Path) -> Result<(), Stop> {
    let used = ws.places.used.clone().unwrap_or_default();
    let base = std::mem::replace(&mut ws.places.samples, used);
    let said = perform(ws, Deed::OpenSong(song.to_owned()), &mut |_| true);
    ws.places.samples = base;
    let said = said?;
    if said.contains(',') {
        complain(&format!("note: {said}"));
    }
    tell_news(ws);
    Ok(())
}

/// What the engine noticed by itself, such as a plugin that failed: on standard error, for no answer says it.
pub fn tell_news(ws: &mut Workspace) {
    let mut news = Vec::new();
    ws.link().happened(&mut news);
    for happened in news {
        match happened {
            Happened::MachineFailed { machine, why } => {
                let name = ws.song().machine(machine).map_or("a machine", |machine| &machine.name);
                complain(&format!("note: {name}: {why}"));
            }
            Happened::SampleFailed { sample, why } => {
                let name = ws.song().sample(sample).map_or("a sample", |sample| &sample.name);
                complain(&format!("note: sample {name}: {why}"));
            }
            Happened::Message(why) => complain(&format!("note: {why}")),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_was_left_for_its_user_is_not_taken_again() {
        let cache = std::env::temp_dir().join(format!("hum-left-{}", std::process::id()));
        assert_eq!(free_folder(&cache, "command-7"), cache.join("command-7"));
        std::fs::create_dir_all(cache.join("command-7")).unwrap();
        Scratch::new(Some(cache.join("command-7"))).leave();
        assert_eq!(free_folder(&cache, "command-7"), cache.join("command-7-2"));
        std::fs::remove_dir_all(cache).unwrap();
    }
}
