//! The plugins that were found, kept between runs of the application.

use crate::{Error, PluginInfo, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Tells whether a file is still the one that was scanned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    size: u64,
    /// Since 1970.
    seconds: u64,
    nanoseconds: u32,
}

impl Stamp {
    fn of(path: &Path) -> Option<Self> {
        let data = std::fs::metadata(path).ok()?;
        let age = data.modified().ok()?.duration_since(UNIX_EPOCH).unwrap_or_default();
        Some(Self { size: data.len(), seconds: age.as_secs(), nanoseconds: age.subsec_nanos() })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Scanned {
    stamp: Stamp,
    /// Failures are kept too: a plugin that crashes should not do so at each start.
    found: std::result::Result<Vec<PluginInfo>, String>,
}

/// What was found in which file. Scans a file again only when it has changed.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    files: BTreeMap<PathBuf, Scanned>,
}

/// The saved form.
#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    files: Vec<(PathBuf, Scanned)>,
}

const VERSION: u32 = 1;

impl Catalog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Brings the catalog up to date with these files, as from [`find_files`](crate::find_files): scans new and
    /// changed ones and forgets those that are not among them. Returns how many were scanned.
    pub fn update(&mut self, files: &[PathBuf], mut scan: impl FnMut(&Path) -> Result<Vec<PluginInfo>>) -> usize {
        self.files.retain(|path, _| files.contains(path));
        let mut scanned = 0;
        for path in files {
            let Some(stamp) = Stamp::of(path) else {
                self.files.remove(path);
                continue;
            };
            if self.files.get(path).is_none_or(|known| known.stamp != stamp) {
                let found = scan(path).map_err(|error| error.to_string());
                self.files.insert(path.clone(), Scanned { stamp, found });
                scanned += 1;
            }
        }
        scanned
    }

    /// The next [`update`](Self::update) scans this file again, even if it has not changed.
    pub fn forget(&mut self, path: &Path) {
        self.files.remove(path);
    }

    /// Ordered by file.
    pub fn plugins(&self) -> impl Iterator<Item = &PluginInfo> {
        self.files.values().filter_map(|file| file.found.as_ref().ok()).flatten()
    }

    /// The files that could not be scanned, and why.
    pub fn failures(&self) -> impl Iterator<Item = (&Path, &str)> {
        self.files.iter().filter_map(|(path, file)| Some((path.as_path(), file.found.as_ref().err()?.as_str())))
    }

    pub fn find(&self, id: &str) -> Option<&PluginInfo> {
        self.plugins().find(|plugin| plugin.id == id)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        // JSON holds text only: files with other names are scanned again next time.
        let files = self.files.iter().filter(|(path, _)| path.to_str().is_some());
        let saved = Saved { version: VERSION, files: files.map(|(path, file)| (path.clone(), file.clone())).collect() };
        let text = serde_json::to_vec_pretty(&saved).map_err(|error| Error::Catalog(error.to_string()))?;
        // Written beside it first, so that a crash never leaves half a file.
        let mut beside = path.as_os_str().to_owned();
        beside.push(format!(".{}.new", std::process::id()));
        std::fs::write(&beside, text)
            .and_then(|()| std::fs::rename(&beside, path))
            .map_err(|error| Error::Catalog(error.to_string()))
    }

    /// After an error, starting with an empty catalog costs no more than a new scan.
    pub fn load(path: &Path) -> Result<Self> {
        let failed = |error: &dyn std::error::Error| Error::Catalog(error.to_string());
        let text = std::fs::read(path).map_err(|error| failed(&error))?;
        let saved: Saved = serde_json::from_slice(&text).map_err(|error| failed(&error))?;
        if saved.version != VERSION {
            return Err(Error::Catalog(format!("saved by another version ({})", saved.version)));
        }
        Ok(Self { files: saved.files.into_iter().collect() })
    }
}
