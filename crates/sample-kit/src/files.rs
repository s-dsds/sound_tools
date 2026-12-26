//! Writing a file in one step, as seen from outside.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Writes `path` through a file next to it that takes its name once `fill` is through, so that an
/// error never leaves half a file. A link is followed, not replaced.
pub(crate) fn replace(path: &Path, fill: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let path: PathBuf = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mut name = path.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file name"))?.to_os_string();
    name.push(format!(".{}-{}.part", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    let part = path.with_file_name(name);
    let done = File::create_new(&part).and_then(|mut file| {
        fill(&mut file)?;
        // Keep who may read and write the file that is replaced.
        if let Ok(old) = std::fs::metadata(&path) {
            file.set_permissions(old.permissions())?;
        }
        file.sync_all()?;
        std::fs::rename(&part, &path)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

/// An empty folder of its own for a test.
#[cfg(test)]
pub(crate) fn test_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("sample-kit-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
