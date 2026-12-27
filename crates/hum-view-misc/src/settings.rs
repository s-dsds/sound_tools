//! What Hum remembers between runs, in a small text file of `key = value` lines. A key that holds several values
//! (devices, folders, songs) has a line for each.

use hum_screen::Theme;
use std::io::Write;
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
    /// MIDI devices that are not listened to, by name. A new one is.
    pub midi_off: Vec<String>,
    /// Folders searched for plugins besides the usual ones.
    pub plugin_folders: Vec<PathBuf>,
    /// Songs opened lately, the latest first.
    pub recent: Vec<PathBuf>,
    /// Folders used lately in the files screen, the latest first.
    pub folders: Vec<PathBuf>,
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
            midi_off: Vec::new(),
            plugin_folders: Vec::new(),
            recent: Vec::new(),
            folders: Vec::new(),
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
        let mut settings = Self::default();
        let Ok(bytes) = std::fs::read(path) else {
            return settings;
        };
        for line in String::from_utf8_lossy(&bytes).lines() {
            if !line.trim().is_empty() && !settings.take(line) {
                settings.other.push(line.to_owned());
            }
        }
        settings
    }

    /// Reads one line. False if it is none of ours. A value that makes no sense leaves what was there.
    fn take(&mut self, line: &str) -> bool {
        let Some((key, value)) = line.split_once('=') else {
            return false;
        };
        // Names of devices and folders may begin or end with spaces: only the one after the sign goes.
        let value = value.strip_prefix(' ').unwrap_or(value);
        let word = value.trim();
        match key.trim() {
            "theme" => {
                if let Some(theme) = Theme::by_name(word) {
                    self.theme = theme.name.into();
                }
            }
            "scale" => read(word, 1..=4, &mut self.scale),
            "font" if word == "tall" => self.tall_font = true,
            "font" if word == "square" => self.tall_font = false,
            "font" => {}
            "output" => self.output = value.into(),
            "sample_rate" => read(word, 8_000..=384_000, &mut self.sample_rate),
            "period_frames" => read(word, 16..=8192, &mut self.period_frames),
            "midi_off" => self.midi_off.push(value.into()),
            // Older versions wrote what was switched on last, and then left out everything else.
            "midi" => {}
            "plugin_folder" => self.plugin_folders.push(value.into()),
            "recent" => self.recent.push(value.into()),
            "folder" => self.folders.push(value.into()),
            "assistants" if word == "yes" => self.assistants = true,
            "assistants" => self.assistants = false,
            _ => return false,
        }
        true
    }

    /// Through a file beside it that takes its name at the end, so that there is never half a file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let part = path.with_extension(format!("part-{}", std::process::id()));
        let done = std::fs::File::create(&part).and_then(|mut file| {
            file.write_all(self.to_text().as_bytes())?;
            file.sync_all()?;
            std::fs::rename(&part, path)
        });
        if done.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        done
    }

    fn to_text(&self) -> String {
        let mut lines = vec![
            format!("theme = {}", self.theme),
            format!("scale = {}", self.scale),
            format!("font = {}", if self.tall_font { "tall" } else { "square" }),
            format!("output = {}", self.output),
            format!("sample_rate = {}", self.sample_rate),
            format!("period_frames = {}", self.period_frames),
            format!("assistants = {}", if self.assistants { "yes" } else { "no" }),
        ];
        lines.extend(self.midi_off.iter().map(|name| format!("midi_off = {name}")));
        let paths = [("plugin_folder", &self.plugin_folders), ("recent", &self.recent), ("folder", &self.folders)];
        for (key, paths) in paths {
            // A path that is no text cannot be kept in a text file.
            lines.extend(paths.iter().filter_map(|path| path.to_str()).map(|path| format!("{key} = {path}")));
        }
        // A line break inside a name would make two lines of it.
        lines.retain(|line| !line.contains(['\n', '\r']));
        lines.extend(self.other.iter().cloned());
        lines.join("\n") + "\n"
    }
}

/// Takes a number that lies in the range.
fn read<T: std::str::FromStr + PartialOrd>(text: &str, range: std::ops::RangeInclusive<T>, into: &mut T) {
    if let Some(value) = text.parse().ok().filter(|value| range.contains(value)) {
        *into = value;
    }
}
