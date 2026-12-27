//! The program under test, in a home of its own.
#![allow(dead_code)]

pub mod assistant;
pub mod plugins;
pub mod song;

use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

/// A folder that stands for a user's home and goes away with this value. Programs started from it know nothing of
/// the real one: not its settings, nor its plugins, nor its display.
pub struct Home(pub PathBuf);

/// How the program ended.
#[derive(Debug)]
pub struct Ended {
    pub code: i32,
    pub out: String,
    pub err: String,
}

impl Home {
    pub fn new() -> Home {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let name = format!("hum-test-{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        for folder in ["config", "data", "cache", "run", "no-plugins"] {
            std::fs::create_dir_all(path.join(folder)).unwrap();
        }
        Home(path)
    }

    pub fn path(&self, inside: &str) -> PathBuf {
        self.0.join(inside)
    }

    pub fn write(&self, inside: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path(inside);
        std::fs::write(&path, text).unwrap();
        path
    }

    /// The program, ready to be started. It finds no plugins unless the test says where they are.
    pub fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hum"));
        for variable in ["DISPLAY", "WAYLAND_DISPLAY", "CLAP_PATH", "XDG_CONFIG_DIRS", "XDG_DATA_DIRS"] {
            command.env_remove(variable);
        }
        command
            .current_dir(&self.0)
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("XDG_DATA_HOME", self.path("data"))
            .env("XDG_CACHE_HOME", self.path("cache"))
            .env("XDG_RUNTIME_DIR", self.path("run"))
            .env("HUM_PLUGINS", self.path("no-plugins"));
        command
    }

    /// The program with the plugins of this repository, and no others.
    pub fn with_plugins(&self) -> Command {
        let mut command = self.command();
        command.env("HUM_PLUGINS", plugins::folder());
        command
    }

    pub fn play<S: AsRef<OsStr>>(&self, words: &[S]) -> Ended {
        finish(self.with_plugins().args(words), "")
    }

    pub fn hum<S: AsRef<OsStr>>(&self, words: &[S]) -> Ended {
        self.hum_with(words, "")
    }

    /// With something on standard input.
    pub fn hum_with<S: AsRef<OsStr>>(&self, words: &[S], input: &str) -> Ended {
        finish(self.command().args(words), input)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn finish(command: &mut Command, input: &str) -> Ended {
    let command = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    // Not all commands read it; that is no failure.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let ended = child.wait_with_output().unwrap();
    Ended {
        code: ended.status.code().unwrap_or(-1),
        out: String::from_utf8(ended.stdout).unwrap(),
        err: String::from_utf8(ended.stderr).unwrap(),
    }
}

impl Ended {
    /// What a command printed that must have gone well.
    #[track_caller]
    pub fn well(self) -> String {
        assert_eq!((self.code, self.err.as_str()), (0, ""), "{}", self.out);
        self.out
    }
}

/// Everything inside a folder, by its name from there.
pub fn files_in(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_owned()];
    while let Some(next) = open.pop() {
        for path in std::fs::read_dir(next).unwrap().map(|entry| entry.unwrap().path()) {
            match path.is_dir() {
                true => open.push(path),
                false => found.push(path.strip_prefix(folder).unwrap().to_string_lossy().into_owned()),
            }
        }
    }
    found.sort();
    found
}
