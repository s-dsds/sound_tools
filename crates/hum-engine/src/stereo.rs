//! A plugin in the graph, where every port is stereo.

use hum_graph::NodeDevice;
use plugin_host::{AudioBuffers, Block, Device, Processor, Status};

/// The audio thread's side of a plugin. A mono input gets the middle of both sides, a mono output goes to both; of a
/// port with more than two channels the first two are used.
pub(crate) struct Stereo<D> {
    pub device: D,
    /// Which loading it belongs to, so that it finds back to its other half.
    pub serial: u64,
    /// The plugin's own channels, if they are not two everywhere.
    own: Option<Own>,
}

struct Own {
    inputs: AudioBuffers,
    outputs: AudioBuffers,
}

pub(crate) type PluginDevice = Stereo<Processor>;

impl<D: Device> Stereo<D> {
    /// `inputs` and `outputs` hold the channels of each port, `max_frames` is the longest block.
    pub fn new(device: D, serial: u64, inputs: &[usize], outputs: &[usize], max_frames: usize) -> Self {
        let plain = inputs.iter().chain(outputs).all(|channels| *channels == 2);
        let buffers = |ports| AudioBuffers::new(ports, max_frames);
        Self { device, serial, own: (!plain).then(|| Own { inputs: buffers(inputs), outputs: buffers(outputs) }) }
    }
}

impl Own {
    fn take_in(&mut self, block: &Block) {
        let frames = block.frames;
        for (port, channels) in self.inputs.ports_mut().iter_mut().enumerate() {
            let sides = block.inputs.get(port).and_then(|port| Some((&port.first()?[..frames], &port.get(1)?[..frames])));
            match (sides, &mut channels[..]) {
                (Some((left, right)), [mono]) => {
                    mono[..frames].iter_mut().zip(left).zip(right).for_each(|((out, left), right)| *out = 0.5 * (left + right));
                }
                (Some((left, right)), [to_left, to_right, rest @ ..]) => {
                    to_left[..frames].copy_from_slice(left);
                    to_right[..frames].copy_from_slice(right);
                    rest.iter_mut().for_each(|channel| channel[..frames].fill(0.0));
                }
                (_, channels) => channels.iter_mut().for_each(|channel| channel[..frames].fill(0.0)),
            }
        }
    }

    fn give_out(&self, block: &mut Block) {
        for (port, sides) in block.outputs.iter_mut().enumerate() {
            let own = self.outputs.ports().get(port).copied().unwrap_or(&[]);
            for (side, out) in sides.iter_mut().enumerate() {
                let out = &mut out[..block.frames];
                match own {
                    [] => out.fill(0.0),
                    [mono] => out.copy_from_slice(&mono[..block.frames]),
                    channels => match channels.get(side) {
                        Some(channel) => out.copy_from_slice(&channel[..block.frames]),
                        None => out.fill(0.0),
                    },
                }
            }
        }
    }
}

impl<D: Device> Device for Stereo<D> {
    fn process(&mut self, block: &mut Block) -> Status {
        let Some(own) = &mut self.own else { return self.device.process(block) };
        own.take_in(block);
        let status = self.device.process(&mut Block {
            frames: block.frames,
            steady_time: block.steady_time,
            transport: block.transport,
            inputs: own.inputs.ports(),
            outputs: own.outputs.ports_mut(),
            events: block.events,
            events_out: &mut *block.events_out,
        });
        own.give_out(block);
        status
    }

    fn reset(&mut self) {
        self.device.reset();
    }

    fn wants_process(&self) -> bool {
        self.device.wants_process()
    }
}

impl NodeDevice for PluginDevice {
    fn stop(&mut self) {
        self.device.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugin_host::{EventList, Transport};

    /// Sends channel `n` of its inputs, taken together, to channel `n` of its outputs.
    struct Straight;

    impl Device for Straight {
        fn process(&mut self, block: &mut Block) -> Status {
            block.silence();
            let inputs = block.inputs.iter().flat_map(|port| port.iter());
            let outputs = block.outputs.iter_mut().flat_map(|port| port.iter_mut());
            outputs.zip(inputs).for_each(|(out, input)| out.copy_from_slice(input));
            Status::Continue
        }

        fn reset(&mut self) {}
    }

    /// What comes out of each stereo output if the sides of the first input are 0.5 and 1 and of the second 2 and 4.
    fn play(inputs: &[usize], outputs: &[usize]) -> Vec<[f32; 2]> {
        let mut device = Stereo::new(Straight, 0, inputs, outputs, 8);
        let (mut input, mut output) = (AudioBuffers::new(&[2, 2], 8), AudioBuffers::new(&vec![2; outputs.len()], 8));
        for (channel, value) in [0.5, 1.0, 2.0, 4.0].into_iter().enumerate() {
            input.channel_mut(channel / 2, channel % 2).fill(value);
        }
        let mut said = EventList::with_capacity(1);
        device.process(&mut Block {
            frames: 5,
            steady_time: 0,
            transport: &Transport::default(),
            inputs: input.ports(),
            outputs: output.ports_mut(),
            events: &[],
            events_out: &mut said,
        });
        (0..outputs.len()).map(|port| [0, 1].map(|side| output.channel(port, side)[4])).collect()
    }

    #[test]
    fn stereo_ports_are_left_alone() {
        assert_eq!(play(&[2, 2], &[2, 2]), [[0.5, 1.0], [2.0, 4.0]]);
    }

    #[test]
    fn a_mono_input_gets_the_middle_and_a_mono_output_goes_to_both_sides() {
        assert_eq!(play(&[1, 1], &[1, 1]), [[0.75, 0.75], [3.0, 3.0]]);
        assert_eq!(play(&[1, 2], &[2, 1]), [[0.75, 2.0], [4.0, 4.0]], "ports of both kinds beside each other");
    }

    #[test]
    fn further_channels_are_silent_and_a_port_without_channels_is_too() {
        assert_eq!(play(&[4], &[2, 2]), [[0.5, 1.0], [0.0, 0.0]]);
        assert_eq!(play(&[2], &[0, 2]), [[0.0, 0.0], [0.5, 1.0]]);
    }
}
