//! Machines that are heard alone.

use crate::{Cable, CableId, CableKind, MachineId, Song};
use std::collections::{BTreeSet, HashSet};

impl Song {
    /// The sound cables that carry nothing because a machine is solo. Only sound that passes through a machine that is
    /// solo gets to the master: what feeds it stays, and so does the way from it, but nothing joins on that way.
    pub fn cut_by_solo(&self) -> BTreeSet<CableId> {
        let solo = || self.machines.iter().filter(|machine| machine.solo).map(|machine| machine.id);
        if solo().next().is_none() {
            return BTreeSet::new();
        }
        let before = self.reached(solo(), |cable| (cable.to, cable.from));
        let behind = self.reached(solo(), |cable| (cable.from, cable.to));
        let sound = self.cables.iter().filter(|cable| carries_sound(cable));
        sound.filter(|cable| !behind.contains(&cable.from) && !before.contains(&cable.to)).map(|cable| cable.id).collect()
    }

    /// The machines one gets to from these along sound cables, these among them. `way` gives the ends of a cable in the
    /// order in which it is walked.
    fn reached(&self, first: impl Iterator<Item = MachineId>, way: impl Fn(&Cable) -> (MachineId, MachineId)) -> HashSet<MachineId> {
        let mut open: Vec<MachineId> = first.collect();
        let mut found = HashSet::new();
        while let Some(machine) = open.pop() {
            if found.insert(machine) {
                let ways = self.cables.iter().filter(|cable| carries_sound(cable)).map(&way);
                open.extend(ways.filter(|(from, _)| *from == machine).map(|(_, to)| to));
            }
        }
        found
    }

    /// Whether a machine can be solo: it gives sound, and is not where all of it goes anyway.
    pub fn can_be_solo(&self, id: MachineId) -> bool {
        id != self.master_id() && self.machine(id).is_some_and(|machine| !machine.ports.audio_out.is_empty())
    }
}

fn carries_sound(cable: &Cable) -> bool {
    matches!(cable.kind, CableKind::Audio { .. })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Builder, Ports};

    /// Kick and Snare go to a bus, the bus and a bass to the master; the bass also feeds the echo, which goes to the bus.
    fn drums() -> (Song, [MachineId; 5]) {
        let mut b = Builder::new("Solo", 120.0);
        let ports = Ports { audio_in: vec!["In".into()], audio_out: vec!["Out".into()], ..Ports::default() };
        let made = ["Kick", "Snare", "Bass", "Echo", "Bus"].map(|name| b.plugin(name, "test.any", ports.clone(), Vec::new()));
        let [kick, snare, bass, echo, bus] = made;
        let mut song = b.build();
        for cable in song.cables.iter().map(|cable| cable.id).collect::<Vec<_>>() {
            song.disconnect(cable).unwrap();
        }
        let master = song.master_id();
        for (from, to) in [(kick, bus), (snare, bus), (bass, echo), (echo, bus), (bass, master), (bus, master)] {
            song.connect_audio(from, to).unwrap();
        }
        (song, made)
    }

    /// The cables that still carry sound, by the names of their ends.
    fn heard(song: &Song) -> Vec<String> {
        let cut = song.cut_by_solo();
        let name = |id| song.machine(id).unwrap().name.as_str();
        let left = song.cables.iter().filter(|cable| !cut.contains(&cable.id));
        left.map(|cable| format!("{}-{}", name(cable.from), name(cable.to))).collect()
    }

    #[test]
    fn without_a_solo_nothing_is_cut() {
        let (song, _) = drums();
        assert_eq!(heard(&song).len(), 6);
    }

    #[test]
    fn a_bus_that_is_solo_keeps_what_feeds_it() {
        let (mut song, [.., bus]) = drums();
        song.machine_mut(bus).unwrap().solo = true;
        assert_eq!(heard(&song), ["Kick-Bus", "Snare-Bus", "Bass-Echo", "Echo-Bus", "Bus-Master"]);
    }

    #[test]
    fn a_source_that_is_solo_keeps_every_way_behind_it_and_nothing_joins_there() {
        let (mut song, [kick, _, bass, ..]) = drums();
        song.machine_mut(bass).unwrap().solo = true;
        assert_eq!(heard(&song), ["Bass-Echo", "Echo-Bus", "Bass-Master", "Bus-Master"]);
        song.machine_mut(kick).unwrap().solo = true;
        assert_eq!(heard(&song), ["Kick-Bus", "Bass-Echo", "Echo-Bus", "Bass-Master", "Bus-Master"], "two of them");
    }

    #[test]
    fn an_effect_that_is_solo_is_heard_without_the_dry_sound_beside_it() {
        let (mut song, [_, _, _, echo, _]) = drums();
        song.machine_mut(echo).unwrap().solo = true;
        assert_eq!(heard(&song), ["Bass-Echo", "Echo-Bus", "Bus-Master"]);
    }

    #[test]
    fn solo_is_a_word_of_the_machine_in_the_file_and_nothing_else_changes() {
        let (mut song, [kick, ..]) = drums();
        let before = crate::to_text(&song);
        song.machine_mut(kick).unwrap().solo = true;
        let text = crate::to_text(&song);
        assert!(!before.contains("solo") && !text.contains("muted") && text.matches("solo").count() == 1, "{text}");
        let back = crate::from_text(&text).unwrap().song;
        assert!(back.machine(kick).unwrap().solo);
        assert!(song.can_be_solo(kick) && !song.can_be_solo(song.master_id()));
    }
}
