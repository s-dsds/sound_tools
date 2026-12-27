//! Long files that are read from disk while they play.
//!
//! A [`Streamer`] has a pool of blocks of fixed size, shared by all its files, and one thread that fills them. The
//! audio thread says what will be needed ([`Sound::want`]); what is not in the pool yet goes into a queue. When a
//! queue is full, or no block is free of use, the wish is dropped, and comes again with the next `want`.

use crate::pcm::{PcmFile, PcmLayout};
use crate::pool::{Pool, BLOCK, BLOCK_BYTES};
use crate::queue::Queue;
use crate::sound::{inside, Reading, Sound};
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Wishes that fit into each of the two queues.
const WISHES: usize = 1024;
/// How often the thread looks for wishes when it has nothing to do. Waking it would be a system call on the audio thread.
const PAUSE: Duration = Duration::from_millis(4);
/// A block that was wanted within this many milliseconds is not given to another piece.
const KEEP: u64 = 150;

/// What a file knows of each of its pieces: these, or the number of a block and `BLOCKS`.
const UNKNOWN: u32 = 0;
const ASKED: u32 = 1;
const ASKED_URGENTLY: u32 = 2;
const BLOCKS: u32 = 3;

struct Shared {
    pool: Pool,
    urgent: Queue,
    later: Queue,
    /// Milliseconds, set by the thread. Starts high enough for new blocks to look old.
    now: AtomicU64,
    asked: AtomicUsize,
    answered: AtomicUsize,
    quit: AtomicBool,
    /// Only for the main thread and the thread that reads.
    files: Mutex<HashMap<u32, Weak<Streamed>>>,
}

struct Streamed {
    /// Counts from 1, never used again.
    number: u32,
    file: PcmFile,
    pieces: Box<[AtomicU32]>,
}

/// The thread, for as long as anyone needs it.
struct Worker {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

/// Reads files ahead of time. Clones share the thread and its memory.
#[derive(Clone)]
pub struct Streamer(Arc<Worker>);

/// A file that a [`Streamer`] reads. In [`Reading::Waiting`] mode it goes to the disk itself.
pub struct StreamedSound {
    streamed: Arc<Streamed>,
    worker: Arc<Worker>,
}

impl Streamer {
    /// Enough for about 100 places in files at once.
    pub const DEFAULT_BYTES: usize = 64 << 20;

    /// `bytes` is the most memory that all files together get. Fails if the system gives no thread.
    pub fn new(bytes: usize) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            pool: Pool::new((bytes / BLOCK_BYTES).max(2)),
            urgent: Queue::new(WISHES),
            later: Queue::new(WISHES),
            now: AtomicU64::new(2 * KEEP),
            asked: AtomicUsize::new(0),
            answered: AtomicUsize::new(0),
            quit: AtomicBool::new(false),
            files: Mutex::new(HashMap::new()),
        });
        let theirs = shared.clone();
        let thread = std::thread::Builder::new().name("tape reader".into()).spawn(move || theirs.run())?;
        Ok(Self(Arc::new(Worker { shared, thread: Some(thread) })))
    }

    /// A WAV or RF64 file with whole numbers of 8 to 32 bits or floats. `Ok(None)` if it is anything else.
    pub fn open_wav(&self, path: &Path) -> io::Result<Option<StreamedSound>> {
        Ok(PcmFile::wav(path)?.map(|file| self.add(file)))
    }

    /// Any file, taken for numbers as `layout` says.
    pub fn open_raw(&self, path: &Path, layout: PcmLayout) -> io::Result<StreamedSound> {
        Ok(self.add(PcmFile::new(File::open(path)?, layout)?))
    }

    pub(crate) fn add(&self, file: PcmFile) -> StreamedSound {
        static FILES: AtomicU32 = AtomicU32::new(1);
        let number = FILES.fetch_add(1, Ordering::Relaxed);
        let pieces = (file.frames() as usize).div_ceil(BLOCK);
        let pieces = (0..pieces).map(|_| AtomicU32::new(UNKNOWN)).collect();
        let streamed = Arc::new(Streamed { number, file, pieces });
        let mut files = self.0.shared.files();
        files.retain(|_, file| file.strong_count() > 0);
        files.insert(number, Arc::downgrade(&streamed));
        StreamedSound { streamed, worker: self.0.clone() }
    }

    /// Pieces that were asked for and are not there yet.
    pub fn pending(&self) -> usize {
        // In this order, so that it is never too small.
        let answered = self.0.shared.answered.load(Ordering::Acquire);
        self.0.shared.asked.load(Ordering::Acquire).wrapping_sub(answered)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.shared.quit.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

impl Shared {
    fn files(&self) -> std::sync::MutexGuard<'_, HashMap<u32, Weak<Streamed>>> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn run(&self) {
        let start = Instant::now();
        while !self.quit.load(Ordering::Acquire) {
            self.now.store(2 * KEEP + start.elapsed().as_millis() as u64, Ordering::Relaxed);
            match self.urgent.pop().or_else(|| self.later.pop()) {
                Some(key) => {
                    self.load(key);
                    self.answered.fetch_add(1, Ordering::Release);
                }
                None => std::thread::park_timeout(PAUSE),
            }
        }
    }

    fn load(&self, key: u64) {
        let streamed = self.files().get(&((key >> 32) as u32)).and_then(Weak::upgrade);
        let Some(streamed) = streamed else { return };
        let piece = (key & 0xffff_ffff) as usize;
        let entry = &streamed.pieces[piece];
        // Asked for twice: first for later, then urgently.
        if streamed.block(self, piece).is_some() {
            return;
        }
        let now = self.now.load(Ordering::Relaxed);
        let from = piece * BLOCK;
        let count = (streamed.file.frames() as usize - from).min(BLOCK);
        let filled = self.pool.claim(now - KEEP).and_then(|mut block| {
            let [left, right] = block.channels();
            let read = streamed.file.read(from as i64, &mut [&mut left[..count], &mut right[..count]]);
            read.then(|| block.finish(key, now))
        });
        entry.store(filled.map_or(UNKNOWN, |slot| slot as u32 + BLOCKS), Ordering::Release);
    }
}

impl Streamed {
    fn key(&self, piece: usize) -> u64 {
        u64::from(self.number) << 32 | piece as u64
    }

    /// The block that has the piece, unless it went to another one in the meantime.
    fn block(&self, shared: &Shared, piece: usize) -> Option<usize> {
        let slot = self.pieces[piece].load(Ordering::Acquire).checked_sub(BLOCKS)? as usize;
        shared.pool.holds(slot, self.key(piece)).then_some(slot)
    }

    /// The pieces that these frames are in.
    fn pieces(&self, frames: Range<i64>) -> Range<usize> {
        let end = frames.end.min(self.file.frames());
        let start = frames.start.max(0);
        if start >= end {
            return 0..0;
        }
        start as usize / BLOCK..(end as usize).div_ceil(BLOCK)
    }
}

impl StreamedSound {
    fn read_live(&self, from: i64, out: &mut [&mut [f32]]) -> usize {
        let pool = &self.worker.shared.pool;
        let len = out.first().map_or(0, |channel| channel.len());
        let mut missing = 0;
        let mut at = 0;
        while at < len {
            let frame = from as usize + at;
            let (piece, first) = (frame / BLOCK, frame % BLOCK);
            let count = (BLOCK - first).min(len - at);
            let ready = self.streamed.block(&self.worker.shared, piece).is_some_and(|slot| {
                pool.read(slot, self.streamed.key(piece), |channels| {
                    for (out, channel) in out.iter_mut().zip(channels) {
                        out[at..at + count].copy_from_slice(&channel[first..first + count]);
                    }
                })
            });
            if !ready {
                out.iter_mut().for_each(|out| out[at..at + count].fill(0.0));
                missing += count;
            }
            at += count;
        }
        missing
    }
}

impl Sound for StreamedSound {
    fn channels(&self) -> usize {
        self.streamed.file.channels()
    }

    fn frames(&self) -> i64 {
        self.streamed.file.frames()
    }

    fn sample_rate(&self) -> f64 {
        self.streamed.file.sample_rate()
    }

    fn read(&self, from: i64, out: &mut [&mut [f32]], reading: Reading) -> usize {
        let len = out.first().map_or(0, |channel| channel.len());
        let within = inside(from, len, self.frames());
        // A silent edge costs nothing, and the rest is a plain read.
        let [left, right] = match out {
            [left, right, ..] => [&mut **left, &mut **right],
            [left] => [&mut **left, &mut [][..]],
            [] => return 0,
        };
        let channels = if right.is_empty() { 1 } else { 2 };
        let mut out = [left, right];
        for channel in &mut out[..channels] {
            channel[..within.start].fill(0.0);
            channel[within.end..].fill(0.0);
        }
        if within.is_empty() {
            return 0;
        }
        let first = from + within.start as i64;
        let count = within.len();
        let [left, right] = out;
        let mut out = [&mut left[within.clone()], if channels == 2 { &mut right[within] } else { right }];
        match reading {
            Reading::Live => self.read_live(first, &mut out[..channels]),
            Reading::Waiting if self.streamed.file.read(first, &mut out[..channels]) => 0,
            Reading::Waiting => count,
        }
    }

    fn ready(&self, frames: Range<i64>) -> bool {
        self.streamed.pieces(frames).all(|piece| self.streamed.block(&self.worker.shared, piece).is_some())
    }

    fn want(&self, frames: Range<i64>, urgent: bool) {
        let shared = &self.worker.shared;
        let now = shared.now.load(Ordering::Relaxed);
        for piece in self.streamed.pieces(frames) {
            if let Some(slot) = self.streamed.block(shared, piece) {
                shared.pool.touch(slot, now);
                continue;
            }
            let entry = &self.streamed.pieces[piece];
            let state = entry.load(Ordering::Acquire);
            if state == ASKED_URGENTLY || (state == ASKED && !urgent) {
                continue;
            }
            let (asked, queue) = if urgent { (ASKED_URGENTLY, &shared.urgent) } else { (ASKED, &shared.later) };
            if entry.compare_exchange(state, asked, Ordering::AcqRel, Ordering::Relaxed).is_err() {
                // Just loaded, or someone else asked.
                continue;
            }
            // Counted first: the answer may come before this thread goes on.
            shared.asked.fetch_add(1, Ordering::Release);
            if !queue.push(self.streamed.key(piece)) {
                shared.answered.fetch_add(1, Ordering::Release);
                entry.store(UNKNOWN, Ordering::Release);
            }
        }
    }
}
