//! Which way of holding a sound suits a file.

use crate::pcm::{PcmFile, PcmLayout};
use crate::sound::{MemorySound, Sound};
use crate::stream::Streamer;
use sample_kit::loader::{self, LoadError};
use sample_kit::SampleData;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

/// Files of this length and more are read from disk while they play. In stereo at 48 kHz it is 12 MB in memory.
pub const STREAM_FROM_SECONDS: f64 = 30.0;

/// Whether a sound of this length is streamed rather than held in memory.
pub fn streams(seconds: f64) -> bool {
    seconds >= STREAM_FROM_SECONDS
}

/// Opens an audio file: a long WAV file through the streamer, all others into memory. Main thread; may take a while.
///
/// Long files of other kinds are decoded into memory too, up to the limit of `sample_kit::loader`.
pub fn open(path: &Path, streamer: &Streamer) -> Result<Arc<dyn Sound>, LoadError> {
    let wav = PcmFile::wav(path).map_err(LoadError::Io)?;
    match wav {
        Some(file) if streams(file.frames() as f64 / file.sample_rate()) => Ok(Arc::new(streamer.add(file))),
        _ => Ok(Arc::new(MemorySound::new(Arc::new(loader::load(path)?)))),
    }
}

/// The same for a file of plain numbers.
pub fn open_raw(path: &Path, layout: PcmLayout, streamer: &Streamer) -> Result<Arc<dyn Sound>, LoadError> {
    let file = File::open(path).and_then(|file| PcmFile::new(file, layout)).map_err(LoadError::Io)?;
    if streams(file.frames() as f64 / file.sample_rate()) {
        return Ok(Arc::new(streamer.add(file)));
    }
    let mut channels = vec![vec![0.0; file.frames() as usize]; file.channels()];
    let mut out: Vec<&mut [f32]> = channels.iter_mut().map(Vec::as_mut_slice).collect();
    if !file.read(0, &mut out) {
        return Err(LoadError::Io(std::io::ErrorKind::UnexpectedEof.into()));
    }
    Ok(Arc::new(MemorySound::new(Arc::new(SampleData::new(channels, file.sample_rate())))))
}
