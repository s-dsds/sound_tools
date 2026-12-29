//! Plugins that are late: they need some time from what goes in to what comes out, and say how much. All that is heard
//! together has to be late by the same amount, or drums that go through a limiter come after the bass that does not.
//!
//! So a cable that brings its sound to a machine earlier than the others there gets a [`Delay`]. And what the song has
//! to say to a machine whose sound arrives late waits for that sound in [`Waiting`]: notes, values, and where the song is.
//! Notes that reach such a machine over a cable wait in a [`NoteDelay`] there.

use crate::plumbing::is_played;
use crate::songs::Songs;
use crate::wiring::Lateness;
use hum_graph::{Graph, NodeDevice, NodeId};
use hum_song::CableId;
use plugin_host::{Block, Device, Event, EventKind, Status};
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

/// What a plugin says beyond this is not believed.
pub(crate) const LATEST: u32 = 1 << 17;
/// Every delay has room for so many frames, so that it need not be made anew whenever a plugin takes longer.
const SPARE: u32 = 4096;
/// Events that can wait for one node. An envelope sends one every 64 frames.
const ROOM: usize = 1024;

/// Stereo in, the same out, some frames later. How many is told by the main thread, and may change at any time: then the
/// sound goes over from one place in the ring to the other, and never stops.
pub(crate) struct Delay {
    ring: Box<[[f32; 2]]>,
    /// Where the next frame goes.
    at: usize,
    /// Frames of silence that went in since the last sound.
    quiet: usize,
    /// So many frames of the ring are what went in, or the silence before all sound.
    filled: usize,
    wanted: Arc<AtomicU32>,
    wait: usize,
    /// The wait before this one, and how many frames of the way from there are left.
    before: usize,
    left: usize,
    ramp: usize,
}

impl Delay {
    /// Has the wait that is wanted now from its first frame on. `room` is the longest that can be wanted.
    pub fn new(wanted: Arc<AtomicU32>, room: u32, ramp: usize) -> Self {
        let ring = vec![[0.0; 2]; room as usize + 1].into_boxed_slice();
        let wait = (wanted.load(Relaxed) as usize).min(room as usize);
        Self { at: 0, quiet: ring.len(), filled: ring.len(), wanted, wait, before: 0, left: 0, ramp: ramp.max(1), ring }
    }

    /// For a place where sound goes through already: that is let through as it comes until there is enough to go over to.
    pub fn joining(wanted: Arc<AtomicU32>, room: u32, ramp: usize) -> Self {
        Self { quiet: 0, filled: 0, wait: 0, ..Self::new(wanted, room, ramp) }
    }

    /// What came in so many frames before the last one.
    fn back(&self, frames: usize) -> [f32; 2] {
        let after = self.at.checked_sub(1 + frames);
        self.ring[after.unwrap_or_else(|| self.at + self.ring.len() - 1 - frames)]
    }

    fn next(&mut self, now: [f32; 2], wanted: usize) -> [f32; 2] {
        self.ring[self.at] = now;
        self.at = if self.at + 1 == self.ring.len() { 0 } else { self.at + 1 };
        self.filled = (self.filled + 1).min(self.ring.len());
        self.quiet = if now == [0.0; 2] { (self.quiet + 1).min(self.ring.len()) } else { 0 };
        if self.left == 0 && self.wait != wanted {
            if self.quiet >= self.filled.max(self.ramp) || self.quiet > self.wait.max(wanted).max(self.ramp) {
                // From silence to silence. A single frame of it is none: a wave may go through zero.
                self.wait = wanted;
            } else if self.filled > wanted {
                (self.before, self.wait, self.left) = (self.wait, wanted, self.ramp);
            }
        }
        let new = self.back(self.wait);
        if self.left == 0 {
            return new;
        }
        self.left -= 1;
        let (old, part) = (self.back(self.before), self.left as f32 / self.ramp as f32);
        [0, 1].map(|side| new[side] + (old[side] - new[side]) * part)
    }
}

impl Device for Delay {
    fn process(&mut self, block: &mut Block) -> Status {
        let Block { inputs, outputs, frames, .. } = block;
        let (Some([left, right, ..]), Some([out_left, out_right, ..])) = (inputs.first(), outputs.first_mut()) else {
            return Status::Sleep;
        };
        let wanted = (self.wanted.load(Relaxed) as usize).min(self.ring.len() - 1);
        for frame in 0..*frames {
            [out_left[frame], out_right[frame]] = self.next([left[frame], right[frame]], wanted);
        }
        // Only when there is nothing in the ring any more: a longer wait would find it there.
        if self.quiet >= self.ring.len() - 1 { Status::Sleep } else { Status::Continue }
    }

    fn reset(&mut self) {
        self.ring.fill([0.0; 2]);
        (self.quiet, self.filled, self.left) = (self.ring.len(), self.ring.len(), 0);
        self.wait = (self.wanted.load(Relaxed) as usize).min(self.ring.len() - 1);
    }
}

impl NodeDevice for Delay {}

/// Passes notes on some frames later, in their order.
pub(crate) struct NoteDelay {
    wanted: Arc<AtomicU32>,
    /// With the frame at which each is due.
    events: VecDeque<(u64, Event)>,
}

impl NoteDelay {
    pub fn new(wanted: Arc<AtomicU32>) -> Self {
        Self { wanted, events: VecDeque::with_capacity(ROOM) }
    }
}

impl Device for NoteDelay {
    fn process(&mut self, block: &mut Block) -> Status {
        let (now, wait) = (block.steady_time, u64::from(self.wanted.load(Relaxed)));
        for event in block.events.iter().filter(|event| is_played(&event.kind)) {
            if self.events.len() == ROOM {
                // As in [`Waiting::send`].
                if let Some((_, event)) = self.events.pop_front() {
                    block.events_out.push(Event { frame: 0, ..event });
                }
            }
            // A wait that has become shorter does not let the end of a note overtake its beginning.
            let before = self.events.back().map_or(0, |(due, _)| *due);
            self.events.push_back(((now + u64::from(event.frame) + wait).max(before), *event));
        }
        while let Some((due, event)) = self.events.front().filter(|(due, _)| *due < now + block.frames as u64) {
            block.events_out.push(Event { frame: due.saturating_sub(now) as u32, ..*event });
            self.events.pop_front();
        }
        block.silence();
        if self.events.is_empty() { Status::Sleep } else { Status::Continue }
    }

    fn reset(&mut self) {
        self.events.clear();
    }
}

impl NodeDevice for NoteDelay {}

/// The main thread's end of the delays that there are.
#[derive(Default)]
pub(crate) struct Delays {
    /// The wait that each has now, and the longest that it can have.
    lines: BTreeMap<CableId, (Arc<AtomicU32>, u32)>,
}

impl Delays {
    /// Has every cable with a line wait as long as it has to, and returns the delays that are new. `sounds` says of
    /// which cables something was heard before.
    pub fn follow(&mut self, late: &Lateness, ramp: usize, sounds: impl Fn(CableId) -> bool) -> Vec<(CableId, Box<dyn NodeDevice>)> {
        self.lines.retain(|cable, _| late.lines.contains(cable) || late.note_lines.contains(cable));
        let mut new: Vec<(CableId, Box<dyn NodeDevice>)> = Vec::new();
        for cable in late.lines.iter().chain(&late.note_lines) {
            let wait = late.waits.get(cable).copied().unwrap_or(0);
            if let Some((wanted, _)) = self.lines.get(cable).filter(|(_, room)| wait <= *room) {
                wanted.store(wait, Relaxed);
                continue;
            }
            let (wanted, room) = (Arc::new(AtomicU32::new(wait)), wait.saturating_mul(2).max(SPARE));
            new.push((*cable, match late.note_lines.contains(cable) {
                true => Box::new(NoteDelay::new(wanted.clone())),
                false if sounds(*cable) => Box::new(Delay::joining(wanted.clone(), room, ramp)),
                false => Box::new(Delay::new(wanted.clone(), room, ramp)),
            }));
            self.lines.insert(*cable, (wanted, room));
        }
        new
    }
}

/// Events on the audio thread for nodes that get their sound late. Made on the main thread whenever the wires change.
#[derive(Default)]
pub(crate) struct Waiting {
    queues: Box<[Queue]>,
}

struct Queue {
    node: NodeId,
    late: u64,
    /// With the frame of the graph at which each is due, in order.
    events: VecDeque<(u64, Event)>,
}

impl Waiting {
    pub fn new(late: &BTreeMap<NodeId, u32>) -> Self {
        let queue = |(node, late): (&NodeId, &u32)| Queue { node: *node, late: u64::from(*late), events: VecDeque::with_capacity(ROOM) };
        Self { queues: late.iter().filter(|(_, late)| **late > 0).map(queue).collect() }
    }

    /// The longest that anything waits.
    pub fn longest(&self) -> u64 {
        self.queues.iter().map(|queue| queue.late).max().unwrap_or(0)
    }

    fn queue(&mut self, node: NodeId) -> Option<&mut Queue> {
        self.queues.binary_search_by_key(&node, |queue| queue.node).ok().map(|at| &mut self.queues[at])
    }

    /// Passes an event on that is meant for the next block of the graph, at once or when its time has come.
    pub fn send(&mut self, graph: &mut Graph, node: NodeId, event: Event) {
        let now = graph.now();
        let Some(queue) = self.queue(node) else {
            graph.events_for(node).push(event);
            return;
        };
        if queue.events.len() == ROOM {
            // Too early is better than never: a note that is not told to end would sound for ever.
            if let Some((_, event)) = queue.events.pop_front() {
                graph.events_for(node).push(Event { frame: 0, ..event });
            }
        }
        queue.events.push_back((now + u64::from(event.frame) + queue.late, event));
    }

    /// Hands the graph what is due within its next frames. `songs` knows where the song is in all of them.
    pub fn hand_over(&mut self, graph: &mut Graph, frames: usize, songs: &Songs) {
        let now = graph.now();
        for queue in &mut self.queues {
            // The song as it was when the sound set out that arrives now.
            let then = now.checked_sub(queue.late);
            graph.events_for(queue.node).push(Event::new(0, EventKind::Transport(songs.at(then))));
            for (since, song) in songs.between(then, (now + frames as u64).saturating_sub(queue.late)) {
                let frame = (since + queue.late - now) as u32;
                graph.events_for(queue.node).push(Event::new(frame, EventKind::Transport(*song)));
            }
            while let Some((due, event)) = queue.events.front().filter(|(due, _)| *due < now + frames as u64) {
                let frame = due.saturating_sub(now) as u32;
                graph.events_for(queue.node).push(Event { frame, ..*event });
                queue.events.pop_front();
            }
        }
    }

    /// Takes over what waits in the one before, for the time that it is to wait now.
    pub fn take_over(&mut self, old: &mut Waiting, graph: &mut Graph) {
        for before in &mut old.queues {
            match self.queue(before.node) {
                Some(queue) => {
                    let moved = before.events.drain(..).map(|(due, event)| (due - before.late + queue.late, event));
                    queue.events.extend(moved);
                }
                None => {
                    for (_, event) in before.events.drain(..) {
                        graph.events_for(before.node).push(Event { frame: 0, ..event });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugin_host::{AudioBuffers, EventList, Transport};

    /// The left side; the right one is its negative.
    fn play(delay: &mut Delay, input: &[f32]) -> (Vec<f32>, Status) {
        let frames = input.len();
        let (mut inputs, mut outputs) = (AudioBuffers::new(&[2], frames), AudioBuffers::new(&[2], frames));
        inputs.channel_mut(0, 0).copy_from_slice(input);
        inputs.channel_mut(0, 1).iter_mut().zip(input).for_each(|(right, left)| *right = -left);
        let status = delay.process(&mut Block {
            frames,
            steady_time: 0,
            transport: &Transport::default(),
            inputs: inputs.ports(),
            outputs: outputs.ports_mut(),
            events: &[],
            events_out: &mut EventList::with_capacity(1),
        });
        assert!(outputs.channel(0, 0).iter().zip(outputs.channel(0, 1)).all(|(left, right)| *left == -right));
        (outputs.channel(0, 0).to_vec(), status)
    }

    #[test]
    fn sound_comes_out_as_much_later_as_was_said_whatever_the_blocks_and_silence_is_told_from_it() {
        let mut delay = Delay::new(Arc::new(AtomicU32::new(5)), 5, 4);
        assert_eq!(play(&mut delay, &[0.0; 2]), (vec![0.0; 2], Status::Sleep));
        assert_eq!(play(&mut delay, &[1.0, 2.0, 0.0]), (vec![0.0; 3], Status::Continue));
        assert_eq!(play(&mut delay, &[0.0; 3]), (vec![0.0, 0.0, 1.0], Status::Continue));
        assert_eq!(play(&mut delay, &[0.0; 1]), (vec![2.0], Status::Sleep));
        play(&mut delay, &[1.0; 4]);
        delay.reset();
        assert_eq!(play(&mut delay, &[0.0; 9]), (vec![0.0; 9], Status::Sleep));
    }

    /// Counts up, so that every place in the ring sounds different.
    fn count(from: u32, frames: u32) -> Vec<f32> {
        (from..from + frames).map(|n| n as f32).collect()
    }

    #[test]
    fn a_wait_that_changes_while_sound_goes_through_is_gone_over_to_without_a_hole() {
        let wanted = Arc::new(AtomicU32::new(3));
        let mut delay = Delay::new(wanted.clone(), 20, 4);
        assert_eq!(play(&mut delay, &count(1, 10)).0[3..], count(1, 7));
        wanted.store(7, Relaxed);
        // Four steps from three frames ago to seven, and then all of it.
        assert_eq!(play(&mut delay, &count(11, 8)).0, [7.0, 7.0, 7.0, 7.0, 8.0, 9.0, 10.0, 11.0]);
        wanted.store(0, Relaxed);
        assert_eq!(play(&mut delay, &count(19, 6)).0[3..], count(22, 3));
        // More than there is room for is not looked for outside.
        wanted.store(99, Relaxed);
        assert_eq!(play(&mut delay, &count(25, 40)).0[30..], count(35, 10));
    }

    #[test]
    fn one_that_joins_in_lets_the_sound_through_until_it_can_hold_it_back() {
        let wanted = Arc::new(AtomicU32::new(6));
        let mut delay = Delay::joining(wanted.clone(), 20, 2);
        let out = play(&mut delay, &count(1, 12)).0;
        assert_eq!(out, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 4.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        // If nothing sounded there is nothing to let through.
        let mut delay = Delay::joining(wanted, 20, 2);
        assert_eq!(play(&mut delay, &[0.0, 0.0, 1.0, 2.0]).0, [0.0; 4]);
        assert_eq!(play(&mut delay, &[0.0; 6]).0, [0.0, 0.0, 0.0, 0.0, 1.0, 2.0]);
        // A wave that only goes through zero is no silence.
        let mut delay = Delay::joining(Arc::new(AtomicU32::new(6)), 20, 2);
        assert_eq!(play(&mut delay, &[0.0, 1.0, 2.0, 3.0]).0, [0.0, 1.0, 2.0, 3.0]);
    }

    #[test]
    fn notes_come_out_as_much_later_whatever_the_blocks_and_never_overtake_each_other() {
        let wanted = Arc::new(AtomicU32::new(50));
        let mut delay = NoteDelay::new(wanted.clone());
        let mut now = 0;
        let mut play = |frames: usize, events: &[(u32, bool)]| {
            let note = plugin_host::NoteAddress { port: 0, channel: 0, key: 60, id: -1 };
            let kind = |on| if on { EventKind::NoteOn { note, velocity: 1.0 } } else { EventKind::NoteOff { note, velocity: 0.0 } };
            let events: Vec<Event> = events.iter().map(|(frame, on)| Event::new(*frame, kind(*on))).collect();
            let mut out = EventList::with_capacity(8);
            let status = delay.process(&mut Block {
                frames, steady_time: now, transport: &Transport::default(), inputs: &[], outputs: &mut [], events: &events, events_out: &mut out,
            });
            now += frames as u64;
            let out: Vec<_> = out.iter().map(|e| (now - frames as u64 + u64::from(e.frame), matches!(e.kind, EventKind::NoteOn { .. }))).collect();
            (out, status)
        };
        assert_eq!(play(40, &[(3, true), (30, false)]), (vec![], Status::Continue));
        assert_eq!(play(40, &[]), (vec![(53, true)], Status::Continue));
        assert_eq!(play(40, &[(0, true)]), (vec![(80, false)], Status::Continue));
        // Due at 130; one that waits for less now comes with it, not before it.
        wanted.store(0, Relaxed);
        assert_eq!(play(1, &[(0, false)]), (vec![], Status::Continue));
        assert_eq!(play(40, &[]), (vec![(130, true), (130, false)], Status::Sleep));
        assert_eq!(play(10, &[(4, true)]), (vec![(165, true)], Status::Sleep));
    }

    /// What waits, as due frame and parameter.
    fn waiting(waiting: &Waiting, node: u32) -> Vec<(u64, u32)> {
        let queue = waiting.queues.iter().find(|queue| queue.node == NodeId(node));
        let id = |event: &Event| if let plugin_host::EventKind::ParamValue { id, .. } = event.kind { id } else { u32::MAX };
        queue.map_or(Vec::new(), |queue| queue.events.iter().map(|(due, event)| (*due, id(event))).collect())
    }

    #[test]
    fn an_event_waits_as_long_as_its_node_is_late_and_goes_on_waiting_when_that_changes() {
        let (_remote, mut graph) = hum_graph::graph(hum_graph::Settings::new(48_000.0, 64));
        let mut first = Waiting::new(&BTreeMap::from([(NodeId(1), 100), (NodeId(2), 0), (NodeId(3), 40)]));
        assert_eq!(first.longest(), 100);
        for node in [1, 2, 3] {
            first.send(&mut graph, NodeId(node), Event::param(7, node, 0.0));
            first.send(&mut graph, NodeId(node), Event::param(9, 10 * node, 0.0));
        }
        assert_eq!([1, 2, 3].map(|node| waiting(&first, node)), [vec![(107, 1), (109, 10)], vec![], vec![(47, 3), (49, 30)]]);
        first.hand_over(&mut graph, 48, &Songs::new(48_000.0));
        assert_eq!([1, 3].map(|node| waiting(&first, node)), [vec![(107, 1), (109, 10)], vec![(49, 30)]]);
        let mut second = Waiting::new(&BTreeMap::from([(NodeId(1), 20)]));
        second.take_over(&mut first, &mut graph);
        assert_eq!(waiting(&second, 1), [(27, 1), (29, 10)]);
        assert_eq!(waiting(&first, 3), []);
    }

    #[test]
    fn when_too_much_waits_the_oldest_goes_first_and_nothing_grows() {
        let (_remote, mut graph) = hum_graph::graph(hum_graph::Settings::new(48_000.0, 64));
        let mut late = Waiting::new(&BTreeMap::from([(NodeId(1), 100)]));
        let room = late.queues[0].events.capacity();
        (0..ROOM as u32 + 3).for_each(|n| late.send(&mut graph, NodeId(1), Event::param(0, n, 0.0)));
        let left = waiting(&late, 1);
        assert_eq!((left.len(), left[0].1, late.queues[0].events.capacity()), (ROOM, 3, room));
    }
}
