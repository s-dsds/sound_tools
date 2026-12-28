//! What is in a folder, read on a thread of its own: a folder may hold thousands of files, or lie on a disk that
//! sleeps.

use crate::clock;
use std::cmp::Ordering;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering as Atomic};
use std::sync::{mpsc, Arc};

/// The endings of files, small letters: what a screen shows when it does not show everything.
pub const SONGS: &[&str] = &["hum"];
pub const SOUNDS: &[&str] = &["wav", "wave", "bwf", "aif", "aiff", "aifc", "flac", "mp3", "ogg", "oga", "mp2"];

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: OsString,
    /// As it is shown: with a stroke behind the name of a folder.
    pub shown: String,
    pub folder: bool,
    pub size: u64,
    /// Size and date in columns.
    pub detail: String,
}

impl Entry {
    /// The size alone.
    pub fn brief(&self) -> String {
        if self.folder { String::new() } else { bytes(self.size) }
    }

    /// It has one of these endings.
    pub fn ends_in(&self, endings: &[&str]) -> bool {
        let ending = Path::new(&self.name).extension().map(|ending| ending.to_string_lossy().to_lowercase());
        ending.is_some_and(|ending| endings.contains(&ending.as_str()))
    }

    pub fn is_hidden(&self) -> bool {
        self.shown.starts_with('.')
    }
}

/// A folder that is being read, or has been.
pub struct Folder {
    pub path: PathBuf,
    pub state: State,
    job: Option<Job>,
}

pub enum State {
    Reading,
    Ready(Vec<Entry>),
    Failed(String),
}

struct Job {
    result: mpsc::Receiver<Result<Vec<Entry>, String>>,
    found: Arc<AtomicUsize>,
    give_up: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.give_up.store(true, Atomic::Relaxed);
    }
}

impl Folder {
    /// Not read yet: it only says where the next visit starts.
    pub fn closed(path: PathBuf) -> Self {
        Self { path, state: State::Ready(Vec::new()), job: None }
    }

    /// Begins to read it.
    pub fn open(path: &Path) -> Self {
        let (send, result) = mpsc::channel();
        let (found, give_up) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
        let job = Job { result, found: found.clone(), give_up: give_up.clone() };
        let to_read = path.to_owned();
        let thread = std::thread::Builder::new().name("folder".into()).spawn(move || {
            let _ = send.send(read(&to_read, &found, &give_up));
        });
        let state = match thread {
            Ok(_) => State::Reading,
            Err(why) => State::Failed(why.to_string()),
        };
        Self { path: path.to_owned(), state, job: Some(job) }
    }

    /// Takes what the thread found, if it is through. True if that is news.
    pub fn poll(&mut self) -> bool {
        let Some(job) = &self.job else {
            return false;
        };
        self.state = match job.result.try_recv() {
            Ok(Ok(entries)) => State::Ready(entries),
            Ok(Err(why)) => State::Failed(why),
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => State::Failed("reading it broke off".into()),
        };
        self.job = None;
        true
    }

    /// How many entries were found so far.
    pub fn found(&self) -> usize {
        self.job.as_ref().map_or(0, |job| job.found.load(Atomic::Relaxed))
    }

    pub fn is_reading(&self) -> bool {
        matches!(self.state, State::Reading)
    }

    pub fn entries(&self) -> &[Entry] {
        match &self.state {
            State::Ready(entries) => entries,
            _ => &[],
        }
    }
}

fn read(path: &Path, found: &AtomicUsize, give_up: &AtomicBool) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(path).map_err(|why| plainly(&why))? {
        if give_up.load(Atomic::Relaxed) {
            break;
        }
        let Ok(entry) = entry else { continue };
        // Of a link, what it points at; of a broken one, itself.
        let about = std::fs::metadata(entry.path()).or_else(|_| entry.metadata());
        let folder = about.as_ref().is_ok_and(|about| about.is_dir());
        let size = about.as_ref().map_or(0, |about| about.len());
        let date = about.ok().and_then(|about| about.modified().ok()).map(clock::day_and_time).unwrap_or_default();
        let name = entry.file_name();
        let shown = format!("{}{}", name.to_string_lossy(), if folder { "/" } else { "" });
        let detail = format!("{:>8}  {date:16}", if folder { String::new() } else { bytes(size) });
        entries.push(Entry { name, shown, folder, size, detail });
        found.fetch_add(1, Atomic::Relaxed);
    }
    entries.sort_by_cached_key(|entry| (!entry.folder, SortKey::new(&entry.shown)));
    Ok(entries)
}

/// The system's reasons in the words of the other messages.
pub fn plainly(why: &std::io::Error) -> String {
    match why.kind() {
        std::io::ErrorKind::PermissionDenied => "not allowed".into(),
        std::io::ErrorKind::NotFound => "it is not there".into(),
        _ => why.to_string(),
    }
}

/// "812 B", "44.1 kB", "3.20 MB": three digits that count.
pub fn bytes(size: u64) -> String {
    let (mut value, mut unit) = (size as f64, "B");
    for next in ["kB", "MB", "GB", "TB"] {
        if value < 999.5 {
            break;
        }
        (value, unit) = (value / 1000.0, next);
    }
    let decimals = if unit == "B" || value >= 99.95 { 0 } else if value >= 9.995 { 1 } else { 2 };
    format!("{value:.decimals$} {unit}")
}

/// Orders names as people do: without regard to case, and numbers by their value ("take 2" before "take 10").
#[derive(PartialEq, Eq)]
struct SortKey {
    parts: Vec<Part>,
    /// Decides between names that are otherwise the same.
    exact: String,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    /// The digits without zeros in front; the longer number is the larger one.
    Number(usize, String),
    Text(String),
}

impl SortKey {
    fn new(name: &str) -> Self {
        let small = name.to_lowercase();
        let (mut parts, mut rest) = (Vec::new(), small.as_str());
        while let Some(first) = rest.chars().next() {
            let digits = first.is_ascii_digit();
            let end = rest.find(|ch: char| ch.is_ascii_digit() != digits).unwrap_or(rest.len());
            let (part, after) = rest.split_at(end);
            let number = part.trim_start_matches('0');
            parts.push(if digits { Part::Number(number.len(), number.into()) } else { Part::Text(part.into()) });
            rest = after;
        }
        Self { parts, exact: name.into() }
    }
}

impl Ord for SortKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.parts.cmp(&other.parts).then_with(|| self.exact.cmp(&other.exact))
    }
}

impl PartialOrd for SortKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_ordered_as_people_order_them() {
        let mut names = ["take 10", "Take 2", "amen", "Zed", "take 02b", "909", "808", "écho"];
        names.sort_by_cached_key(|name| SortKey::new(name));
        assert_eq!(names, ["808", "909", "amen", "Take 2", "take 02b", "take 10", "Zed", "écho"]);
    }

    #[test]
    fn sizes_have_three_digits_that_count() {
        let shown = [0, 999, 1000, 44_100, 3_200_000, 999_600, 5_000_000_000].map(bytes);
        assert_eq!(shown, ["0 B", "999 B", "1.00 kB", "44.1 kB", "3.20 MB", "1.00 MB", "5.00 GB"]);
    }
}
