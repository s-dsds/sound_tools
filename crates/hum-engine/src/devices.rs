//! The MIDI devices, as the main thread sees them.

use crate::midi::Routes;
use audio_io::{MidiInput, MidiInputConfig, MidiReceiver, SourceId};
use hum_link::Source;
use hum_song::Song;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct Devices {
    input: Option<MidiInput>,
    /// Set by the thread that reads MIDI when a device came or went.
    changed: Arc<AtomicBool>,
    /// Those that are listened to.
    heard: Vec<(SourceId, String)>,
    /// The instrument for notes that no cable leads anywhere.
    pub followed: Option<u8>,
    /// As the audio thread was told.
    routes: Routes,
}

impl Devices {
    /// Starts to listen to every device but those with a name in `left_out`. The events come out of the receiver.
    /// None if that was done before.
    pub fn open(&mut self, left_out: &[String]) -> Result<Option<MidiReceiver>, String> {
        if self.input.as_ref().is_some_and(MidiInput::is_listening) {
            return Ok(None);
        }
        let changed = self.changed.clone();
        let config = MidiInputConfig { name: "Hum".to_owned(), left_out: left_out.to_vec(), ..MidiInputConfig::default() };
        let (input, receiver) = MidiInput::open(config, move |_| changed.store(true, Relaxed)).map_err(|error| error.to_string())?;
        self.input = Some(input);
        self.changed.store(true, Relaxed);
        Ok(Some(receiver))
    }

    pub fn sources(&self) -> Vec<Source> {
        let sources = self.input.as_ref().map(MidiInput::sources).unwrap_or_default();
        sources.into_iter().map(|source| Source { id: source.id.0, name: source.name, connected: source.connected }).collect()
    }

    pub fn connect(&mut self, id: u32, on: bool) {
        if let Some(input) = &self.input {
            // The only thing that can go wrong is that there is no such device, and then nobody misses it.
            _ = if on { input.connect(SourceId(id)) } else { input.disconnect(SourceId(id)) };
            self.changed.store(true, Relaxed);
        }
    }

    /// If devices came or went since the last call, those that are not heard any more.
    pub fn changes(&mut self) -> Option<Vec<SourceId>> {
        if !self.changed.swap(false, Relaxed) {
            return None;
        }
        let heard = self.sources().into_iter().filter(|source| source.connected).map(|source| (SourceId(source.id), source.name));
        let before = std::mem::replace(&mut self.heard, heard.collect());
        let gone = before.into_iter().map(|(source, _)| source).filter(|source| self.heard.iter().all(|(heard, _)| heard != source));
        Some(gone.collect())
    }

    /// Where the notes are to go now, if that is not where they go already.
    pub fn new_routes(&mut self, song: &Song) -> Option<Routes> {
        let routes = Routes::of(song, self.followed, &self.heard);
        (routes != self.routes).then(|| {
            self.routes = routes.clone();
            routes
        })
    }
}
