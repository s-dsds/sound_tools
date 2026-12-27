//! Where the running Hum and `hum mcp` meet: a Unix socket in a folder that only the user can open.

use crate::VERSION;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::fs::{self, DirBuilder, File, OpenOptions, Permissions, TryLockError};
use std::io::ErrorKind;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

/// `$XDG_RUNTIME_DIR/hum/mcp.sock`. Several assistants' programs start `hum mcp` without that variable; then the
/// folder is the one every login gets, `/run/user/<number>`.
pub fn default_socket() -> Result<PathBuf, String> {
    let me = fs::metadata("/proc/self").map(|m| m.uid()).ok();
    socket_in(std::env::var_os("XDG_RUNTIME_DIR"), me)
}

fn socket_in(runtime: Option<OsString>, me: Option<u32>) -> Result<PathBuf, String> {
    let given = runtime.map(PathBuf::from).filter(|p| p.is_absolute());
    let folder = given.or_else(|| me.map(|me| PathBuf::from(format!("/run/user/{me}"))));
    let folder = folder.ok_or("There is no folder for running programs: XDG_RUNTIME_DIR is not set.")?;
    Ok(folder.join("hum").join("mcp.sock"))
}

/// A socket we listen on. It goes away with this value.
pub(crate) struct Place {
    pub listener: UnixListener,
    path: PathBuf,
    /// Which file it is, so that we never remove somebody else's.
    file: (u64, u64),
    /// Held as long as we listen: of two Hums that start at once and find a dead socket, only one may clear it away.
    _lock: File,
}

impl Place {
    pub fn open(path: &Path) -> Result<Place, String> {
        let say = |what: &str, e: std::io::Error| format!("{what} {}: {e}", path.display());
        let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
        let folder = folder.ok_or_else(|| format!("{} names no folder", path.display()))?;
        private_folder(folder)?;

        let mut options = OpenOptions::new();
        let lock = options.write(true).create(true).truncate(false).mode(0o600).open(path.with_extension("lock"));
        let lock = lock.map_err(|e| say("Cannot make the lock file for", e))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(in_use(path)),
            Err(TryLockError::Error(e)) => return Err(say("Cannot lock", e)),
        }
        clear_dead(path)?;

        let listener = UnixListener::bind(path).map_err(|e| say("Cannot listen on", e))?;
        // Made before anything can fail, so that a failure below removes the file again.
        let made = fs::symlink_metadata(path).map_err(|e| say("Cannot find", e))?;
        let place = Place { listener, path: path.to_path_buf(), file: (made.dev(), made.ino()), _lock: lock };
        fs::set_permissions(path, Permissions::from_mode(0o600)).map_err(|e| say("Cannot protect", e))?;
        place.listener.set_nonblocking(true).map_err(|e| say("Cannot listen on", e))?;
        Ok(place)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.path).is_ok_and(|m| (m.dev(), m.ino()) == self.file) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn in_use(path: &Path) -> String {
    format!("Another Hum is already open to assistants ({}). Only one at a time can be.", path.display())
}

fn private_folder(folder: &Path) -> Result<(), String> {
    let say = |e: std::io::Error| format!("Cannot use the folder {}: {e}", folder.display());
    match DirBuilder::new().mode(0o700).create(folder) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(say(e)),
        _ => {}
    }
    let found = fs::symlink_metadata(folder).map_err(say)?;
    if !found.is_dir() {
        return Err(format!("{} is not a folder", folder.display()));
    }
    if found.mode() & 0o7777 != 0o700 {
        // Fails if the folder is not ours, which is what we want.
        fs::set_permissions(folder, Permissions::from_mode(0o700)).map_err(say)?;
    }
    Ok(())
}

/// Removes a socket that nobody listens on: a Hum that crashed leaves its own behind.
fn clear_dead(path: &Path) -> Result<(), String> {
    let Ok(found) = fs::symlink_metadata(path) else { return Ok(()) };
    if !found.file_type().is_socket() {
        return Err(format!("{} is in the way: it is a file, not a socket of Hum", path.display()));
    }
    match UnixStream::connect(path) {
        Ok(_) => Err(in_use(path)),
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
            fs::remove_file(path).map_err(|e| format!("Cannot remove the old {}: {e}", path.display()))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Cannot tell who uses {}: {e}", path.display())),
    }
}

/// The first line each way on the socket. Not part of the assistants' protocol, and it must stay readable for all
/// versions to come: it is how two versions find out that they differ.
#[derive(Debug, PartialEq)]
pub(crate) struct Greeting {
    pub version: String,
    /// Why the running Hum does not want this connection.
    pub refused: Option<String>,
}

impl Greeting {
    pub fn ours(refused: Option<&str>) -> Greeting {
        Greeting { version: VERSION.into(), refused: refused.map(String::from) }
    }

    pub fn to_line(&self) -> String {
        let mut hum = json!({"version": self.version});
        if let Some(why) = &self.refused {
            hum["refused"] = json!(why);
        }
        json!({"hum": hum}).to_string()
    }

    pub fn read(line: &[u8]) -> Option<Greeting> {
        let hum = serde_json::from_slice::<Value>(line).ok()?.get("hum")?.clone();
        let version = hum["version"].as_str()?.chars().take(40).collect();
        Some(Greeting { version, refused: hum["refused"].as_str().map(|w| w.chars().take(400).collect()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_socket_is_found_with_and_without_the_variable() {
        let with = socket_in(Some("/run/user/7".into()), Some(1000)).unwrap();
        assert_eq!(with, Path::new("/run/user/7/hum/mcp.sock"));
        let without = socket_in(None, Some(1000)).unwrap();
        assert_eq!(without, Path::new("/run/user/1000/hum/mcp.sock"));
        // The rules for the variable say that a relative path is to be ignored.
        assert_eq!(socket_in(Some("here".into()), Some(1000)).unwrap(), without);
        assert!(socket_in(None, None).is_err());
    }

    #[test]
    fn a_greeting_survives_the_way_and_other_lines_are_none() {
        for greeting in [Greeting::ours(None), Greeting::ours(Some("full"))] {
            assert_eq!(Greeting::read(greeting.to_line().as_bytes()), Some(greeting));
        }
        for wrong in ["{}", "[]", "hello", "{\"hum\":1}", "{\"hum\":{}}", "{\"jsonrpc\":\"2.0\",\"id\":1}"] {
            assert_eq!(Greeting::read(wrong.as_bytes()), None, "{wrong}");
        }
    }
}
