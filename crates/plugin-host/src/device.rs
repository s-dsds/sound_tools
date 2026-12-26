//! Anything that makes or changes sound in blocks: a hosted plugin or something built in.

use crate::{Event, EventList, Transport};

/// One call of [`Device::process`].
pub struct Block<'a> {
    pub frames: usize,
    /// Frames since the engine started. Runs on while the song is stopped.
    pub steady_time: u64,
    /// At the first frame of the block.
    pub transport: &'a Transport,
    /// Ports, their channels, and at least `frames` samples in each.
    pub inputs: &'a [&'a [&'a [f32]]],
    /// Like `inputs`. The device writes all of it; what was in there does not matter.
    pub outputs: &'a mut [&'a mut [&'a mut [f32]]],
    /// Sorted by frame.
    pub events: &'a [Event],
    /// The device adds its events; the caller empties the list.
    pub events_out: &'a mut EventList,
}

impl Block<'_> {
    /// Writes zeros to all outputs.
    pub fn silence(&mut self) {
        let channels = self.outputs.iter_mut().flat_map(|port| port.iter_mut());
        channels.for_each(|channel| channel.iter_mut().take(self.frames).for_each(|sample| *sample = 0.0));
    }
}

/// What an engine may do after a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Continue,
    /// Go on until the output is quiet. Then the device may be left out until something comes in.
    ContinueIfNotQuiet,
    /// Go on for the length of the tail. Then as above.
    Tail,
    /// May be left out from now on until an event or a sound comes in, or [`Device::wants_process`].
    Sleep,
    /// It could not process; the outputs are silent.
    Failed,
}

pub trait Device {
    /// Audio thread.
    fn process(&mut self, block: &mut Block) -> Status;

    /// Forgets all sounding notes and echoes, for a jump in the song. Audio thread.
    fn reset(&mut self);

    /// A sleeping device needs to be called again.
    fn wants_process(&self) -> bool {
        false
    }
}
