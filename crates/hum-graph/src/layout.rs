//! What is to be run, as plain data for the main thread.

/// Names a node. The same id in a later layout is the same node, which then keeps running.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

/// Names a cable, among the audio and the note cables together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CableKey(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub nodes: Vec<NodeSpec>,
    pub audio: Vec<AudioCable>,
    pub notes: Vec<NoteCable>,
    /// The sound that arrives here is what one hears.
    pub master: NodeId,
}

/// A place for a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeSpec {
    pub id: NodeId,
    /// Stereo ports. The master always has at least one of each.
    pub audio_in: u16,
    pub audio_out: u16,
    /// Sends out neither sound nor notes, but runs on.
    pub muted: bool,
    /// The first input goes to the first output untouched, also if there is no device. The device runs on unheard.
    pub bypassed: bool,
}

impl NodeSpec {
    pub const fn new(id: u32, audio_in: u16, audio_out: u16) -> Self {
        Self { id: NodeId(id), audio_in, audio_out, muted: false, bypassed: false }
    }
}

/// Sound from an output port to an input port. Several into one port are summed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AudioCable {
    pub key: CableKey,
    pub from: NodeId,
    pub from_port: u16,
    pub to: NodeId,
    pub to_port: u16,
    /// Linear: 1 is unity. May be negative, which turns the wave over.
    pub gain: f32,
    /// -1 left, 0 middle, 1 right: turns the other side down and leaves the near one as it is.
    pub pan: f32,
    pub muted: bool,
}

impl AudioCable {
    /// From the first output to the first input, with nothing changed on the way.
    pub const fn new(key: u32, from: u32, to: u32) -> Self {
        let (key, from, to) = (CableKey(key), NodeId(from), NodeId(to));
        Self { key, from, from_port: 0, to, to_port: 0, gain: 1.0, pan: 0.0, muted: false }
    }
}

/// Notes, their expressions and controllers, from what a device sends out to what another one gets.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteCable {
    pub key: CableKey,
    pub from: NodeId,
    /// Index of the note port.
    pub from_port: u16,
    pub to: NodeId,
    pub to_port: u16,
    pub rule: NoteRule,
    pub muted: bool,
}

impl NoteCable {
    /// From the first note output to the first note input, with nothing changed on the way.
    pub fn new(key: u32, from: u32, to: u32) -> Self {
        let (key, from, to) = (CableKey(key), NodeId(from), NodeId(to));
        Self { key, from, from_port: 0, to, to_port: 0, rule: NoteRule::default(), muted: false }
    }
}

/// Which notes pass, and how they are changed on the way.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteRule {
    /// Lowest and highest key that passes, before `transpose`.
    pub key_low: u8,
    pub key_high: u8,
    /// Semitones. A note that ends up outside of 0 to 127 does not pass.
    pub transpose: i8,
    /// Velocity in, velocity out, both 0 to 1: straight between the points, flat outside of them. Without points the
    /// velocity stays as it is. A note whose velocity becomes 0 does not pass, so a curve can also split by velocity.
    pub velocity: Vec<(f32, f32)>,
    /// Only this channel passes, 0 to 15.
    pub channel: Option<u8>,
}

impl Default for NoteRule {
    fn default() -> Self {
        Self { key_low: 0, key_high: 127, transpose: 0, velocity: Vec::new(), channel: None }
    }
}
