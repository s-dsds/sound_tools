//! A plan with everything it needs to run. Made on the main thread, run on the audio thread, dropped on the main
//! thread.

use crate::levels::Levels;
use crate::meter::{NodeMeter, Peaks};
use crate::notes::NoteWire;
use crate::ramp::Ramp;
use crate::{AudioCable, CableKey, NodeDevice, NodeId, NodeSpec, NoteCable, Plan, Settings};
use plugin_host::{AudioBuffers, EventList, Transport};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::Duration;

pub(crate) struct Stage {
    /// In the order they run.
    pub nodes: Box<[Node]>,
    /// Those that end at the same node are next to each other.
    pub wires: Box<[Wire]>,
    pub notes: Box<[NoteWire]>,
    pub master: usize,
    node_at: Box<[(NodeId, usize)]>,
    wire_at: Box<[(CableKey, usize)]>,
    note_at: Box<[(CableKey, usize)]>,
    /// Cables of the stage before that are not in this one.
    pub gone_wires: Box<[usize]>,
    pub gone_notes: Box<[usize]>,
    pub other_master: bool,
    /// Which nodes may run at the same time.
    pub levels: Levels,
}

pub(crate) struct Node {
    pub id: NodeId,
    /// The cables that end here.
    pub wires: Range<usize>,
    pub notes: Range<usize>,
    pub muted: bool,
    pub bypassed: bool,
    /// The same node in the stage before.
    pub old: Option<usize>,
    /// None until it is taken over from the stage before, and there from then on.
    pub body: Option<Box<Body>>,
}

/// What stays with a node from one stage to the next.
pub(crate) struct Body {
    pub device: Option<Box<dyn NodeDevice>>,
    /// Comes at frame `due`, when the device that is here now is silent.
    pub next: Option<Change>,
    pub due: u64,
    pub inputs: AudioBuffers,
    pub outputs: AudioBuffers,
    pub arrived: Box<[Input]>,
    /// Of each output port in the present piece.
    pub peaks: Box<[[f32; 2]]>,
    /// From outside, for the present block.
    pub given: EventList,
    /// So many of these came in earlier blocks, while the stage with this node was waiting.
    pub early: usize,
    /// The node did not run yet.
    pub fresh: bool,
    /// What the device sent in the present block, and where the present piece begins in it.
    pub sent: EventList,
    pub sent_before: usize,
    /// The device, against nothing.
    pub present: Ramp,
    /// The first input instead of the device.
    pub dry: Ramp,
    /// Everything, for muting.
    pub open: Ramp,
    /// Frames since the device last had something to do.
    pub rest: u32,
    /// Where the song should be for this node when the next piece begins, if it was told so for itself in this one.
    pub song: Option<Transport>,
    pub failing: bool,
    /// Something in its sound was not a number.
    pub broken: bool,
    pub spent: Duration,
    /// For the main thread, from the present piece: what the device sent, and that it began to fail or to make
    /// what is not a number. Kept here until all nodes have run, so that the messages have one order.
    pub told: EventList,
    pub tell_failed: bool,
    pub tell_broken: bool,
    pub meter: Arc<NodeMeter>,
    /// Output ports with a tap.
    pub tapped: Box<[bool]>,
}

pub(crate) enum Change {
    Put(Box<dyn NodeDevice>),
    Take,
}

/// State of an input port.
#[derive(Clone, Copy)]
pub(crate) struct Input {
    /// Something arrived in the present piece.
    pub loud: bool,
    /// All of the buffer is zero.
    pub blank: bool,
    /// So much arrived that the sum may not be a number.
    pub huge: bool,
}

pub(crate) struct Wire {
    pub key: CableKey,
    pub from: usize,
    pub from_port: usize,
    pub to_port: usize,
    /// The same cable in the stage before.
    pub old: Option<usize>,
    pub gain: f32,
    pub pan: f32,
    pub muted: bool,
    pub leaving: bool,
    /// Left and right.
    pub gains: [Ramp; 2],
    pub meter: Arc<Peaks>,
    pub tapped: bool,
}

/// Meters by the names of what they measure. The main thread's copy, so that they last from stage to stage.
#[derive(Default)]
pub(crate) struct Meters {
    pub cables: HashMap<CableKey, Arc<Peaks>>,
    pub nodes: HashMap<NodeId, Arc<NodeMeter>>,
}

impl Meters {
    /// Has a meter for all of the plan and no more.
    pub fn follow(&mut self, plan: &Plan) {
        let audio = plan.audio.iter().map(|cable| cable.key);
        let notes = plan.notes.iter().map(|cable| cable.key);
        let keys = audio.chain(notes).chain(plan.loose.iter().copied());
        self.cables = keys.map(|key| (key, self.cables.get(&key).cloned().unwrap_or_default())).collect();
        let node = |spec: &NodeSpec| {
            let ports = usize::from(spec.audio_out);
            let same = self.nodes.get(&spec.id).filter(|meter| meter.outputs.len() == ports);
            (spec.id, same.cloned().unwrap_or_else(|| Arc::new(NodeMeter::new(ports))))
        };
        self.nodes = plan.nodes.iter().map(node).collect();
    }
}

impl Stage {
    pub fn empty() -> Self {
        Self {
            nodes: Box::default(),
            wires: Box::default(),
            notes: Box::default(),
            master: 0,
            node_at: Box::default(),
            wire_at: Box::default(),
            note_at: Box::default(),
            gone_wires: Box::default(),
            gone_notes: Box::default(),
            other_master: false,
            levels: Levels::default(),
        }
    }

    /// `before` is the plan that will run when this stage takes over.
    pub fn new(plan: &Plan, before: Option<&Plan>, meters: &Meters, settings: &Settings) -> Self {
        let place: HashMap<NodeId, usize> = plan.nodes.iter().enumerate().map(|(i, node)| (node.id, i)).collect();
        let (nodes_before, audio_before, notes_before) =
            before.map_or((&[][..], &[][..], &[][..]), |plan| (&plan.nodes, &plan.audio, &plan.notes));
        let same_audio = |cable: &AudioCable| audio_before.iter().position(|old| audio_ends(old) == audio_ends(cable));
        let same_notes = |cable: &NoteCable| notes_before.iter().position(|old| note_ends(old) == note_ends(cable));
        let length = settings.ramp();

        let node = |(i, spec): (usize, &NodeSpec)| {
            let old = nodes_before.iter().position(|old| old.id == spec.id);
            // With other ports it needs other buffers, but the rest goes on.
            let ports = |node: &NodeSpec| (node.audio_in, node.audio_out);
            let same_ports = old.is_some_and(|old| ports(&nodes_before[old]) == ports(spec));
            Node {
                id: spec.id,
                wires: range(plan.audio.iter().map(|cable| place[&cable.to]), i),
                notes: range(plan.notes.iter().map(|cable| place[&cable.to]), i),
                muted: spec.muted,
                bypassed: spec.bypassed,
                old,
                body: (!same_ports).then(|| Box::new(Body::new(spec, settings, meters.nodes[&spec.id].clone()))),
            }
        };
        let wire = |cable: &AudioCable| Wire {
            key: cable.key,
            from: place[&cable.from],
            from_port: cable.from_port.into(),
            to_port: cable.to_port.into(),
            old: same_audio(cable),
            gain: cable.gain,
            pan: cable.pan,
            muted: cable.muted,
            leaving: false,
            gains: [Ramp::still(0.0, length); 2],
            meter: meters.cables[&cable.key].clone(),
            tapped: false,
        };
        let note = |cable: &NoteCable| {
            NoteWire::new(cable, place[&cable.from], same_notes(cable), meters.cables[&cable.key].clone())
        };
        let nodes: Box<[Node]> = plan.nodes.iter().enumerate().map(node).collect();
        let wires: Box<[Wire]> = plan.audio.iter().map(wire).collect();
        let notes: Box<[NoteWire]> = plan.notes.iter().map(note).collect();
        let heard = nodes.iter().enumerate().flat_map(|(to, node)| {
            let sound = wires[node.wires.clone()].iter().map(|wire| wire.from);
            sound.chain(notes[node.notes.clone()].iter().map(|wire| wire.from)).map(move |from| (from, to))
        });
        Self {
            levels: Levels::new(nodes.len(), heard),
            master: place[&plan.master],
            node_at: sorted(nodes.iter().map(|node| node.id)),
            wire_at: sorted(wires.iter().map(|wire| wire.key)),
            note_at: sorted(notes.iter().map(|wire| wire.key)),
            gone_wires: missing(audio_before.len(), wires.iter().filter_map(|wire| wire.old).collect()),
            gone_notes: missing(notes_before.len(), notes.iter().filter_map(|wire| wire.old).collect()),
            other_master: before.is_some_and(|before| before.master != plan.master),
            nodes,
            wires,
            notes,
        }
    }

    pub fn node(&self, id: NodeId) -> Option<usize> {
        find(&self.node_at, id)
    }

    pub fn wire(&self, key: CableKey) -> Option<usize> {
        find(&self.wire_at, key)
    }

    pub fn note_wire(&self, key: CableKey) -> Option<usize> {
        find(&self.note_at, key)
    }

    /// Goes on where the stage before is. What is in both keeps its state; what is only in `old` stays there.
    pub fn take_over(&mut self, old: &mut Stage, jump: bool) {
        for (i, node) in self.nodes.iter_mut().enumerate() {
            let before = node.old.and_then(|old_index| old.nodes.get_mut(old_index)).map(|old| &mut old.body);
            if let Some(before) = before {
                match (&mut node.body, before) {
                    (Some(fresh), Some(before)) => fresh.take_over(before),
                    (body, before) => *body = before.take(),
                }
            }
            node.aim(i == self.master, jump);
        }
        for wire in &mut self.wires {
            if let Some(before) = wire.old.and_then(|old_index| old.wires.get(old_index)) {
                wire.gains = before.gains;
            }
            wire.aim(jump);
        }
        for wire in &mut self.notes {
            if let Some(before) = wire.old.and_then(|old_index| old.notes.get_mut(old_index)) {
                wire.take_over(before);
            }
        }
    }

    /// Begins to turn down what the next stage does not have. False if there is nothing to be heard of it.
    pub fn begin_to_leave(&mut self, next: &Stage) -> bool {
        let mut heard = false;
        for &gone in &next.gone_wires {
            if let Some(wire) = self.wires.get_mut(gone) {
                heard |= !wire.is_shut();
                wire.leaving = true;
                wire.aim(false);
            }
        }
        for &gone in &next.gone_notes {
            if let Some(wire) = self.notes.get_mut(gone) {
                heard |= wire.holds_notes();
                wire.leaving = true;
            }
        }
        heard || next.other_master
    }
}

impl Node {
    /// Sets off for the levels that its switches and its device ask for.
    pub fn aim(&mut self, is_master: bool, jump: bool) {
        let Some(body) = &mut self.body else { return };
        let has_device = body.device.is_some() && body.next.is_none();
        // The master without a device is a plain wire.
        let dry = self.bypassed || (is_master && !has_device);
        let level = |on: bool| if on { 1.0 } else { 0.0 };
        body.present.go_or_jump(level(has_device), jump);
        body.dry.go_or_jump(level(dry), jump);
        body.open.go_or_jump(level(!self.muted), jump);
    }
}

impl Body {
    fn new(spec: &NodeSpec, settings: &Settings, meter: Arc<NodeMeter>) -> Self {
        let (inputs, outputs) = (usize::from(spec.audio_in), usize::from(spec.audio_out));
        let ramp = |value| Ramp::still(value, settings.ramp());
        Self {
            device: None,
            next: None,
            due: 0,
            inputs: AudioBuffers::new(&vec![2; inputs], settings.max_frames),
            outputs: AudioBuffers::new(&vec![2; outputs], settings.max_frames),
            arrived: vec![Input { loud: false, blank: true, huge: false }; inputs].into(),
            peaks: vec![[0.0; 2]; outputs].into(),
            given: EventList::with_capacity(settings.events),
            early: 0,
            fresh: true,
            sent: EventList::with_capacity(settings.events),
            sent_before: 0,
            present: ramp(0.0),
            dry: ramp(f32::from(u8::from(spec.bypassed))),
            open: ramp(f32::from(u8::from(!spec.muted))),
            rest: 0,
            song: None,
            failing: false,
            broken: false,
            spent: Duration::ZERO,
            told: EventList::with_capacity(settings.events),
            tell_failed: false,
            tell_broken: false,
            meter,
            tapped: vec![false; outputs].into(),
        }
    }

    /// Everything but the buffers and what goes with them.
    fn take_over(&mut self, old: &mut Self) {
        self.device = old.device.take();
        self.next = old.next.take();
        self.due = old.due;
        (self.early, self.fresh) = (old.early, old.fresh);
        std::mem::swap(&mut self.given, &mut old.given);
        std::mem::swap(&mut self.sent, &mut old.sent);
        (self.present, self.dry, self.open) = (old.present, old.dry, old.open);
        (self.failing, self.broken, self.spent) = (old.failing, old.broken, old.spent);
        self.meter.failing.store(self.failing, Relaxed);
    }
}

impl Wire {
    pub fn aim(&mut self, jump: bool) {
        let shut = self.muted || self.leaving || !self.gain.is_finite();
        let gain = if shut { 0.0 } else { self.gain };
        let pan = if self.pan.is_nan() { 0.0 } else { self.pan.clamp(-1.0, 1.0) };
        let sides = [gain * (1.0 - pan).min(1.0), gain * (1.0 + pan).min(1.0)];
        self.gains.iter_mut().zip(sides).for_each(|(ramp, side)| ramp.go_or_jump(side, jump));
    }

    pub fn is_shut(&self) -> bool {
        self.gains.iter().all(|gain| gain.rests_at(0.0))
    }
}

/// What makes two cables the same one. If any of it is different, the old one is taken out and a new one put in.
fn audio_ends(cable: &AudioCable) -> (CableKey, NodeId, u16, NodeId, u16) {
    (cable.key, cable.from, cable.from_port, cable.to, cable.to_port)
}

fn note_ends(cable: &NoteCable) -> (CableKey, NodeId, u16, NodeId, u16) {
    (cable.key, cable.from, cable.from_port, cable.to, cable.to_port)
}

/// Where in a sorted list this number is.
fn range(numbers: impl Iterator<Item = usize> + Clone, number: usize) -> Range<usize> {
    let start = numbers.clone().take_while(|other| *other < number).count();
    start..start + numbers.filter(|other| *other == number).count()
}

fn missing(count: usize, there: Vec<usize>) -> Box<[usize]> {
    (0..count).filter(|i| !there.contains(i)).collect()
}

fn sorted<K: Ord + Copy>(names: impl Iterator<Item = K>) -> Box<[(K, usize)]> {
    let mut places: Box<[(K, usize)]> = names.zip(0..).collect();
    places.sort();
    places
}

fn find<K: Ord + Copy>(places: &[(K, usize)], name: K) -> Option<usize> {
    places.binary_search_by_key(&name, |place| place.0).ok().map(|at| places[at].1)
}
