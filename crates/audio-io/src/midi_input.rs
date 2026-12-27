//! Listening to every MIDI device there is.

use crate::backend;
use crate::error::Error;
use crate::midi::{MidiReceiver, Source, SourceId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MidiInputConfig {
    /// What other programs see us as.
    pub name: String,
    /// Events the queue to the audio thread holds.
    pub capacity: usize,
    /// Names of sources that are not listened to when they turn up, until somebody [connects](MidiInput::connect) them.
    pub left_out: Vec<String>,
}

impl Default for MidiInputConfig {
    fn default() -> Self {
        Self { name: "sound-tools".into(), capacity: 1024, left_out: Vec::new() }
    }
}

/// Where the times of events come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stamping {
    /// The kernel notes the time as an event comes in.
    Kernel,
    /// We note it when we get to read the event, later by however long our thread took to wake up.
    Arrival,
}

/// Connected to every source of MIDI, also to those that appear later. Dropping it ends that.
pub struct MidiInput {
    inner: backend::Input,
}

impl MidiInput {
    /// Starts listening. The events come out of the receiver, which is meant for the audio thread.
    ///
    /// `on_change` is given the new list whenever a source has appeared or gone. It runs on the
    /// thread that reads MIDI, so it should only pass the news on. A device that is pulled out
    /// sends no note-offs: whoever plays its notes has to end them.
    pub fn open(config: MidiInputConfig, on_change: impl FnMut(&[Source]) + Send + 'static) -> Result<(Self, MidiReceiver), Error> {
        Self::open_with(config, on_change, true)
    }

    /// As `open`; without `kernel_time` as if the kernel could not stamp events.
    pub(crate) fn open_with(
        config: MidiInputConfig, on_change: impl FnMut(&[Source]) + Send + 'static, kernel_time: bool,
    ) -> Result<(Self, MidiReceiver), Error> {
        let (inner, receiver) = backend::Input::open(&config, Box::new(on_change), kernel_time)?;
        Ok((Self { inner }, receiver))
    }

    /// Everything that can be listened to, whether we do or not.
    pub fn sources(&self) -> Vec<Source> {
        self.inner.sources()
    }

    /// Stops listening to a source, also after it has been unplugged and plugged in again.
    pub fn disconnect(&self, source: SourceId) -> Result<(), Error> {
        self.inner.set_connected(source, false)
    }

    /// Listens to a source again.
    pub fn connect(&self, source: SourceId) -> Result<(), Error> {
        self.inner.set_connected(source, true)
    }

    pub fn stamping(&self) -> Stamping {
        self.inner.stamping()
    }

    /// False if the thread that reads MIDI has ended by itself, after an error of the system or a
    /// panic in `on_change`.
    pub fn is_listening(&self) -> bool {
        self.inner.is_listening()
    }
}

#[cfg(all(test, target_os = "linux"))]
impl MidiInput {
    pub(crate) fn address(&self) -> backend::Address {
        self.inner.address()
    }

    pub(crate) fn source_addresses(&self) -> Vec<backend::Address> {
        self.inner.source_addresses()
    }

    /// Runs `work` while nothing can be read.
    pub(crate) fn while_held<R>(&self, work: impl FnOnce() -> R) -> R {
        self.inner.while_held(work)
    }
}
