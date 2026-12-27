//! Getting the sound of a layer: from a file, or made here. Not for the audio thread.

use crate::instrument::{Instrument, Source};
use crate::raw::{RawFormat, MAX_RAW_BYTES};
use crate::voice::Program;
use sample_kit::loader::{self, LoadError};
use sample_kit::SampleData;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

/// A sound that was loaded, and how.
pub struct Loaded {
    pub data: SampleData,
    /// How its bytes were read, if it was not decoded as an audio file.
    pub raw: Option<RawFormat>,
}

/// Loads the sound of `source`. None for a layer without one. The error says why, in plain words.
///
/// A file is decoded if it is an audio file, and read as bytes if it is anything else.
pub fn load(source: &Source) -> Result<Option<Loaded>, String> {
    match source {
        Source::None => Ok(None),
        Source::Wave(wave) => Ok(Some(Loaded { data: wave.make(), raw: None })),
        Source::File { path, raw: Some(format) } => read_raw(path, *format).map(Some),
        Source::File { path, raw: None } => match loader::load(path) {
            Ok(data) if data.frames() > 0 => Ok(Some(Loaded { data, raw: None })),
            Ok(_) | Err(LoadError::Unsupported(_) | LoadError::Empty) => read_raw(path, RawFormat::default()).map(Some),
            Err(e @ (LoadError::Io(_) | LoadError::TooLong { .. })) => Err(e.to_string()),
        },
    }
}

fn read_raw(path: &Path, format: RawFormat) -> Result<Loaded, String> {
    let cannot = |e: std::io::Error| format!("cannot read file: {e}");
    let file = std::fs::File::open(path).map_err(cannot)?;
    let mut bytes = Vec::new();
    // A device that never ends must not either fill the memory.
    file.take(u64::from(format.skip) + MAX_RAW_BYTES as u64).read_to_end(&mut bytes).map_err(cannot)?;
    let data = format.read(&bytes).ok_or("there is nothing in this file")?;
    Ok(Loaded { data, raw: Some(format) })
}

/// Loads every layer's sound, one after the other, for rendering without a plugin. Layers that cannot be
/// loaded are silent and named in the list.
pub fn build(instrument: Instrument) -> (Program, Vec<(usize, String)>) {
    let mut failed = Vec::new();
    let samples = (instrument.layers.iter().enumerate())
        .map(|(i, layer)| match load(&layer.source) {
            Ok(loaded) => loaded.map(|l| Arc::new(l.data)),
            Err(why) => {
                failed.push((i, why));
                None
            }
        })
        .collect();
    (Program::new(instrument, samples), failed)
}
