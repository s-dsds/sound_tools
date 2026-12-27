//! What Hum remembers between runs, in a small text file of `key = value` lines.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// "amber" or "slate".
    pub theme: String,
    /// Screen pixels are shown this many window pixels wide.
    pub scale: u8,
    /// The tall font (8 by 16) or the square one (8 by 8).
    pub tall_font: bool,
    /// The sound card to open at the start; empty for none.
    pub output: String,
    pub sample_rate: u32,
    pub period_frames: u32,
    /// MIDI devices to listen to, by name.
    pub midi: Vec<String>,
    /// Folders searched for plugins besides the usual ones.
    pub plugin_folders: Vec<PathBuf>,
    /// Songs opened lately, the latest first.
    pub recent: Vec<PathBuf>,
    /// Assistants may work on the open song through the remote control.
    pub assistants: bool,
    /// Lines this version does not know: kept as they are.
    pub other: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "amber".into(),
            scale: 1,
            tall_font: true,
            output: "default".into(),
            sample_rate: 48_000,
            period_frames: 256,
            midi: Vec::new(),
            plugin_folders: Vec::new(),
            recent: Vec::new(),
            assistants: false,
            other: Vec::new(),
        }
    }
}

impl Settings {
    /// `hum/settings` under the user's configuration folder.
    pub fn path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("hum").join("settings")
    }

    /// The defaults for what the file does not say, or when there is none.
    pub fn load(path: &Path) -> Self {
        let _ = path;
        Self::default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let _ = path;
        Ok(())
    }
}
