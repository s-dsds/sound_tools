//! Names for sound files that a song speaks of and that are not to be read.
//!
//! A song file may name any file of the computer. Whoever opens it decides which of them are followed; the others get
//! a name here under which there is nothing, and which still says what was meant. So no part of the program can read
//! them by mistake, a plugin neither.

use std::path::{Path, PathBuf};

/// Below something that is no folder there can never be a file.
const NOWHERE: &str = "/dev/null";

/// The name for a file that is not to be read.
pub fn set_aside(file: &Path) -> PathBuf {
    let whole = std::path::absolute(file).unwrap_or_else(|_| file.to_owned());
    Path::new(NOWHERE).join(whole.strip_prefix("/").unwrap_or(&whole))
}

/// The file that was meant, if this is a name made by [`set_aside`].
pub fn was_aside(name: &Path) -> Option<PathBuf> {
    let inside = name.strip_prefix(NOWHERE).ok()?;
    (!inside.as_os_str().is_empty()).then(|| Path::new("/").join(inside))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_set_aside_cannot_be_read_and_its_name_comes_back() {
        let file = std::env::current_exe().unwrap();
        assert!(file.is_file());
        for named in [file.clone(), file.join("../x"), "/a b/c.wav".into(), "/dev/null/x".into(), "/dev/null".into()] {
            let aside = set_aside(&named);
            assert!(std::fs::File::open(&aside).is_err() && !aside.exists() && aside.canonicalize().is_err(), "{aside:?}");
            assert_eq!(was_aside(&aside), Some(named));
        }
        assert_eq!(was_aside(&set_aside(Path::new("x.wav"))), Some(std::env::current_dir().unwrap().join("x.wav")));
        for other in ["/dev/null", "/dev/nullx/a.wav", "/a.wav", "a.wav", ""] {
            assert_eq!(was_aside(Path::new(other)), None);
        }
    }
}
