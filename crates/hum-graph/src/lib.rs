//! Runs devices and the cables between them, block by block, for a sound card and for rendering alike.
//!
//! * [`Layout`] says which nodes and cables there are, [`Plan`] puts the nodes in order or names the loop that
//!   keeps them from having one.
//! * [`graph()`] makes the two sides. [`Remote`] stays on the main thread: it sends plans, devices and settings, and
//!   reads meters, loads and [`Message`]s. [`Graph`] goes to the audio thread, or stays where a song is rendered.
//! * A [`NodeDevice`] is a [`plugin_host::Device`] that can live in a node. It comes back as the box that was put in.
//! * [`Tap`] and [`NoteTap`] hear what passes at one place.
//!
//! What would click is faded over 5 ms: a cable or device that goes is turned down first and taken out then, one
//! that comes is turned up. What is sent before the first frame is there from the first frame on. No result depends
//! on the size of the blocks.

mod crew;
mod denormal;
mod device;
mod graph;
mod layout;
mod levels;
mod meter;
mod mix;
mod notes;
mod plan;
mod ramp;
mod remote;
mod ring;
mod run;
mod stage;
mod tap;

pub use device::NodeDevice;
pub use graph::Graph;
pub use layout::{AudioCable, CableKey, Layout, NodeId, NodeSpec, NoteCable, NoteRule};
pub use meter::Load;
pub use plan::{LayoutError, Plan};
pub use remote::{graph, graph_with, Lost, Message, Remote};
pub use tap::{NoteTap, PassedNote, Tap, TapPoint};

/// How long a change of level takes, in seconds.
const RAMP: f64 = 0.005;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub sample_rate: f64,
    /// The longest block a device gets. Longer blocks of the graph are given to the devices in pieces.
    pub max_frames: usize,
    /// How many events a node can get, and send, in one block of the graph. More are left out and counted.
    pub events: usize,
    /// Leaves devices out that said they may [`Sleep`](plugin_host::Status::Sleep), while nothing comes in and they
    /// have been silent for a while. Nobody hears it as long as they keep that promise: one that counts the time by
    /// what it is given, for a vibrato that runs on through the silence, wakes up elsewhere than it would have been.
    pub sleep: bool,
    /// How many threads run the nodes: the audio thread and this many less one that the graph starts for itself.
    /// With 1 the audio thread does it alone. The sound is the same to the last bit with any number, as long as no
    /// device keeps something outside of itself; what the nodes cost adds up to more than the time that passed.
    pub threads: usize,
}

impl Settings {
    pub fn new(sample_rate: f64, max_frames: usize) -> Self {
        Self { sample_rate, max_frames: max_frames.max(1), events: 512, sleep: true, threads: 1 }
    }

    fn ramp(&self) -> u32 {
        (self.sample_rate * RAMP).round().max(1.0) as u32
    }
}
