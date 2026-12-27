//! Which parameters a song moves by itself.

use hum_song::{CableKind, Column, EnvTarget, ParamTarget, Song};
use std::collections::{HashMap, HashSet};

/// All that patterns, envelopes and commands move, and what hangs on those through control cables. What such a parameter
/// stands at depends on where the song is, so that it says nothing about where it starts from.
pub(crate) fn moved(song: &Song) -> HashSet<ParamTarget> {
    let mut open: Vec<ParamTarget> = Vec::new();
    for pattern in &song.patterns {
        open.extend(pattern.curves.iter().map(|curve| curve.target));
        for column in pattern.tracks.iter().flat_map(|track| &track.columns) {
            if let Column::Param(column) = column {
                open.extend(column.cells.iter().any(|cell| cell.value.is_some()).then_some(column.target));
            }
        }
    }
    for envelope in song.lanes.iter().flat_map(|lane| &lane.envelopes) {
        if let EnvTarget::Param(target) = envelope.target {
            open.push(target);
        }
    }
    for instrument in &song.instruments {
        open.extend(instrument.offset_param.map(|param| ParamTarget { machine: instrument.machine, param }));
        open.extend(instrument.z_param);
    }
    let mut leads_to: HashMap<ParamTarget, Vec<ParamTarget>> = HashMap::new();
    for cable in song.cables.iter().filter(|cable| !cable.muted) {
        if let CableKind::Control { knob, param, .. } = cable.kind {
            let from = ParamTarget { machine: cable.from, param: knob };
            leads_to.entry(from).or_default().push(ParamTarget { machine: cable.to, param });
        }
    }
    let mut found = HashSet::new();
    while let Some(target) = open.pop() {
        if found.insert(target) {
            open.extend(leads_to.get(&target).into_iter().flatten());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::{Builder, TrackSpec, Transfer};

    #[test]
    fn what_hangs_on_a_moved_knob_is_moved_and_a_knob_that_only_a_hand_moves_is_not() {
        let mut b = Builder::new("Moved", 120.0);
        let synth = b.synth("Synth", &["A", "B", "C", "D"]);
        let knobs = b.song.add_machine("Knobs", hum_song::MachineKind::Macro, (0, 0)).unwrap();
        let at = |machine, param| ParamTarget { machine, param };
        for (knob, param) in [(0, 0), (1, 1)] {
            b.song.connect_control(at(knobs, knob), at(synth, param), Transfer::identity()).unwrap();
        }
        let number = b.instrument(synth);
        let tracks = [TrackSpec::notes("Synth", number, 1).value(synth, 2).value(synth, 3).value(knobs, 0)];
        b.pattern("A", 4, &tracks, "00: C-4 .. 7F  40 .. 80");
        assert_eq!(moved(&b.song), HashSet::from([at(synth, 2), at(knobs, 0), at(synth, 0)]));
    }
}
