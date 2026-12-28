//! Names and copies of files.

use hum_song::FILE_NAME;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Where a song file keeps its sounds.
pub fn sounds_folder(song: &Path) -> PathBuf {
    let usual = song.file_name().is_some_and(|name| name == FILE_NAME);
    let stem = song.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    song.with_file_name(if usual { "samples".to_owned() } else { format!("{stem}-samples") })
}

/// A name that every file system takes, with what it refuses replaced and no longer than 80 letters.
pub(crate) fn plain_name(name: &str) -> String {
    let plain = |c: char| if c.is_alphanumeric() || " -_+#()&'.,".contains(c) { c } else { '_' };
    let name: String = name.chars().map(plain).take(80).collect();
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if name.is_empty() { "sound".to_owned() } else { name.to_owned() }
}

/// A file that does not exist yet: `name.wav`, or `name-2.wav` and so on.
pub fn free_file(folder: &Path, name: &str, extension: &str) -> PathBuf {
    let name = plain_name(name);
    // "Break-2" is followed by "Break-3", not by "Break-2-2": a sound is often edited many times.
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let (stem, first) = match (stem.strip_suffix('-'), name[stem.len()..].parse::<u32>()) {
        (Some(stem), Ok(number)) if !stem.is_empty() => (stem, number.saturating_add(1)),
        _ => (name.as_str(), 2),
    };
    let with = |name: String| folder.join(if extension.is_empty() { name } else { format!("{name}.{extension}") });
    let names = std::iter::once(name.clone()).chain((first..).map(|number| format!("{stem}-{number}")));
    // A link that leads nowhere is not there for `exists`, and must not be written through.
    names.map(with).find(|path| fs::symlink_metadata(path).is_err()).unwrap_or_else(|| with(name.clone()))
}

/// Copies a file into a folder and answers where it is now. A file with the same name and the same content is not
/// copied again, so that saving a song twice in two places does not pile up files.
pub fn bring(source: &Path, folder: &Path) -> io::Result<PathBuf> {
    let name = source.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "this is no file"))?;
    let there = folder.join(name);
    if same_content(source, &there)? {
        return Ok(there);
    }
    let stem = source.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let extension = source.extension().map(|extension| extension.to_string_lossy().into_owned()).unwrap_or_default();
    let target = free_file(folder, &stem, &extension);
    copy_whole(source, &target).map(|()| target)
}

/// Copies a file, under another name until it is whole: a full disk must not leave half a sound under a good name. When
/// this returns the copy is on the disk, for the original may be deleted next. See also [`settle_folder`].
pub(crate) fn copy_whole(source: &Path, target: &Path) -> io::Result<()> {
    let mut from = File::open(source)?;
    let (part, mut file) = hum_song::unfinished(target)?;
    let done = io::copy(&mut from, &mut file)
        .and_then(|_| file.set_permissions(from.metadata()?.permissions()))
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&part, target));
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done
}

/// Has the disk know what files are in a folder. Where a file system cannot do that, it does it in its own time.
pub(crate) fn settle_folder(folder: &Path) {
    let _ = File::open(folder).and_then(|folder| folder.sync_all());
}

fn same_content(a: &Path, b: &Path) -> io::Result<bool> {
    let (Ok(there), here) = (fs::metadata(b), fs::metadata(a)?) else { return Ok(false) };
    if !there.is_file() || there.len() != here.len() {
        return Ok(false);
    }
    let (mut a, mut b) = (io::BufReader::new(File::open(a)?), io::BufReader::new(File::open(b)?));
    let (mut one, mut other) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let read = a.read(&mut one)?;
        if read == 0 {
            return Ok(true);
        }
        if b.read_exact(&mut other[..read]).is_err() || one[..read] != other[..read] {
            return Ok(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::stage::Folder;
    use super::*;

    #[test]
    fn each_song_file_has_a_folder_of_sounds_of_its_own() {
        assert_eq!(sounds_folder(Path::new("/music/Dub One/song.hum")), Path::new("/music/Dub One/samples"));
        assert_eq!(sounds_folder(Path::new("/music/dub.hum")), Path::new("/music/dub-samples"));
        assert_eq!(sounds_folder(Path::new("/music/dub.2.hum")), Path::new("/music/dub.2-samples"));
    }

    #[test]
    fn a_free_name_counts_on_and_holds_nothing_a_file_system_refuses() {
        let folder = Folder::new();
        assert_eq!(free_file(&folder, "a/b:c", "wav").file_name().unwrap(), "a_b_c.wav");
        assert_eq!(free_file(&folder, "..", "wav").file_name().unwrap(), "sound.wav");
        for want in ["Break.wav", "Break-2.wav", "Break-3.wav"] {
            let path = free_file(&folder, "Break", "wav");
            assert_eq!(path.file_name().unwrap(), want);
            fs::write(path, want).unwrap();
        }
        assert_eq!(free_file(&folder, "Break-2", "wav").file_name().unwrap(), "Break-4.wav");
    }

    #[test]
    fn a_file_that_is_there_already_is_not_copied_again() {
        let (from, to) = (Folder::new(), Folder::new());
        fs::write(from.join("a.wav"), "one").unwrap();
        assert_eq!(bring(&from.join("a.wav"), &to).unwrap(), to.join("a.wav"));
        assert_eq!(bring(&from.join("a.wav"), &to).unwrap(), to.join("a.wav"));
        fs::write(from.join("a.wav"), "two").unwrap();
        assert_eq!(bring(&from.join("a.wav"), &to).unwrap(), to.join("a-2.wav"), "another sound under the same name");
        assert_eq!(fs::read_dir(&*to).unwrap().count(), 2, "no half files are left");
        assert!(bring(&from.join("gone.wav"), &to).is_err());
    }

    #[test]
    fn a_copy_is_not_written_through_a_link_that_has_the_name_of_an_unfinished_one() {
        let (from, to) = (Folder::new(), Folder::new());
        fs::write(from.join("a.wav"), "one").unwrap();
        fs::write(from.join("mine"), "the person's").unwrap();
        for name in [format!("a.wav.{}.part", std::process::id()), format!(".a.wav.{}.part", std::process::id())] {
            std::os::unix::fs::symlink(from.join("mine"), to.join(name)).unwrap();
        }
        assert_eq!(bring(&from.join("a.wav"), &to).unwrap(), to.join("a.wav"));
        assert_eq!(fs::read(to.join("a.wav")).unwrap(), b"one");
        assert!(fs::read(from.join("mine")).unwrap() == b"the person's" && !to.join("a.wav").is_symlink());
    }
}
