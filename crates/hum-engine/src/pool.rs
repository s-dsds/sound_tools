//! The sounds of the song's pool, decoded.

use hum_song::{sample_path, was_aside, Sample, Song};
use hum_tape::{MemorySound, Sound};
use sample_kit::open::open_audio;
use sample_kit::sample::{Peaks, SampleData};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

/// Holds each file once, whole and in memory. The live song and renders share it.
#[derive(Default)]
pub(crate) struct Pool {
    /// The song's own, from which names of files count that are not absolute.
    folder: Option<PathBuf>,
    files: HashMap<PathBuf, Entry>,
    /// Reads the files. Without it, they are read by whoever asks for them.
    reader: Option<FileReader>,
}

enum Entry {
    /// The reader has it.
    Loading,
    There(Held),
    Broken(String),
}

struct Held {
    data: Arc<SampleData>,
    /// The same for a tape, which tells sounds apart by their `Arc`.
    sound: Arc<dyn Sound>,
    peaks: Option<Arc<Peaks>>,
}

type Loaded = (PathBuf, Result<Held, String>);

/// A thread that reads one file after the other.
struct FileReader {
    /// None once it is to end.
    paths: Option<mpsc::Sender<PathBuf>>,
    loaded: mpsc::Receiver<Loaded>,
    enough: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FileReader {
    fn start() -> std::io::Result<Self> {
        let ((paths, wanted), (send, loaded)) = (mpsc::channel::<PathBuf>(), mpsc::channel());
        let enough = Arc::new(AtomicBool::new(false));
        let stop = enough.clone();
        let work = move || {
            for path in wanted {
                let result = load(&path, &|| !stop.load(Relaxed)).map(|mut held| {
                    held.peaks = Some(Arc::new(Peaks::build(&held.data)));
                    held
                });
                if stop.load(Relaxed) || send.send((path, result)).is_err() {
                    return;
                }
            }
        };
        let thread = Some(std::thread::Builder::new().name("sample-reader".to_owned()).spawn(work)?);
        Ok(Self { paths: Some(paths), loaded, enough, thread })
    }
}

impl Drop for FileReader {
    fn drop(&mut self) {
        self.enough.store(true, Relaxed);
        self.paths = None;
        if let Some(thread) = self.thread.take() {
            // What went wrong there is of no interest any more.
            _ = thread.join();
        }
    }
}

/// Of any length, as when it came into the song: what was recorded for hours is to be heard as well.
fn load(path: &Path, go_on: &dyn Fn() -> bool) -> Result<Held, String> {
    if let Some(file) = was_aside(path) {
        return Err(format!("{} lies elsewhere, neither with the song nor in the folders you use, and was not read", file.display()));
    }
    let opened = open_audio(path, &|_, _| go_on());
    let data = Arc::new(opened.map_err(|error| format!("{}: {error}", path.display()))?.sample);
    Ok(Held { sound: Arc::new(MemorySound::new(data.clone())), data, peaks: None })
}

impl Pool {
    /// Has files be read in the background from now on, while the program goes on.
    pub fn read_in_background(&mut self) {
        if self.reader.is_none() {
            self.reader = FileReader::start().ok();
        }
    }

    /// True if it is another one than before.
    pub fn set_folder(&mut self, folder: Option<&Path>) -> bool {
        let differs = self.folder.as_deref() != folder;
        self.folder = folder.map(Path::to_owned);
        differs
    }

    pub fn path(&self, sample: &Sample) -> PathBuf {
        match &self.folder {
            Some(folder) => sample_path(&sample.file, folder),
            None => PathBuf::from(&sample.file),
        }
    }

    /// None as long as it is being read; not if one can `wait`.
    fn held(&mut self, sample: &Sample, wait: bool) -> Result<Option<&mut Held>, String> {
        let path = self.path(sample);
        let is_open = match self.files.get(&path) {
            None => true,
            // What the reader will have to say then comes too late, and is passed over.
            Some(Entry::Loading) => wait,
            Some(_) => false,
        };
        if is_open {
            let sent = |reader: &FileReader| reader.paths.as_ref().is_some_and(|paths| paths.send(path.clone()).is_ok());
            let entry = if !wait && self.reader.as_ref().is_some_and(sent) {
                Entry::Loading
            } else {
                load(&path, &|| true).map_or_else(Entry::Broken, Entry::There)
            };
            self.files.insert(path.clone(), entry);
        }
        match self.files.get_mut(&path) {
            Some(Entry::There(held)) => Ok(Some(held)),
            Some(Entry::Broken(why)) => Err(why.clone()),
            Some(Entry::Loading) | None => Ok(None),
        }
    }

    /// For a tape. The error says which file and why. None as long as it is being read; not if one can `wait`.
    pub fn sound(&mut self, sample: &Sample, wait: bool) -> Result<Option<Arc<dyn Sound>>, String> {
        Ok(self.held(sample, wait)?.map(|held| held.sound.clone()))
    }

    pub fn data(&mut self, sample: &Sample) -> Option<Arc<SampleData>> {
        Some(self.held(sample, false).ok()??.data.clone())
    }

    pub fn peaks(&mut self, sample: &Sample) -> Option<Arc<Peaks>> {
        let held = self.held(sample, false).ok()??;
        Some(held.peaks.get_or_insert_with(|| Arc::new(Peaks::build(&held.data))).clone())
    }

    /// The files that the reader is done with since the last call, and what was wrong with them.
    pub fn arrived(&mut self) -> Vec<(PathBuf, Option<String>)> {
        let mut arrived = Vec::new();
        for (path, result) in self.reader.iter().flat_map(|reader| reader.loaded.try_iter()) {
            // Without an entry nobody wants it any more.
            let Some(entry) = self.files.get_mut(&path) else { continue };
            // Somebody may not have been able to wait, and read it as well.
            if matches!(entry, Entry::Loading) {
                *entry = result.map_or_else(Entry::Broken, Entry::There);
            }
            let why = if let Entry::Broken(why) = entry { Some(why.clone()) } else { None };
            arrived.push((path, why));
        }
        arrived
    }

    /// Forgets the files that the song does not name any more, and those that could not be read, to try them again.
    pub fn tidy(&mut self, song: &Song) {
        let named: HashSet<PathBuf> = song.samples.iter().map(|sample| self.path(sample)).collect();
        self.files.retain(|path, entry| named.contains(path) && !matches!(entry, Entry::Broken(_)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sample_kit::{marks::Marks, wav};

    #[test]
    fn a_recording_of_more_than_half_an_hour_is_there_to_be_played() {
        let file = std::env::temp_dir().join(format!("hum-engine-long-{}.wav", std::process::id()));
        // 31 minutes at a rate that keeps the test small.
        let frames = 31 * 60 * 1000;
        wav::write(&file, &[vec![0.25; frames]], 1000.0, wav::WavFormat::Int16, &Marks::default(), &|_| true).unwrap();
        let mut song = Song::new();
        let id = song.add_sample("Long", file.to_str().unwrap(), frames as u64, 1000, 1).unwrap();
        let sample = song.sample(id).unwrap();
        let mut pool = Pool::default();
        let sound = pool.sound(sample, true).map(|sound| sound.is_some());
        let length = pool.data(sample).map(|data| data.frames());
        std::fs::remove_file(file).unwrap();
        assert_eq!((sound, length), (Ok(true), Some(frames)));
    }

    #[test]
    fn a_device_is_no_sound_and_a_missing_file_is_said_to_be_missing() {
        let why = |path: &str| load(Path::new(path), &|| true).err().unwrap();
        assert_eq!(why("/dev/null"), "/dev/null: cannot read file: this is no ordinary file");
        let aside = hum_song::set_aside(Path::new("/home/me/a.wav"));
        assert!(why(aside.to_str().unwrap()).starts_with("/home/me/a.wav lies elsewhere"));
        assert!(why("/nowhere/a.wav").contains("No such file"), "{}", why("/nowhere/a.wav"));
    }
}
