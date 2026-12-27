//! One run through all nodes, for a piece of a block in which nothing changes.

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

/// What the nodes use one after the other.
pub(crate) struct Tools {
    /// The events for the device that runs now, and those it sends.
    pub todo: EventList,
    pub said: EventList,
    pub scratch: [Box<[f32]>; 2],
    pub taps: Vec<Box<TapWriter>>,
    pub messages: Writer<Message>,
    pub shared: Arc<Shared>,
}

impl Tools {
    fn tell(&mut self, message: Message) {
        if self.messages.push(message).is_err() {
            self.shared.lost_messages.fetch_add(1, Relaxed);
        }
    }
}

pub(crate) fn run(stage: &mut Stage, level: &mut Ramp, piece: &Piece, tools: &mut Tools) {
    let Stage { nodes, wires, notes, master, .. } = stage;
    let mut clock = Instant::now();
    for i in 0..nodes.len() {
        let (before, rest) = nodes.split_at_mut(i);
        let node = &mut rest[0];
        let Some(body) = node.body.as_deref_mut() else { continue };
        sum(body, before, wires, node.wires.clone(), piece, tools);
        let song = gather(body, before, notes, node.notes.clone(), piece, tools);
        play(node.id, body, &song, piece, tools);
        shape(body, (i == *master).then_some(&mut *level), piece.frames);
        for (port, peaks) in body.peaks.iter().enumerate() {
            body.meter.outputs[port].see(*peaks);
            if body.tapped[port] {
                let [left, right] = [0, 1].map(|channel| &body.outputs.channel(port, channel)[..piece.frames]);
                feed(&mut tools.taps, Place::Output(i, port), piece.now, left, right);
            }
        }
        let done = Instant::now();
        body.spent += done.saturating_duration_since(clock);
        clock = done;
    }
    tools.taps.iter_mut().for_each(|tap| tap.close_piece(piece.now, piece.frames));
}

/// Fills the inputs of a node from its cables.
fn sum(body: &mut Body, before: &[Node], wires: &mut [Wire], range: std::ops::Range<usize>, piece: &Piece, tools: &mut Tools) {
    let frames = piece.frames;
    body.arrived.iter_mut().for_each(|input| (input.loud, input.huge) = (false, false));
    let inputs = body.inputs.ports_mut();
    for i in range {
        let wire = &mut wires[i];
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
                let alone = &mut tools.scratch[channel][..frames];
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
            let [left, right] = &tools.scratch;
            feed(&mut tools.taps, Place::Wire(i), piece.now, &left[..frames], &right[..frames]);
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

/// Collects the events of the piece in `tools.todo`, and returns where the song is for this node.
fn gather(
    body: &mut Body, before: &[Node], notes: &mut [NoteWire], range: std::ops::Range<usize>, piece: &Piece, tools: &mut Tools,
) -> Transport {
    let Tools { todo, taps, .. } = tools;
    todo.clear();
    let mut song = piece.song;
    let mut song_frame = None;
    // Notes that end because of a change come first: a new one at the same frame must not end with them.
    for i in range.clone() {
        let wire = &mut notes[i];
        let source = before.get(wire.from);
        let shut = wire.muted || wire.leaving || source.is_none_or(|node| node.muted);
        let failing = source.and_then(|node| node.body.as_ref()).is_none_or(|body| body.failing);
        if wire.holds_notes() && (shut || failing || wire.end) {
            let tapped = wire.tapped;
            wire.end_notes(|event| {
                todo.push(event);
                if tapped {
                    feed_note(taps, Place::NoteWire(i), piece.now, &event);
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
        if early || frame < piece.at {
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
    for i in range {
        let wire = &mut notes[i];
        let Some(node) = before.get(wire.from).filter(|node| !node.muted && !wire.muted && !wire.leaving) else { continue };
        let Some(source) = node.body.as_deref() else { continue };
        let tapped = wire.tapped;
        for event in &source.sent[source.sent_before.min(source.sent.len())..] {
            let event = Event { frame: event.frame - piece.at as u32, ..*event };
            wire.carry(&event, |event| {
                todo.push(event);
                if tapped {
                    feed_note(taps, Place::NoteWire(i), piece.now, &event);
                }
            });
        }
    }
    todo.sort();
    if todo.lost() > 0 {
        tools.shared.lost_events.fetch_add(todo.lost() as u64, Relaxed);
    }
    song
}

/// Has the device make its sound, and keeps what it sends.
fn play(id: NodeId, body: &mut Body, song: &Transport, piece: &Piece, tools: &mut Tools) {
    let frames = piece.frames;
    body.sent_before = body.sent.len();
    let idle = tools.todo.is_empty() && !body.arrived.iter().any(|input| input.loud);
    let rested = piece.settings.sleep && body.rest >= REST && idle && !piece.moved;
    let device = body.device.as_mut().filter(|device| !rested || device.wants_process());
    let Some(device) = device else {
        body.outputs.ports_mut().iter_mut().flat_map(|port| port.iter_mut()).for_each(|channel| channel[..frames].fill(0.0));
        body.peaks.fill([0.0; 2]);
        return;
    };
    tools.said.clear();
    let mut block = Block {
        frames,
        steady_time: piece.now,
        transport: song,
        inputs: body.inputs.ports(),
        outputs: body.outputs.ports_mut(),
        events: &tools.todo,
        events_out: &mut tools.said,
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
        if failed {
            tools.tell(Message::Failed { node: id, time: piece.now });
        }
    }
    if broken && !body.broken {
        body.broken = true;
        tools.tell(Message::NotFinite { node: id, time: piece.now });
    }
    listen(id, body, piece, tools);
}

/// Keeps what the device sent for the cables, and tells the main thread what is for it.
fn listen(id: NodeId, body: &mut Body, piece: &Piece, tools: &mut Tools) {
    let lost = tools.said.lost();
    if lost > 0 {
        tools.shared.lost_events.fetch_add(lost as u64, Relaxed);
    }
    for i in 0..tools.said.len() {
        let event = tools.said[i];
        let frame = (event.frame as usize).min(piece.frames - 1);
        body.sent.push(Event { frame: (piece.at + frame) as u32, ..event });
        if let EventKind::ParamValue { .. }
        | EventKind::ParamGestureBegin { .. }
        | EventKind::ParamGestureEnd { .. }
        | EventKind::NoteEnd { .. } = event.kind
        {
            tools.tell(Message::Event { node: id, time: piece.now + frame as u64, kind: event.kind });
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
