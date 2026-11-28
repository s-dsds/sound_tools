//! Audio file decoding. Blocking and allocating: never call from the audio thread.

use crate::sample::SampleData;
use std::fmt;
use std::fs::File;
use std::path::Path;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Longest file accepted, to keep a mis-click from eating all the memory.
pub const MAX_SECONDS: f64 = 30.0 * 60.0;

#[derive(Debug)]
pub enum LoadError {
    Io(std::io::Error),
    /// Not an audio file this build can read.
    Unsupported(String),
    Empty,
    TooLong { seconds: f64 },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "cannot read file: {e}"),
            Self::Unsupported(e) => write!(f, "unsupported audio file: {e}"),
            Self::Empty => write!(f, "the file contains no audio"),
            Self::TooLong { seconds } => {
                write!(f, "file is {:.0} min long; the limit is {:.0} min", seconds / 60.0, MAX_SECONDS / 60.0)
            }
        }
    }
}

impl std::error::Error for LoadError {}

/// Decodes a whole file (WAV, AIFF, FLAC, MP3, Ogg Vorbis) into memory.
pub fn load(path: &Path) -> Result<SampleData, LoadError> {
    let file = File::open(path).map_err(LoadError::Io)?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let unsupported = |e: SymphoniaError| LoadError::Unsupported(e.to_string());
    let mut format = symphonia::default::get_probe()
        .probe(&hint, stream, FormatOptions::default(), MetadataOptions::default())
        .map_err(unsupported)?;
    let track = format.default_track(TrackType::Audio).ok_or(LoadError::Empty)?;
    let track_id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or(LoadError::Empty)?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(unsupported)?;

    let mut channels: Vec<Vec<f32>> = Vec::new();
    let mut rate = 0.0f64;
    let mut interleaved: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            // A truncated file still yields everything decoded so far.
            Err(SymphoniaError::IoError(_)) | Err(SymphoniaError::DecodeError(_)) => break,
            Err(e) => return Err(unsupported(e)),
        };
        if packet.track_id != track_id {
            continue;
        }
        let buf = match decoder.decode(&packet) {
            Ok(buf) => buf,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(SymphoniaError::IoError(_)) => break,
            Err(e) => return Err(unsupported(e)),
        };
        let count = buf.spec().channels().count();
        if count == 0 {
            continue;
        }
        if channels.is_empty() {
            rate = f64::from(buf.spec().rate());
            channels = vec![Vec::new(); count.min(2)];
        }
        interleaved.resize(buf.samples_interleaved(), 0.0);
        buf.copy_to_slice_interleaved(&mut interleaved);
        for frame in interleaved.chunks_exact(count) {
            for (channel, value) in channels.iter_mut().zip(frame) {
                channel.push(*value);
            }
        }
        let seconds = channels[0].len() as f64 / rate.max(1.0);
        if seconds > MAX_SECONDS {
            return Err(LoadError::TooLong { seconds });
        }
    }
    if channels.first().map_or(true, Vec::is_empty) {
        return Err(LoadError::Empty);
    }
    Ok(SampleData::new(channels, rate))
}
