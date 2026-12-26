//! Finding plugin files, and looking into them without risk.

use crate::{Error, PluginFile, PluginInfo, Result};
use std::collections::{HashSet, VecDeque};
use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::Duration;

/// Where the CLAP standard tells hosts to look: first the folders of `$CLAP_PATH`, then those of the system.
pub fn search_paths() -> Vec<PathBuf> {
    search_paths_from(std::env::var_os("CLAP_PATH").as_deref(), &system_paths())
}

/// [`search_paths`] with another `$CLAP_PATH` and other system folders. Each folder comes once.
pub fn search_paths_from(clap_path: Option<&OsStr>, system: &[PathBuf]) -> Vec<PathBuf> {
    let own = clap_path.map(std::env::split_paths).into_iter().flatten().filter(|path| !path.as_os_str().is_empty());
    let mut seen = HashSet::new();
    own.chain(system.iter().cloned()).filter(|path| seen.insert(path.clone())).collect()
}

fn system_paths() -> Vec<PathBuf> {
    let under = |variable: &str, rest: &str| std::env::var_os(variable).map(|base| PathBuf::from(base).join(rest));
    let (own, shared) = if cfg!(target_os = "windows") {
        (under("LOCALAPPDATA", "Programs/Common/CLAP"), under("COMMONPROGRAMFILES", "CLAP"))
    } else if cfg!(target_os = "macos") {
        (under("HOME", "Library/Audio/Plug-Ins/CLAP"), Some(PathBuf::from("/Library/Audio/Plug-Ins/CLAP")))
    } else {
        (under("HOME", ".clap"), Some(PathBuf::from("/usr/lib/clap")))
    };
    own.into_iter().chain(shared).collect()
}

/// All plugin files in these folders and the folders inside them, sorted. What cannot be read is passed over.
pub fn find_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    let (mut files, mut seen) = (Vec::new(), HashSet::new());
    // The nearest folders first, so that a file reached in several ways is known by the shortest.
    let mut folders = VecDeque::from(paths.to_vec());
    while let Some(folder) = folders.pop_front() {
        // Links may lead back to where one came from, or to the same folder twice.
        let Ok(real) = folder.canonicalize() else { continue };
        if !seen.insert(real) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for path in entries.flatten().map(|entry| entry.path()) {
            let named = path.extension().is_some_and(|extension| extension == "clap");
            // On macOS a plugin is itself a folder.
            if named && (path.is_file() || cfg!(target_os = "macos")) {
                files.push(path);
            } else if path.is_dir() {
                folders.push_back(path);
            }
        }
    }
    files.sort();
    files.dedup();
    files
}

/// What is in a plugin file. Runs code of the plugin in this process: see [`ChildScan`] for files not known yet.
pub fn scan_file(path: &Path) -> Result<Vec<PluginInfo>> {
    Ok(PluginFile::open(path)?.plugins())
}

/// Begins the line with the answer, since plugins may print things of their own.
const ANSWER: &str = "plugin-host-scan:";

/// The child's side of [`ChildScan`]: scans one file and prints what it found. The program should then exit.
pub fn print_scan(path: &Path) {
    let answer = scan_file(path).map_err(|error| match error {
        Error::File(why) => why,
        other => other.to_string(),
    });
    let answer = answer.map(|mut plugins| {
        // The parent knows the path, and JSON cannot hold every one.
        plugins.iter_mut().for_each(|plugin| plugin.path = PathBuf::new());
        plugins
    });
    let text = serde_json::to_string(&answer).expect("plain strings");
    let mut out = std::io::stdout().lock();
    // A parent that is gone needs no answer.
    let _ = writeln!(out, "\n{ANSWER}{text}").and_then(|()| out.flush());
}

/// Scans in a process of its own, so that a plugin that crashes or hangs does not take the application along.
#[derive(Clone, Debug)]
pub struct ChildScan {
    /// A program that calls [`print_scan`] with its last argument; often the application itself.
    pub program: PathBuf,
    /// Go before the path of the plugin file.
    pub args: Vec<OsString>,
    pub timeout: Duration,
}

impl ChildScan {
    pub fn scan(&self, path: &Path) -> Result<Vec<PluginInfo>> {
        let failed = |error: std::io::Error| Error::Child(error.to_string());
        let mut command = Command::new(&self.program);
        command.args(&self.args).arg(path).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = command.spawn().map_err(failed)?;
        let out = child.stdout.take().expect("piped");
        // On a thread of its own: reading cannot time out, and a full pipe would block the child.
        let (send, answer) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).split(b'\n').map_while(|line| line.ok()) {
                let line = String::from_utf8_lossy(&line).into_owned();
                if let Some(text) = line.strip_prefix(ANSWER) {
                    let _ = send.send(text.to_owned());
                    return;
                }
            }
        });
        let answer = answer.recv_timeout(self.timeout);
        // Whatever comes after the answer does not matter, such as a crash while the plugin is unloaded.
        let ended = if matches!(answer, Err(RecvTimeoutError::Disconnected)) { child.try_wait().ok().flatten() } else { None };
        let _ = child.kill();
        let ended = ended.or(child.wait().ok());
        let text = match answer {
            Ok(text) => text,
            Err(RecvTimeoutError::Timeout) => return Err(Error::TimedOut),
            Err(RecvTimeoutError::Disconnected) => {
                return Err(Error::Child(ended.map_or("it ended without an answer".into(), |status| status.to_string())));
            }
        };
        let plugins: std::result::Result<Vec<PluginInfo>, String> =
            serde_json::from_str(&text).map_err(|error| Error::Child(error.to_string()))?;
        let mut plugins = plugins.map_err(Error::File)?;
        plugins.iter_mut().for_each(|plugin| plugin.path = path.to_owned());
        Ok(plugins)
    }
}
