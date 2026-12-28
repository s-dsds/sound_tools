//! The sound of the file one is on: decoded on a thread of its own, drawn small, and ready to be heard.

use super::folder::plainly;
use hum_screen::{Rect, Screen, Theme};
use sample_kit::loader::{check_ordinary, LoadError};
use sample_kit::open::open_audio;
use sample_kit::raw::{self, RawFormat};
use sample_kit::{Marks, Peaks, SampleData};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

/// Seconds one has to stay on a file before it is read: holding an arrow key down reads nothing.
const SETTLE: f64 = 0.08;
/// Seconds of a recording, and bytes of a raw file, that are read to look at and to hear.
const SECONDS: f64 = 600.0;
const BYTES: u64 = 32 << 20;

pub struct Sound {
    pub data: Arc<SampleData>,
    pub peaks: Peaks,
    pub marks: Marks,
    /// It goes on after what was read.
    pub cut: bool,
}

#[derive(Default)]
pub enum State {
    /// There is no file to read.
    #[default]
    Nothing,
    Working,
    Ready(Box<Sound>),
    Failed(String),
}

/// What is to be read: a file, and how if not as audio.
type Wanted = (PathBuf, Option<RawFormat>);

#[derive(Default)]
pub struct Preview {
    wanted: Option<Wanted>,
    since: f64,
    job: Option<Job>,
    pub state: State,
    /// The lowest and highest value of each column of pixels, for the width drawn last.
    columns: Vec<[f32; 2]>,
}

struct Job {
    result: mpsc::Receiver<Result<Sound, String>>,
    give_up: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.give_up.store(true, Ordering::Relaxed);
    }
}

impl Preview {
    /// Says which file is the one to read now. True if it is another one than before.
    pub fn want(&mut self, wanted: Option<Wanted>, now: f64) -> bool {
        if self.wanted == wanted {
            return false;
        }
        self.job = None;
        self.state = if wanted.is_some() { State::Working } else { State::Nothing };
        (self.wanted, self.since) = (wanted, now);
        true
    }

    /// Starts and finishes the work. True when a sound has just become ready.
    pub fn poll(&mut self, now: f64) -> bool {
        if let Some(job) = &self.job {
            self.state = match job.result.try_recv() {
                Ok(Ok(sound)) => State::Ready(Box::new(sound)),
                Ok(Err(why)) => State::Failed(why),
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => State::Failed("reading it broke off".into()),
            };
            self.job = None;
            self.columns.clear();
            return matches!(self.state, State::Ready(_));
        }
        if matches!(self.state, State::Working) && now - self.since >= SETTLE {
            if let Some((path, format)) = self.wanted.clone() {
                let (send, result) = mpsc::channel();
                let give_up = Arc::new(AtomicBool::new(false));
                self.job = Some(Job { result, give_up: give_up.clone() });
                let work = move || {
                    let _ = send.send(read(&path, format, &give_up));
                };
                if let Err(why) = std::thread::Builder::new().name("preview".into()).spawn(work) {
                    self.job = None;
                    self.state = State::Failed(why.to_string());
                }
            }
        }
        false
    }

    pub fn is_working(&self) -> bool {
        matches!(self.state, State::Working)
    }

    pub fn sound(&self) -> Option<&Sound> {
        match &self.state {
            State::Ready(sound) => Some(sound),
            _ => None,
        }
    }

    /// The waveform; `played` is how much of it was heard, 0 to 1.
    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, rect: Rect, played: Option<f64>) {
        screen.fill_rect(rect, theme.background);
        let middle = rect.y + rect.h / 2;
        screen.hline(rect.x, middle, rect.w, theme.grid);
        let State::Ready(sound) = &self.state else {
            return;
        };
        if self.columns.len() != rect.w.max(0) as usize {
            self.columns = columns(sound, rect.w);
        }
        let half = f64::from(rect.h / 2 - 1).max(0.0);
        for (x, [low, high]) in (rect.x..).zip(&self.columns) {
            let y = |value: f32| middle - (f64::from(value.clamp(-1.0, 1.0)) * half).round() as i32;
            let (top, bottom) = (y(*high), y(*low));
            screen.vline(x, top, bottom - top + 1, theme.audio);
        }
        if let Some(played) = played {
            screen.vline(rect.x + (f64::from(rect.w - 1) * played) as i32, rect.y, rect.h, theme.live);
        }
    }
}

fn columns(sound: &Sound, width: i32) -> Vec<[f32; 2]> {
    let step = sound.data.frames() as f64 / f64::from(width.max(1));
    let column = |x: i32| {
        let (from, to) = (f64::from(x) * step, f64::from(x + 1) * step);
        if step >= Peaks::BASE as f64 * 2.0 { sound.peaks.range(from, to, step) } else { sound.data.range(from, to) }
    };
    (0..width.max(0)).map(column).collect()
}

fn read(path: &Path, format: Option<RawFormat>, give_up: &AtomicBool) -> Result<Sound, String> {
    let refused = |why: LoadError| match why {
        LoadError::Io(why) => plainly(&why),
        LoadError::Unsupported(_) => "not a sound file that can be read".into(),
        why => why.to_string(),
    };
    let (data, marks, cut) = match format {
        Some(format) => {
            check_ordinary(path).map_err(refused)?;
            let file = std::fs::File::open(path).map_err(|why| plainly(&why))?;
            let size = file.metadata().map_or(0, |about| about.len());
            let mut bytes = Vec::new();
            file.take(BYTES + format.skip as u64).read_to_end(&mut bytes).map_err(|why| plainly(&why))?;
            (raw::from_bytes(&bytes, &format), Marks::default(), size > bytes.len() as u64)
        }
        None => {
            let cut = AtomicBool::new(false);
            let go_on = |frames: usize, rate: f64| {
                let enough = frames as f64 >= SECONDS * rate;
                cut.fetch_or(enough, Ordering::Relaxed);
                !enough && !give_up.load(Ordering::Relaxed)
            };
            let opened = open_audio(path, &go_on).map_err(refused)?;
            (opened.sample, opened.marks, cut.into_inner())
        }
    };
    if data.frames() == 0 {
        return Err("there is no sound in it".into());
    }
    Ok(Sound { peaks: Peaks::build(&data), data: Arc::new(data), marks, cut })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pipe_is_refused_as_audio_and_as_raw_bytes_and_nothing_waits_for_it() {
        let folder = std::env::temp_dir().join(format!("hum-preview-pipe-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (pipe, file, link) = (folder.join("pipe.raw"), folder.join("file.raw"), folder.join("link.raw"));
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        std::fs::write(&file, [1; 400]).unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        // Beside this thread: whoever opens the pipe would wait for ever.
        let (say, said) = mpsc::channel();
        for format in [None, Some(RawFormat::default())] {
            let (say, pipe) = (say.clone(), pipe.clone());
            std::thread::spawn(move || say.send(read(&pipe, format, &AtomicBool::new(false)).err()));
        }
        for _ in 0..2 {
            let why = said.recv_timeout(std::time::Duration::from_secs(10)).expect("nothing waits");
            assert_eq!(why.as_deref(), Some("this is no ordinary file"));
        }
        assert!(read(&link, Some(RawFormat::default()), &AtomicBool::new(false)).is_ok(), "a link to a file is followed");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
