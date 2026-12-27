//! The main thread's side.

use crate::graph::{Command, Return};
use crate::meter::Shared;
use crate::ring::{ring, Reader, Writer};
use crate::stage::{Change, Meters, Stage};
use crate::tap::TapWriter;
use crate::{CableKey, Graph, Load, NodeDevice, NodeId, NoteTap, Plan, Settings, Tap, TapPoint};
use plugin_host::EventKind;
use std::collections::VecDeque;
use std::mem::discriminant;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

const COMMANDS: usize = 1024;
const RETURNS: usize = 1024;
const MESSAGES: usize = 2048;
/// Taps there can be at one time.
pub(crate) const TAPS: usize = 64;

/// What the audio thread has to say.
pub enum Message {
    /// A device came back: taken out, replaced, its node gone, or put into a node that does not exist.
    Device { node: NodeId, device: Box<dyn NodeDevice> },
    /// A device sent a parameter value, a gesture or the end of a note. `time` is that of
    /// [`Block::steady_time`](plugin_host::Block::steady_time).
    Event { node: NodeId, time: u64, kind: EventKind },
    /// A device could not process, and is silent. Said once, until it could again. See [`Remote::is_failing`].
    Failed { node: NodeId, time: u64 },
    /// A device's sound had something in it that is not a number, which was made 0. Said once for a device.
    NotFinite { node: NodeId, time: u64 },
}

/// How much was left out because a queue or a list was full, since the start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lost {
    /// Events to or from devices.
    pub events: u64,
    /// [`Message`]s, except for devices: these are never lost.
    pub messages: u64,
}

/// Sends changes to the [`Graph`] and reads what it measures.
///
/// Nothing here fails or waits. What finds no room in the queue is kept and sent on by [`receive`](Self::receive),
/// which is to be called regularly: the audio thread takes no more changes when what it gave back is not picked up.
/// Everything arrives in the order it was sent. Names of nodes and cables that are gone by then do nothing.
pub struct Remote {
    shared: Arc<Shared>,
    commands: Writer<Command>,
    waiting: VecDeque<Command>,
    returns: Reader<Return>,
    messages: Reader<Message>,
    came_back: VecDeque<Message>,
    /// The last one that was sent.
    plan: Option<Plan>,
    meters: Meters,
    settings: Settings,
    taps: usize,
}

/// A graph without nodes, and its remote.
pub fn graph(settings: Settings) -> (Remote, Graph) {
    graph_with(settings, None)
}

/// As [`graph()`], and each thread that the graph starts calls this once, on itself and before it runs a node. That is
/// for playing live: the audio thread may have to wait for a node that a worker has taken, so the worker should ask for
/// the priority that the audio thread has, neither more nor less, or the two do not make room for each other. If the
/// system refuses, the worker carries on as it is. Not for rendering, where such workers would push the ordinary thread
/// aside that renders. The function must not panic.
pub fn graph_with(settings: Settings, worker_start: Option<fn()>) -> (Remote, Graph) {
    let settings = Settings { max_frames: settings.max_frames.max(1), ..settings };
    let shared = Arc::new(Shared::default());
    let (commands, commands_out) = ring(COMMANDS);
    let (returns_in, returns) = ring(RETURNS);
    let (messages_in, messages) = ring(MESSAGES);
    let graph = Graph::new(settings, worker_start, shared.clone(), commands_out, returns_in, messages_in);
    let remote = Remote {
        shared,
        commands,
        waiting: VecDeque::new(),
        returns,
        messages,
        came_back: VecDeque::new(),
        plan: None,
        meters: Meters::default(),
        settings,
        taps: 0,
    };
    (remote, graph)
}

impl Remote {
    /// Has the graph run this from now on. Nodes that are in both plans keep their device and all that sounds; the
    /// levels and switches of nodes and cables become those of the plan. Devices of nodes that are gone come back as
    /// [`Message::Device`].
    pub fn apply(&mut self, plan: Plan) {
        self.meters.follow(&plan);
        let stage = Stage::new(&plan, self.plan.as_ref(), &self.meters, &self.settings);
        self.plan = Some(plan);
        self.send(Command::Stage(Box::new(stage)));
    }

    /// Puts a device into a node. One that is there already comes back.
    pub fn put(&mut self, node: NodeId, device: Box<dyn NodeDevice>) {
        self.send(Command::Put(node, device));
    }

    /// Has the device of a node come back. The node stays.
    pub fn take(&mut self, node: NodeId) {
        self.send(Command::Take(node));
    }

    pub fn set_gain(&mut self, cable: CableKey, gain: f32) {
        self.send(Command::Gain(cable, gain));
    }

    pub fn set_pan(&mut self, cable: CableKey, pan: f32) {
        self.send(Command::Pan(cable, pan));
    }

    /// For audio and note cables. Notes that sound through a cable end when it is muted.
    pub fn set_cable_muted(&mut self, cable: CableKey, muted: bool) {
        self.send(Command::CableMuted(cable, muted));
    }

    pub fn set_muted(&mut self, node: NodeId, muted: bool) {
        self.send(Command::Muted(node, muted));
    }

    pub fn set_bypassed(&mut self, node: NodeId, bypassed: bool) {
        self.send(Command::Bypassed(node, bypassed));
    }

    /// Linear: 1, as in the beginning, is unity. Stays when the plan changes.
    pub fn set_level(&mut self, level: f32) {
        self.send(Command::Level(level));
    }

    /// Listens at a place, which may also come into being later. None while there are 64 taps already.
    pub fn tap(&mut self, point: TapPoint, frames: usize) -> Option<Tap> {
        let (writer, tap) = TapWriter::sound(point, frames);
        self.send_tap(writer).then_some(tap)
    }

    /// Sees the events that a note cable carries.
    pub fn tap_notes(&mut self, cable: CableKey, events: usize) -> Option<NoteTap> {
        let (writer, tap) = TapWriter::notes(cable, events);
        self.send_tap(writer).then_some(tap)
    }

    fn send_tap(&mut self, writer: TapWriter) -> bool {
        let room = self.taps < TAPS;
        if room {
            self.taps += 1;
            self.send(Command::Tap(Box::new(writer)));
        }
        room
    }

    /// The greatest level on both sides since the last call. On a note cable, the greatest velocity.
    pub fn cable_peak(&self, cable: CableKey) -> Option<[f32; 2]> {
        Some(self.meters.cables.get(&cable)?.take())
    }

    /// The same for an output of a node.
    pub fn output_peak(&self, node: NodeId, port: u16) -> Option<[f32; 2]> {
        Some(self.meters.nodes.get(&node)?.outputs.get(usize::from(port))?.take())
    }

    /// What a node cost since the last call, with its cables.
    pub fn load(&self, node: NodeId) -> Option<Load> {
        Some(self.meters.nodes.get(&node)?.busy.take(self.settings.sample_rate))
    }

    pub fn total_load(&self) -> Load {
        self.shared.busy.take(self.settings.sample_rate)
    }

    /// The node's device could not process its last block.
    pub fn is_failing(&self, node: NodeId) -> bool {
        self.meters.nodes.get(&node).is_some_and(|meter| meter.failing.load(Relaxed))
    }

    pub fn lost(&self) -> Lost {
        Lost { events: self.shared.lost_events.load(Relaxed), messages: self.shared.lost_messages.load(Relaxed) }
    }

    /// Changes that the audio thread did not take yet.
    pub fn pending(&self) -> usize {
        self.waiting.len() + self.commands.len()
    }

    /// The next message, or None if there is none now. Also sends what had to wait and drops what is worn out.
    pub fn receive(&mut self) -> Option<Message> {
        if self.commands.is_closed() {
            self.keep_devices();
        }
        while let Some(command) = self.waiting.pop_front() {
            if let Err(command) = self.commands.push(command) {
                self.waiting.push_front(command);
                break;
            }
        }
        while let Some(back) = self.returns.pop() {
            match back {
                Return::Device(node, device) => self.came_back.push_back(Message::Device { node, device }),
                Return::Stage(stage) => {
                    let devices = devices(*stage).map(|(node, device)| Message::Device { node, device });
                    self.came_back.extend(devices);
                }
                Return::Tap(_) => self.taps -= 1,
            }
        }
        self.came_back.pop_front().or_else(|| self.messages.pop())
    }

    /// The graph is gone. What was still to go there stays here, and the devices among it come back.
    fn keep_devices(&mut self) {
        for command in self.waiting.drain(..) {
            if let Command::Put(node, mut device) = command {
                device.stop();
                self.came_back.push_back(Message::Device { node, device });
            }
        }
    }

    fn send(&mut self, command: Command) {
        let goes = self.waiting.is_empty() && !self.commands.is_closed();
        let command = if goes { self.commands.push(command) } else { Err(command) };
        let Err(command) = command else { return };
        // A level that is not on its way yet only needs its last value, as long as the plan stays the same.
        let later = self.waiting.iter_mut().rev().take_while(|other| !matches!(other, Command::Stage(_)));
        for other in later {
            if command.is_level() && discriminant(other) == discriminant(&command) && other.target() == command.target() {
                *other = command;
                return;
            }
        }
        self.waiting.push_back(command);
    }
}

/// All devices that are in a stage.
pub(crate) fn devices(stage: Stage) -> impl Iterator<Item = (NodeId, Box<dyn NodeDevice>)> {
    stage.nodes.into_vec().into_iter().flat_map(|node| {
        let (device, next) = node.body.map_or((None, None), |body| (body.device, body.next));
        let next = next.and_then(|next| match next {
            Change::Put(device) => Some(device),
            Change::Take => None,
        });
        device.into_iter().chain(next).map(move |device| (node.id, device))
    })
}
