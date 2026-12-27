//! Any file as sound: its bytes read as numbers.

use crate::instrument::fit;
use sample_kit::SampleData;
use serde::{Deserialize, Serialize};

/// Most bytes read of a file that is no audio file.
pub const MAX_RAW_BYTES: usize = 64 * 1024 * 1024;

/// How bytes are read as sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct RawFormat {
    /// Two bytes to a number instead of one.
    pub sixteen_bit: bool,
    /// Whether zero is in the middle of the range (unsigned) or a byte of 0 (signed).
    pub unsigned: bool,
    /// The numbers go left, right, left, right.
    pub stereo: bool,
    /// Of two bytes the high one comes first.
    pub big_endian: bool,
    /// Frames per second.
    pub rate: u32,
    /// Bytes left out at the start of the file, such as a header.
    pub skip: u32,
    /// Take out the constant part. Text, for one, lies all on one side, and gain into the clipper
    /// would flatten it to silence.
    pub center: bool,
}

impl Default for RawFormat {
    /// 8-bit signed mono, at the rate at which the old machines played C-5 of such a sample.
    fn default() -> Self {
        Self { sixteen_bit: false, unsigned: false, stereo: false, big_endian: false, rate: 8363, skip: 0, center: true }
    }
}

impl RawFormat {
    pub const MIN_RATE: u32 = 1000;
    pub const MAX_RATE: u32 = 192_000;

    pub fn sanitize(&mut self) {
        let mut rate = self.rate as f32;
        fit(&mut rate, Self::MIN_RATE as f32, Self::MAX_RATE as f32, 8363.0);
        self.rate = rate as u32;
    }

    /// The bytes as sound. None if there is not one frame in them. Bytes left over at the end are
    /// dropped, and so is everything after [`MAX_RAW_BYTES`].
    pub fn read(&self, bytes: &[u8]) -> Option<SampleData> {
        let bytes = bytes.get(self.skip as usize..)?;
        let bytes = &bytes[..bytes.len().min(MAX_RAW_BYTES)];
        let numbers: Vec<f32> = if self.sixteen_bit {
            bytes.chunks_exact(2).map(|b| self.wide([b[0], b[1]])).collect()
        } else {
            bytes.iter().map(|b| self.narrow(*b)).collect()
        };
        let mut channels = if self.stereo {
            let side = |k: usize| numbers.chunks_exact(2).map(|f| f[k]).collect::<Vec<f32>>();
            vec![side(0), side(1)]
        } else {
            vec![numbers]
        };
        if channels[0].is_empty() {
            return None;
        }
        if self.center {
            for channel in &mut channels {
                let mean = (channel.iter().map(|v| f64::from(*v)).sum::<f64>() / channel.len() as f64) as f32;
                channel.iter_mut().for_each(|v| *v -= mean);
            }
        }
        Some(SampleData::new(channels, f64::from(self.rate)))
    }

    fn narrow(&self, b: u8) -> f32 {
        let v = if self.unsigned { i16::from(b) - 128 } else { i16::from(b as i8) };
        f32::from(v) / 128.0
    }

    fn wide(&self, b: [u8; 2]) -> f32 {
        let word = if self.big_endian { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) };
        let v = if self.unsigned { i32::from(word) - 32_768 } else { i32::from(word as i16) };
        v as f32 / 32_768.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: RawFormat =
        RawFormat { sixteen_bit: false, unsigned: false, stereo: false, big_endian: false, rate: 8363, skip: 0, center: false };

    fn read(format: RawFormat, bytes: &[u8]) -> Vec<Vec<f32>> {
        format.read(bytes).unwrap().channels().to_vec()
    }

    #[test]
    fn bytes_become_signed_or_unsigned_numbers() {
        assert_eq!(read(PLAIN, &[0, 64, 127, 128, 255]), [[0.0, 0.5, 127.0 / 128.0, -1.0, -1.0 / 128.0]]);
        assert_eq!(read(RawFormat { unsigned: true, ..PLAIN }, &[0, 64, 128, 255]), [[-1.0, -0.5, 0.0, 127.0 / 128.0]]);
    }

    #[test]
    fn two_bytes_make_a_number_in_either_order() {
        let wide = RawFormat { sixteen_bit: true, ..PLAIN };
        assert_eq!(read(wide, &[0x00, 0x40, 0x00, 0x80, 0xff]), [[0.5, -1.0]], "the odd byte is dropped");
        assert_eq!(read(RawFormat { big_endian: true, ..wide }, &[0x40, 0x00]), [[0.5]]);
        assert_eq!(read(RawFormat { unsigned: true, ..wide }, &[0x00, 0xc0]), [[0.5]]);
    }

    #[test]
    fn stereo_alternates_and_a_header_can_be_skipped() {
        let stereo = RawFormat { stereo: true, skip: 1, ..PLAIN };
        assert_eq!(read(stereo, &[99, 64, 192, 32, 224, 7]), [[0.5, 0.25], [-0.5, -0.25]]);
        assert!(stereo.read(&[1, 2]).is_none() && stereo.read(&[]).is_none(), "not one frame");
    }

    #[test]
    fn text_is_centred_so_that_gain_does_not_flatten_it() {
        let text = b"any file is a sound if one asks it nicely";
        let as_is = PLAIN.read(text).unwrap();
        assert!(as_is.channels()[0].iter().all(|v| *v > 0.0));
        let centred = RawFormat::default().read(text).unwrap();
        let mean = centred.channels()[0].iter().sum::<f32>() / text.len() as f32;
        assert!(mean.abs() < 1e-5 && centred.sample_rate() == 8363.0, "{mean}");
    }
}
