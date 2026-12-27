//! The loaded sounds of the layers, and the background threads that read them.

use super::{lock, Command, Core};
use layers_engine::{load, Instrument, RawFormat, Source};
use sample_kit::{Peaks, SampleData};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};

/// A sound in memory, with what the editor draws of it.
pub struct Sound {
    pub data: Arc<SampleData>,
    pub peaks: Peaks,
    /// Its highest level.
    pub peak: f32,
    /// How its bytes were read, if it was not decoded as an audio file.
    pub raw: Option<RawFormat>,
}

#[derive(Clone)]
pub enum Status {
    /// The layer has no source.
    Empty,
    Loading,
    Ready(Arc<Sound>),
    /// Why it cannot be loaded.
    Failed(Arc<str>),
}

/// The sounds of the current instrument, by source: two layers of one file share one.
#[derive(Default)]
pub(super) struct Sounds {
    held: Vec<(Source, Status)>,
    /// The background thread is running.
    loading: bool,
}

impl Sounds {
    fn status(&self, source: &Source) -> Status {
        if *source == Source::None {
            return Status::Empty;
        }
        self.held.iter().find(|(s, _)| s == source).map_or(Status::Loading, |(_, status)| status.clone())
    }

    /// The sound of every layer that has one.
    pub(super) fn samples(&self, instrument: &Instrument) -> Vec<Option<Arc<SampleData>>> {
        let sample = |source| match self.status(source) {
            Status::Ready(sound) => Some(Arc::clone(&sound.data)),
            _ => None,
        };
        instrument.layers.iter().map(|l| sample(&l.source)).collect()
    }
}

fn read(source: &Source) -> Status {
    match load::load(source) {
        Ok(Some(loaded)) => {
            let peaks = Peaks::build(&loaded.data);
            let peak = loaded.data.channels().iter().flatten().fold(0.0, |m: f32, v| m.max(v.abs()));
            Status::Ready(Arc::new(Sound { data: Arc::new(loaded.data), peaks, peak, raw: loaded.raw }))
        }
        Ok(None) => Status::Empty,
        Err(why) => Status::Failed(why.into()),
    }
}

/// Reads one waiting file after the other until there is none.
fn work(core: Weak<Core>) {
    loop {
        let source = {
            let Some(core) = core.upgrade() else { return };
            let mut sounds = lock(&core.sounds);
            let next = sounds.held.iter().find(|(_, s)| matches!(s, Status::Loading)).map(|(s, _)| s.clone());
            match next {
                Some(source) if !core.stopping.load(Ordering::SeqCst) => source,
                _ => {
                    sounds.loading = false;
                    return;
                }
            }
        };
        let status = read(&source);
        let Some(core) = core.upgrade() else { return };
        // It may have been taken out of the instrument meanwhile.
        if let Some((_, slot)) = lock(&core.sounds).held.iter_mut().find(|(s, _)| *s == source) {
            *slot = status;
        }
        core.republish();
        core.touch();
    }
}

impl Core {
    /// Forgets the sounds no layer uses, makes the built-in ones at once and starts reading files that
    /// are new.
    pub(super) fn load_missing(&self) {
        let instrument = self.instrument();
        let mut sounds = lock(&self.sounds);
        sounds.held.retain(|(s, _)| instrument.layers.iter().any(|l| l.source == *s));
        for layer in &instrument.layers {
            if layer.source == Source::None || sounds.held.iter().any(|(s, _)| *s == layer.source) {
                continue;
            }
            // A built-in sound takes less time to make than a thread to start.
            let status = if matches!(layer.source, Source::Wave(_)) { read(&layer.source) } else { Status::Loading };
            sounds.held.push((layer.source.clone(), status));
        }
        let waiting = sounds.held.iter().any(|(_, s)| matches!(s, Status::Loading));
        if waiting && !sounds.loading {
            sounds.loading = self.spawn("layers-load", work);
        }
    }

    /// Whether the sound of `source`, which a layer uses, is there.
    pub fn status(&self, source: &Source) -> Status {
        lock(&self.sounds).status(source)
    }

    pub fn is_loading(&self) -> bool {
        lock(&self.sounds).held.iter().any(|(_, s)| matches!(s, Status::Loading))
    }

    /// Reads the files again that could not be read.
    pub fn retry(&self) {
        lock(&self.sounds).held.retain(|(_, s)| !matches!(s, Status::Failed(_)));
        self.instrument_changed();
    }

    /// Plays a file by itself, once it is read.
    pub fn preview(&self, source: Source) {
        let mine = self.preview_generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.spawn("layers-preview", move |core| {
            let is_latest = |core: &Weak<Core>| core.upgrade().filter(|c| c.preview_generation.load(Ordering::SeqCst) == mine);
            if is_latest(&core).is_none() {
                return;
            }
            let Ok(Some(loaded)) = load::load(&source) else { return };
            if let Some(core) = is_latest(&core) {
                let data = Arc::new(loaded.data);
                // Kept before it can reach the audio thread.
                core.previews.keep(&data);
                core.send(Command::Preview(Some(data)));
            }
        });
    }

    pub fn stop_preview(&self) {
        self.preview_generation.fetch_add(1, Ordering::SeqCst);
        self.send(Command::Preview(None));
    }
}
