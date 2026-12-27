//! The presets: the factory's, and the user's own files in a folder.

use super::history::{clean_name, NAME_LEN};
use super::{lock, Core, MAX_PATCH_BYTES};
use keys_engine::{factory_patches, Patch, PatchError};
use serde::Deserialize;
use std::io::Read;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

/// Extension of preset files.
pub const EXTENSION: &str = "keys";
/// Most preset files listed, to survive a folder that is something else entirely.
const MAX_FILES: usize = 5000;
/// Category of a preset file that names none.
const NO_CATEGORY: &str = "User";
/// Name of a preset saved without one.
const UNTITLED: &str = "Untitled";

/// Which preset.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PresetId {
    /// Index in `keys_engine::factory_patches()`.
    Factory(usize),
    /// A file.
    User(PathBuf),
}

/// A line of the preset browser.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub id: PresetId,
    pub name: String,
    pub category: String,
}

impl Preset {
    /// Whether it is one of the user's own files.
    pub fn is_user(&self) -> bool {
        matches!(self.id, PresetId::User(_))
    }
}

/// A preset could not be written, read or deleted.
#[derive(Debug)]
pub enum PresetError {
    Io(std::io::Error),
    Format(PatchError),
    /// More than [`MAX_PATCH_BYTES`].
    TooLarge,
    /// The user has no folder for presets.
    NoFolder,
    /// Not a preset that can be deleted (the factory's), or it does not exist.
    NotFound,
}

impl std::fmt::Display for PresetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Format(e) => write!(f, "{e}"),
            Self::TooLarge => f.write_str("the file is too large to be a preset"),
            Self::NoFolder => f.write_str("there is no folder for presets"),
            Self::NotFound => f.write_str("there is no such preset"),
        }
    }
}

impl std::error::Error for PresetError {}

/// Where the user's presets are: `$XDG_DATA_HOME/dsds/keys`, or `~/.local/share/dsds/keys`.
pub fn user_folder() -> Option<PathBuf> {
    let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let data = absolute("XDG_DATA_HOME").or_else(|| absolute("HOME").map(|home| home.join(".local/share")))?;
    Some(data.join("dsds").join("keys"))
}

pub(super) struct Library {
    /// The factory's presets by category, then the user's.
    presets: Arc<Vec<Preset>>,
    /// Counts changes, so a scan of the folder that a save overtook is not believed.
    generation: u64,
    scanning: bool,
}

impl Library {
    pub(super) fn new() -> Self {
        Self { presets: Arc::new(with_user(Vec::new())), generation: 0, scanning: false }
    }
}

/// The complete list, with the user's presets `user`.
fn with_user(mut user: Vec<Preset>) -> Vec<Preset> {
    let patches = factory_patches();
    let mut categories: Vec<&str> = Vec::new();
    for patch in patches {
        if !categories.contains(&patch.category.as_str()) {
            categories.push(&patch.category);
        }
    }
    let mut list = Vec::with_capacity(patches.len() + user.len());
    for category in categories {
        let these = patches.iter().enumerate().filter(|(_, p)| p.category == category);
        list.extend(these.map(|(i, p)| Preset { id: PresetId::Factory(i), name: p.name.clone(), category: p.category.clone() }));
    }
    user.sort_by_cached_key(|p| (p.category.to_lowercase(), p.name.to_lowercase()));
    list.extend(user);
    list
}

/// The factory preset called what `patch` is called.
pub(super) fn factory_id(patch: &Patch) -> Option<PresetId> {
    factory_patches().iter().position(|p| p.name == patch.name && p.category == patch.category).map(PresetId::Factory)
}

/// Reads a file of at most [`MAX_PATCH_BYTES`].
pub(super) fn read_file(path: &Path) -> Result<Vec<u8>, PresetError> {
    // A pipe or device would keep the thread waiting forever.
    if !std::fs::metadata(path).map_err(PresetError::Io)?.is_file() {
        return Err(PresetError::NotFound);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(MAX_PATCH_BYTES + 1).read_to_end(&mut bytes)).map_err(PresetError::Io)?;
    if bytes.len() as u64 > MAX_PATCH_BYTES {
        return Err(PresetError::TooLarge);
    }
    Ok(bytes)
}

/// Just the parts of a preset file the list shows.
#[derive(Deserialize)]
struct Head {
    format: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    category: String,
}

fn stem(path: &Path) -> String {
    path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// What a preset is called whose file at `path` says `name`.
fn name_in(mut name: String, path: &Path) -> String {
    clean_name(&mut name);
    if name.trim().is_empty() {
        name = stem(path);
        clean_name(&mut name);
    }
    name
}

/// What the user typed for a name; `default` if there is nothing in it.
fn typed(text: &str, default: &str) -> String {
    let text: String = text.trim().chars().filter(|c| !c.is_control()).take(NAME_LEN).collect();
    if text.is_empty() {
        default.to_owned()
    } else {
        text
    }
}

/// Where to write first what will be at `path`: a name nobody else uses, not even another instance
/// of the plugin in this process.
fn temp_beside(path: &Path) -> PathBuf {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}-{}.tmp", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    path.with_file_name(name)
}

fn is_preset_file(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// The presets in `folder` and the folders directly in it. Files that are not presets are left
/// out. Ends early once `stop` says so.
fn scan(folder: &Path, stop: &dyn Fn() -> bool) -> Vec<Preset> {
    let list = |dir: &Path| -> Vec<PathBuf> { std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default() };
    let mut files = Vec::new();
    for path in list(folder) {
        if path.is_dir() {
            files.extend(list(&path).into_iter().filter(|p| is_preset_file(p)));
        } else if is_preset_file(&path) {
            files.push(path);
        }
    }
    files.sort();
    files.truncate(MAX_FILES);
    files.into_iter().take_while(|_| !stop()).filter_map(|path| read_head(&path)).collect()
}

fn read_head(path: &Path) -> Option<Preset> {
    let head: Head = serde_json::from_slice(&read_file(path).ok()?).ok()?;
    if head.format != keys_engine::file::FORMAT {
        return None;
    }
    let name = name_in(head.name, path);
    let mut category = head.category;
    clean_name(&mut category);
    if category.trim().is_empty() {
        category = NO_CATEGORY.to_owned();
    }
    Some(Preset { id: PresetId::User(path.to_owned()), name, category })
}

/// A file name (without its extension) for a preset called `name`: whatever a file system might
/// refuse or take for a path becomes "_".
pub(super) fn file_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '_' } else { c })
        .take(NAME_LEN)
        .collect();
    // Dots in front hide a file, and dots or spaces at the end get lost on some systems.
    let safe = safe.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if safe.is_empty() {
        UNTITLED.to_owned()
    } else {
        safe.to_owned()
    }
}

fn scan_worker(me: Weak<Core>) {
    while me.upgrade().is_some_and(|core| core.scan_once()) {}
}

impl Core {
    /// Every preset: the factory's grouped by category, then the user's by category and name.
    /// Cheap (a shared pointer).
    pub fn presets(&self) -> Arc<Vec<Preset>> {
        Arc::clone(&lock(&self.library).presets)
    }

    /// Where the user's presets are saved, if they can be.
    pub fn preset_folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// Reads the user's folder again, in the background; [`Core::revision`] changes when done.
    pub fn rescan_presets(&self) {
        if self.folder.is_none() {
            return;
        }
        {
            let mut library = lock(&self.library);
            library.generation += 1;
            if std::mem::replace(&mut library.scanning, true) {
                return;
            }
        }
        if !self.spawn("keys-presets", scan_worker) {
            lock(&self.library).scanning = false;
        }
    }

    /// Whether the user's folder is still being read.
    pub fn is_scanning(&self) -> bool {
        lock(&self.library).scanning
    }

    /// Scan thread: reads the folder once; true if it has to be read again.
    fn scan_once(&self) -> bool {
        let generation = lock(&self.library).generation;
        // A bug in here must not leave the list waiting forever.
        let read = |folder: &Path| catch_unwind(AssertUnwindSafe(|| scan(folder, &|| self.stopping()))).ok();
        let user = self.folder.as_deref().filter(|_| !self.stopping()).and_then(read).unwrap_or_default();
        {
            let mut library = lock(&self.library);
            if library.generation != generation && !self.stopping() {
                return true;
            }
            self.shelve(&mut library, user);
            library.scanning = false;
        }
        self.tell_presets_changed();
        self.touch();
        false
    }

    /// Makes `user` the user's presets.
    fn shelve(&self, library: &mut Library, user: Vec<Preset>) {
        let presets = with_user(user);
        if *library.presets != presets {
            library.presets = Arc::new(presets);
            self.presets_changed.store(true, Ordering::Release);
        }
    }

    /// Wakes the main thread, which tells the host. Not while the library is locked.
    fn tell_presets_changed(&self) {
        if self.presets_changed.load(Ordering::Acquire) {
            self.notify_main_thread();
        }
    }

    /// Puts `preset` (or, with None, nothing) in place of the listed preset at `path`.
    fn relist(&self, path: &Path, preset: Option<Preset>) {
        {
            let mut library = lock(&self.library);
            library.generation += 1;
            let mut user: Vec<Preset> = library.presets.iter().filter(|p| p.is_user()).cloned().collect();
            user.retain(|p| !matches!(&p.id, PresetId::User(p) if p == path));
            user.extend(preset);
            self.shelve(&mut library, user);
        }
        self.tell_presets_changed();
        self.touch();
    }

    /// The user preset called `name` in `category`, as far as the folder has been read.
    pub(super) fn find_preset(&self, name: &str, category: &str) -> Option<PresetId> {
        self.presets().iter().find(|p| p.name == name && p.category == category).map(|p| p.id.clone())
    }

    /// Loads a sound that is no preset of the library as one undo step.
    pub fn load_patch(&self, patch: Patch) {
        let preset = factory_id(&patch);
        self.replace(patch, preset);
    }

    /// Goes to the init sound, as one undo step.
    pub fn init(&self) {
        self.load_patch(Patch::init());
    }

    /// Loads a preset as one undo step. On an error the sound stays as it is.
    pub fn load_preset(&self, id: &PresetId) -> Result<(), PresetError> {
        let patch = match id {
            PresetId::Factory(index) => factory_patches().get(*index).cloned().ok_or(PresetError::NotFound)?,
            PresetId::User(path) => {
                let mut patch = Patch::from_json(&read_file(path)?).map_err(PresetError::Format)?;
                patch.name = name_in(patch.name, path);
                patch
            }
        };
        self.replace(patch, Some(id.clone()));
        Ok(())
    }

    /// Loads a preset file from anywhere (dropped on the window, say), as one undo step.
    pub fn load_file(&self, path: &Path) -> Result<(), PresetError> {
        self.load_preset(&PresetId::User(path.to_owned()))
    }

    /// Loads the preset after the current one in [`Core::presets`], around the end to the first.
    pub fn next_preset(&self) {
        self.move_preset(1);
    }

    /// Loads the preset before the current one, around the start to the last.
    pub fn previous_preset(&self) {
        self.move_preset(-1);
    }

    fn move_preset(&self, by: isize) {
        let list = self.presets();
        let (name, category) = self.title();
        let here = self
            .preset()
            .and_then(|id| list.iter().position(|p| p.id == id))
            .or_else(|| list.iter().position(|p| p.name == name && p.category == category));
        let count = list.len() as isize;
        // From nowhere, forward is the first and back is the last.
        let mut at = here.map_or(if by > 0 { -1 } else { 0 }, |i| i as isize);
        // A file that is gone or damaged is passed over.
        for _ in 0..count {
            at = (at + by).rem_euclid(count);
            if self.load_preset(&list[at as usize].id).is_ok() {
                return;
            }
        }
    }

    /// Whether [`Core::save_preset`] would replace a preset of that name, so the editor can ask
    /// first.
    pub fn preset_exists(&self, name: &str) -> bool {
        self.save_path(&typed(name, UNTITLED)).is_ok_and(|(_, exists)| exists)
    }

    /// Where a preset called `name` goes, and whether that replaces one of the same name. Two
    /// names that make the same file name do not overwrite each other.
    fn save_path(&self, name: &str) -> Result<(PathBuf, bool), PresetError> {
        let folder = self.folder.as_deref().ok_or(PresetError::NoFolder)?;
        let base = file_name(name);
        for n in 1..1000 {
            let numbered = if n == 1 { format!("{base}.{EXTENSION}") } else { format!("{base} {n}.{EXTENSION}") };
            let path = folder.join(numbered);
            if path.symlink_metadata().is_err() {
                return Ok((path, false));
            }
            if read_head(&path).is_some_and(|p| p.name == name) {
                return Ok((path, true));
            }
        }
        Err(PresetError::NotFound)
    }

    /// Saves the sound as the user's preset `name` in `category`, replacing one of the same name;
    /// the sound is then that preset, unmodified. Both are trimmed; an empty name is "Untitled".
    pub fn save_preset(&self, name: &str, category: &str) -> Result<PresetId, PresetError> {
        let (name, category) = (typed(name, UNTITLED), typed(category, NO_CATEGORY));
        let (path, _) = self.save_path(&name)?;
        let (mut patch, sound) = self.snapshot();
        (patch.name, patch.category) = (name.clone(), category.clone());
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(PresetError::Io)?;
        }
        // Through a temporary file, so a failed write leaves the old file whole.
        let temp = temp_beside(&path);
        std::fs::write(&temp, patch.to_json()).and_then(|()| std::fs::rename(&temp, &path)).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            PresetError::Io(e)
        })?;
        let id = PresetId::User(path.clone());
        self.mark_saved(id.clone(), patch, sound);
        self.relist(&path, Some(Preset { id: id.clone(), name, category }));
        Ok(id)
    }

    /// Deletes one of the user's presets. The sound playing stays, even if it came from it.
    pub fn delete_preset(&self, id: &PresetId) -> Result<(), PresetError> {
        let listed = self.presets().iter().any(|p| p.id == *id);
        let PresetId::User(path) = id else { return Err(PresetError::NotFound) };
        // Only what the library lists: a file loaded from elsewhere is not ours to delete.
        if !listed {
            return Err(PresetError::NotFound);
        }
        std::fs::remove_file(path).map_err(PresetError::Io)?;
        self.forget_preset(id);
        self.relist(path, None);
        Ok(())
    }
}
