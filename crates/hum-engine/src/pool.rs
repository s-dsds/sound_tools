//! The sounds of the song's pool, decoded.

use hum_song::{sample_path, Sample, Song};
use hum_tape::{MemorySound, Sound};
use sample_kit::sample::{Peaks, SampleData};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Holds each file once, whole and in memory. The live song and renders share it.
///
/// Reads files where it is asked, on the thread that asks. Whoever moves that to the background needs only this module:
/// [`sound`](Self::sound) then answers with nothing until the file is there.
#[derive(Default)]
pub(crate) struct Pool {
    /// The song's own, from which names of files count that are not absolute.
    folder: Option<PathBuf>,
    files: HashMap<PathBuf, Entry>,
}

enum Entry {
    There(Held),
    Broken(String),
}

struct Held {
    data: Arc<SampleData>,
    /// The same for a tape, which tells sounds apart by their `Arc`.
    sound: Arc<dyn Sound>,
    peaks: Option<Arc<Peaks>>,
}

impl Pool {
    /// True if it is another one than before.
    pub fn set_folder(&mut self, folder: Option<&Path>) -> bool {
        let differs = self.folder.as_deref() != folder;
        if differs {
            self.folder = folder.map(Path::to_owned);
            self.files.retain(|_, entry| matches!(entry, Entry::There(_)));
        }
        differs
    }

    fn path(&self, sample: &Sample) -> PathBuf {
        match &self.folder {
            Some(folder) => sample_path(&sample.file, folder),
            None => PathBuf::from(&sample.file),
        }
    }

    fn held(&mut self, sample: &Sample) -> Result<&mut Held, String> {
        let path = self.path(sample);
        let entry = self.files.entry(path).or_insert_with_key(|path| match sample_kit::loader::load(path) {
            Ok(data) => {
                let data = Arc::new(data);
                Entry::There(Held { sound: Arc::new(MemorySound::new(data.clone())), data, peaks: None })
            }
            Err(error) => Entry::Broken(format!("{}: {error}", path.display())),
        });
        match entry {
            Entry::There(held) => Ok(held),
            Entry::Broken(why) => Err(why.clone()),
        }
    }

    /// For a tape. The error says which file and why.
    pub fn sound(&mut self, sample: &Sample) -> Result<Arc<dyn Sound>, String> {
        self.held(sample).map(|held| held.sound.clone())
    }

    pub fn data(&mut self, sample: &Sample) -> Result<Arc<SampleData>, String> {
        self.held(sample).map(|held| held.data.clone())
    }

    pub fn peaks(&mut self, sample: &Sample) -> Option<Arc<Peaks>> {
        let held = self.held(sample).ok()?;
        Some(held.peaks.get_or_insert_with(|| Arc::new(Peaks::build(&held.data))).clone())
    }

    /// Forgets the files that the song does not name any more, and those that could not be read, to try them again.
    pub fn tidy(&mut self, song: &Song) {
        let named: HashSet<PathBuf> = song.samples.iter().map(|sample| self.path(sample)).collect();
        self.files.retain(|path, entry| named.contains(path) && matches!(entry, Entry::There(_)));
    }
}
