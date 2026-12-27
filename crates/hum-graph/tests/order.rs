//! From a layout to the order its nodes run in.

use hum_graph::{AudioCable, CableKey, Layout, LayoutError, NodeId, NodeSpec, NoteCable, Plan};

/// Nodes with one input and one output, in this order; the last one is the master.
fn layout(nodes: &[u32], audio: &[(u32, u32)], notes: &[(u32, u32)]) -> Layout {
    Layout {
        nodes: nodes.iter().map(|&id| NodeSpec::new(id, 1, 1)).collect(),
        audio: audio.iter().zip(0..).map(|(&(from, to), key)| AudioCable::new(key, from, to)).collect(),
        notes: notes.iter().zip(100..).map(|(&(from, to), key)| NoteCable::new(key, from, to)).collect(),
        master: NodeId(nodes[nodes.len() - 1]),
    }
}

fn order(layout: &Layout) -> Vec<u32> {
    Plan::new(layout).unwrap().order().map(|node| node.0).collect()
}

#[test]
fn a_node_runs_after_everything_that_feeds_it_with_sound_or_notes() {
    // Against the order of the layout: 5 feeds 4 with sound, 4 feeds 3 with notes, and so on.
    assert_eq!(order(&layout(&[1, 2, 3, 4, 5], &[(5, 4), (3, 2)], &[(4, 3), (2, 1)])), [5, 4, 3, 2, 1]);
}

#[test]
fn nodes_that_do_not_depend_on_each_other_keep_the_order_of_the_layout() {
    assert_eq!(order(&layout(&[7, 3, 9, 1], &[(9, 1), (3, 1)], &[])), [7, 3, 9, 1]);
}

#[test]
fn a_loop_is_refused_and_named_from_node_to_node() {
    // 1 and 6 hang on the loop but are not part of it.
    let looped = layout(&[1, 2, 3, 4, 6], &[(1, 2), (2, 3), (4, 2), (4, 6)], &[(3, 4)]);
    let Err(LayoutError::Loop(nodes)) = Plan::new(&looped) else { panic!("no loop found") };
    assert_eq!(nodes.len(), 3);
    let start = nodes.iter().position(|node| node.0 == 2).unwrap();
    let from_two: Vec<u32> = (0..3).map(|i| nodes[(start + i) % 3].0).collect();
    assert_eq!(from_two, [2, 3, 4], "each one feeds the next");
    let text = LayoutError::Loop(vec![NodeId(2), NodeId(3)]).to_string();
    assert_eq!(text, "the cables make a loop: 2 > 3 > 2");
}

#[test]
fn a_node_that_feeds_itself_is_a_loop_of_one() {
    assert_eq!(Plan::new(&layout(&[1, 2], &[(1, 1)], &[])).unwrap_err(), LayoutError::Loop(vec![NodeId(1)]));
}

#[test]
fn a_layout_that_contradicts_itself_is_refused() {
    let refused = |layout: &Layout| Plan::new(layout).unwrap_err();
    assert_eq!(refused(&layout(&[1, 2, 1], &[], &[])), LayoutError::NodeTwice(NodeId(1)));
    assert_eq!(refused(&Layout { master: NodeId(8), ..layout(&[1], &[], &[]) }), LayoutError::NoMaster);
    let nowhere = LayoutError::NoSuchNode { cable: CableKey(0), node: NodeId(5) };
    assert_eq!(refused(&layout(&[1, 2], &[(1, 5)], &[])), nowhere);
    let mut twice = layout(&[1, 2], &[(1, 2)], &[(1, 2)]);
    twice.notes[0].key = CableKey(0);
    assert_eq!(refused(&twice), LayoutError::CableTwice(CableKey(0)));
}

#[test]
fn a_cable_to_a_port_that_is_not_there_is_left_loose_and_does_not_stop_the_rest() {
    let mut song = layout(&[1, 2], &[(1, 2), (1, 2), (1, 2)], &[]);
    song.audio[0].from_port = 1;
    song.audio[2].to_port = 4;
    let plan = Plan::new(&song).unwrap();
    assert_eq!(plan.loose_cables(), [CableKey(0), CableKey(2)]);
}
