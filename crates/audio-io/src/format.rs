//! From one slice per channel to the interleaved samples a device takes.

/// How the device wants its samples, in the byte order of this machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleFormat {
    F32,
    I32,
    I16,
}

impl SampleFormat {
    /// In the order they are asked for: the first one needs no conversion.
    pub const ALL: [SampleFormat; 3] = [SampleFormat::F32, SampleFormat::I32, SampleFormat::I16];

    pub const fn bytes(self) -> usize {
        match self {
            SampleFormat::F32 | SampleFormat::I32 => 4,
            SampleFormat::I16 => 2,
        }
    }
}

/// Writes `planar` (the channels one after the other) to `out` frame by frame. Beyond full scale is
/// cut off, and what is not a finite number becomes silence, whatever the format.
pub fn interleave(format: SampleFormat, planar: &[f32], channels: usize, out: &mut [u8]) {
    match format {
        SampleFormat::F32 => weave(planar, channels, out, |v| v.to_ne_bytes()),
        // Casting to an integer stops at its ends, so +1.0 becomes the highest value there is.
        SampleFormat::I32 => weave(planar, channels, out, |v| ((f64::from(v) * 2_147_483_648.0).round() as i32).to_ne_bytes()),
        SampleFormat::I16 => weave(planar, channels, out, |v| ((v * 32_768.0).round() as i16).to_ne_bytes()),
    }
}

#[inline]
fn weave<const N: usize>(planar: &[f32], channels: usize, out: &mut [u8], convert: impl Fn(f32) -> [u8; N]) {
    let frames = planar.len().checked_div(channels).unwrap_or(0);
    if frames == 0 {
        return;
    }
    for (index, channel) in planar.chunks_exact(frames).enumerate() {
        let places = out.chunks_exact_mut(N).skip(index).step_by(channels);
        for (place, &value) in places.zip(channel) {
            let value = if value.is_finite() { value.clamp(-1.0, 1.0) } else { 0.0 };
            place.copy_from_slice(&convert(value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converted<const N: usize>(format: SampleFormat, planar: &[f32], channels: usize) -> Vec<[u8; N]> {
        let mut out = vec![0xaa; planar.len() * N];
        interleave(format, planar, channels, &mut out);
        out.chunks_exact(N).map(|c| c.try_into().unwrap()).collect()
    }

    #[test]
    fn channels_are_woven_together_frame_by_frame() {
        let floats = converted::<4>(SampleFormat::F32, &[0.1, 0.2, 0.3, -0.1, -0.2, -0.3], 2);
        let floats: Vec<f32> = floats.into_iter().map(f32::from_ne_bytes).collect();
        assert_eq!(floats, [0.1, -0.1, 0.2, -0.2, 0.3, -0.3]);
    }

    #[test]
    fn full_scale_reaches_the_ends_of_the_integers_and_goes_no_further() {
        let input = [0.0, 1.0, -1.0, 0.5, 7.0, -7.0];
        let short: Vec<i16> = converted::<2>(SampleFormat::I16, &input, 1).into_iter().map(i16::from_ne_bytes).collect();
        assert_eq!(short, [0, i16::MAX, i16::MIN, 16_384, i16::MAX, i16::MIN]);
        let long: Vec<i32> = converted::<4>(SampleFormat::I32, &input, 1).into_iter().map(i32::from_ne_bytes).collect();
        assert_eq!(long, [0, i32::MAX, i32::MIN, 1 << 30, i32::MAX, i32::MIN]);
        let float: Vec<f32> = converted::<4>(SampleFormat::F32, &input, 1).into_iter().map(f32::from_ne_bytes).collect();
        assert_eq!(float, [0.0, 1.0, -1.0, 0.5, 1.0, -1.0]);
    }

    #[test]
    fn small_values_are_rounded_to_the_nearest_step() {
        let step = 1.0 / 32_768.0;
        let input = [0.4 * step, 0.6 * step, -0.4 * step, -0.6 * step];
        let short: Vec<i16> = converted::<2>(SampleFormat::I16, &input, 1).into_iter().map(i16::from_ne_bytes).collect();
        assert_eq!(short, [0, 1, 0, -1]);
    }

    #[test]
    fn what_is_not_a_number_becomes_silence() {
        let input = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        let float: Vec<f32> = converted::<4>(SampleFormat::F32, &input, 1).into_iter().map(f32::from_ne_bytes).collect();
        assert_eq!(float, [0.0; 3]);
        assert_eq!(converted::<2>(SampleFormat::I16, &input, 1), [[0; 2]; 3]);
        assert_eq!(converted::<4>(SampleFormat::I32, &input, 1), [[0; 4]; 3]);
    }

    #[test]
    fn nothing_to_convert_is_not_an_accident() {
        interleave(SampleFormat::F32, &[], 0, &mut []);
        interleave(SampleFormat::I16, &[], 2, &mut []);
    }
}
