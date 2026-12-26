//! Sample memory in the shape a block needs it.

use std::ptr::NonNull;

/// Owns the samples of all channels of some ports. Handing them out as slices of slices does not allocate, so an
/// engine can keep one of these for each device, or give the outputs of one device to the next as inputs.
pub struct AudioBuffers {
    samples: NonNull<[f32]>,
    channels: usize,
    ports: Vec<PortShape>,
    frames: usize,
    /// Never handed out for writing, so it stays as it was made.
    shared: Table,
    /// Made again each time, since the borrower may write to it.
    exclusive: Table,
}

struct PortShape {
    first: usize,
    channels: usize,
}

struct Table {
    channels: Vec<NonNull<[f32]>>,
    ports: Vec<NonNull<[NonNull<[f32]>]>>,
}

// SAFETY: all pointers lead to memory that this type owns alone.
unsafe impl Send for AudioBuffers {}
// SAFETY: through a shared reference the memory can only be read.
unsafe impl Sync for AudioBuffers {}

impl AudioBuffers {
    /// `channels` holds the number of channels of each port, `frames` the largest block.
    pub fn new(channels: &[usize], frames: usize) -> Self {
        let total = channels.iter().sum();
        let samples = Box::into_raw(vec![0.0f32; total * frames].into_boxed_slice());
        let mut first = 0;
        let mut shapes = Vec::with_capacity(channels.len());
        for &channels in channels {
            shapes.push(PortShape { first, channels });
            first += channels;
        }
        let table = || Table { channels: Vec::with_capacity(total), ports: Vec::with_capacity(channels.len()) };
        let mut buffers = Self {
            // SAFETY: a box is never null.
            samples: unsafe { NonNull::new_unchecked(samples) },
            channels: total,
            ports: shapes,
            frames,
            shared: table(),
            exclusive: table(),
        };
        fill(&mut buffers.shared, buffers.samples, buffers.channels, &buffers.ports, frames);
        buffers
    }

    /// The largest block there is room for.
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// All ports, for [`Block::inputs`](crate::Block::inputs).
    pub fn ports(&self) -> &[&[&[f32]]] {
        // SAFETY: a `NonNull<[T]>` is laid out like a `&[T]`. The table leads to memory that lives as long as `self`,
        // and that can only be written through `&mut self`.
        unsafe { &*(self.shared.ports.as_slice() as *const [NonNull<[NonNull<[f32]>]>] as *const [&[&[f32]]]) }
    }

    /// All ports, for [`Block::outputs`](crate::Block::outputs).
    pub fn ports_mut(&mut self) -> &mut [&mut [&mut [f32]]] {
        fill(&mut self.exclusive, self.samples, self.channels, &self.ports, self.frames);
        // SAFETY: as above; the slices do not overlap, and `&mut self` lasts as long as they do.
        unsafe { &mut *(self.exclusive.ports.as_mut_slice() as *mut [NonNull<[NonNull<[f32]>]>] as *mut [&mut [&mut [f32]]]) }
    }

    pub fn channel(&self, port: usize, channel: usize) -> &[f32] {
        self.ports()[port][channel]
    }

    pub fn channel_mut(&mut self, port: usize, channel: usize) -> &mut [f32] {
        &mut *self.ports_mut()[port][channel]
    }

    pub fn clear(&mut self) {
        // SAFETY: owned, and borrowed exclusively.
        unsafe { self.samples.as_mut() }.fill(0.0);
    }
}

/// Points the table at the samples. Allocates nothing: the vectors have their capacity from the start.
fn fill(table: &mut Table, samples: NonNull<[f32]>, channels: usize, ports: &[PortShape], frames: usize) {
    table.channels.clear();
    table.ports.clear();
    for channel in 0..channels {
        // SAFETY: there are `channels * frames` samples.
        let start = unsafe { samples.cast::<f32>().add(channel * frames) };
        table.channels.push(NonNull::slice_from_raw_parts(start, frames));
    }
    let first = NonNull::from(table.channels.as_mut_slice()).cast::<NonNull<[f32]>>();
    for port in ports {
        // SAFETY: the channels of all ports together are the channels of the table.
        let start = unsafe { first.add(port.first) };
        table.ports.push(NonNull::slice_from_raw_parts(start, port.channels));
    }
}

impl Drop for AudioBuffers {
    fn drop(&mut self) {
        // SAFETY: came out of a box and is freed only here.
        drop(unsafe { Box::from_raw(self.samples.as_ptr()) });
    }
}
