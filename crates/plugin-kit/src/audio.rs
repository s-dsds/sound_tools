//! Audio buffers for effects: the main stereo pair, ready to be processed in place.

use clack_plugin::prelude::{Audio, PluginError};
use clack_plugin::process::audio::ChannelPair;

/// The most frames a spare channel is allocated for. A host may report an absurd maximum block
/// size to mean "unbounded"; a later block past this fails with an error instead.
const MAX_SPARE_FRAMES: usize = 1 << 16;

/// A silent spare channel for [`stereo_in_place`], for blocks of up to `max_frames` frames (and
/// never more than 65536).
pub fn spare_channel(max_frames: u32) -> Vec<f32> {
    vec![0.0; (max_frames as usize).min(MAX_SPARE_FRAMES)]
}

/// The main port pair of an effect as two output channels that hold the input, so the effect can
/// process them in place.
///
/// Whatever the host passes is brought to that form:
///
/// * separate input and output buffers: the input is copied to the output first;
/// * in-place buffers: nothing to copy;
/// * a mono input feeds both channels; a missing input (no port, or no channels) is silence;
/// * a mono output: the right channel is `spare` (at least a block long), filled like the output
///   would have been, and simply not heard;
/// * output channels past the second are zeroed.
///
/// Only 32-bit buffers are supported. Never allocates.
pub fn stereo_in_place<'a>(audio: &'a mut Audio<'_>, spare: &'a mut [f32]) -> Result<[&'a mut [f32]; 2], PluginError> {
    let frames = audio.frames_count() as usize;
    let mut pair = audio.port_pair(0).ok_or(PluginError::Message("no audio ports"))?;
    let channels = pair.channels()?.into_f32().ok_or(PluginError::Message("expected 32-bit audio"))?;
    let mut outputs: [Option<&'a mut [f32]>; 2] = [None, None];
    // Output channels that had no input of their own.
    let mut unfed = [false; 2];
    let mut right_input: Option<&'a [f32]> = None;
    for (i, channel) in channels.into_iter().enumerate() {
        match (i, channel) {
            (_, ChannelPair::InputOnly(input)) => {
                if i == 1 {
                    right_input = Some(input);
                }
            }
            (0 | 1, ChannelPair::InPlace(io)) => outputs[i] = Some(io),
            (0 | 1, ChannelPair::InputOutput(input, output)) => {
                output.copy_from_slice(input);
                outputs[i] = Some(output);
            }
            (0 | 1, ChannelPair::OutputOnly(output)) => {
                unfed[i] = true;
                outputs[i] = Some(output);
            }
            (_, ChannelPair::InPlace(output) | ChannelPair::OutputOnly(output) | ChannelPair::InputOutput(_, output)) => {
                output.fill(0.0);
            }
        }
    }
    let [left, right] = outputs;
    let left = left.ok_or(PluginError::Message("output port has no channels"))?;
    if unfed[0] {
        left.fill(0.0);
    }
    let right = match right {
        Some(right) if !unfed[1] => right,
        Some(right) => {
            right.copy_from_slice(left);
            right
        }
        None => {
            let right = spare.get_mut(..frames).ok_or(PluginError::Message("block larger than announced"))?;
            match right_input {
                Some(input) => right.copy_from_slice(input),
                None => right.copy_from_slice(left),
            }
            right
        }
    };
    Ok([left, right])
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap_sys::audio_buffer::clap_audio_buffer;

    const FRAMES: usize = 4;

    fn buffer(channels: &mut [*mut f32]) -> clap_audio_buffer {
        clap_audio_buffer {
            data32: channels.as_mut_ptr(),
            data64: std::ptr::null_mut(),
            channel_count: channels.len() as u32,
            latency: 0,
            constant_mask: 0,
        }
    }

    /// Runs [`stereo_in_place`] over the given channels (input and output may alias) and
    /// returns what it handed back.
    fn run(inputs: &mut [*mut f32], outputs: &mut [*mut f32], spare: &mut [f32]) -> Result<[Vec<f32>; 2], PluginError> {
        let ins = if inputs.is_empty() { vec![] } else { vec![buffer(inputs)] };
        let mut outs = [buffer(outputs)];
        // SAFETY: every channel pointer points at a live array of FRAMES samples.
        let mut audio = unsafe { Audio::from_raw_buffers(&ins, &mut outs, FRAMES as u32) };
        let [l, r] = stereo_in_place(&mut audio, spare)?;
        Ok([l.to_vec(), r.to_vec()])
    }

    #[test]
    fn separate_buffers_are_copied_and_in_place_ones_used_as_they_are() {
        let (mut l, mut r) = ([1.0f32, 2.0, 3.0, 4.0], [5.0f32, 6.0, 7.0, 8.0]);
        let (mut ol, mut or) = ([9.0f32; FRAMES], [9.0f32; FRAMES]);
        let got = run(&mut [l.as_mut_ptr(), r.as_mut_ptr()], &mut [ol.as_mut_ptr(), or.as_mut_ptr()], &mut []).unwrap();
        assert_eq!(got, [l.to_vec(), r.to_vec()]);
        assert_eq!((ol, or), (l, r), "the output holds the input");

        let got = run(&mut [l.as_mut_ptr(), r.as_mut_ptr()], &mut [l.as_mut_ptr(), r.as_mut_ptr()], &mut []).unwrap();
        assert_eq!(got, [vec![1.0, 2.0, 3.0, 4.0], vec![5.0, 6.0, 7.0, 8.0]]);
    }

    #[test]
    fn mono_and_missing_inputs_fill_both_channels() {
        let mut m = [1.0f32, 2.0, 3.0, 4.0];
        let (mut ol, mut or) = ([9.0f32; FRAMES], [9.0f32; FRAMES]);
        let got = run(&mut [m.as_mut_ptr()], &mut [ol.as_mut_ptr(), or.as_mut_ptr()], &mut []).unwrap();
        assert_eq!(got, [m.to_vec(), m.to_vec()]);
        let got = run(&mut [], &mut [ol.as_mut_ptr(), or.as_mut_ptr()], &mut []).unwrap();
        assert_eq!(got, [vec![0.0; FRAMES], vec![0.0; FRAMES]], "no input is silence");
        // In place, mono: the right channel is the spare, holding the same input.
        let mut spare = [9.0f32; 8];
        let got = run(&mut [m.as_mut_ptr()], &mut [m.as_mut_ptr()], &mut spare).unwrap();
        assert_eq!(got, [m.to_vec(), m.to_vec()]);
    }

    #[test]
    fn a_mono_output_keeps_the_right_input_in_the_spare_and_extra_outputs_are_zeroed() {
        let (mut l, mut r) = ([1.0f32; FRAMES], [2.0f32; FRAMES]);
        let mut o = [9.0f32; FRAMES];
        let mut spare = [9.0f32; FRAMES];
        let got = run(&mut [l.as_mut_ptr(), r.as_mut_ptr()], &mut [o.as_mut_ptr()], &mut spare).unwrap();
        assert_eq!(got, [vec![1.0; FRAMES], vec![2.0; FRAMES]]);
        assert!(run(&mut [l.as_mut_ptr(), r.as_mut_ptr()], &mut [o.as_mut_ptr()], &mut [0.0; 2]).is_err(), "spare too short");

        let mut extra = [9.0f32; FRAMES];
        let (mut ol, mut or) = ([9.0f32; FRAMES], [9.0f32; FRAMES]);
        run(&mut [l.as_mut_ptr(), r.as_mut_ptr()], &mut [ol.as_mut_ptr(), or.as_mut_ptr(), extra.as_mut_ptr()], &mut []).unwrap();
        assert_eq!(extra, [0.0; FRAMES]);
    }

    #[test]
    fn the_spare_channel_is_capped_when_the_host_reports_a_huge_block_size() {
        assert_eq!(spare_channel(512).len(), 512);
        assert_eq!(spare_channel(u32::MAX).len(), MAX_SPARE_FRAMES);
    }

    #[test]
    fn only_32_bit_audio_is_accepted() {
        let mut o = [0.0f64; FRAMES];
        let mut channels = [o.as_mut_ptr()];
        let mut outs = [clap_audio_buffer {
            data32: std::ptr::null_mut(),
            data64: channels.as_mut_ptr(),
            channel_count: 1,
            latency: 0,
            constant_mask: 0,
        }];
        // SAFETY: as in `run`.
        let mut audio = unsafe { Audio::from_raw_buffers(&[], &mut outs, FRAMES as u32) };
        assert!(stereo_in_place(&mut audio, &mut [0.0; FRAMES]).is_err());
        let mut audio = unsafe { Audio::from_raw_buffers(&[], &mut [], FRAMES as u32) };
        assert!(stereo_in_place(&mut audio, &mut [0.0; FRAMES]).is_err(), "no ports at all");
    }
}
