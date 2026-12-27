//! From a layout to the order in which its nodes run.

use crate::{AudioCable, CableKey, Layout, NodeId, NodeSpec, NoteCable};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;

/// A layout that can run: every node comes after everything that feeds it, by sound or by notes.
#[derive(Clone, Debug)]
pub struct Plan {
    /// In the order they run.
    pub(crate) nodes: Vec<NodeSpec>,
    /// Those that end at the same node are next to each other, and the nodes come in the order they run.
    pub(crate) audio: Vec<AudioCable>,
    pub(crate) notes: Vec<NoteCable>,
    pub(crate) loose: Vec<CableKey>,
    pub(crate) master: NodeId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    /// The nodes of a loop, each one feeding the next and the last one the first.
    Loop(Vec<NodeId>),
    /// The master is not among the nodes.
    NoMaster,
    /// Two nodes have this id.
    NodeTwice(NodeId),
    /// Two cables have this key.
    CableTwice(CableKey),
    /// The cable begins or ends at a node that is not there.
    NoSuchNode { cable: CableKey, node: NodeId },
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            LayoutError::Loop(nodes) => {
                write!(f, "the cables make a loop: ")?;
                nodes.iter().try_for_each(|node| write!(f, "{} > ", node.0))?;
                nodes.first().map_or(Ok(()), |node| write!(f, "{}", node.0))
            }
            LayoutError::NoMaster => write!(f, "the master is not among the nodes"),
            LayoutError::NodeTwice(node) => write!(f, "two nodes have the id {}", node.0),
            LayoutError::CableTwice(key) => write!(f, "two cables have the key {}", key.0),
            LayoutError::NoSuchNode { cable, node } => write!(f, "cable {} needs node {}, which is not there", cable.0, node.0),
        }
    }
}

impl std::error::Error for LayoutError {}

impl Plan {
    pub fn new(layout: &Layout) -> Result<Self, LayoutError> {
        let mut index = HashMap::new();
        for (i, node) in layout.nodes.iter().enumerate() {
            if index.insert(node.id, i).is_some() {
                return Err(LayoutError::NodeTwice(node.id));
            }
        }
        if !index.contains_key(&layout.master) {
            return Err(LayoutError::NoMaster);
        }
        let audio = layout.audio.iter().map(|cable| (cable.key, cable.from, cable.to));
        let notes = layout.notes.iter().map(|cable| (cable.key, cable.from, cable.to));
        let (mut keys, mut edges) = (HashSet::new(), Vec::new());
        for (key, from, to) in audio.chain(notes) {
            if !keys.insert(key) {
                return Err(LayoutError::CableTwice(key));
            }
            let place = |node| index.get(&node).copied().ok_or(LayoutError::NoSuchNode { cable: key, node });
            edges.push((place(from)?, place(to)?));
        }
        let order = order(layout.nodes.len(), &edges)
            .map_err(|nodes| LayoutError::Loop(nodes.into_iter().map(|i| layout.nodes[i].id).collect()))?;

        let mut nodes: Vec<NodeSpec> = order.iter().map(|&i| layout.nodes[i]).collect();
        for node in nodes.iter_mut().filter(|node| node.id == layout.master) {
            (node.audio_in, node.audio_out) = (node.audio_in.max(1), node.audio_out.max(1));
        }
        let place: HashMap<NodeId, usize> = nodes.iter().enumerate().map(|(i, node)| (node.id, i)).collect();
        let ends = |cable: &AudioCable| {
            cable.from_port < nodes[place[&cable.from]].audio_out && cable.to_port < nodes[place[&cable.to]].audio_in
        };
        let (mut audio, loose): (Vec<_>, Vec<_>) = layout.audio.iter().copied().partition(ends);
        let mut notes = layout.notes.clone();
        // Both sorts are stable: cables into one node keep the order they have in the layout.
        audio.sort_by_key(|cable| place[&cable.to]);
        notes.sort_by_key(|cable| place[&cable.to]);
        Ok(Self { nodes, audio, notes, loose: loose.iter().map(|cable| cable.key).collect(), master: layout.master })
    }

    /// The nodes as they run. Where the cables leave a choice, it is the order of the layout.
    pub fn order(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.nodes.iter().map(|node| node.id)
    }

    /// Audio cables that name a port their node does not have. They carry nothing.
    pub fn loose_cables(&self) -> &[CableKey] {
        &self.loose
    }
}

/// Sorts the nodes so that all edges point forward, or returns the nodes of a loop.
fn order(count: usize, edges: &[(usize, usize)]) -> Result<Vec<usize>, Vec<usize>> {
    let (mut feeds, mut fed_by) = (vec![Vec::new(); count], vec![Vec::new(); count]);
    for &(from, to) in edges {
        feeds[from].push(to);
        fed_by[to].push(from);
    }
    let mut waits_for: Vec<usize> = fed_by.iter().map(Vec::len).collect();
    let mut ready: BTreeSet<usize> = (0..count).filter(|&node| waits_for[node] == 0).collect();
    let mut order = Vec::with_capacity(count);
    while let Some(node) = ready.pop_first() {
        order.push(node);
        for &next in &feeds[node] {
            waits_for[next] -= 1;
            if waits_for[next] == 0 {
                ready.insert(next);
            }
        }
    }
    let Some(stuck) = (0..count).find(|&node| waits_for[node] > 0) else { return Ok(order) };
    // Whatever is stuck waits for something that is stuck too, so walking upstream ends in a circle.
    let mut path = vec![stuck];
    loop {
        let node = path[path.len() - 1];
        let Some(&before) = fed_by[node].iter().find(|&&from| waits_for[from] > 0) else { return Err(path) };
        if let Some(start) = path.iter().position(|&seen| seen == before) {
            path.drain(..start);
            path.reverse();
            return Err(path);
        }
        path.push(before);
    }
}
