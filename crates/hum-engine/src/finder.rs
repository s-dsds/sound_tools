//! Which plugins there are, and loading them.

use hum_link::{PluginChoice, Template};
use hum_song::{Param, PluginRef, Ports};
use plugin_host::{find_files, scan_file, Catalog, ChildScan, Host, Kind, ParamInfo, Plugin, PluginFile, PluginInfo};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Where plugins come from. Given to the engine by whoever makes it.
#[derive(Clone, Debug)]
pub struct Plugins {
    /// What plugins are told about the program.
    pub host: Host,
    /// Folders that are searched, with those inside them.
    pub folders: Vec<PathBuf>,
    /// Single files besides, whatever they are called.
    pub files: Vec<PathBuf>,
    /// Looks into a file in a process of its own: a program that calls [`plugin_host::print_scan`] with its last
    /// argument. Without one, files are looked into in this process, and one that crashes takes it along.
    pub scan: Option<ChildScan>,
    /// Where what was found is kept between two runs.
    pub catalog: Option<PathBuf>,
    /// The first search looks again into files that failed in an earlier run. Otherwise only a second one does, which
    /// somebody asked for: a plugin that hangs is not to cost its time at every start.
    pub again: bool,
    /// The X11 display for the plugins' own windows. None for the one that the environment names.
    pub display: Option<String>,
}

impl Default for Plugins {
    /// Those installed where the plugin standard says, without a file to remember them and without a child process.
    fn default() -> Self {
        let version = env!("CARGO_PKG_VERSION").to_owned();
        Self {
            host: Host { name: "Hum".to_owned(), vendor: "dsds".to_owned(), url: String::new(), version },
            folders: plugin_host::search_paths(),
            files: Vec::new(),
            scan: None,
            catalog: None,
            again: false,
            display: None,
        }
    }
}

pub(crate) struct Finder {
    from: Plugins,
    catalog: Catalog,
    /// The folders were searched since the start.
    searched: bool,
    /// Never closed again: a library that is taken out of memory while a thread of it still runs would crash.
    open: HashMap<PathBuf, PluginFile>,
    replaced: Vec<PluginFile>,
    templates: HashMap<String, Template>,
}

impl Finder {
    pub fn new(from: Plugins) -> Self {
        // A list that cannot be read is as good as none: it is made anew.
        let catalog = from.catalog.as_deref().and_then(|path| Catalog::load(path).ok()).unwrap_or_default();
        Self { from, catalog, searched: false, open: HashMap::new(), replaced: Vec::new(), templates: HashMap::new() }
    }

    pub fn choices(&self) -> Vec<PluginChoice> {
        let choice = |info: &PluginInfo| PluginChoice {
            format: "clap".to_owned(),
            id: info.id.clone(),
            name: info.name.clone(),
            vendor: info.vendor.clone(),
            path: info.path.to_string_lossy().into_owned(),
            instrument: info.kind == Kind::Instrument,
            features: info.features.clone(),
        };
        let mut choices: Vec<_> = self.catalog.plugins().map(choice).collect();
        choices.sort_by_key(|choice| (choice.name.to_lowercase(), choice.path.clone()));
        choices
    }

    /// Searches again. Returns how many plugins there are, and what is wrong with files that hold none.
    pub fn search(&mut self) -> (usize, Vec<String>) {
        // Whoever asks again may have mended what a file missed, and that does not show in the file itself.
        if std::mem::replace(&mut self.searched, true) || self.from.again {
            let failed: Vec<PathBuf> = self.catalog.failures().map(|(path, _)| path.to_owned()).collect();
            failed.iter().for_each(|path| self.catalog.forget(path));
        }
        self.replaced.extend(self.open.drain().map(|(_, file)| file));
        self.templates.clear();
        let mut files = find_files(&self.from.folders);
        files.extend(self.from.files.iter().filter(|file| !files.contains(file)).cloned().collect::<Vec<_>>());
        let scan = &self.from.scan;
        self.catalog.update(&files, |path| look_into(scan.as_ref(), path));
        let mut wrong: Vec<_> = self.catalog.failures().map(|(path, why)| format!("{}: {why}", path.display())).collect();
        if let Some(Err(error)) = self.from.catalog.as_deref().map(|path| self.catalog.save(path)) {
            wrong.push(error.to_string());
        }
        (self.catalog.plugins().count(), wrong)
    }

    /// The file a plugin is in: the one that is named if it is one of ours and has it, else any that has it.
    fn find(&mut self, plugin: &PluginRef) -> Result<PathBuf, String> {
        if plugin.format != "clap" {
            return Err(format!("\"{}\" is a plugin of the kind \"{}\", which Hum cannot load", plugin.name, plugin.format));
        }
        if let Some(named) = self.ours(Path::new(&plugin.path)).filter(|named| self.holds(named, &plugin.id)) {
            return Ok(named);
        }
        if self.catalog.find(&plugin.id).is_none_or(|found| !found.path.is_file()) && !self.searched {
            self.search();
        }
        let found = self.catalog.find(&plugin.id).map(|info| info.path.clone());
        found.ok_or_else(|| format!("the plugin \"{}\" is not installed", if plugin.name.is_empty() { &plugin.id } else { &plugin.name }))
    }

    /// The file that a song names, if it is one that was found in the folders that the person gave, or lies in one of
    /// them. To look into any other would be to run it, and songs come from strangers. Judged with links followed; a
    /// file that is known is meant by the name it is known by.
    fn ours(&self, named: &Path) -> Option<PathBuf> {
        let real = named.canonicalize().ok().filter(|real| real.is_file())?;
        let known = || self.catalog.plugins().map(|info| &info.path).chain(&self.from.files);
        if let Some(known) = known().find(|known| *known == named) {
            return Some(known.clone());
        }
        let known = known().find(|known| known.canonicalize().is_ok_and(|known| known == real)).cloned();
        let inside = || self.from.folders.iter().filter_map(|folder| folder.canonicalize().ok()).any(|folder| real.starts_with(folder));
        known.or_else(|| inside().then(|| real.clone()))
    }

    /// Whether a file has a plugin. One that the catalogue does not know is looked into with the same care.
    fn holds(&self, path: &Path, id: &str) -> bool {
        self.open.get(path).is_some_and(|file| file.plugins().iter().any(|info| info.id == id))
            || self.catalog.plugins().any(|info| info.path == path && info.id == id)
            || look_into(self.from.scan.as_ref(), path).is_ok_and(|found| found.iter().any(|info| info.id == id))
    }

    pub fn load(&mut self, plugin: &PluginRef) -> Result<Plugin, String> {
        let path = self.find(plugin)?;
        let file = match self.open.get(&path) {
            Some(file) => file.clone(),
            None => {
                let file = PluginFile::open(&path).map_err(|error| error.to_string())?;
                self.open.insert(path, file.clone());
                file
            }
        };
        file.load(&plugin.id, &self.from.host).map_err(|error| error.to_string())
    }

    pub fn template(&mut self, format: &str, id: &str) -> Result<Template, String> {
        if let Some(template) = self.templates.get(id) {
            return Ok(template.clone());
        }
        let wanted = PluginRef { format: format.to_owned(), id: id.to_owned(), name: String::new(), path: String::new() };
        let plugin = self.load(&wanted)?;
        let info = plugin.info();
        let path = info.path.to_string_lossy().into_owned();
        let named = PluginRef { format: "clap".to_owned(), id: info.id.clone(), name: info.name.clone(), path };
        let template = Template { plugin: named, ports: ports(&plugin), params: params(&plugin) };
        self.templates.insert(id.to_owned(), template.clone());
        Ok(template)
    }
}

fn look_into(scan: Option<&ChildScan>, path: &Path) -> plugin_host::Result<Vec<PluginInfo>> {
    match scan {
        Some(child) => child.scan(path),
        None => scan_file(path),
    }
}

/// The plugin's ports as the song records them.
pub(crate) fn ports(plugin: &Plugin) -> Ports {
    // A port without a name still takes its place, for ports go by number.
    let named = |name: &str, n: usize, word: &str| if name.is_empty() { format!("{word} {}", n + 1) } else { name.to_owned() };
    let audio = |ports: &[plugin_host::AudioPort], word| ports.iter().enumerate().map(|(n, p)| named(&p.name, n, word)).collect();
    let notes = |ports: &[plugin_host::NotePort], word| ports.iter().enumerate().map(|(n, p)| named(&p.name, n, word)).collect();
    Ports {
        audio_in: audio(plugin.audio_inputs(), "In"),
        audio_out: audio(plugin.audio_outputs(), "Out"),
        note_in: notes(plugin.note_inputs(), "Notes"),
        note_out: notes(plugin.note_outputs(), "Notes"),
    }
}

/// The plugin's parameters with their values, as the song records them.
pub(crate) fn params(plugin: &Plugin) -> Vec<Param> {
    plugin.params().iter().filter_map(|info| param(info, plugin.param_value(info.id))).collect()
}

/// None for one that makes no sense, which the song would refuse.
fn param(info: &ParamInfo, value: Option<f64>) -> Option<Param> {
    let sound = info.min.is_finite() && info.max.is_finite() && info.max >= info.min;
    let within = |value: f64| if value.is_finite() { value.clamp(info.min, info.max) } else { info.min };
    sound.then(|| Param {
        id: info.id,
        name: info.name.clone(),
        module: info.module.clone(),
        min: info.min,
        max: info.max,
        default: within(info.default),
        value: within(value.unwrap_or(info.default)),
        stepped: info.flags.stepped,
        hidden: info.flags.hidden,
        automatable: info.flags.automatable && !info.flags.read_only,
    })
}
