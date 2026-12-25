//! Slow work the editor asks for, done one after another on a background thread: resampling the
//! sound and turning recordings into wavetables.

use super::publish::guarded;
use super::{lock, Core};
use bass_engine::params::{osc, OSC};
use bass_engine::patch::{TableRef, UserTable, OSCS};
use bass_engine::Patch;
use sample_kit::loader;
use std::collections::VecDeque;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use wavetable::import::{from_audio, Cycle};
use wavetable::{FRAME, MAX_FRAMES};

/// Largest audio file read for a wavetable.
const MAX_AUDIO_BYTES: u64 = 512 * 1024 * 1024;
/// Most of a recording looked at. A table holds 256 cycles; at 20 Hz that is 13 seconds.
const MAX_AUDIO_SECONDS: f64 = 20.0;

/// What the background is busy with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    Resampling,
    /// Making a wavetable for this oscillator (0..3).
    Importing(usize),
}

/// Something to tell the user: how a task ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub error: bool,
}

enum Job {
    Resample { patch: Box<Patch>, sound: u64 },
    Import { osc: usize, path: PathBuf, sound: u64 },
}

impl Job {
    fn task(&self) -> Task {
        match self {
            Job::Resample { .. } => Task::Resampling,
            Job::Import { osc, .. } => Task::Importing(*osc),
        }
    }

    /// The sound it is for: see [`Core::sound_id`].
    fn sound(&self) -> u64 {
        match self {
            Job::Resample { sound, .. } | Job::Import { sound, .. } => *sound,
        }
    }
}

#[derive(Default)]
pub(super) struct Jobs {
    queue: VecDeque<Job>,
    running: Option<Task>,
    busy: bool,
}

fn worker(me: Weak<Core>) {
    while me.upgrade().is_some_and(|core| core.work_on_jobs()) {}
}

/// The frame length a wavetable editor noted in a WAV file (`clm ` chunk: "<!>2048 ...").
fn noted_frame(bytes: &[u8]) -> Option<usize> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut at = 12;
    loop {
        let header = bytes.get(at..at + 8)?;
        let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let body = at + 8;
        if &header[..4] == b"clm " {
            let text = bytes.get(body..body.checked_add(size)?.min(bytes.len()))?;
            let digits: Vec<u8> = text.strip_prefix(b"<!>")?.iter().copied().take_while(u8::is_ascii_digit).take(6).collect();
            return std::str::from_utf8(&digits).ok()?.parse().ok().filter(|n| (16..=65536).contains(n));
        }
        // Chunks start on even bytes.
        at = body.checked_add(size)?.checked_add(size & 1)?;
    }
}

/// Reads the file at `path` until `stop` says so.
fn read_unless(path: &Path, stop: &dyn Fn() -> bool) -> std::io::Result<Vec<u8>> {
    const PIECE: u64 = 4 * 1024 * 1024;
    let mut file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    while !stop() && bytes.len() as u64 <= MAX_AUDIO_BYTES && file.by_ref().take(PIECE).read_to_end(&mut bytes)? > 0 {}
    Ok(bytes)
}

/// Reads an audio file as a wavetable. The error is for the user. Ends early, with whatever
/// result, once `stop` says so.
fn import(path: &Path, stop: &dyn Fn() -> bool) -> Result<UserTable, String> {
    let info = std::fs::metadata(path).map_err(|e| format!("cannot read file: {e}"))?;
    if !info.is_file() {
        return Err("not a file".into());
    }
    if info.len() > MAX_AUDIO_BYTES {
        return Err("the file is too large".into());
    }
    let bytes = read_unless(path, stop).map_err(|e| format!("cannot read file: {e}"))?;
    let frame = noted_frame(&bytes);
    // The longest file that can be a wavetable as it is.
    let table = MAX_FRAMES * frame.unwrap_or(FRAME);
    let seconds = |rate: f64| (rate * MAX_AUDIO_SECONDS) as usize;
    // A little more than is used, to tell a file of just that length from a longer one.
    let go_on = |frames: usize, rate: f64| !stop() && frames <= table.max(seconds(rate));
    let data = loader::decode_while(bytes, path.extension().and_then(|e| e.to_str()), &go_on).map_err(|e| e.to_string())?;
    if stop() {
        return Err("stopped".into());
    }
    let rate = data.sample_rate();
    let whole = data.frames();
    // A file cut in whole frames must keep its length, or it would no longer look like one.
    let is_table = frame.is_some() || whole % FRAME == 0 && whole <= table;
    let most = if is_table { table } else { seconds(rate) };
    let channels = data.channels();
    let gain = 1.0 / channels.len().max(1) as f32;
    let mono: Vec<f32> = (0..whole.min(most)).map(|i| channels.iter().map(|c| c[i]).sum::<f32>() * gain).collect();
    let samples = from_audio(&mono, rate, frame.map_or(Cycle::Auto, Cycle::Frames));
    if samples.is_empty() || samples.iter().all(|v| v.abs() < 1e-6 || !v.is_finite()) {
        return Err("the file is silent".into());
    }
    let name = path.file_stem().map_or_else(|| "Imported".to_owned(), |s| s.to_string_lossy().chars().filter(|c| !c.is_control()).take(48).collect());
    Ok(UserTable { name, samples })
}

impl Core {
    /// Renders the sound and turns it into a wavetable that Osc 1 of a new sound plays, everything
    /// else reset. Runs in the background; when done it becomes one undo step, unless another
    /// preset was loaded meanwhile. Ignored while one is already under way.
    pub fn resample(&self) {
        let (patch, sound) = self.snapshot();
        self.start_job(Job::Resample { patch: Box::new(patch), sound });
    }

    /// Makes a wavetable of the audio file at `path` and has oscillator `osc` (0..3) play it,
    /// turning the oscillator on. Runs in the background; when done it becomes one undo step, unless
    /// another sound was loaded meanwhile. How it went is told by [`Core::take_notice`].
    pub fn import_table(&self, osc: usize, path: &Path) {
        if osc < OSCS {
            self.start_job(Job::Import { osc, path: path.to_owned(), sound: self.sound_id() });
        }
    }

    /// What the background is busy with, for the editor to show.
    pub fn task(&self) -> Option<Task> {
        let jobs = lock(&self.jobs);
        jobs.running.or_else(|| jobs.queue.front().map(Job::task))
    }

    /// The latest message for the user, once.
    pub fn take_notice(&self) -> Option<Notice> {
        lock(&self.notice).take()
    }

    fn notify(&self, text: String, error: bool) {
        *lock(&self.notice) = Some(Notice { text, error });
        self.touch();
    }

    /// Forgets the jobs waiting that are not for sound `sound`.
    pub(super) fn keep_jobs_of(&self, sound: u64) {
        lock(&self.jobs).queue.retain(|job| job.sound() == sound);
    }

    fn start_job(&self, job: Job) {
        let start = {
            let mut jobs = lock(&self.jobs);
            let task = job.task();
            // Resampling twice at once makes no sense, and of two files for one oscillator only
            // the last can stay.
            if task == Task::Resampling && (jobs.running == Some(task) || jobs.queue.iter().any(|j| j.task() == task)) {
                return;
            }
            jobs.queue.retain(|j| j.task() != task);
            jobs.queue.push_back(job);
            !std::mem::replace(&mut jobs.busy, true)
        };
        if start && !self.spawn("growl-jobs", worker) {
            *lock(&self.jobs) = Jobs::default();
        }
        self.touch();
    }

    /// Job thread: does the next job; false when there is none.
    fn work_on_jobs(&self) -> bool {
        let job = {
            let mut jobs = lock(&self.jobs);
            let job = if self.stopping() { None } else { jobs.queue.pop_front() };
            jobs.busy = job.is_some();
            jobs.running = job.as_ref().map(Job::task);
            job
        };
        let Some(job) = job else { return false };
        let stop = || self.stopping();
        match job {
            Job::Resample { patch, sound } => match guarded(|| bass_engine::resample_unless(&patch, &stop)) {
                // An undo step of its own: the user may well want to go back and forth.
                Some(Some(made)) => {
                    if !self.replace_made(sound, made) {
                        self.notify("Another sound was loaded: resampling dropped".into(), false);
                    }
                }
                Some(None) => {}
                None => self.notify("Resampling failed".into(), true),
            },
            Job::Import { osc, path, sound } => {
                let file = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                let table = guarded(|| import(&path, &stop)).unwrap_or_else(|| Err("the file cannot be read".into()));
                match table {
                    _ if stop() => {}
                    Ok(table) => {
                        let done = self.edit_made(sound, |patch| {
                            patch.tables[osc] = TableRef::User(Arc::new(table));
                            patch.values[OSC.at(osc, osc::ON)] = 1.0;
                        });
                        if done {
                            self.notify(format!("{file} is now the table of Osc {}", osc + 1), false);
                        } else {
                            self.notify(format!("Another sound was loaded: {file} dropped"), false);
                        }
                    }
                    Err(e) => self.notify(format!("{file}: {e}"), true),
                }
            }
        }
        lock(&self.jobs).running = None;
        self.touch();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_length_noted_in_a_wav_file_is_found() {
        let mut wav = b"RIFF\0\0\0\0WAVE".to_vec();
        wav.extend(b"odd \x03\0\0\0abc\0");
        wav.extend(b"clm \x10\0\0\0<!>1024 10000000");
        assert_eq!(noted_frame(&wav), Some(1024));
        for cut in 0..wav.len() {
            let found = noted_frame(&wav[..cut]);
            assert!(found.is_none_or(|n| n <= 1024), "a damaged file is no trouble");
        }
        assert_eq!(noted_frame(b"RIFF\0\0\0\0WAVEclm \xff\xff\xff\xff<!>0"), None);
        assert_eq!(noted_frame(b"fLaC"), None);
    }
}
