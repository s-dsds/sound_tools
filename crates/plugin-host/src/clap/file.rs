//! Opening plugin files.

use super::Plugin;
use crate::{Error, Host, Kind, PluginInfo, Result};
use clack_host::plugin::PluginDescriptor;
use clack_host::prelude::PluginEntry;
use clap_sys::entry::clap_plugin_entry;
use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};

/// An open plugin file. It stays loaded as long as this or a plugin from it exists.
#[derive(Clone)]
pub struct PluginFile {
    entry: PluginEntry,
    path: PathBuf,
}

impl PluginFile {
    /// Loads the file into this process, which runs code of the plugin.
    pub fn open(path: &Path) -> Result<Self> {
        // A bare file name would be looked for in the folders of the system's libraries.
        let path = std::path::absolute(path).map_err(|error| Error::File(error.to_string()))?;
        // SAFETY: nothing can prove that a file keeps to the standard. That is the risk of any plugin host.
        let entry = unsafe { PluginEntry::load(&path) }.map_err(|error| Error::File(error.to_string()))?;
        Ok(Self { entry, path })
    }

    /// Plugins that are linked into the application. `path` is where they are told to live.
    ///
    /// # Safety
    /// The entry must keep to the CLAP standard.
    pub unsafe fn linked(entry: &'static clap_plugin_entry, path: &Path) -> Result<Self> {
        let told = CString::new(path.to_string_lossy().into_owned()).map_err(|error| Error::File(error.to_string()))?;
        // SAFETY: as promised by the caller.
        let entry = unsafe { PluginEntry::load_from_raw(entry, &told) }.map_err(|error| Error::File(error.to_string()))?;
        Ok(Self { entry, path: path.to_owned() })
    }

    /// What is in the file, in its own order. Plugins without an id are left out.
    pub fn plugins(&self) -> Vec<PluginInfo> {
        let Some(factory) = self.entry.get_plugin_factory() else { return Vec::new() };
        factory.plugin_descriptors().filter_map(|descriptor| self.info(descriptor)).collect()
    }

    fn info(&self, descriptor: &PluginDescriptor) -> Option<PluginInfo> {
        let text = |text: Option<&CStr>| text.map(|text| text.to_string_lossy().into_owned()).unwrap_or_default();
        let id = descriptor.id().filter(|id| !id.is_empty())?;
        let features: Vec<String> = descriptor.features().map(|feature| text(Some(feature))).collect();
        Some(PluginInfo {
            path: self.path.clone(),
            id: text(Some(id)),
            name: text(descriptor.name()),
            vendor: text(descriptor.vendor()),
            version: text(descriptor.version()),
            description: text(descriptor.description()),
            kind: Kind::from_features(&features),
            features,
        })
    }

    /// Makes an instance. The thread that calls this is the plugin's main thread from then on.
    pub fn load(&self, id: &str, host: &Host) -> Result<Plugin> {
        let info = self.plugins().into_iter().find(|plugin| plugin.id == id);
        Plugin::new(&self.entry, info.ok_or_else(|| Error::Create(format!("no plugin {id} in the file")))?, host)
    }
}
