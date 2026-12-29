//! One run through all nodes, for a piece of a block in which nothing changes.

use crate::crew::Crew;
use crate::meter::Shared;
use crate::mix;
use crate::notes::NoteWire;
use crate::ramp::Ramp;
use crate::remote::Message;
use crate::ring::Writer;
use crate::stage::{Body, Node, Stage, Wire};
use crate::tap::{feed, feed_note, Place, TapWriter};
use crate::{NodeId, Settings};
use plugin_host::{Block, Event, EventKind, EventList, Status, Transport};
use std::marker::PhantomData;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::Instant;

/// A device that may sleep is left out after this many frames in which it had nothing to do and made no sound.
const REST: u32 = 2048;
/// Sums of what is lower than this are finite, however many cables there are.
const HUGE: f32 = 1e30;

pub(crate) struct Piece<'a> {
    /// Its first frame in the block.
    pub at: usize,
    pub frames: usize,
    /// The block ends with it.
    pub last: bool,
    /// Frames since the start.
    pub now: u64,
    /// Where the song is at the first frame.
    pub song: Transport,
    /// Somebody touched the song right before.
    pub moved: bool,
    pub settings: &'a Settings,
}

/// What a thread needs while it runs a node. Each thread has its own, and nothing in it lasts from node to node.
pub(crate) struct Bench {
    /// The events for the device that runs now, and those it sends.
    todo: EventList,
    said: EventList,
    scratch: [Box<[f32]>; 2],
}

impl Bench {
    pub fn new(settings: &Settings) -> Self {
        Self {
            todo: EventList::with_capacity(4 * settings.events),
            said: EventList::with_capacity(settings.events),
            scratch: [(); 2].map(|_| vec![0.0; settings.max_frames].into()),
        }
    }
}

/// What the graph runs its nodes with.
pub(crate) struct Tools {
    /// The audio thread's own.
    pub bench: Bench,
    pub taps: Vec<Box<TapWriter>>,
    pub messages: Writer<Message>,
    pub shared: Arc<Shared>,
    /// The other threads, if the settings ask for any.
    pub crew: Option<Crew>,
}

/// A stage while its nodes run, as every thread sees it that runs some of them.
///
/// The rule behind every `unsafe` here: the thread that runs node `i` is alone with node `i`, with the wires and note
/// wires in that node's ranges, with the taps at these places and, at the master, with the level. Of all other nodes
/// it only reads those its cables come from, and of them what they made in this piece: sound, events and switches,
/// never the device, which is for one thread at a time. They have run, and nobody changes them before the piece is
/// over. The audio thread sees to that: it runs the nodes one by one in the order of the plan, or gives out one level
/// at a time, whose nodes do not listen to each other, and waits until all have left it.
pub(crate) struct Scene<'a> {
    nodes: *mut Node,
    count: usize,
    wires: *mut Wire,
    notes: *mut NoteWire,
    master: usize,
    level: *mut Ramp,
    taps: &'a [Box<TapWriter>],
    shared: &'a Shared,
    piece: &'a Piece<'a>,
}

// SAFETY: the pointers stand for the stage and the level, which the scene has borrowed for itself as long as it
// lives. Which thread may use which part of them is the rule above; the rest is shared data that any thread may read.
unsafe impl Sync for Scene<'_> {}

/// The nodes that come before one in the plan, to read from.
struct Before<'a> {
    nodes: *const Node,
    count: usize,
    stage: PhantomData<&'a Node>,
}

impl<'a> Before<'a> {
    fn get(&self, node: usize) -> Option<&'a Node> {
        // SAFETY: within the nodes of the stage; whoever made this says that nobody changes them (see `Scene::before`).
        (node < self.count).then(|| unsafe { &*self.nodes.add(node) })
    }
}

impl Scene<'_> {
    /// # Safety
    /// For the thread that runs node `i`, which only asks for nodes its cables come from, and as long as it runs it.
    unsafe fn before(&self, i: usize) -> Before<'_> {
        // The sources of a node come before it in the plan, so this leaves out the node itself.
        Before { nodes: self.nodes, count: i.min(self.count), stage: PhantomData }
    }

    /// How many of these nodes have a device that is not asleep: only they are worth another thread.
    ///
    /// # Safety
    /// For the audio thread while no node runs.
    unsafe fn awake(&self, nodes: &[usize]) -> usize {
        let may_sleep = self.piece.settings.sleep && !self.piece.moved;
        let awake = |node: &&usize| {
            // SAFETY: a place in the stage, which nobody else looks at between two levels.
            let body = unsafe { (*self.nodes.add(**node)).body.as_deref() };
            body.is_some_and(|body| body.device.is_some() && !(may_sleep && body.rest >= REST))
        };
        nodes.iter().filter(awake).count()
    }
}

pub(crate) fn run(stage: &mut Stage, level: &mut Ramp, piece: &Piece, tools: &mut Tools) {
    let Tools { bench, taps, messages, shared, crew } = tools;
    let Stage { nodes, wires, notes, master, levels, .. } = stage;
    let scene = Scene {
        nodes: nodes.as_mut_ptr(),
        count: nodes.len(),
        wires: wires.as_mut_ptr(),
        notes: notes.as_mut_ptr(),
        master: *master,
        level,
        taps,
        shared,
        piece,
    };
    let mut clock = Instant::now();
    match crew {
        // SAFETY: one node at a time and in the order of the plan, in which every node comes after its sources.
        None => (0..scene.count).for_each(|i| unsafe { run_node(&scene, i, bench, &mut clock) }),
        Some(crew) => {
            for level in levels.each() {
                // SAFETY: between two levels no node runs.
                let awake = unsafe { scene.awake(level) };
                if awake > 1 {
                    // SAFETY: the nodes of a level do not listen to each other, and the levels below have run.
                    unsafe { crew.share(&scene, level, awake - 1, bench, &mut clock) };
                } else {
                    // SAFETY: one node at a time; the levels come in order, so every source has run.
                    level.iter().for_each(|&i| unsafe { run_node(&scene, i, bench, &mut clock) });
                }
            }
        }
    }
    for node in nodes.iter_mut() {
        let Some(body) = node.body.as_deref_mut() else { continue };
        tell(node.id, body, piece, messages, shared);
    }
    taps.iter_mut().for_each(|tap| tap.close_piece(piece.now, piece.frames));
}

/// Runs one node for the piece.
///
/// # Safety
/// By the rule of [`Scene`]: the nodes that `i` listens to have run in this piece, and until this returns nobody else
/// runs `i`, or any node that listens to `i` or that `i` listens to.
pub(crate) unsafe fn run_node(scene: &Scene, i: usize, bench: &mut Bench, clock: &mut Instant) {
    debug_assert!(i < scene.count);
    // SAFETY: a place in the stage, and by the caller's promise this thread is alone with the node.
    let node = unsafe { &mut *scene.nodes.add(i) };
    let Some(body) = node.body.as_deref_mut() else { return };
    // SAFETY: the ranges of a node lie in the tables of its stage. Those of two nodes do not overlap, and they are
    // only for whoever runs the node.
    let (wires, notes) = unsafe {
        let wires = std::slice::from_raw_parts_mut(scene.wires.add(node.wires.start), node.wires.len());
        (wires, std::slice::from_raw_parts_mut(scene.notes.add(node.notes.start), node.notes.len()))
    };
    // SAFETY: this thread runs `i`; `sum` and `gather` ask for the sources of these wires and no other node.
    let before = unsafe { scene.before(i) };
    sum(body, &before, wires, node.wires.start, scene, bench);
    let (song, moved) = gather(body, &before, notes, node.notes.start, scene, bench);
    play(body, &song, moved, scene, bench);
    // SAFETY: only whoever runs the master takes the level.
    let level = (i == scene.master).then(|| unsafe { &mut *scene.level });
    shape(body, level, scene.piece.frames);
    for (port, peaks) in body.peaks.iter().enumerate() {
        body.meter.outputs[port].see(*peaks);
        if body.tapped[port] {
            let [left, right] = [0, 1].map(|channel| &body.outputs.channel(port, channel)[..scene.piece.frames]);
            // SAFETY: an output of the node that this thread runs.
            unsafe { feed(scene.taps, Place::Output(i, port), scene.piece.now, left, right) };
        }
    }
    let done = Instant::now();
    body.spent += done.saturating_duration_since(*clock);
    *clock = done;
}

/// Tells the main thread what a node found in this piece. After all nodes have run, node by node, so that the
/// messages come in the same order however the nodes were shared out.
fn tell(id: NodeId, body: &mut Body, piece: &Piece, messages: &mut Writer<Message>, shared: &Shared) {
    if !body.tell_failed && !body.tell_broken && body.told.is_empty() {
        return;
    }
    let mut tell = |message: Message| {
        if messages.push(message).is_err() {
            shared.lost_messages.fetch_add(1, Relaxed);
        }
    };
    if std::mem::take(&mut body.tell_failed) {
        tell(Message::Failed { node: id, time: piece.now });
    }
    if std::mem::take(&mut body.tell_broken) {
        tell(Message::NotFinite { node: id, time: piece.now });
    }
    for event in body.told.iter() {
        tell(Message::Event { node: id, time: piece.now + u64::from(event.frame), kind: event.kind });
    }
    body.told.clear();
}

/// Fills the inputs of a node from its cables.
/// `wires` are those that end here, the first of which is number `first_wire` in the stage.
fn sum(body: &mut Body, before: &Before, wires: &mut [Wire], first_wire: usize, scene: &Scene, bench: &mut Bench) {
    let (piece, frames) = (scene.piece, scene.piece.frames);
    body.arrived.iter_mut().for_each(|input| (input.loud, input.huge) = (false, false));
    let inputs = body.inputs.ports_mut();
    for (i, wire) in wires.iter_mut().enumerate() {
        let source = before.get(wire.from).and_then(|node| node.body.as_deref());
        let Some(source) = source.filter(|source| source.peaks[wire.from_port] != [0.0; 2] && !wire.is_shut()) else {
            wire.gains.iter_mut().for_each(|gain| gain.skip(frames));
            continue;
        };
        let first = !std::mem::replace(&mut body.arrived[wire.to_port].loud, true);
        let mut peaks = [0.0; 2];
        for channel in 0..2 {
            let from = &source.outputs.channel(wire.from_port, channel)[..frames];
            let into = &mut inputs[wire.to_port][channel][..frames];
            let gain = &mut wire.gains[channel];
            let mut add = |into: &mut [f32], first| match gain.rests() {
                true => mix::add(into, from, gain.value(), first),
                false => mix::add_moving(into, from, gain, first),
            };
            peaks[channel] = if wire.tapped {
                // Seen for itself, before it is lost in the sum.
                let alone = &mut bench.scratch[channel][..frames];
                let peak = add(&mut *alone, true);
                mix::add(into, alone, 1.0, first);
                peak
            } else {
                add(into, first)
            };
        }
        body.arrived[wire.to_port].huge |= !peaks.iter().all(|peak| *peak < HUGE);
        wire.meter.see(peaks);
        if wire.tapped {
            let [left, right] = &bench.scratch;
            // SAFETY: a wire that ends at the node this thread runs.
            unsafe { feed(scene.taps, Place::Wire(first_wire + i), piece.now, &left[..frames], &right[..frames]) };
        }
    }
    for (port, input) in body.arrived.iter_mut().enumerate() {
        if !input.loud && !input.blank {
            inputs[port].iter_mut().for_each(|channel| channel.fill(0.0));
        }
        if input.huge {
            for channel in inputs[port].iter_mut() {
                mix::clean(&mut channel[..frames]);
            }
        }
        input.blank = !input.loud;
    }
}

/// Collects the events of the piece in `bench.todo`, and returns where the song is for this node, and whether somebody
/// touched it right before. A node may be told for itself where the song is, by an event. `notes` are the note wires that end here, the first of which is number `first_wire` in the stage.
fn gather(
    body: &mut Body, before: &Before, notes: &mut [NoteWire], first_wire: usize, scene: &Scene, bench: &mut Bench,
) -> (Transport, bool) {
    let (piece, taps, todo) = (scene.piece, scene.taps, &mut bench.todo);
    todo.clear();
    let mut song = piece.song;
    let mut song_frame = None;
    // Notes that end because of a change come first: a new one at the same frame must not end with them.
    for (i, wire) in notes.iter_mut().enumerate() {
        let source = before.get(wire.from);
        let shut = wire.muted || wire.leaving || source.is_none_or(|node| node.muted);
        let failing = source.and_then(|node| node.body.as_ref()).is_none_or(|body| body.failing);
        if wire.holds_notes() && (shut || failing || wire.end) {
            let tapped = wire.tapped;
            wire.end_notes(|event| {
                todo.push(event);
                if tapped {
                    // SAFETY: a note wire that ends at the node this thread runs.
                    unsafe { feed_note(taps, Place::NoteWire(first_wire + i), piece.now, &event) };
                }
            });
        }
        wire.end = false;
    }
    let first = std::mem::take(&mut body.fresh);
    for (i, event) in body.given.iter().enumerate() {
        let frame = event.frame as usize;
        // From a block before this one, when the node was still to come.
        let early = i < body.early;
        let tells = matches!(event.kind, EventKind::Transport(_));
        if early || frame < piece.at || tells && frame == piece.at {
            if let EventKind::Transport(moved) = event.kind {
                // Went to an earlier piece; but it may have moved the song.
                if !early && song_frame.is_none_or(|last| last <= frame) {
                    song_frame = Some(frame);
                    song = moved.after(piece.at - frame, piece.settings.sample_rate);
                }
            } else if first {
                todo.push(Event { frame: 0, ..*event });
            }
        } else if frame < piece.at + piece.frames || piece.last {
            todo.push(Event { frame: (frame - piece.at).min(piece.frames - 1) as u32, ..*event });
        }
    }
    for (i, wire) in notes.iter_mut().enumerate() {
        let Some(node) = before.get(wire.from).filter(|node| !node.muted && !wire.muted && !wire.leaving) else { continue };
        let Some(source) = node.body.as_deref() else { continue };
        let tapped = wire.tapped;
        for event in &source.sent[source.sent_before.min(source.sent.len())..] {
            let event = Event { frame: event.frame - piece.at as u32, ..*event };
            wire.carry(&event, |event| {
                todo.push(event);
                if tapped {
                    // SAFETY: as above.
                    unsafe { feed_note(taps, Place::NoteWire(first_wire + i), piece.now, &event) };
                }
            });
        }
    }
    todo.sort();
    let rate = piece.settings.sample_rate;
    let own = song_frame.is_some();
    let moved = if own { body.song.is_none_or(|expected| !song.goes_on_from(&expected)) } else { piece.moved };
    let told = todo.iter().rev().find_map(|event| match event.kind {
        EventKind::Transport(song) => Some(song.after(piece.frames - event.frame as usize, rate)),
        _ => None,
    });
    body.song = told.or_else(|| own.then(|| song.after(piece.frames, rate)));
    if todo.lost() > 0 {
        scene.shared.lost_events.fetch_add(todo.lost() as u64, Relaxed);
    }
    (song, moved)
}

/// Has the device make its sound, and keeps what it sends.
fn play(body: &mut Body, song: &Transport, moved: bool, scene: &Scene, bench: &mut Bench) {
    let (piece, frames) = (scene.piece, scene.piece.frames);
    body.sent_before = body.sent.len();
    let idle = bench.todo.is_empty() && !body.arrived.iter().any(|input| input.loud);
    let rested = piece.settings.sleep && body.rest >= REST && idle && !moved;
    let device = body.device.as_mut().filter(|device| !rested || device.wants_process());
    let Some(device) = device else {
        body.outputs.ports_mut().iter_mut().flat_map(|port| port.iter_mut()).for_each(|channel| channel[..frames].fill(0.0));
        body.peaks.fill([0.0; 2]);
        return;
    };
    bench.said.clear();
    let mut block = Block {
        frames,
        steady_time: piece.now,
        transport: song,
        inputs: body.inputs.ports(),
        outputs: body.outputs.ports_mut(),
        events: &bench.todo,
        events_out: &mut bench.said,
    };
    let status = device.process(&mut block);
    let failed = status == Status::Failed;
    if failed {
        block.silence();
    }
    let mut broken = false;
    for (port, peaks) in body.outputs.ports_mut().iter_mut().zip(&mut body.peaks) {
        for (channel, peak) in port.iter_mut().zip(peaks) {
            let (highest, wrong) = mix::clean(&mut channel[..frames]);
            *peak = highest;
            broken |= wrong;
        }
    }
    let resting = status == Status::Sleep && idle && body.peaks.iter().all(|peaks| *peaks == [0.0; 2]);
    body.rest = if resting { body.rest.saturating_add(frames as u32) } else { 0 };
    if failed != body.failing {
        body.failing = failed;
        body.meter.failing.store(failed, Relaxed);
        body.tell_failed = failed;
    }
    if broken && !body.broken {
        (body.broken, body.tell_broken) = (true, true);
    }
    listen(body, scene, &bench.said);
}

/// Keeps what the device sent: for the cables, and for the main thread what is for it.
fn listen(body: &mut Body, scene: &Scene, said: &EventList) {
    let piece = scene.piece;
    if said.lost() > 0 {
        scene.shared.lost_events.fetch_add(said.lost() as u64, Relaxed);
    }
    for event in said.iter() {
        let frame = (event.frame as usize).min(piece.frames - 1);
        body.sent.push(Event { frame: (piece.at + frame) as u32, ..*event });
        if let EventKind::ParamValue { .. }
        | EventKind::ParamGestureBegin { .. }
        | EventKind::ParamGestureEnd { .. }
        | EventKind::NoteEnd { .. } = event.kind
        {
            // As many fit as the device can say in a piece.
            body.told.push(Event { frame: frame as u32, ..*event });
        }
    }
}

/// Applies the switches of the node to its outputs, and the level if it is the master.
fn shape(body: &mut Body, level: Option<&mut Ramp>, frames: usize) {
    let Body { inputs, outputs, present, dry, open, peaks, .. } = body;
    let as_it_is = present.rests_at(1.0) && dry.rests_at(0.0) && open.rests_at(1.0);
    let straight_through = dry.rests_at(1.0) && open.rests_at(1.0);
    if !as_it_is {
        for (port, channels) in outputs.ports_mut().iter_mut().enumerate() {
            for (channel, out) in channels.iter_mut().enumerate() {
                let out = &mut out[..frames];
                let (mut present, mut dry, mut open) = (*present, *dry, *open);
                match inputs.ports().first().filter(|_| port == 0) {
                    _ if open.rests_at(0.0) => out.fill(0.0),
                    Some(input) if straight_through => out.copy_from_slice(&input[channel][..frames]),
                    Some(input) => {
                        for (out, input) in out.iter_mut().zip(input[channel]) {
                            let dry = dry.next();
                            *out = (*out * present.next() * (1.0 - dry) + input * dry) * open.next();
                        }
                    }
                    None => out.iter_mut().for_each(|out| *out *= present.next() * (1.0 - dry.next()) * open.next()),
                }
                peaks[port][channel] = mix::peak(out);
            }
        }
        [present, dry, open].into_iter().for_each(|ramp| ramp.skip(frames));
    }
    let Some(level) = level else { return };
    if !level.rests_at(1.0) {
        for (channel, out) in outputs.ports_mut()[0].iter_mut().enumerate() {
            let mut level = *level;
            let out = &mut out[..frames];
            out.iter_mut().for_each(|out| *out *= level.next());
            (peaks[0][channel], _) = mix::clean(out);
        }
        level.skip(frames);
    }
}
