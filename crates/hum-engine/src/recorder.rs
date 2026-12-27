//! What passes a point, written into a sound file while the song plays: on a thread of its own, which hears it through a
//! tap and has a few seconds to spare when the disk is slow.

use hum_graph::Tap;
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

/// Seconds that wait in memory at most.
pub(crate) const SPARE: usize = 10;
const LOOK_EVERY: Duration = Duration::from_millis(10);
const PIECE: usize = 4096;
/// Stereo in 32-bit floats.
const FRAME: u64 = 8;
const HEAD: u64 = 58;
/// What a WAV file can count, less the head.
const MOST_FRAMES: u64 = (u32::MAX as u64 - HEAD) / FRAME;

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    /// Written so far.
    frames: AtomicU64,
    /// That the file is known to hold, whatever happens next.
    whole: AtomicU64,
    /// That found no room, for the disk was too slow.
    lost: AtomicU64,
    /// The graph's time of the first frame, once there is one. Counted from 1.
    start: AtomicU64,
}

pub(crate) struct Recorder {
    pub file: PathBuf,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<Result<(), String>>>,
    told: u64,
    /// How it ended, once it has.
    result: Option<Result<(), String>>,
}

fn head(sample_rate: u32, frames: u64) -> Vec<u8> {
    let data = (frames * FRAME) as u32;
    let mut head = Vec::with_capacity(HEAD as usize);
    head.extend(b"RIFF");
    head.extend((data + HEAD as u32 - 8).to_le_bytes());
    head.extend(b"WAVEfmt ");
    head.extend(18u32.to_le_bytes());
    // Floats, two channels.
    head.extend([3u16, 2].map(u16::to_le_bytes).concat());
    head.extend([sample_rate, sample_rate * FRAME as u32].map(u32::to_le_bytes).concat());
    head.extend([FRAME as u16, 32, 0].map(u16::to_le_bytes).concat());
    head.extend(b"fact");
    head.extend([4, frames as u32].map(u32::to_le_bytes).concat());
    head.extend(b"data");
    head.extend(data.to_le_bytes());
    head
}

/// Writes what comes until it is told to stop. About every second the file is made complete, so that what was recorded
/// is not lost with the program.
fn write(
    mut out: BufWriter<File>, mut tap: Tap, mut skip: usize, sample_rate: u32, most: u64, shared: &Shared,
) -> std::io::Result<()> {
    let (mut buffer, mut bytes) = (vec![[0.0f32; 2]; PIECE], Vec::with_capacity(PIECE * FRAME as usize));
    let (mut frames, mut complete) = (0u64, 0u64);
    loop {
        // Before the last look, so that nothing is missed that came before the stop.
        let last = shared.stop.load(Relaxed);
        loop {
            let got = tap.read(&mut buffer);
            shared.lost.store(tap.lost(), Relaxed);
            if let Some(start) = tap.start() {
                shared.start.store(start + 1, Relaxed);
            }
            if got == 0 {
                break;
            }
            let late = skip.min(got);
            skip -= late;
            let got = got.min(late + (most - frames) as usize);
            bytes.clear();
            buffer[late..got].iter().flatten().for_each(|sample| bytes.extend(sample.to_le_bytes()));
            out.write_all(&bytes)?;
            frames += (got - late) as u64;
            shared.frames.store(frames, Relaxed);
            if frames == most {
                break;
            }
        }
        if last || frames == most || frames - complete >= u64::from(sample_rate) {
            out.seek(SeekFrom::Start(0))?;
            out.write_all(&head(sample_rate, frames))?;
            out.seek(SeekFrom::End(0))?;
            out.flush()?;
            complete = frames;
            shared.whole.store(complete, Relaxed);
        }
        if last {
            return Ok(());
        }
        if frames == most {
            return Err(std::io::Error::other("the file is as long as it can be, and holds what came until then"));
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

impl Recorder {
    /// Leaves the first `skip` frames out.
    pub fn start(file: &Path, tap: Tap, skip: usize, sample_rate: u32) -> Result<Self, String> {
        Self::start_for(file, tap, skip, sample_rate, MOST_FRAMES)
    }

    /// Ends by itself after `most` frames.
    fn start_for(file: &Path, tap: Tap, skip: usize, sample_rate: u32, most: u64) -> Result<Self, String> {
        let cannot = |error: std::io::Error| format!("{}: {error}", file.display());
        let mut out = BufWriter::with_capacity(1 << 16, File::create(file).map_err(cannot)?);
        out.write_all(&head(sample_rate, 0)).map_err(cannot)?;
        let shared = Arc::new(Shared::default());
        let (theirs, name) = (shared.clone(), file.to_owned());
        let work = move || write(out, tap, skip, sample_rate, most, &theirs).map_err(|error| format!("{}: {error}", name.display()));
        let thread = std::thread::Builder::new().name("recorder".to_owned()).spawn(work).map_err(cannot)?;
        Ok(Self { file: file.to_owned(), shared, thread: Some(thread), told: 0, result: None })
    }

    pub fn frames(&self) -> u64 {
        self.shared.frames.load(Relaxed)
    }

    /// Frames that the file holds for sure. After [`finish`](Self::finish) without an error these are all.
    pub fn whole(&self) -> u64 {
        self.shared.whole.load(Relaxed)
    }

    /// The graph's time of the first frame that came, once there is one.
    pub fn began(&self) -> Option<u64> {
        self.shared.start.load(Relaxed).checked_sub(1)
    }

    /// Frames that are missing in the file since this was last asked.
    pub fn newly_lost(&mut self) -> u64 {
        let lost = self.shared.lost.load(Relaxed);
        lost.saturating_sub(std::mem::replace(&mut self.told, lost))
    }

    /// It has closed its file, and why was asked for.
    pub fn has_ended(&self) -> bool {
        self.thread.is_none()
    }

    /// Why it has ended by itself. Said once.
    pub fn broke_off(&mut self) -> Option<String> {
        let ended = self.thread.as_ref().is_some_and(JoinHandle::is_finished);
        ended.then(|| self.finish().err()).flatten()
    }

    /// Writes what is still on its way, and closes the file.
    pub fn finish(&mut self) -> Result<(), String> {
        self.shared.stop.store(true, Relaxed);
        if let Some(thread) = self.thread.take() {
            let broke_off = |_| Err(format!("{}: the recording broke off", self.file.display()));
            self.result = Some(thread.join().unwrap_or_else(broke_off));
        }
        self.result.clone().unwrap_or(Ok(()))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        _ = self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_that_broke_off_leaves_a_file_with_what_came_until_then() {
        let file = std::env::temp_dir().join(format!("hum-engine-recorder-{}.wav", std::process::id()));
        let (mut remote, mut graph) = hum_graph::graph(hum_graph::Settings::new(48_000.0, 512));
        let nodes = vec![hum_graph::NodeSpec::new(1, 1, 1)];
        let layout = hum_graph::Layout { nodes, audio: Vec::new(), notes: Vec::new(), master: hum_graph::NodeId(1) };
        remote.apply(crate::wiring::plan(layout).0);
        let tap = remote.tap(hum_graph::TapPoint::Output { node: hum_graph::NodeId(1), port: 0 }, 1 << 14).unwrap();
        // Less than a second, after which the file would be made whole in any case.
        let mut recorder = Recorder::start_for(&file, tap, 0, 48_000, 5_000).unwrap();
        let (mut left, mut right) = ([0.0; 512], [0.0; 512]);
        for _ in 0..12 {
            graph.process(512, &plugin_host::Transport::default(), &mut left, &mut right);
        }
        let start = std::time::Instant::now();
        while recorder.broke_off().is_none() {
            assert!(start.elapsed() < Duration::from_secs(20), "it goes on and on");
            std::thread::sleep(LOOK_EVERY);
        }
        assert!(recorder.finish().is_err());
        let read = sample_kit::loader::load(&file).map(|sound| sound.frames());
        std::fs::remove_file(&file).unwrap();
        assert_eq!((recorder.whole(), read.unwrap()), (5_000, 5_000));
    }
}
