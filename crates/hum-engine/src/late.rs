//! Plugins that are late: they need some time from what goes in to what comes out, and say how much. All that is heard
//! together has to be late by the same amount, or drums that go through a limiter come after the bass that does not.
//!
//! So a cable that brings its sound to a machine earlier than the others there gets a [`Delay`]. And what the song has
//! to say to a machine whose sound arrives late waits for that sound in [`Waiting`].

use hum_graph::{Graph, NodeDevice, NodeId};
use plugin_host::{Block, Device, Event, Status};
use std::collections::{BTreeMap, VecDeque};

/// What a plugin says beyond this is not believed.
pub(crate) const LATEST: u32 = 1 << 17;
/// Events that can wait for one node. An envelope sends one every 64 frames.
const ROOM: usize = 1024;

/// Stereo in, the same out, some frames later.
pub(crate) struct Delay {
    ring: Box<[[f32; 2]]>,
    at: usize,
    /// Frames of silence that went in since the last sound.
    quiet: usize,
}

impl Delay {
    pub fn new(frames: u32) -> Self {
        let frames = frames.max(1) as usize;
        Self { ring: vec![[0.0; 2]; frames].into(), at: 0, quiet: frames }
    }
}

impl Device for Delay {
    fn process(&mut self, block: &mut Block) -> Status {
        let Block { inputs, outputs, frames, .. } = block;
        let (Some([left, right, ..]), Some([out_left, out_right, ..])) = (inputs.first(), outputs.first_mut()) else {
            return Status::Sleep;
        };
        for frame in 0..*frames {
            let now = [left[frame], right[frame]];
            self.quiet = if now == [0.0; 2] { self.quiet.saturating_add(1) } else { 0 };
            [out_left[frame], out_right[frame]] = std::mem::replace(&mut self.ring[self.at], now);
            self.at = if self.at + 1 == self.ring.len() { 0 } else { self.at + 1 };
        }
        if self.quiet >= self.ring.len() { Status::Sleep } else { Status::Continue }
    }

    fn reset(&mut self) {
        self.ring.fill([0.0; 2]);
        self.quiet = self.ring.len();
    }
}

impl NodeDevice for Delay {}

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

    /// Hands the graph what is due within its next frames.
    pub fn hand_over(&mut self, graph: &mut Graph, frames: usize) {
        let now = graph.now();
        for queue in &mut self.queues {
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
        let mut delay = Delay::new(5);
        assert_eq!(play(&mut delay, &[0.0; 2]), (vec![0.0; 2], Status::Sleep));
        assert_eq!(play(&mut delay, &[1.0, 2.0, 0.0]), (vec![0.0; 3], Status::Continue));
        assert_eq!(play(&mut delay, &[0.0; 3]), (vec![0.0, 0.0, 1.0], Status::Continue));
        assert_eq!(play(&mut delay, &[0.0; 1]), (vec![2.0], Status::Sleep));
        play(&mut delay, &[1.0; 4]);
        delay.reset();
        assert_eq!(play(&mut delay, &[0.0; 9]), (vec![0.0; 9], Status::Sleep));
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
        first.hand_over(&mut graph, 48);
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
