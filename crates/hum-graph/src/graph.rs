//! The audio thread's side: takes in changes, each at its frame, and runs the stage in between.

use crate::denormal::NoDenormals;
use crate::meter::Shared;
use crate::ramp::Ramp;
use crate::remote::{devices, Message, TAPS};
use crate::ring::{Reader, Writer};
use crate::run::{run, Piece, Tools};
use crate::stage::{Change, Stage};
use crate::tap::{Place, TapPoint, TapWriter};
use crate::{CableKey, NodeDevice, NodeId, Settings};
use plugin_host::{Event, EventList, Transport};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::Instant;

pub(crate) enum Command {
    Stage(Box<Stage>),
    Put(NodeId, Box<dyn NodeDevice>),
    Take(NodeId),
    Gain(CableKey, f32),
    Pan(CableKey, f32),
    CableMuted(CableKey, bool),
    Muted(NodeId, bool),
    Bypassed(NodeId, bool),
    Level(f32),
    Tap(Box<TapWriter>),
}

impl Command {
    /// It only says where something stands, so that a later one makes it needless.
    pub fn is_level(&self) -> bool {
        !matches!(self, Command::Stage(_) | Command::Put(..) | Command::Take(_) | Command::Tap(_))
    }

    pub fn target(&self) -> u32 {
        match self {
            Command::Put(node, _) | Command::Take(node) | Command::Muted(node, _) | Command::Bypassed(node, _) => node.0,
            Command::Gain(cable, _) | Command::Pan(cable, _) | Command::CableMuted(cable, _) => cable.0,
            Command::Stage(_) | Command::Level(_) | Command::Tap(_) => 0,
        }
    }
}

/// What is not needed here any more. Only the main thread may free it.
pub(crate) enum Return {
    Stage(Box<Stage>),
    Device(NodeId, Box<dyn NodeDevice>),
    Tap(#[allow(dead_code, reason = "only sent to be dropped there")] Box<TapWriter>),
}

/// Runs the nodes. Nothing here allocates, frees, locks or panics, as long as the devices do not. Dropping it frees
/// memory; see [`dismantle`](Self::dismantle).
pub struct Graph {
    settings: Settings,
    commands: Reader<Command>,
    returns: Writer<Return>,
    stage: Box<Stage>,
    /// Takes over at this frame. Until then no more commands are taken, so that they stay in order.
    next_stage: Option<(u64, Box<Stage>)>,
    /// Nodes whose device is about to change.
    changes: usize,
    level: Ramp,
    level_wanted: f32,
    /// Frames since the start.
    now: u64,
    tools: Tools,
    /// Stands in for the events of a node that does not exist.
    nowhere: EventList,
    /// Where the song should be when the next block begins, if nobody touches it.
    expected: Transport,
}

impl Graph {
    pub(crate) fn new(
        settings: Settings, shared: Arc<Shared>, commands: Reader<Command>, returns: Writer<Return>, messages: Writer<Message>,
    ) -> Self {
        Self {
            settings,
            commands,
            returns,
            stage: Box::new(Stage::empty()),
            next_stage: None,
            changes: 0,
            level: Ramp::still(1.0, settings.ramp()),
            level_wanted: 1.0,
            now: 0,
            tools: Tools {
                todo: EventList::with_capacity(4 * settings.events),
                said: EventList::with_capacity(settings.events),
                scratch: [(); 2].map(|_| vec![0.0; settings.max_frames].into()),
                taps: Vec::with_capacity(TAPS),
                messages,
                shared,
            },
            nowhere: EventList::with_capacity(settings.events),
            expected: Transport::default(),
        }
    }

    /// Where the events for a node's next block go, in any order. [`process`](Self::process) empties the list.
    ///
    /// They go to the device that is there at their frame: one that is on its way out still gets them. A node whose
    /// plan waits for something else to fade out keeps them until its first frame. What is written for a node that
    /// does not exist, or only in a plan behind the one that waits, gets lost, without being counted.
    pub fn events_for(&mut self, node: NodeId) -> &mut EventList {
        if self.stage.node(node).is_none() {
            // It may have been sent since the last block.
            self.take_in();
        }
        let present = self.stage.node(node).map(|i| (&mut self.stage, i));
        let place = present.or_else(|| {
            let (_, next) = self.next_stage.as_mut()?;
            next.node(node).map(|i| (next, i))
        });
        let body = place.and_then(|(stage, i)| stage.nodes[i].body.as_deref_mut());
        body.map_or(&mut self.nowhere, |body| &mut body.given)
    }

    /// What a node's device sent in the last block, for whoever has to answer on the audio thread.
    pub fn events_from(&self, node: NodeId) -> &[Event] {
        let body = self.stage.node(node).and_then(|i| self.stage.nodes[i].body.as_deref());
        body.map_or(&[], |body| &body.sent)
    }

    /// Frames made so far.
    pub fn now(&self) -> u64 {
        self.now
    }

    /// Makes the next `frames` frames, or as many as both sides have room for. `transport` is where the song is at
    /// the first one. A call without frames only takes in what the remote sent.
    pub fn process(&mut self, frames: usize, transport: &Transport, left: &mut [f32], right: &mut [f32]) {
        let _guard = NoDenormals::begin();
        let started = Instant::now();
        let frames = frames.min(left.len()).min(right.len());
        self.take_in();
        if frames == 0 {
            return;
        }
        self.bodies(|body| body.sent.clear());
        let mut moved = self.song_moved(frames, transport);
        let mut at = 0;
        while at < frames {
            self.make_due_changes();
            let length = self.settings.max_frames.min(frames - at).min(self.frames_until_change());
            let piece = Piece {
                at,
                frames: length,
                last: at + length == frames,
                now: self.now,
                song: transport.after(at, self.settings.sample_rate),
                moved: std::mem::take(&mut moved),
                settings: &self.settings,
            };
            run(&mut self.stage, &mut self.level, &piece, &mut self.tools);
            for (channel, out) in [&mut *left, &mut *right].into_iter().enumerate() {
                let out = &mut out[at..at + length];
                match self.stage.nodes.get(self.stage.master).and_then(|master| master.body.as_ref()) {
                    Some(master) => out.copy_from_slice(&master.outputs.channel(0, channel)[..length]),
                    None => out.fill(0.0),
                }
            }
            at += length;
            self.now += length as u64;
        }
        let mut lost = 0;
        self.nowhere.clear();
        self.bodies(|body| {
            lost += body.given.lost() + body.sent.lost();
            body.given.clear();
            body.early = 0;
            body.meter.busy.add(std::mem::take(&mut body.spent), frames);
        });
        if let Some((_, next)) = &mut self.next_stage {
            next.nodes.iter_mut().filter_map(|node| node.body.as_mut()).for_each(|body| body.early = body.given.len());
        }
        if lost > 0 {
            self.tools.shared.lost_events.fetch_add(lost as u64, Relaxed);
        }
        self.tools.shared.busy.add(started.elapsed(), frames);
    }

    /// Has all devices forget what sounds, at once: for a jump in the song. Events that were not played yet stay.
    pub fn reset(&mut self) {
        self.bodies(|body| {
            if let Some(device) = &mut body.device {
                device.reset();
            }
            body.rest = 0;
        });
        self.stage.notes.iter_mut().for_each(|wire| wire.forget_notes());
    }

    /// Takes everything apart, for when no more blocks are wanted, and returns the devices that are still here,
    /// stopped. For the main thread. What had come back before waits in the remote.
    pub fn dismantle(mut self) -> Vec<(NodeId, Box<dyn NodeDevice>)> {
        let mut all: Vec<_> = devices(std::mem::replace(&mut *self.stage, Stage::empty())).collect();
        while let Some(command) = self.commands.pop() {
            if let Command::Put(node, device) = command {
                all.push((node, device));
            }
        }
        all.iter_mut().for_each(|(_, device)| device.stop());
        all
    }

    fn bodies(&mut self, each: impl FnMut(&mut crate::stage::Body)) {
        self.stage.nodes.iter_mut().filter_map(|node| node.body.as_deref_mut()).for_each(each);
    }

    /// The song was started, stopped or moved, or its tempo changed. Also remembers this block for the next time.
    fn song_moved(&mut self, frames: usize, transport: &Transport) -> bool {
        let state = |t: &Transport| (t.playing, t.recording, t.tempo, t.time_signature, t.loop_range);
        let expected = std::mem::replace(&mut self.expected, transport.after(frames, self.settings.sample_rate));
        let jumped = (transport.position_beats - expected.position_beats).abs() > 1e-6;
        jumped || state(transport) != state(&expected)
    }

    /// There is room for one more thing to go back, besides all that is already bound to.
    fn can_give_back(&self) -> bool {
        self.returns.free() > self.changes + usize::from(self.next_stage.is_some())
    }

    fn give_back(&mut self, item: Return) {
        if let Err(item) = self.returns.push(item) {
            // Cannot happen, see `can_give_back`. If it does, losing memory is better than freeing it here.
            debug_assert!(false, "no room for what goes back");
            std::mem::forget(item);
        }
    }

    fn give_back_taps(&mut self) {
        let before = self.tools.taps.len();
        for i in (0..before).rev() {
            if self.tools.taps[i].is_closed() && self.can_give_back() {
                let tap = self.tools.taps.swap_remove(i);
                self.give_back(Return::Tap(tap));
            }
        }
        if self.tools.taps.len() < before {
            self.aim_taps();
        }
    }

    /// All that changes between two blocks.
    fn take_in(&mut self) {
        self.give_back_taps();
        self.make_due_changes();
        self.receive();
    }

    fn receive(&mut self) {
        // As many as there are now: the main thread may send more all the time.
        for _ in 0..self.commands.len() {
            if self.next_stage.is_some() || !self.can_give_back() {
                break;
            }
            // A node changes its device one at a time.
            if let Some(Command::Put(node, _) | Command::Take(node)) = self.commands.peek() {
                let body = self.stage.node(*node).and_then(|i| self.stage.nodes[i].body.as_ref());
                if body.is_some_and(|body| body.next.is_some()) {
                    break;
                }
            }
            let Some(command) = self.commands.pop() else { break };
            self.obey(command);
        }
    }

    fn obey(&mut self, command: Command) {
        // Before the first frame there is nothing that could click.
        let jump = self.now == 0;
        match command {
            Command::Stage(stage) => {
                if self.stage.begin_to_leave(&stage) && !jump {
                    if stage.other_master {
                        self.level.go(0.0);
                    }
                    self.next_stage = Some((self.now + u64::from(self.settings.ramp()), stage));
                } else {
                    self.change_stage(stage);
                }
            }
            Command::Put(node, device) => self.change_device(node, Change::Put(device)),
            Command::Take(node) => self.change_device(node, Change::Take),
            Command::Gain(key, gain) => self.set_wire(key, jump, |wire| wire.gain = gain),
            Command::Pan(key, pan) => self.set_wire(key, jump, |wire| wire.pan = pan),
            Command::CableMuted(key, muted) => {
                self.set_wire(key, jump, |wire| wire.muted = muted);
                if let Some(i) = self.stage.note_wire(key) {
                    self.stage.notes[i].muted = muted;
                }
            }
            Command::Muted(node, muted) => self.set_node(node, jump, |node| node.muted = muted),
            Command::Bypassed(node, bypassed) => self.set_node(node, jump, |node| node.bypassed = bypassed),
            Command::Level(level) => {
                self.level_wanted = if level.is_finite() { level } else { 0.0 };
                self.level.go_or_jump(self.level_wanted, jump);
            }
            Command::Tap(tap) => {
                // The remote counts them, so there is room.
                if self.tools.taps.len() < self.tools.taps.capacity() {
                    self.tools.taps.push(tap);
                    self.aim_taps();
                } else {
                    self.give_back(Return::Tap(tap));
                }
            }
        }
    }

    fn set_wire(&mut self, key: CableKey, jump: bool, set: impl FnOnce(&mut crate::stage::Wire)) {
        if let Some(i) = self.stage.wire(key) {
            set(&mut self.stage.wires[i]);
            self.stage.wires[i].aim(jump);
        }
    }

    fn set_node(&mut self, id: NodeId, jump: bool, set: impl FnOnce(&mut crate::stage::Node)) {
        if let Some(i) = self.stage.node(id) {
            set(&mut self.stage.nodes[i]);
            self.stage.nodes[i].aim(i == self.stage.master, jump);
        }
    }

    /// Turns the device of a node down, to have it change when it is silent. An empty node changes at once.
    fn change_device(&mut self, id: NodeId, change: Change) {
        let place = self.stage.node(id);
        let Some((i, body)) = place.and_then(|i| Some((i, self.stage.nodes[i].body.as_mut()?))) else {
            if let Change::Put(mut device) = change {
                device.stop();
                self.give_back(Return::Device(id, device));
            }
            return;
        };
        body.next = Some(change);
        body.due = self.now + u64::from(self.settings.ramp());
        self.changes += 1;
        if body.device.is_none() || self.now == 0 {
            self.finish_change(i);
        } else {
            self.stage.nodes[i].aim(i == self.stage.master, false);
        }
    }

    fn finish_change(&mut self, i: usize) {
        let node = &mut self.stage.nodes[i];
        let Some(body) = &mut node.body else { return };
        let Some(next) = body.next.take() else { return };
        self.changes -= 1;
        let old = body.device.take();
        if let Change::Put(device) = next {
            body.device = Some(device);
        }
        body.rest = 0;
        (body.failing, body.broken) = (false, false);
        body.meter.failing.store(false, Relaxed);
        node.aim(i == self.stage.master, self.now == 0);
        let id = node.id;
        // Nobody else will end the notes that the old one began.
        self.stage.notes.iter_mut().filter(|wire| wire.from == i).for_each(|wire| wire.end = true);
        if let Some(mut old) = old {
            old.stop();
            self.give_back(Return::Device(id, old));
        }
    }

    fn change_stage(&mut self, next: Box<Stage>) {
        let mut old = std::mem::replace(&mut self.stage, next);
        let jump = self.now == 0;
        self.stage.take_over(&mut old, jump);
        for body in old.nodes.iter_mut().filter_map(|node| node.body.as_deref_mut()) {
            if let Some(device) = &mut body.device {
                device.stop();
            }
            if let Some(next) = &mut body.next {
                self.changes -= 1;
                if let Change::Put(device) = next {
                    device.stop();
                }
            }
        }
        self.give_back(Return::Stage(old));
        self.level.go_or_jump(self.level_wanted, jump);
        self.aim_taps();
    }

    fn make_due_changes(&mut self) {
        let mut changed = false;
        if self.next_stage.as_ref().is_some_and(|(due, _)| *due <= self.now) {
            if let Some((_, stage)) = self.next_stage.take() {
                self.change_stage(stage);
                changed = true;
            }
        }
        if self.changes > 0 {
            for i in 0..self.stage.nodes.len() {
                let body = self.stage.nodes[i].body.as_ref();
                if body.is_some_and(|body| body.next.is_some() && body.due <= self.now) {
                    self.finish_change(i);
                    changed = true;
                }
            }
        }
        if changed {
            // What had to wait for this.
            self.receive();
        }
    }

    fn frames_until_change(&self) -> usize {
        let bodies = self.stage.nodes.iter().filter_map(|node| node.body.as_ref());
        let devices = bodies.filter(|body| self.changes > 0 && body.next.is_some()).map(|body| body.due);
        let due = devices.chain(self.next_stage.as_ref().map(|(due, _)| *due)).min();
        due.map_or(usize::MAX, |due| (due.saturating_sub(self.now) as usize).max(1))
    }

    /// Finds the places of all taps in the present stage.
    fn aim_taps(&mut self) {
        let stage = &mut *self.stage;
        stage.wires.iter_mut().for_each(|wire| wire.tapped = false);
        stage.notes.iter_mut().for_each(|wire| wire.tapped = false);
        stage.nodes.iter_mut().filter_map(|node| node.body.as_mut()).for_each(|body| body.tapped.fill(false));
        for tap in &mut self.tools.taps {
            tap.place = Place::Nowhere;
            match tap.point {
                TapPoint::Cable(key) => {
                    if let Some(i) = stage.wire(key) {
                        (stage.wires[i].tapped, tap.place) = (true, Place::Wire(i));
                    } else if let Some(i) = stage.note_wire(key) {
                        (stage.notes[i].tapped, tap.place) = (true, Place::NoteWire(i));
                    }
                }
                TapPoint::Output { node, port } => {
                    let port = usize::from(port);
                    let Some(i) = stage.node(node) else { continue };
                    if let Some(tapped) = stage.nodes[i].body.as_mut().and_then(|body| body.tapped.get_mut(port)) {
                        (*tapped, tap.place) = (true, Place::Output(i, port));
                    }
                }
            }
        }
    }
}
