//! The audio files the kit plays: decoding them in the background, trying again those that
//! failed, decoding again those that changed on disk, and freeing what nothing needs.
//!
//! One loading thread at most works through a queue of files, one at a time. Files dropped or
//! picked whose earlier load failed are tried again; after a project or kit file is loaded, every
//! file it uses that failed is tried again, and every decoded one whose length or modification
//! time changed on disk is decoded again (the old audio plays until the new is ready).

use super::{lock, Core};
use crate::doc::{Document, DropAs, SourceDoc};
use crate::pool::{SampleStatus, Stamp};
use sample_kit::loader::{self, LoadError};
use sample_kit::{Peaks, SampleData};
use std::collections::{HashSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};

/// Why a file whose decoder broke down cannot be played.
pub const UNREADABLE: &str = "could not read this file";

/// What the loading thread does with a file.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Job {
    /// Decodes it; its pool entry waits as Loading.
    Load(PathBuf),
    /// Decodes it again if it changed on disk since it was decoded.
    Check(PathBuf),
}

impl Job {
    fn path(&self) -> &Path {
        match self {
            Self::Load(path) | Self::Check(path) => path,
        }
    }
}

/// Files waiting for the loading thread, and whether it runs.
#[derive(Default)]
pub(super) struct Loads {
    queue: VecDeque<Job>,
    busy: bool,
}

/// Runs `work`, or None if it panics: a broken file must cost only itself.
pub(super) fn guarded<T>(work: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok()
}

/// Decodes a file into a pool entry with `load`, and stamps it as the file was just before.
fn decode_with(path: &Path, load: impl FnOnce(&Path) -> Result<SampleData, LoadError>) -> (SampleStatus, Option<Stamp>) {
    let stamp = Stamp::of(path);
    let status = guarded(|| match load(path) {
        Ok(data) => {
            let peaks = Arc::new(Peaks::build(&data));
            SampleStatus::Ready { data: Arc::new(data), peaks }
        }
        Err(e) => SampleStatus::Failed(e.to_string()),
    });
    (status.unwrap_or_else(|| SampleStatus::Failed(UNREADABLE.to_owned())), stamp)
}

/// The audio files of `paths`, a folder standing for the audio files directly in it (by name).
fn expand_folders(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(path)
                .map(|dir| dir.flatten().map(|e| e.path()).filter(|p| p.is_file() && plugin_kit::browser::is_audio_file(p)).collect())
                .unwrap_or_default();
            inside.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
            files.extend(inside);
        } else {
            files.push(path.clone());
        }
    }
    files
}

/// Bytes of decoded audio.
fn size(data: &SampleData) -> usize {
    data.channels().len() * data.frames() * std::mem::size_of::<f32>()
}

/// The loading thread: decodes what it is given until there is nothing left.
fn load_worker(me: Weak<Core>) {
    loop {
        let Some((job, checked)) = me.upgrade().and_then(|core| core.next_job()) else { return };
        if matches!(job, Job::Check(_)) && Stamp::of(job.path()) == checked {
            continue;
        }
        let (status, stamp) = decode_with(job.path(), loader::load);
        // A file that changed and now cannot be read keeps the audio it had.
        if matches!(job, Job::Check(_)) && !status.is_ready() {
            continue;
        }
        let Some(core) = me.upgrade() else { return };
        core.loaded(&job, status, stamp, checked);
    }
}

impl Core {
    /// Where `path` is in its loading; None for a file the kit does not use.
    pub fn sample_status(&self, path: &Path) -> Option<SampleStatus> {
        lock(&self.pool).get(path).cloned()
    }

    /// Whether any file is still being decoded.
    pub fn is_loading(&self) -> bool {
        lock(&self.pool).is_loading()
    }

    /// Puts audio files dropped on pad `pad` into the kit, as one undo step; see
    /// [`Document::drop_files`]. A folder stands for the audio files directly in it, by name. A
    /// file that failed to load before is tried again. Returns how many files were placed.
    pub fn drop_files(&self, pad: usize, paths: &[PathBuf], how: DropAs) -> usize {
        let files = expand_folders(paths);
        let placed = self.edit(|doc| doc.drop_files(pad, &files, how));
        self.retry_failed(&files);
        placed
    }

    /// Gives a layer another source, as one undo step; see [`Document::set_layer_source`]. A
    /// file that failed to load before is tried again.
    pub fn set_layer_source(&self, pad: usize, layer: usize, source: SourceDoc) -> bool {
        let path = source.path().map(Path::to_owned);
        let done = self.edit(|doc| doc.set_layer_source(pad, layer, source));
        if let Some(path) = path {
            self.retry_failed(&[path]);
        }
        done
    }

    /// Decodes `path` again (after it failed, or changed on disk). Its layers fall silent until
    /// it is ready.
    pub fn reload_sample(&self, path: &Path) {
        {
            let mut pool = lock(&self.pool);
            if !pool.contains(path) {
                return;
            }
            if let Some(SampleStatus::Ready { data, .. }) = pool.insert(path.to_owned(), SampleStatus::Loading) {
                self.graveyard.bury(&data);
            }
        }
        self.forget_analyses(path);
        self.queue(vec![Job::Load(path.to_owned())]);
        self.republish();
        self.touch();
    }

    /// Starts decoding every file of `doc` that the pool does not have.
    pub(super) fn load_missing(&self, doc: &Document) {
        let jobs: Vec<Job> = {
            let mut pool = lock(&self.pool);
            let missing: Vec<PathBuf> = doc.sample_paths().into_iter().filter(|p| !pool.contains(p)).map(Path::to_owned).collect();
            for path in &missing {
                pool.insert(path.clone(), SampleStatus::Loading);
            }
            missing.into_iter().map(Job::Load).collect()
        };
        self.queue(jobs);
    }

    /// Tries again those of `paths` that failed to load.
    fn retry_failed(&self, paths: &[PathBuf]) {
        let mut jobs = Vec::new();
        {
            let mut pool = lock(&self.pool);
            for path in paths {
                if matches!(pool.get(path), Some(SampleStatus::Failed(_))) {
                    pool.insert(path.clone(), SampleStatus::Loading);
                    jobs.push(Job::Load(path.clone()));
                }
            }
        }
        if !jobs.is_empty() {
            self.queue(jobs);
            self.touch();
        }
    }

    /// After a project or kit file is loaded: tries again the files of `doc` that failed, and
    /// checks the decoded ones against the files on disk.
    pub(super) fn recheck(&self, doc: &Document) {
        let mut jobs = Vec::new();
        {
            let mut pool = lock(&self.pool);
            for path in doc.sample_paths() {
                match pool.get(path) {
                    Some(SampleStatus::Failed(_)) => {
                        pool.insert(path.to_owned(), SampleStatus::Loading);
                        jobs.push(Job::Load(path.to_owned()));
                    }
                    Some(SampleStatus::Ready { .. }) => jobs.push(Job::Check(path.to_owned())),
                    _ => {}
                }
            }
        }
        if !jobs.is_empty() {
            self.queue(jobs);
            self.touch();
        }
    }

    /// Hands `jobs` to the loading thread, starting it if it is not running.
    fn queue(&self, jobs: Vec<Job>) {
        if jobs.is_empty() {
            return;
        }
        let start = {
            let mut loads = lock(&self.loads);
            for job in jobs {
                if !loads.queue.contains(&job) {
                    loads.queue.push_back(job);
                }
            }
            !std::mem::replace(&mut loads.busy, true)
        };
        if start {
            if let Err(e) = self.spawn("pads-load", load_worker) {
                let jobs: Vec<Job> = {
                    let mut loads = lock(&self.loads);
                    loads.busy = false;
                    loads.queue.drain(..).collect()
                };
                self.fail_loading(jobs.iter().map(Job::path), &format!("cannot start loading: {e}"));
            }
        }
    }

    /// Marks those of `paths` that wait to load as failed, for `why`. Nothing else: a decoded
    /// sample is never replaced by a failure.
    pub(super) fn fail_loading<'p>(&self, paths: impl Iterator<Item = &'p Path>, why: &str) {
        {
            let mut pool = lock(&self.pool);
            for path in paths {
                if pool.get(path).is_some_and(SampleStatus::is_loading) {
                    pool.insert(path.to_owned(), SampleStatus::Failed(why.to_owned()));
                }
            }
        }
        self.touch();
    }

    /// Loading thread: the next job still wanted, with the stamp of the audio a check is for;
    /// None when there is none or the core is stopping (the thread then ends).
    fn next_job(&self) -> Option<(Job, Option<Stamp>)> {
        let mut loads = lock(&self.loads);
        loop {
            let job = if self.stopping.load(Ordering::SeqCst) { None } else { loads.queue.pop_front() };
            let Some(job) = job else {
                loads.busy = false;
                return None;
            };
            let pool = lock(&self.pool);
            match (&job, pool.get(job.path())) {
                (Job::Load(_), Some(SampleStatus::Loading)) => return Some((job, None)),
                (Job::Check(path), Some(SampleStatus::Ready { .. })) => {
                    let stamp = pool.stamp(path);
                    return Some((job, stamp));
                }
                // Forgotten, reloaded or done meanwhile.
                _ => {}
            }
        }
    }

    /// Loading thread: a job's file was decoded. A load fills the entry if it still waits; a
    /// check replaces the audio it checked if it is still there.
    fn loaded(&self, job: &Job, status: SampleStatus, stamp: Option<Stamp>, checked: Option<Stamp>) {
        {
            let mut pool = lock(&self.pool);
            let path = job.path();
            let wanted = match job {
                Job::Load(_) => pool.get(path).is_some_and(SampleStatus::is_loading),
                Job::Check(_) => pool.get(path).is_some_and(SampleStatus::is_ready) && pool.stamp(path) == checked,
            };
            if !wanted {
                return;
            }
            if let Some(SampleStatus::Ready { data, .. }) = pool.insert_stamped(path.to_owned(), status, stamp) {
                self.graveyard.bury(&data);
            }
        }
        if matches!(job, Job::Check(_)) {
            self.forget_analyses(job.path());
        }
        self.republish();
        self.collect_garbage();
        self.touch();
    }

    /// Moves the samples no kept document uses from the pool to the graveyard.
    pub(super) fn forget_unused_samples(&self) {
        let history = lock(&self.history);
        let used: HashSet<&Path> = history.all().flat_map(|d| d.sample_paths()).collect();
        let mut pool = lock(&self.pool);
        let unused: Vec<PathBuf> = pool.paths().filter(|p| !used.contains(p)).map(Path::to_owned).collect();
        for path in unused {
            if let Some(SampleStatus::Ready { data, .. }) = pool.remove(&path) {
                self.graveyard.bury(&data);
            }
        }
    }

    /// Lets go of the oldest undo steps while the decoded audio that only undo steps use is over
    /// the budget ([`super::PINNED_BUDGET`]). True if any went; the caller then forgets the
    /// samples nothing uses any more.
    pub(super) fn trim_history(&self) -> bool {
        let budget = self.pinned_budget.load(Ordering::Relaxed);
        let mut history = lock(&self.history);
        let pool = lock(&self.pool);
        let mut trimmed = false;
        loop {
            let pinned: usize = {
                let live: HashSet<&Path> = std::iter::once(&history.doc).chain(history.redo.iter().map(|s| &s.doc)).flat_map(|d| d.sample_paths()).collect();
                let only_undo: HashSet<&Path> = history.undo.iter().flat_map(|s| s.doc.sample_paths()).filter(|p| !live.contains(p)).collect();
                only_undo.into_iter().filter_map(|p| pool.get(p).and_then(SampleStatus::data)).map(|d| size(d)).sum()
            };
            if pinned <= budget || history.undo.pop_front().is_none() {
                return trimmed;
            }
            trimmed = true;
        }
    }

    /// Frees the kits and samples nothing holds any more: neither the audio thread (its kit, its
    /// voices, its audition) nor the document. Never frees what the audio thread may still use.
    pub fn collect_garbage(&self) {
        self.kits.collect();
        self.graveyard.collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decoder_that_breaks_down_fails_only_its_file() {
        let (status, _) = decode_with(Path::new("/any.wav"), |_| panic!("a decoder bug"));
        assert!(matches!(status, SampleStatus::Failed(why) if why == UNREADABLE));
        let (status, _) = decode_with(Path::new("/any.wav"), |_| Err(LoadError::Empty));
        assert!(matches!(status, SampleStatus::Failed(why) if why == LoadError::Empty.to_string()));
        assert_eq!(guarded(|| 4), Some(4));
        assert_eq!(guarded(|| -> u8 { panic!("an analysis bug") }), None);
    }
}
