//! The sound card, which takes the playback along to its own thread.

use crate::playback::Playback;
use crate::ring::{ring, Reader, Writer};
use audio_io::{Block, Error, Negotiated, Output, OutputConfig, Stats};
use std::sync::{Arc, Mutex, PoisonError};

/// Where the playback is left when the card is closed.
type Back = Arc<Mutex<Option<Box<Playback>>>>;

/// An open card. It is silent until it is given a playback.
pub(crate) struct Card {
    output: Output,
    playback: Writer<Box<Playback>>,
    back: Back,
}

/// The audio thread's side.
struct Desk {
    arriving: Reader<Box<Playback>>,
    playback: Option<Box<Playback>>,
    back: Back,
}

impl Desk {
    fn fill(&mut self, block: &mut Block) {
        if self.playback.is_none() {
            self.playback = self.arriving.pop();
        }
        if let Some(playback) = &mut self.playback {
            playback.fill(block);
        }
    }
}

/// The callback is dropped by whoever closes the card, or by its thread if that comes to a bad end. Nobody plays then.
impl Drop for Desk {
    fn drop(&mut self) {
        let playback = self.playback.take().or_else(|| self.arriving.pop());
        *self.back.lock().unwrap_or_else(PoisonError::into_inner) = playback;
    }
}

impl Card {
    /// The card may play at another rate than the one that is asked for: see [`negotiated`](Self::negotiated).
    pub fn open(device: &str, sample_rate: u32, period_frames: u32) -> Result<Self, String> {
        let config = OutputConfig { device: device.to_owned(), sample_rate, period_frames, ..OutputConfig::default() };
        let (playback, arriving) = ring(1);
        let back = Back::default();
        let mut desk = Desk { arriving, playback: None, back: back.clone() };
        let output = Output::start(config, move |block| desk.fill(block)).map_err(|error| error.to_string())?;
        Ok(Self { output, playback, back })
    }

    pub fn negotiated(&self) -> Negotiated {
        self.output.negotiated()
    }

    /// Has the card play this from its next block on. Once.
    pub fn play(&mut self, playback: Playback) {
        // There is room: it is the only one.
        _ = self.playback.push(Box::new(playback));
    }

    pub fn stats(&self) -> Stats {
        self.output.stats()
    }

    /// Why the card has stopped by itself, if it has.
    pub fn failure(&self) -> Option<Error> {
        self.output.failure()
    }

    /// Closes the card and returns what it played.
    pub fn close(self) -> Option<Playback> {
        self.output.stop();
        // What was on its way may still be there: the callback is gone, and with it the other end of the ring.
        drop(self.playback);
        self.back.lock().unwrap_or_else(PoisonError::into_inner).take().map(|playback| *playback)
    }
}

/// The devices there are, by name and description.
pub(crate) fn devices() -> Vec<(String, String)> {
    let devices = audio_io::output_devices().unwrap_or_default();
    devices.into_iter().map(|device| (device.name, device.description)).collect()
}
