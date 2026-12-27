//! Files that hold plain numbers, which can be read from anywhere in the middle.

use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::path::Path;

/// How one sample is written. All little endian.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    U8,
    S8,
    S16,
    S24,
    S32,
    F32,
}

impl Encoding {
    pub fn bytes(self) -> usize {
        match self {
            Self::U8 | Self::S8 => 1,
            Self::S16 => 2,
            Self::S24 => 3,
            Self::S32 | Self::F32 => 4,
        }
    }

    /// Full scale is 1, as in what `sample_kit::loader` makes of the same file.
    fn decode(self, bytes: &[u8]) -> f32 {
        match (self, bytes) {
            (Self::U8, &[a]) => (f32::from(a) - 128.0) / 128.0,
            (Self::S8, &[a]) => f32::from(a as i8) / 128.0,
            (Self::S16, &[a, b]) => f32::from(i16::from_le_bytes([a, b])) / 32_768.0,
            (Self::S24, &[a, b, c]) => (i32::from_le_bytes([0, a, b, c]) >> 8) as f32 / 8_388_608.0,
            (Self::S32, &[a, b, c, d]) => (f64::from(i32::from_le_bytes([a, b, c, d])) / 2_147_483_648.0) as f32,
            (Self::F32, &[a, b, c, d]) => f32::from_le_bytes([a, b, c, d]),
            _ => 0.0,
        }
    }
}

/// What the numbers in a file mean, and where they are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PcmLayout {
    pub encoding: Encoding,
    /// In the file. The first two are played.
    pub channels: usize,
    pub sample_rate: f64,
    /// Bytes before the first frame.
    pub start: u64,
    /// `u64::MAX` for as many as the file has.
    pub frames: u64,
}

impl PcmLayout {
    fn frame_bytes(&self) -> usize {
        self.channels * self.encoding.bytes()
    }
}

/// An open file and its layout.
pub(crate) struct PcmFile {
    file: File,
    layout: PcmLayout,
}

impl PcmFile {
    /// Trusts the length of the file more than the layout.
    pub fn new(file: File, mut layout: PcmLayout) -> io::Result<Self> {
        let usable = (1..=256).contains(&layout.channels) && layout.sample_rate.is_finite() && layout.sample_rate > 0.0;
        if !usable {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "no channels, or no sample rate"));
        }
        let there = file.metadata()?.len().saturating_sub(layout.start) / layout.frame_bytes() as u64;
        layout.frames = layout.frames.min(there);
        Ok(Self { file, layout })
    }

    /// None if the file is no WAV file, or one of a kind that cannot be read from the middle.
    pub fn wav(path: &Path) -> io::Result<Option<Self>> {
        let file = File::open(path)?;
        match wav_layout(&file) {
            Some(layout) => Self::new(file, layout).map(Some),
            None => Ok(None),
        }
    }

    pub fn frames(&self) -> i64 {
        self.layout.frames as i64
    }

    pub fn sample_rate(&self) -> f64 {
        self.layout.sample_rate
    }

    pub fn channels(&self) -> usize {
        self.layout.channels.min(2)
    }

    /// Fills `out`, one slice for each channel, from the frame `from` on; all of it has to lie within the file.
    /// Waits for the disk. False if it could not be read; then `out` is silent from there on.
    pub fn read(&self, from: i64, out: &mut [&mut [f32]]) -> bool {
        // On the stack, so that a reader needs nothing but this. Larger than a frame of 256 channels.
        let mut bytes = [0u8; 16_384];
        let frame = self.layout.frame_bytes();
        let sample = self.layout.encoding.bytes();
        let len = out.first().map_or(0, |channel| channel.len());
        let mut done = 0;
        while done < len {
            let count = (bytes.len() / frame).min(len - done);
            let at = self.layout.start + (from as u64 + done as u64) * frame as u64;
            let read = self.file.read_exact_at(&mut bytes[..count * frame], at).is_ok();
            for (i, channel) in out.iter_mut().enumerate() {
                if !read || i >= self.channels() {
                    channel[done..].fill(0.0);
                    continue;
                }
                for (out, frame) in channel[done..done + count].iter_mut().zip(bytes.chunks_exact(frame)) {
                    *out = self.layout.encoding.decode(&frame[i * sample..(i + 1) * sample]);
                }
            }
            if !read {
                return false;
            }
            done += count;
        }
        true
    }
}

/// Finds the format and the data among the chunks of a RIFF or RF64 file.
fn wav_layout(file: &File) -> Option<PcmLayout> {
    let bytes = |at: u64, count: usize| {
        let mut bytes = [0u8; 40];
        file.read_exact_at(&mut bytes[..count], at).ok().map(|()| bytes)
    };
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);

    let head = bytes(0, 12)?;
    if !matches!(&head[..4], b"RIFF" | b"RF64") || &head[8..12] != b"WAVE" {
        return None;
    }
    let mut at = 12;
    let mut format = None;
    // In an RF64 file the length of the data stands in a chunk of its own.
    let mut long = None;
    loop {
        let chunk = bytes(at, 8)?;
        let size = u32_at(&chunk, 4);
        let body = at + 8;
        match &chunk[..4] {
            b"ds64" => {
                let sizes = bytes(body, 16)?;
                long = Some(u64::from(u32_at(&sizes, 8)) | u64::from(u32_at(&sizes, 12)) << 32);
            }
            b"fmt " => {
                let extensible = size >= 40;
                let fmt = bytes(body, if extensible { 40 } else { 16 })?;
                let tag = match u16_at(&fmt, 0) {
                    0xfffe if extensible => u16_at(&fmt, 24),
                    tag => tag,
                };
                let encoding = match (tag, u16_at(&fmt, 14)) {
                    (1, 8) => Encoding::U8,
                    (1, 16) => Encoding::S16,
                    (1, 24) => Encoding::S24,
                    (1, 32) => Encoding::S32,
                    (3, 32) => Encoding::F32,
                    _ => return None,
                };
                let channels = usize::from(u16_at(&fmt, 2));
                if channels == 0 || usize::from(u16_at(&fmt, 12)) != channels * encoding.bytes() {
                    return None;
                }
                format = Some((encoding, channels, f64::from(u32_at(&fmt, 4))));
            }
            b"data" => {
                let (encoding, channels, sample_rate) = format?;
                let size = match (size, long) {
                    (u32::MAX, Some(long)) => long,
                    // Left like this by a recorder that did not get to its end: what is there counts.
                    (0 | u32::MAX, None) => u64::MAX,
                    _ => u64::from(size),
                };
                let frames = size / (channels * encoding.bytes()) as u64;
                return Some(PcmLayout { encoding, channels, sample_rate, start: body, frames });
            }
            _ => {}
        }
        at = body + u64::from(size) + u64::from(size % 2);
    }
}
