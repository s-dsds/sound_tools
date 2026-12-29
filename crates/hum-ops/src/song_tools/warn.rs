//! What is likely to be a mistake in a song: things that play nothing, move nothing or are not heard.

use crate::text::find::{lane_name, machine_name, pattern_name};
use crate::text::names::list;
use hum_song::{CableKind, ClipContent, Machine, MachineId, MachineKind, Song};
use std::collections::HashSet;

/// The machines whose sound comes to the master, over whatever way.
fn heard(song: &Song) -> HashSet<MachineId> {
    let mut heard = HashSet::from([song.master_id()]);
    loop {
        let more: Vec<_> = song
            .cables
            .iter()
            .filter(|cable| matches!(cable.kind, CableKind::Audio { .. }) && heard.contains(&cable.to) && !heard.contains(&cable.from))
            .map(|cable| cable.from)
            .collect();
        if more.is_empty() {
            return heard;
        }
        heard.extend(more);
    }
}

fn about_machine(song: &Song, machine: &Machine, heard: &HashSet<MachineId>) -> Option<String> {
    let name = machine_name(song, machine.id);
    let gets = |is_kind: fn(&CableKind) -> bool| song.cables_into(machine.id).any(|cable| is_kind(&cable.kind));
    let gives = |is_kind: fn(&CableKind) -> bool| song.cables_out_of(machine.id).any(|cable| is_kind(&cable.kind));
    let audio: fn(&CableKind) -> bool = |kind| matches!(kind, CableKind::Audio { .. });
    let notes: fn(&CableKind) -> bool = |kind| matches!(kind, CableKind::Notes { .. });
    let control: fn(&CableKind) -> bool = |kind| matches!(kind, CableKind::Control { .. });
    let has_instrument = song.instruments.iter().any(|instrument| instrument.machine == machine.id);
    match machine.kind {
        MachineKind::Master => None,
        MachineKind::Macro if !gives(control) => Some(format!("the knobs of macro {name} move nothing yet: modulation_set ties them to parameters.")),
        MachineKind::Macro => None,
        MachineKind::NoteHub | MachineKind::MidiIn(_) if !gives(notes) => Some(format!("{name} passes its notes to no machine: cable_set {name} -> MACHINE.")),
        MachineKind::NoteHub | MachineKind::MidiIn(_) => None,
        _ if machine.ports.audio_out.is_empty() => None,
        _ if !heard.contains(&machine.id) => Some(format!("machine {name} is not heard: no way over cables leads from it to Master.")),
        MachineKind::Plugin(_) if machine.ports.note_in.is_empty() && !gets(audio) => Some(format!("machine {name} gets no sound: no cable leads to it.")),
        // An effect can take notes and do without them, as a ducker does that hears the kick.
        MachineKind::Plugin(_) if gets(audio) => None,
        MachineKind::Plugin(_) if !machine.ports.note_in.is_empty() && !has_instrument && !gets(notes) => {
            Some(format!("machine {name} has no instrument number and no note cable, so no pattern can play it."))
        }
        _ => None,
    }
}

/// All there is to say, a line each.
pub fn about(song: &Song) -> Vec<String> {
    let heard = heard(song);
    let mut warnings: Vec<String> = song.machines.iter().filter_map(|machine| about_machine(song, machine, &heard)).collect();
    let mut played = HashSet::new();
    for clip in song.lanes.iter().flat_map(|lane| &lane.clips) {
        if let ClipContent::Pattern { pattern, .. } = clip.content {
            played.insert(pattern);
        }
    }
    let idle: Vec<_> = song.patterns.iter().filter(|pattern| !played.contains(&pattern.id)).map(|pattern| pattern_name(song, pattern.id)).collect();
    // One line each, so that a change that adds one is told only about this one.
    warnings.extend(idle.iter().map(|name| format!("pattern {name} is not in the sequence.")));
    let solo: Vec<_> = song.lanes.iter().filter(|lane| lane.solo).map(|lane| lane_name(song, lane.id)).collect();
    if !solo.is_empty() && solo.len() < song.lanes.len() {
        warnings.push(format!("only {} is heard: it is set to solo.", list(&solo)));
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::{Builder, MidiSource};

    #[test]
    fn a_song_with_everything_wired_has_no_warnings() {
        let mut b = Builder::new("Fine", 120.0);
        let synth = b.synth("Bass", &["Level"]);
        let room = b.effect("Room", &["Mix"]);
        b.song.connect_audio(synth, room).unwrap();
        b.instrument(synth);
        let pattern = b.pattern("Beat", 16, &[], "");
        b.play(pattern, 0.0);
        assert_eq!(about(&b.song), Vec::<String>::new());
    }

    #[test]
    fn what_is_not_heard_not_played_or_does_nothing_is_named() {
        let mut b = Builder::new("Odd", 120.0);
        let bass = b.synth("Bass", &["Level"]);
        let room = b.effect("Room", &["Mix"]);
        b.song.disconnect(b.song.cables[0].id).unwrap();
        b.song.connect_audio(bass, room).unwrap();
        b.song.disconnect(b.song.cables[0].id).unwrap();
        b.song.add_machine("Heat", MachineKind::Macro, (0, 0)).unwrap();
        b.song.add_machine("Keys", MachineKind::MidiIn(MidiSource::All), (0, 0)).unwrap();
        b.effect("Echo", &["Mix"]);
        let pad = b.synth("Pad", &[]);
        b.pattern("Fill", 16, &[], "");
        let all = about(&b.song);
        for wanted in ["machine Bass is not heard", "machine Room is not heard", "macro Heat move nothing", "Keys passes its notes", "Echo gets no sound", "Pad has no instrument", "pattern Fill is not"] {
            assert!(all.iter().any(|warning| warning.contains(wanted)), "{wanted}: {all:?}");
        }
        assert_eq!(all.len(), 7, "{all:?}");
        b.instrument(pad);
        assert_eq!(about(&b.song).len(), 6);
    }

    #[test]
    fn an_effect_that_takes_notes_may_go_without_them() {
        let mut b = Builder::new("Ducked", 120.0);
        let bass = b.synth("Bass", &["Level"]);
        let duck = b.effect("Duck", &["Mix"]);
        b.song.machine_mut(duck).unwrap().ports.note_in = vec!["Hits".into()];
        b.instrument(bass);
        b.through(bass, duck);
        assert_eq!(about(&b.song), Vec::<String>::new());
    }
}
