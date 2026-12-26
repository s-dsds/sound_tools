//! Any bytes as sound: a program, a text, a picture, or audio without a header.

use crate::sample::SampleData;
use std::path::Path;

/// How a number is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawEncoding {
    Int8,
    Int16,
    Int24,
    Int32,
    Float32,
}

impl RawEncoding {
    pub fn bytes(self) -> usize {
        match self {
            Self::Int8 => 1,
            Self::Int16 => 2,
            Self::Int24 => 3,
            Self::Int32 | Self::Float32 => 4,
        }
    }
}

/// How to read bytes as sound. The default is the old trackers': 8 bit signed mono, at the speed
/// their middle C had.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawFormat {
    pub encoding: RawEncoding,
    /// Signed or unsigned; of no matter for floats.
    pub signed: bool,
    pub big_endian: bool,
    /// Channels stored frame by frame (only the first two are kept).
    pub channels: usize,
    pub sample_rate: f64,
    /// Bytes left out at the start.
    pub skip: usize,
}

impl Default for RawFormat {
    fn default() -> Self {
        Self { encoding: RawEncoding::Int8, signed: true, big_endian: false, channels: 1, sample_rate: 8363.0, skip: 0 }
    }
}

/// Reads bytes as sound; a last frame that is not complete is left out. Floats that are no numbers
/// are silent and the others are held to full scale, since random bytes make numbers of any size.
pub fn from_bytes(bytes: &[u8], format: &RawFormat) -> SampleData {
    let count = format.channels.max(1);
    let width = format.encoding.bytes();
    let bytes = bytes.get(format.skip..).unwrap_or_default();
    let frame = width.saturating_mul(count);
    let frames = bytes.len() / frame;
    let channels = (0..count.min(2))
        .map(|channel| {
            let mut out = Vec::with_capacity(frames);
            out.extend(bytes.chunks_exact(frame).map(|f| value(&f[channel * width..][..width], format)));
            out
        })
        .collect();
    SampleData::new(channels, format.sample_rate)
}

/// Reads a file as raw sound, whatever is in it.
pub fn load(path: &Path, format: &RawFormat) -> std::io::Result<SampleData> {
    Ok(from_bytes(&std::fs::read(path)?, format))
}

#[inline]
fn value(bytes: &[u8], format: &RawFormat) -> f32 {
    // The bytes as the top ones of a 32 bit number: every width has the same full scale.
    let mut top = [0u8; 4];
    let width = bytes.len();
    for (i, &b) in bytes.iter().enumerate() {
        top[if format.big_endian { i } else { width - 1 - i }] = b;
    }
    let bits = u32::from_be_bytes(top);
    if format.encoding == RawEncoding::Float32 {
        let v = f32::from_bits(bits);
        return if v.is_nan() { 0.0 } else { v.clamp(-1.0, 1.0) };
    }
    let signed = if format.signed { bits } else { bits ^ 0x8000_0000 };
    (f64::from(signed as i32) / 2_147_483_648.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8], encoding: RawEncoding, signed: bool, big_endian: bool) -> Vec<f32> {
        from_bytes(bytes, &RawFormat { encoding, signed, big_endian, ..RawFormat::default() }).channels()[0].clone()
    }

    #[test]
    fn known_bytes_give_known_samples_in_every_width_and_order() {
        use RawEncoding::*;
        assert_eq!(read(&[0, 0x40, 0x80, 0xc0, 0x7f], Int8, true, false), [0.0, 0.5, -1.0, -0.5, 127.0 / 128.0]);
        assert_eq!(read(&[0, 0x40, 0x80, 0xc0], Int8, false, false), [-1.0, -0.5, 0.0, 0.5]);
        assert_eq!(read(&[0x00, 0x40, 0x01, 0x80], Int16, true, false), [0.5, -32_767.0 / 32_768.0]);
        assert_eq!(read(&[0x40, 0x00, 0x80, 0x01], Int16, true, true), [0.5, -32_767.0 / 32_768.0]);
        assert_eq!(read(&[0x40, 0x00], Int16, false, true), [-0.5]);
        assert_eq!(read(&[0x01, 0x00, 0x40], Int24, true, false), [0.5 + 1.0 / 8_388_608.0]);
        assert_eq!(read(&[0xc0, 0x00, 0x00], Int24, true, true), [-0.5]);
        assert_eq!(read(&[0, 0, 0, 0x40], Int32, true, false), [0.5]);
        assert_eq!(read(&[0xc0, 0, 0, 0], Int32, false, true), [0.5]);
        assert_eq!(read(&(-0.3f32).to_le_bytes(), Float32, true, false), [-0.3]);
        assert_eq!(read(&(-0.3f32).to_be_bytes(), Float32, false, true), [-0.3]);
    }

    #[test]
    fn floats_out_of_random_bytes_stay_within_full_scale() {
        let mut bytes = Vec::new();
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30] {
            bytes.extend(v.to_le_bytes());
        }
        assert_eq!(read(&bytes, RawEncoding::Float32, true, false), [0.0, 1.0, -1.0, 1.0, -1.0]);
    }

    #[test]
    fn channels_are_taken_apart_after_the_bytes_to_skip() {
        let format = RawFormat { channels: 2, skip: 1, sample_rate: 22_050.0, ..RawFormat::default() };
        let s = from_bytes(&[9, 0x10, 0x20, 0x30, 0x40, 0x50], &format);
        assert_eq!(s.sample_rate(), 22_050.0);
        assert_eq!(s.channels(), [vec![0.125, 0.375], vec![0.25, 0.5]]);
        // Of more channels the first two are kept, in step.
        let s = from_bytes(&[0x10, 0x20, 0x30, 0x40, 0x50, 0x60], &RawFormat { channels: 3, ..RawFormat::default() });
        assert_eq!(s.channels(), [vec![0.125, 0.5], vec![0.25, 0.625]]);
        for (bytes, skip) in [(&[][..], 0), (&[1, 2][..], 2), (&[1, 2][..], 100)] {
            assert_eq!(from_bytes(bytes, &RawFormat { skip, ..RawFormat::default() }).frames(), 0);
        }
    }
}
