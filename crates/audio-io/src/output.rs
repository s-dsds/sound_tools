//! Playing: a device, and a thread that has a callback fill it.

use crate::backend;
use crate::block::Block;
use crate::error::Error;
use crate::format::SampleFormat;
use crate::pump::{Pump, Shared, PANICKED};
use crate::schedule::{self, Scheduling};
use crate::stats::Stats;
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

pub(crate) type Callback = Box<dyn FnMut(&mut Block) + Send>;

/// The most channels a device is asked for.
const MOST_CHANNELS: u32 = 64;
const MOST_FRAMES: u32 = 1 << 16;

/// A device that can play.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputDevice {
    /// What [`OutputConfig::device`] takes.
    pub name: String,
    /// For people. May be empty.
    pub description: String,
}

/// What is asked of the device. It may answer with something else: see [`Output::negotiated`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputConfig {
    /// `default` goes wherever the desktop sends sound. ALSA's `null` plays nothing and takes blocks as
    /// fast as they come, not in real time.
    pub device: String,
    pub sample_rate: u32,
    pub channels: u32,
    /// Frames per block.
    pub period_frames: u32,
    /// Blocks the device holds. More of them survive a longer hiccup, and are heard later.
    pub periods: u32,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self { device: "default".into(), sample_rate: 48_000, channels: 2, period_frames: 256, periods: 3 }
    }
}

impl OutputConfig {
    fn check(&self) -> Result<(), Error> {
        if self.sample_rate == 0 {
            return Err(Error::Invalid("the sample rate is zero"));
        }
        if !(1..=MOST_CHANNELS).contains(&self.channels) {
            return Err(Error::Invalid("the number of channels is not between 1 and 64"));
        }
        if !(1..=MOST_FRAMES).contains(&self.period_frames) {
            return Err(Error::Invalid("the period is not between 1 and 65536 frames"));
        }
        if !(2..=64).contains(&self.periods) {
            return Err(Error::Invalid("the number of periods is not between 2 and 64"));
        }
        Ok(())
    }
}

/// What the device agreed to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Negotiated {
    pub sample_rate: u32,
    pub channels: u32,
    /// Frames in every block.
    pub period_frames: u32,
    /// Frames the device holds; about how long after its start a block is heard.
    pub buffer_frames: u32,
    pub format: SampleFormat,
}

/// The devices that can play.
pub fn output_devices() -> Result<Vec<OutputDevice>, Error> {
    backend::devices()
}

/// A device that is playing. Dropping it stops it.
pub struct Output {
    negotiated: Negotiated,
    scheduling: Scheduling,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<Callback>>,
}

impl Output {
    /// Opens the device and has `callback` fill one block after the other, on a thread of its own.
    /// The callback must neither wait nor allocate; it has less than the length of a block.
    pub fn start(config: OutputConfig, callback: impl FnMut(&mut Block) + Send + 'static) -> Result<Self, Error> {
        config.check()?;
        let (card, negotiated) = backend::open(&config)?;
        let shared = Arc::new(Shared::default());
        let mut callback: Callback = Box::new(callback);
        let (report, reported) = mpsc::sync_channel(1);
        let theirs = Arc::clone(&shared);
        let work = move || {
            let _mark = MarkPanic(&theirs);
            let mut pump = Pump::new(card, negotiated, &theirs);
            // Reported before the first block, so that nothing but the loop runs from there on.
            let _ = report.send(schedule::raise(schedule::AUDIO));
            drop(report);
            if let Err(code) = pump.run(&mut callback) {
                theirs.failure.store(code, Ordering::Release);
            }
            // Handed back, so that whatever the callback owns is freed by whoever stops the output.
            callback
        };
        let thread = std::thread::Builder::new().name("audio-output".into()).spawn(work).map_err(|e| Error::Device {
            action: "start the audio thread", code: e.raw_os_error().unwrap_or(0), text: e.to_string(),
        })?;
        let scheduling = reported.recv().unwrap_or(Scheduling::Normal);
        Ok(Self { negotiated, scheduling, shared, thread: Some(thread) })
    }

    pub fn negotiated(&self) -> Negotiated {
        self.negotiated
    }

    /// What the system allowed the audio thread.
    pub fn scheduling(&self) -> Scheduling {
        self.scheduling
    }

    pub fn stats(&self) -> Stats {
        self.shared.meter.read()
    }

    /// Forgets the highest load so far.
    pub fn reset_peak(&self) {
        self.shared.meter.reset_peak();
    }

    /// Why the output ended by itself, if it has: the device is gone, or the callback panicked.
    pub fn failure(&self) -> Option<Error> {
        match self.shared.failure.load(Ordering::Acquire) {
            0 => None,
            PANICKED => Some(Error::CallbackPanicked),
            code => Some(Error::Device { action: "play", code, text: backend::explain(code) }),
        }
    }

    /// Ends the thread and closes the device. What is still in the device's buffer is not played.
    pub fn stop(self) {}
}

impl Drop for Output {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            // A panic of the callback has been noted already.
            let _ = thread.join();
        }
    }
}

struct MarkPanic<'a>(&'a Shared);

impl Drop for MarkPanic<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.failure.store(PANICKED, Ordering::Release);
        }
    }
}
