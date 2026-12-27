//! Devices that turn sound up and down: the master, and the fader in a cable whose gain an envelope draws.

use crate::values::Values;
use hum_graph::NodeDevice;
use hum_song::MASTER_VOLUME;
use plugin_host::{Block, Device, EventKind, Status};
use std::sync::Arc;

/// Frames that a change of level takes. Envelopes send a value this often, so that what is heard between two of them is
/// a straight line.
const GLIDE: u32 = 64;

/// One stereo input to one stereo output, times a level. Its parameter 0 is the level, linear.
pub(crate) struct Gain {
    level: f32,
    target: f32,
    step: f32,
    left: u32,
    /// Nothing but silence was played yet, so that a change is no step in the sound.
    fresh: bool,
    /// Where the main thread reads what came in.
    values: Option<Arc<Values>>,
}

impl Gain {
    pub fn new(level: f64, values: Option<Arc<Values>>) -> Self {
        let level = level as f32;
        Self { level, target: level, step: 0.0, left: 0, fresh: true, values }
    }

    fn go(&mut self, to: f64) {
        let to = if to.is_finite() { to as f32 } else { 0.0 };
        self.target = to;
        self.left = if self.fresh || to == self.level { 0 } else { GLIDE };
        self.step = (to - self.level) / GLIDE as f32;
        if self.left == 0 {
            self.level = to;
        }
    }

    fn next(&mut self) -> f32 {
        if self.left > 0 {
            self.left -= 1;
            // Counted back from the goal, so that the end is exact.
            self.level = self.target - self.step * self.left as f32;
        }
        self.level
    }

    fn play(&mut self, block: &mut Block, from: usize, to: usize) {
        if from == to {
            return;
        }
        let Block { inputs, outputs, .. } = block;
        let (Some([left, right, ..]), Some([out_left, out_right, ..])) = (inputs.first(), outputs.first_mut()) else { return };
        for frame in from..to {
            let level = self.next();
            self.fresh &= left[frame] == 0.0 && right[frame] == 0.0;
            out_left[frame] = left[frame] * level;
            out_right[frame] = right[frame] * level;
        }
    }
}

impl Device for Gain {
    fn process(&mut self, block: &mut Block) -> Status {
        let mut at = 0;
        for event in block.events {
            let EventKind::ParamValue { id, value } = event.kind else { continue };
            if let Some(values) = &self.values {
                values.set(id, value);
            }
            if id == MASTER_VOLUME {
                let frame = (event.frame as usize).clamp(at, block.frames);
                self.play(block, at, frame);
                at = frame;
                self.go(value);
            }
        }
        self.play(block, at, block.frames);
        if self.left > 0 { Status::Continue } else { Status::Sleep }
    }

    fn reset(&mut self) {}
}

impl NodeDevice for Gain {}

#[cfg(test)]
mod tests {
    use super::*;
    use plugin_host::{AudioBuffers, Event, EventList, Transport};

    fn play(gain: &mut Gain, frames: usize, events: &[Event]) -> Vec<f32> {
        let (mut input, mut output) = (AudioBuffers::new(&[2], frames), AudioBuffers::new(&[2], frames));
        input.channel_mut(0, 0).fill(1.0);
        input.channel_mut(0, 1).fill(-1.0);
        let mut said = EventList::with_capacity(1);
        gain.process(&mut Block {
            frames,
            steady_time: 0,
            transport: &Transport::default(),
            inputs: input.ports(),
            outputs: output.ports_mut(),
            events,
            events_out: &mut said,
        });
        assert!(output.channel(0, 0).iter().zip(output.channel(0, 1)).all(|(left, right)| *left == -right));
        output.channel(0, 0).to_vec()
    }

    #[test]
    fn a_level_given_before_the_first_frame_is_there_at_once_and_later_ones_glide() {
        let mut gain = Gain::new(1.0, None);
        assert_eq!(play(&mut gain, 4, &[Event::param(0, 0, 0.5)]), [0.5; 4]);
        let heard = play(&mut gain, 200, &[Event::param(100, 0, 1.0)]);
        assert_eq!(heard[..100], [0.5; 100]);
        assert!(heard[100..164].windows(2).all(|pair| (pair[1] - pair[0] - 0.5 / 64.0).abs() < 1e-6), "a straight line");
        assert_eq!(heard[163..], [1.0; 37]);
    }

    #[test]
    fn the_glide_does_not_depend_on_the_blocks() {
        let events = [Event::param(10, 0, 0.2), Event::param(50, 0, 0.9)];
        let whole = play(&mut Gain::new(1.0, None), 256, &events);
        let mut gain = Gain::new(1.0, None);
        let mut parts = play(&mut gain, 30, &events[..1]);
        parts.extend(play(&mut gain, 226, &[Event::param(20, 0, 0.9)]));
        assert_eq!(parts, whole);
    }

    #[test]
    fn a_level_that_changes_before_any_sound_came_is_there_at_once() {
        let mut gain = Gain::new(1.0, None);
        let (mut input, mut output) = (AudioBuffers::new(&[2], 8), AudioBuffers::new(&[2], 8));
        input.channel_mut(0, 0)[5..].fill(1.0);
        gain.process(&mut Block {
            frames: 8,
            steady_time: 0,
            transport: &Transport::default(),
            inputs: input.ports(),
            outputs: output.ports_mut(),
            events: &[Event::param(4, 0, 0.5)],
            events_out: &mut EventList::with_capacity(1),
        });
        assert_eq!(output.channel(0, 0), [0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5]);
    }

    #[test]
    fn a_level_that_is_no_number_is_silence() {
        assert_eq!(play(&mut Gain::new(1.0, None), 2, &[Event::param(0, 0, f64::NAN)]), [0.0; 2]);
    }
}
