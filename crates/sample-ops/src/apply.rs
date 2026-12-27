//! Any effect on a sample: a plugin, or a chain of them.

use crate::{Cancelled, Progress, Sound};
use std::ops::Range;

/// How an effect wants to be run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// Most frames it gets at a time.
    pub block: usize,
    /// Frames its output comes late; made up for.
    pub latency: usize,
    /// Frames it goes on sounding after its input ends, such as an echo; mixed into what follows the
    /// range, and the sound grows if nothing does.
    pub tail: usize,
}

/// Runs `effect` over the range and puts its output in the place of the input. It is given one buffer per
/// channel, block after block, to change in place; after the input come `latency + tail` frames of silence.
/// Returns the frames that may have changed.
pub fn apply(
    sound: &mut Sound,
    range: Range<usize>,
    run: Run,
    effect: &mut dyn FnMut(&mut [Vec<f32>]),
    progress: Progress,
) -> Result<Range<usize>, Cancelled> {
    let range = sound.clamp(range);
    if range.is_empty() || sound.channels.is_empty() {
        return Ok(range);
    }
    let total = range.len() + run.latency + run.tail;
    let mut wet: Vec<Vec<f32>> = sound.channels.iter().map(|_| Vec::with_capacity(range.len() + run.tail)).collect();
    let mut buffers = vec![Vec::new(); sound.channels.len()];
    let mut at = 0;
    while at < total {
        let len = run.block.max(1).min(total - at);
        for (buffer, channel) in buffers.iter_mut().zip(&sound.channels) {
            let input = &channel[(range.start + at).min(range.end)..(range.start + at + len).min(range.end)];
            buffer.clear();
            buffer.extend_from_slice(input);
            buffer.resize(len, 0.0);
        }
        effect(&mut buffers);
        for (wet, buffer) in wet.iter_mut().zip(&buffers) {
            wet.extend(buffer.iter().skip(run.latency.saturating_sub(at)).take(len));
        }
        at += len;
        if !progress(at as f64 / total as f64) {
            return Err(Cancelled);
        }
    }
    let end = range.end + run.tail;
    for (channel, wet) in sound.channels.iter_mut().zip(wet) {
        let mut wet = wet;
        // An effect that shortened its buffers leaves silence, not sounds of different lengths.
        wet.resize(range.len() + run.tail, 0.0);
        channel[range.clone()].copy_from_slice(&wet[..range.len()]);
        if channel.len() < end {
            channel.resize(end, 0.0);
        }
        channel[range.end..end].iter_mut().zip(&wet[range.len()..]).for_each(|(v, w)| *v += w);
    }
    Ok(range.start..end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals::*;

    /// Half the level, `late` frames late, with an echo `echo` frames after that.
    fn effect(late: usize, echo: usize) -> impl FnMut(&mut [Vec<f32>]) {
        let mut lines = vec![vec![0.0f32; late + echo]; 2];
        move |buffers| {
            for (buffer, line) in buffers.iter_mut().zip(&mut lines) {
                for v in buffer {
                    line.push(*v);
                    let n = line.len() - 1;
                    *v = 0.5 * line[n - late] + 0.25 * line[n - late - echo];
                }
            }
        }
    }

    #[test]
    fn an_effect_lands_in_place_whatever_its_latency_and_block() {
        for (block, late) in [(1, 0), (64, 0), (64, 100), (100, 100), (5000, 7), (0, 3)] {
            let mut x = vec![0.0f32; 1000];
            x[300] = 1.0;
            x[499] = 1.0;
            x[520] = 0.5;
            let mut s = Sound::new(vec![x.clone(), x], SR);
            let run = Run { block, latency: late, tail: 50 };
            assert_eq!(apply(&mut s, 200..500, run, &mut effect(late, 40), &|_| true), Ok(200..550));
            for c in &s.channels {
                let heard: Vec<(usize, f32)> = c.iter().copied().enumerate().filter(|v| v.1 != 0.0).collect();
                assert_eq!(heard, [(300, 0.5), (340, 0.25), (499, 0.5), (520, 0.5), (539, 0.25)], "{block}, {late}");
            }
        }
    }

    #[test]
    fn the_sound_grows_for_the_tail_and_a_no_changes_nothing() {
        let before = mono(vec![1.0; 100]);
        let mut s = before.clone();
        let run = Run { block: 32, latency: 10, tail: 30 };
        assert_eq!(apply(&mut s, 0..100, run, &mut effect(10, 30), &|p| p < 0.5), Err(Cancelled));
        assert_eq!(s, before);
        assert_eq!(apply(&mut s, 0..100, run, &mut effect(10, 30), &|_| true), Ok(0..130));
        assert_eq!((s.frames(), s.channels[0][99], s.channels[0][129]), (130, 0.75, 0.25));
        assert_eq!(apply(&mut s, 50..50, run, &mut |_| panic!("nothing to do"), &|_| true), Ok(50..50));
    }
}
