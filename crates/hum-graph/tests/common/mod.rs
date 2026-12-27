//! Small devices, and a graph with both of its sides in one place.
#![allow(dead_code)]

use hum_graph::*;
use plugin_host::{Block, Device, Event, EventKind, Status, Transport};
use std::f64::consts::TAU;
use std::sync::{Arc, Mutex};

pub const RATE: f64 = 48_000.0;
/// Frames that a change of level takes.
pub const RAMP: usize = 240;
pub const MASTER: u32 = 99;

/// A device made of a function.
pub struct Act<F>(pub F);

impl<F: FnMut(&mut Block) -> Status> Device for Act<F> {
    fn process(&mut self, block: &mut Block) -> Status {
        (self.0)(block)
    }

    fn reset(&mut self) {}
}

impl<F: FnMut(&mut Block) -> Status + Send + 'static> NodeDevice for Act<F> {}

pub fn act(process: impl FnMut(&mut Block) -> Status + Send + 'static) -> Box<dyn NodeDevice> {
    Box::new(Act(process))
}

/// Fills all outputs: `wave` gets the number of the frame, counted from the first one the device plays, and the side.
pub fn source(wave: impl Fn(u64, usize) -> f32 + Send + 'static) -> Box<dyn NodeDevice> {
    let mut played = 0u64;
    act(move |block| {
        for port in block.outputs.iter_mut() {
            for (side, channel) in port.iter_mut().enumerate() {
                (0..block.frames).for_each(|i| channel[i] = wave(played + i as u64, side));
            }
        }
        played += block.frames as u64;
        Status::Continue
    })
}

/// Another number for each frame and side, all of them exact and never 0.
pub fn number(frame: u64, side: usize) -> f32 {
    (frame % 1000 + 1) as f32 / 1024.0 * if side == 0 { 1.0 } else { -0.5 }
}

pub fn numbers() -> Box<dyn NodeDevice> {
    source(number)
}

pub fn constant(value: f32) -> Box<dyn NodeDevice> {
    source(move |_, _| value)
}

pub fn sine(frequency: f64) -> Box<dyn NodeDevice> {
    source(move |frame, _| (TAU * frequency * frame as f64 / RATE).sin() as f32)
}

/// Each output is the sum of all inputs times the gain.
pub fn gain(gain: f32) -> Box<dyn NodeDevice> {
    act(move |block| {
        block.silence();
        for out in block.outputs.iter_mut() {
            for (side, out) in out.iter_mut().enumerate() {
                for input in block.inputs {
                    (0..block.frames).for_each(|i| out[i] += input[side][i] * gain);
                }
            }
        }
        Status::Continue
    })
}

pub fn delay(frames: usize) -> Box<dyn NodeDevice> {
    let (mut memory, mut at) = (vec![[0.0f32; 2]; frames], 0);
    act(move |block| {
        for i in 0..block.frames {
            for side in 0..2 {
                let old = std::mem::replace(&mut memory[at][side], block.inputs[0][side][i]);
                block.outputs[0][side][i] = old;
            }
            at = (at + 1) % frames;
        }
        Status::Continue
    })
}

/// Sends out what it gets.
pub fn echo() -> Box<dyn NodeDevice> {
    act(|block| {
        block.silence();
        block.events.iter().for_each(|event| assert!(block.events_out.push(*event)));
        Status::Continue
    })
}

pub type Seen = Arc<Mutex<Vec<(u64, EventKind)>>>;

/// Writes down all events with their time, and is silent.
pub fn witness() -> (Box<dyn NodeDevice>, Seen) {
    let seen = Seen::default();
    let list = seen.clone();
    let device = act(move |block| {
        block.silence();
        list.lock().unwrap().extend(block.events.iter().map(|event| (block.steady_time + u64::from(event.frame), event.kind)));
        Status::Continue
    });
    (device, seen)
}

pub struct Rig {
    pub remote: Remote,
    pub graph: Graph,
    /// Devices that came back, and all other messages.
    pub back: Vec<(NodeId, Box<dyn NodeDevice>)>,
    pub messages: Vec<Message>,
    pub block: usize,
}

impl Rig {
    pub fn new() -> Self {
        Self::with(Settings::new(RATE, 256))
    }

    pub fn with(settings: Settings) -> Self {
        let (remote, graph) = graph(settings);
        Self { remote, graph, back: Vec::new(), messages: Vec::new(), block: 256 }
    }

    /// With these nodes and cables, and these devices in the nodes.
    pub fn of(layout: &Layout, devices: Vec<(u32, Box<dyn NodeDevice>)>) -> Self {
        let mut rig = Self::new();
        rig.apply(layout);
        devices.into_iter().for_each(|(node, device)| rig.remote.put(NodeId(node), device));
        rig
    }

    pub fn apply(&mut self, layout: &Layout) {
        self.remote.apply(Plan::new(layout).unwrap());
    }

    pub fn send(&mut self, node: u32, event: Event) {
        assert!(self.graph.events_for(NodeId(node)).push(event));
    }

    /// Takes what the audio thread sent.
    pub fn listen(&mut self) {
        while let Some(message) = self.remote.receive() {
            match message {
                Message::Device { node, device } => self.back.push((node, device)),
                other => self.messages.push(other),
            }
        }
    }

    /// Plays this many frames in blocks and returns both sides.
    pub fn play(&mut self, frames: usize) -> [Vec<f32>; 2] {
        // Filled with something, so that what is not written is seen.
        let mut out = [vec![9.0; frames], vec![9.0; frames]];
        let mut at = 0;
        while at < frames {
            let length = self.block.min(frames - at);
            let [left, right] = &mut out;
            self.graph.process(length, &Transport::default(), &mut left[at..at + length], &mut right[at..at + length]);
            self.listen();
            at += length;
        }
        out
    }
}

/// Nodes with one input and output each, the master as the last one, and cables between them, numbered from 0.
pub fn layout(nodes: &[u32], audio: &[(u32, u32)]) -> Layout {
    Layout {
        nodes: nodes.iter().copied().chain([MASTER]).map(|id| NodeSpec::new(id, 1, 1)).collect(),
        audio: audio.iter().zip(0..).map(|(&(from, to), key)| AudioCable::new(key, from, to)).collect(),
        notes: Vec::new(),
        master: NodeId(MASTER),
    }
}

/// The greatest difference between neighbours.
pub fn step(samples: &[f32]) -> f32 {
    samples.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max)
}

pub fn numbers_from(first: u64, frames: usize, side: usize) -> Vec<f32> {
    (first..first + frames as u64).map(|frame| number(frame, side)).collect()
}
