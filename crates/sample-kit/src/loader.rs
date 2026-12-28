//! Audio file decoding. Blocking and allocating: never call from the audio thread.

use crate::sample::SampleData;
use std::fmt;
use std::io::Cursor;
use std::path::Path;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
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

/// An error unless there is an ordinary file, or a link to one: a device has no end, and a pipe lets one wait for ever.
/// To be asked before a file is opened whose name comes from somewhere else.
pub fn check_ordinary(path: &Path) -> Result<(), LoadError> {
    let about = std::fs::metadata(path).map_err(LoadError::Io)?;
    if about.is_file() {
        return Ok(());
    }
    Err(LoadError::Io(std::io::Error::new(std::io::ErrorKind::InvalidInput, "this is no ordinary file")))
}

/// Decodes a whole file (WAV, AIFF, FLAC, MP3, Ogg Vorbis) into memory.
pub fn load(path: &Path) -> Result<SampleData, LoadError> {
    check_ordinary(path)?;
    let bytes = std::fs::read(path).map_err(LoadError::Io)?;
    decode(bytes, path.extension().and_then(|e| e.to_str()))
}

/// Decodes an audio file held in memory. `extension` is a hint for telling formats apart.
pub fn decode(bytes: Vec<u8>, extension: Option<&str>) -> Result<SampleData, LoadError> {
    decode_while(bytes, extension, &|_, _| true)
}

/// The same, but only as long as `go_on` agrees. It is asked every few thousand frames, with the
/// frames so far and the sample rate; once it refuses, what has been decoded is the result.
pub fn decode_while(mut bytes: Vec<u8>, extension: Option<&str>, go_on: &dyn Fn(usize, f64) -> bool) -> Result<SampleData, LoadError> {
    repair_flac_stream_info(&mut bytes);
    decode_source(Box::new(Cursor::new(bytes)), extension, MAX_SECONDS, go_on)
}

/// Decodes `source` as long as `go_on` agrees; an error if it is longer than `limit` seconds.
pub(crate) fn decode_source(
    source: Box<dyn MediaSource>,
    extension: Option<&str>,
    limit: f64,
    go_on: &dyn Fn(usize, f64) -> bool,
) -> Result<SampleData, LoadError> {
    let stream = MediaSourceStream::new(source, Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = extension {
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
        if seconds > limit {
            return Err(LoadError::TooLong { seconds });
        }
        if !go_on(channels[0].len(), rate) {
            break;
        }
    }
    if channels.first().map_or(true, Vec::is_empty) {
        return Err(LoadError::Empty);
    }
    Ok(SampleData::new(channels, rate))
}

/// Makes FLAC files from encoders that count the short last block in "minimum block size"
/// readable.
///
/// The FLAC header states the smallest and largest block size, and readers treat "equal" as
/// "fixed block size". The last block of a file is usually shorter and must not be counted, but
/// some encoders count it. The decoder used here then expects a variable-block-size stream,
/// rejects every (fixed-size) frame and reports an unexpected end of file. When the first frame
/// says the stream is fixed-size, the stated minimum is corrected to match the maximum.
pub(crate) fn repair_flac_stream_info(bytes: &mut [u8]) {
    const STREAM_INFO_LEN: usize = 34;
    // "fLaC", then a metadata block header (1 byte type, 3 bytes length), then STREAMINFO.
    if bytes.len() < 8 + STREAM_INFO_LEN || &bytes[..4] != b"fLaC" || bytes[4] & 0x7f != 0 {
        return;
    }
    if bytes[8..10] == bytes[10..12] {
        return;
    }
    // Skip the metadata blocks to reach the first audio frame.
    let mut pos = 4;
    loop {
        let Some(header) = bytes.get(pos..pos + 4) else { return };
        let last = header[0] & 0x80 != 0;
        let len = usize::from(header[1]) << 16 | usize::from(header[2]) << 8 | usize::from(header[3]);
        pos += 4 + len;
        if last {
            break;
        }
    }
    // Frame sync code with the "fixed block size" strategy bit.
    if bytes.get(pos..pos + 2) == Some(&[0xff, 0xf8]) {
        bytes.copy_within(10..12, 8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crc(data: &[u8], bits: u32, poly: u32) -> u32 {
        let top = 1u32 << (bits - 1);
        let mut crc = 0u32;
        for &byte in data {
            crc ^= u32::from(byte) << (bits - 8);
            for _ in 0..8 {
                crc = if crc & top != 0 { (crc << 1) ^ poly } else { crc << 1 };
            }
        }
        crc & ((1u64 << bits) - 1) as u32
    }

    /// A minimal mono 16-bit 44.1 kHz FLAC file: each block is one constant value.
    /// `stated_min` is what the header claims the minimum block size is.
    fn flac(blocks: &[(u16, i16)], stated_min: u16) -> Vec<u8> {
        let total: u64 = blocks.iter().map(|b| u64::from(b.0)).sum();
        let mut out = b"fLaC".to_vec();
        out.extend([0x80, 0, 0, 34]); // last metadata block, STREAMINFO, 34 bytes
        out.extend(stated_min.to_be_bytes());
        out.extend(4096u16.to_be_bytes());
        out.extend([0; 6]); // frame sizes unknown
        out.extend(((44_100u64 << 44) | (15 << 36) | total).to_be_bytes()); // rate, 1 ch, 16 bit, length
        out.extend([0; 16]); // no MD5
        for (number, &(len, value)) in blocks.iter().enumerate() {
            let mut frame = vec![0xff, 0xf8]; // sync, fixed block size
            let size_code = if len == 4096 { 0xc } else { 0x7 };
            frame.push(size_code << 4 | 0x9); // block size, 44.1 kHz
            frame.push(0x08); // mono, 16 bit
            frame.push(number as u8);
            if size_code == 0x7 {
                frame.extend((len - 1).to_be_bytes());
            }
            frame.push(crc(&frame, 8, 0x07) as u8);
            frame.push(0x00); // subframe: constant
            frame.extend(value.to_be_bytes());
            frame.extend((crc(&frame, 16, 0x8005) as u16).to_be_bytes());
            out.extend(frame);
        }
        out
    }

    const BLOCKS: [(u16, i16); 3] = [(4096, 1000), (4096, -2000), (1000, 3000)];

    fn check(sample: &SampleData) {
        assert_eq!(sample.frames(), 9192);
        assert_eq!(sample.sample_rate(), 44_100.0);
        let ch = &sample.channels()[0];
        for (at, value) in [(0, 1000.0), (4095, 1000.0), (4096, -2000.0), (8192, 3000.0), (9191, 3000.0)] {
            assert!((ch[at] * 32768.0 - value).abs() < 0.5, "sample {at} is {}", ch[at] * 32768.0);
        }
    }

    #[test]
    fn decodes_a_well_formed_flac() {
        check(&decode(flac(&BLOCKS, 4096), Some("flac")).unwrap());
    }

    #[test]
    fn decodes_a_flac_whose_minimum_block_size_counts_the_last_block() {
        // Written like this by some encoders; every other FLAC reader accepts it.
        check(&decode(flac(&BLOCKS, 1000), Some("flac")).unwrap());
    }

    #[test]
    fn decoding_ends_where_the_caller_has_enough() {
        let part = decode_while(flac(&BLOCKS, 4096), None, &|frames, rate| {
            assert_eq!(rate, 44_100.0);
            frames < 5000
        });
        assert_eq!(part.unwrap().frames(), 8192);
    }

    #[test]
    fn repair_leaves_other_data_alone() {
        let good = flac(&BLOCKS, 4096);
        let mut copy = good.clone();
        repair_flac_stream_info(&mut copy);
        assert_eq!(copy, good);

        for mut junk in [Vec::new(), b"fLaC".to_vec(), b"RIFF....WAVEfmt ".repeat(4), vec![0xff; 64]] {
            let before = junk.clone();
            repair_flac_stream_info(&mut junk);
            assert_eq!(junk, before);
        }
        // Truncated right after the header: nothing to inspect, nothing changed, no panic.
        let mut cut = flac(&BLOCKS, 1000)[..42].to_vec();
        let before = cut.clone();
        repair_flac_stream_info(&mut cut);
        assert_eq!(cut, before);
        assert!(decode(Vec::new(), None).is_err());
        assert!(decode(b"not audio at all".to_vec(), Some("wav")).is_err());
    }
}
