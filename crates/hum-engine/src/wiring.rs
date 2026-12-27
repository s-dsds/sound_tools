//! From the song's machines and cables to what the graph runs.

use hum_graph::{AudioCable, CableKey, Layout, LayoutError, NodeId, NodeSpec, NoteCable, NoteRule, Plan};
use hum_link::Point;
use hum_song::{Cable, CableId, CableKind, EnvTarget, Machine, MachineId, MachineKind, Song};
use std::collections::HashSet;

/// Set in the names of what stands in a cable. Ids of a song count up from 0 and do not get there.
const IN_CABLE: u32 = 1 << 31;

pub(crate) fn node(machine: MachineId) -> NodeId {
    NodeId(machine.0)
}

pub(crate) fn machine(node: NodeId) -> Option<MachineId> {
    (node.0 & IN_CABLE == 0).then_some(MachineId(node.0))
}

/// The fader in a cable whose gain is drawn by an envelope.
pub(crate) fn fader(cable: CableId) -> NodeId {
    NodeId(cable.0 | IN_CABLE)
}

pub(crate) fn key(cable: CableId) -> CableKey {
    CableKey(cable.0)
}

pub(crate) fn gain(cable: &Cable) -> Option<f32> {
    if let CableKind::Audio { gain, .. } = cable.kind { Some(gain) } else { None }
}

/// The cables with a fader: an envelope may move their gain at any frame, which the graph itself cannot do.
pub(crate) fn faders(song: &Song) -> HashSet<CableId> {
    let targets = song.lanes.iter().flat_map(|lane| &lane.envelopes).map(|envelope| envelope.target);
    let drawn: HashSet<CableId> =
        targets.filter_map(|target| if let EnvTarget::CableGain(cable) = target { Some(cable) } else { None }).collect();
    song.cables.iter().filter(|cable| gain(cable).is_some() && drawn.contains(&cable.id)).map(|cable| cable.id).collect()
}

/// The machines whose sound or notes get to a point, and the master, which every graph has. What else there is in the
/// song cannot be heard there.
pub(crate) fn upstream(song: &Song, point: Point) -> HashSet<MachineId> {
    let first = match point {
        Point::Master => Some(song.master_id()),
        Point::Machine { machine, .. } => Some(machine),
        Point::Cable(cable) => song.cable(cable).map(|cable| cable.from),
    };
    let mut open: Vec<MachineId> = first.into_iter().collect();
    let mut found = HashSet::new();
    while let Some(machine) = open.pop() {
        if found.insert(machine) {
            let carries = |cable: &&Cable| cable.to == machine && !cable.muted && !matches!(cable.kind, CableKind::Control { .. });
            open.extend(song.cables.iter().filter(carries).map(|cable| cable.from));
        }
    }
    found.insert(song.master_id());
    found
}

/// `ports` says how many stereo inputs and outputs a machine has, `is_there` which machines take part.
pub(crate) fn layout(
    song: &Song, faders: &HashSet<CableId>, is_there: impl Fn(MachineId) -> bool, ports: impl Fn(&Machine) -> (u16, u16),
) -> Layout {
    let mut nodes: Vec<NodeSpec> = Vec::new();
    for machine in song.machines.iter().filter(|machine| is_there(machine.id)) {
        let (audio_in, audio_out) = if machine.kind == MachineKind::Master { (1, 1) } else { ports(machine) };
        let (muted, bypassed) = (machine.muted, machine.bypassed);
        nodes.push(NodeSpec { id: node(machine.id), audio_in, audio_out, muted, bypassed });
    }
    let (mut audio, mut notes) = (Vec::new(), Vec::new());
    for cable in song.cables.iter().filter(|cable| is_there(cable.from) && is_there(cable.to)) {
        let (from, to, muted) = (node(cable.from), node(cable.to), cable.muted);
        match &cable.kind {
            CableKind::Audio { from_port, to_port, gain, pan } => {
                let wire = AudioCable {
                    key: key(cable.id), from, from_port: *from_port, to, to_port: *to_port, gain: *gain, pan: *pan, muted,
                };
                if faders.contains(&cable.id) {
                    let fader = fader(cable.id);
                    nodes.push(NodeSpec::new(fader.0, 1, 1));
                    let before = AudioCable { key: CableKey(fader.0), to: fader, to_port: 0, gain: 1.0, pan: 0.0, muted: false, ..wire };
                    // What is behind the fader is the cable as far as meters and taps go: they are to see its gain.
                    audio.extend([before, AudioCable { from: fader, from_port: 0, gain: 1.0, ..wire }]);
                } else {
                    audio.push(wire);
                }
            }
            CableKind::Notes { from_port, to_port, rule } => {
                let rule = NoteRule {
                    key_low: rule.key_low,
                    key_high: rule.key_high,
                    transpose: rule.transpose,
                    velocity: rule.velocity.points.clone(),
                    channel: rule.channel,
                };
                notes.push(NoteCable { key: key(cable.id), from, from_port: *from_port, to, to_port: *to_port, rule, muted });
            }
            // The sequencer follows these.
            CableKind::Control { .. } => {}
        }
    }
    Layout { nodes, audio, notes, master: node(song.master_id()) }
}

/// Something that a graph can change without another plan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Level {
    Gain(CableKey, f32),
    Pan(CableKey, f32),
    CableMuted(CableKey, bool),
    Muted(NodeId, bool),
    Bypassed(NodeId, bool),
}

/// What leads from one layout to the other, if that takes no more than levels and switches. A cable's gain is dragged
/// with the mouse, and then this is all there is to do.
pub(crate) fn levels(old: &Layout, new: &Layout) -> Option<Vec<Level>> {
    if (old.nodes.len(), old.audio.len(), old.notes.len(), old.master) != (new.nodes.len(), new.audio.len(), new.notes.len(), new.master) {
        return None;
    }
    let mut levels = Vec::new();
    let mut tell = |differs: bool, level: Level| levels.extend(differs.then_some(level));
    for (old, new) in old.nodes.iter().zip(&new.nodes) {
        if *new != (NodeSpec { muted: new.muted, bypassed: new.bypassed, ..*old }) {
            return None;
        }
        tell(old.muted != new.muted, Level::Muted(new.id, new.muted));
        tell(old.bypassed != new.bypassed, Level::Bypassed(new.id, new.bypassed));
    }
    for (old, new) in old.audio.iter().zip(&new.audio) {
        if *new != (AudioCable { gain: new.gain, pan: new.pan, muted: new.muted, ..*old }) {
            return None;
        }
        tell(old.gain != new.gain, Level::Gain(new.key, new.gain));
        tell(old.pan != new.pan, Level::Pan(new.key, new.pan));
        tell(old.muted != new.muted, Level::CableMuted(new.key, new.muted));
    }
    for (old, new) in old.notes.iter().zip(&new.notes) {
        if *new != (NoteCable { muted: new.muted, ..old.clone() }) {
            return None;
        }
        tell(old.muted != new.muted, Level::CableMuted(new.key, new.muted));
    }
    Some(levels)
}

/// Puts the nodes in order. A song that was checked has nothing that keeps them from having one; in any other, cables
/// that cannot be are left out, and named.
pub(crate) fn plan(mut layout: Layout) -> (Plan, Vec<CableKey>) {
    let mut left_out = Vec::new();
    let mut seen = HashSet::new();
    layout.nodes.retain(|node| seen.insert(node.id));
    loop {
        let bad = match Plan::new(&layout) {
            Ok(plan) => return (plan, left_out),
            Err(LayoutError::Loop(nodes)) => {
                let next = |from: NodeId| nodes.iter().position(|node| *node == from).map(|at| nodes[(at + 1) % nodes.len()]);
                let audio = layout.audio.iter().map(|cable| (cable.key, cable.from, cable.to));
                let notes = layout.notes.iter().map(|cable| (cable.key, cable.from, cable.to));
                audio.chain(notes).filter(|(_, from, to)| next(*from) == Some(*to)).map(|(key, ..)| key).max()
            }
            Err(LayoutError::CableTwice(key) | LayoutError::NoSuchNode { cable: key, .. }) => Some(key),
            Err(LayoutError::NoMaster | LayoutError::NodeTwice(_)) => None,
        };
        let before = layout.audio.len() + layout.notes.len();
        layout.audio.retain(|cable| Some(cable.key) != bad);
        layout.notes.retain(|cable| Some(cable.key) != bad);
        if before == layout.audio.len() + layout.notes.len() {
            // Nothing left to take out: an empty graph, with a master that hears nothing.
            layout = Layout { nodes: vec![NodeSpec::new(layout.master.0, 1, 1)], audio: Vec::new(), notes: Vec::new(), ..layout };
        }
        left_out.extend(bad);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::{Builder, Point as At, Shape, Song};

    fn whole(song: &Song) -> Layout {
        let ports = |machine: &Machine| (machine.ports.audio_in.len() as u16, machine.ports.audio_out.len() as u16);
        layout(song, &faders(song), |_| true, ports)
    }

    #[test]
    fn a_loop_in_a_broken_song_costs_the_cable_that_closes_it_and_nothing_else() {
        let mut b = Builder::new("Loop", 120.0);
        let (first, second) = (b.effect("First", &[]), b.effect("Second", &[]));
        let there = b.through(first, second);
        let mut back = b.song.cable(there).unwrap().clone();
        (back.id, back.from, back.to) = (CableId(b.song.fresh_id()), second, first);
        let bad = back.id;
        b.song.cables.push(back);
        let (plan, left_out) = plan(whole(&b.song));
        assert_eq!(left_out, [key(bad)]);
        assert_eq!(plan.order().map(|node| node.0).collect::<Vec<_>>(), [first.0, second.0, 0]);
    }

    #[test]
    fn levels_and_switches_need_no_other_plan_and_everything_else_does() {
        let mut b = Builder::new("Levels", 120.0);
        let (synth, echo) = (b.synth("Synth", &[]), b.effect("Echo", &[]));
        let hub = b.song.add_machine("Hub", MachineKind::NoteHub, (0, 0)).unwrap();
        let sound = b.through(synth, echo);
        let notes = b.song.connect_notes(hub, synth, hum_song::NoteRule::default()).unwrap();
        let before = whole(&b.song);
        assert_eq!(levels(&before, &before), Some(Vec::new()));
        let plain = b.song.clone();
        b.song.set_cable_gain(sound, 0.5).unwrap();
        b.song.set_cable_pan(sound, 0.25).unwrap();
        b.song.mute_cable(sound, true).unwrap();
        b.song.mute_cable(notes, true).unwrap();
        b.song.machine_mut(synth).unwrap().muted = true;
        b.song.machine_mut(echo).unwrap().bypassed = true;
        let (sound, notes) = (key(sound), key(notes));
        let expected = [
            Level::Muted(node(synth), true),
            Level::Bypassed(node(echo), true),
            Level::Gain(sound, 0.5),
            Level::Pan(sound, 0.25),
            Level::CableMuted(sound, true),
            Level::CableMuted(notes, true),
        ];
        assert_eq!(levels(&before, &whole(&b.song)), Some(expected.to_vec()));
        let rule = hum_song::NoteRule { transpose: 1, ..Default::default() };
        let mut other = plain.clone();
        other.set_note_rule(CableId(notes.0), rule).unwrap();
        assert_eq!(levels(&before, &whole(&other)), None);
        let mut other = plain.clone();
        other.disconnect(CableId(sound.0)).unwrap();
        assert_eq!(levels(&before, &whole(&other)), None);
        let mut other = plain;
        other.machine_mut(synth).unwrap().ports.audio_out.push("More".to_owned());
        assert_eq!(levels(&before, &whole(&other)), None);
    }

    #[test]
    fn a_cable_with_a_drawn_gain_has_a_fader_and_keeps_its_name_behind_it() {
        let mut b = Builder::new("Fader", 120.0);
        let synth = b.synth("Synth", &[]);
        let cable = b.song.cables[0].id;
        assert_eq!(b.song.cables[0].from, synth);
        let lane = b.lane("One");
        let points = vec![At { at: 0.0, value: 0.5, shape: Shape::Line }];
        let envelope = hum_song::EnvelopeId(b.song.fresh_id());
        let envelope = hum_song::Envelope { id: envelope, target: EnvTarget::CableGain(cable), points, shown: true };
        b.song.lane_mut(lane).unwrap().envelopes.push(envelope);
        let layout = whole(&b.song);
        let ends: Vec<_> = layout.audio.iter().map(|cable| (cable.key, cable.from, cable.to)).collect();
        let fader = fader(cable);
        assert_eq!(ends, [(CableKey(fader.0), node(synth), fader), (key(cable), fader, NodeId(0))]);
        assert_eq!(machine(fader), None);
    }

    #[test]
    fn only_what_leads_to_a_point_is_upstream_of_it() {
        let mut b = Builder::new("Points", 120.0);
        let (synth, other, echo) = (b.synth("Synth", &[]), b.synth("Other", &[]), b.effect("Echo", &["Mix"]));
        let into_echo = b.through(synth, echo);
        let hub = b.song.add_machine("Hub", MachineKind::NoteHub, (0, 0)).unwrap();
        b.song.connect_notes(hub, synth, hum_song::NoteRule::default()).unwrap();
        let of = |point| {
            let mut found: Vec<_> = upstream(&b.song, point).into_iter().collect();
            found.sort();
            found
        };
        assert_eq!(of(Point::Master), [MachineId(0), synth, other, echo, hub]);
        assert_eq!(of(Point::Machine { machine: echo, port: 0 }), [MachineId(0), synth, echo, hub]);
        assert_eq!(of(Point::Cable(into_echo)), [MachineId(0), synth, hub]);
        assert_eq!(of(Point::Machine { machine: other, port: 0 }), [MachineId(0), other]);
    }
}
