//! Changes of the song's machines and cables that take more than one of hum-song's steps. Each does all of its work or
//! refuses; what is half done then is thrown away with the copy that the edit worked on.

use hum_link::Template;
use hum_song::{Cable, CableId, CableKind, MachineId, MachineKind, MidiSource, NoteRule, Song, Transfer};

pub type Done<T = ()> = Result<T, String>;

pub fn plain_audio() -> CableKind {
    CableKind::Audio { from_port: 0, to_port: 0, gain: 1.0, pan: 0.0 }
}

pub fn plain_notes() -> CableKind {
    CableKind::Notes { from_port: 0, to_port: 0, rule: NoteRule::default() }
}

pub fn plain_control(knob: u32, param: u32) -> CableKind {
    CableKind::Control { knob, param, transfer: Transfer::identity() }
}

pub fn midi_all() -> MachineKind {
    MachineKind::MidiIn(MidiSource::All)
}

pub fn add_plugin(song: &mut Song, template: &Template, place: (i32, i32)) -> Done<MachineId> {
    let name = song.free_machine_name(&template.plugin.name);
    Ok(song.add_plugin(&name, template.plugin.clone(), template.ports.clone(), template.params.clone(), place)?)
}

pub fn change_rule(song: &mut Song, id: CableId, change: impl FnOnce(&mut NoteRule)) -> Done {
    if let Some(CableKind::Notes { rule, .. }) = song.cable(id).map(|cable| &cable.kind) {
        let mut rule = rule.clone();
        change(&mut rule);
        song.set_note_rule(id, rule)?;
    }
    Ok(())
}

/// Gives a cable other ends: other machines, ports, a knob or a parameter. It stays the same cable, at its place in the
/// list and with the envelopes of its gain.
pub fn replug(song: &mut Song, id: CableId, change: impl FnOnce(&mut Cable)) -> Done {
    let at = song.cables.iter().position(|cable| cable.id == id).ok_or("that cable is gone")?;
    let mut next = song.cables.remove(at);
    change(&mut next);
    // It is made as a new one would be, so that everything is checked.
    song.connect(next.from, next.to, next.kind.clone())?;
    song.cables.pop();
    song.cables.insert(at, next);
    Ok(())
}

/// Cuts an audio cable in two around an effect. The cable keeps its gain and now ends at the effect.
pub fn insert(song: &mut Song, id: CableId, effect: MachineId) -> Done<CableId> {
    let old = song.cable(id).ok_or("that cable is gone")?.clone();
    let CableKind::Audio { to_port, .. } = old.kind else {
        return Err("only a cable that carries sound can take an effect".into());
    };
    replug(song, id, |cable| {
        cable.to = effect;
        if let CableKind::Audio { to_port, .. } = &mut cable.kind {
            *to_port = 0;
        }
    })?;
    Ok(song.connect(effect, old.to, CableKind::Audio { from_port: 0, to_port, gain: 1.0, pan: 0.0 })?)
}

/// Puts an effect right behind a machine: what went out of the machine now goes through the effect.
pub fn put_after(song: &mut Song, machine: MachineId, effect: MachineId) -> Done {
    let first = |c: &&Cable| c.from == machine && matches!(c.kind, CableKind::Audio { from_port: 0, .. });
    let going: Vec<CableId> = song.cables.iter().filter(first).map(|c| c.id).collect();
    for id in &going {
        replug(song, *id, |cable| cable.from = effect)?;
    }
    song.connect(machine, effect, plain_audio())?;
    if going.is_empty() {
        song.connect(effect, song.master_id(), plain_audio())?;
    }
    Ok(())
}

/// Removes an effect and joins what came in with what went out.
pub fn take_out(song: &mut Song, id: MachineId) -> Done {
    let audio = |cable: &&Cable| matches!(cable.kind, CableKind::Audio { .. });
    let coming: Vec<Cable> = song.cables_into(id).filter(audio).cloned().collect();
    let going: Vec<Cable> = song.cables_out_of(id).filter(audio).cloned().collect();
    if coming.is_empty() || going.is_empty() {
        return Err(format!("no sound passes through {}", crate::text::name(song, id)));
    }
    song.remove_machine(id)?;
    for a in &coming {
        for b in &going {
            if let (CableKind::Audio { from_port, gain, pan, .. }, CableKind::Audio { to_port, gain: more, .. }) = (&a.kind, &b.kind) {
                let kind = CableKind::Audio { from_port: *from_port, to_port: *to_port, gain: gain * more, pan: *pan };
                // Two ways that end up the same are one.
                let _ = song.connect(a.from, b.to, kind);
            }
        }
    }
    Ok(())
}

pub fn number_of(song: &Song, machine: MachineId) -> Option<u8> {
    song.instruments.iter().filter(|i| i.machine == machine).map(|i| i.number).min()
}

/// Makes a machine an instrument, with the number after the last one, or the first free one if there is none after it.
pub fn new_number(song: &mut Song, machine: MachineId) -> Done<u8> {
    let last = song.instruments.iter().map(|i| i.number).max().unwrap_or(0);
    Ok(song.add_instrument(machine, last.checked_add(1), "")?)
}

/// Gives a machine this number. If it had another one, the patterns that name it follow.
pub fn give_number(song: &mut Song, machine: MachineId, number: u8) -> Done {
    match number_of(song, machine) {
        Some(old) => song.renumber_instrument(old, number, true)?,
        None => _ = song.add_instrument(machine, Some(number), "")?,
    }
    Ok(())
}

pub fn drop_number(song: &mut Song, machine: MachineId) -> Done {
    while let Some(number) = number_of(song, machine) {
        song.remove_instrument(number)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tape, a hub that also passes sound, and the master.
    fn song() -> (Song, MachineId, MachineId, MachineId) {
        let mut song = Song::new();
        let tape = song.add_machine("", MachineKind::Tape, (0, 0)).unwrap();
        let effect = song.add_machine("", MachineKind::NoteHub, (0, 9)).unwrap();
        let ports = &mut song.machine_mut(effect).unwrap().ports;
        (ports.audio_in, ports.audio_out) = (vec!["In".into()], vec!["Out".into(), "Side".into()]);
        let master = song.master_id();
        (song, tape, effect, master)
    }

    #[test]
    fn a_cable_that_an_effect_goes_into_stays_the_same_cable() {
        let (mut song, tape, effect, master) = song();
        let id = song.connect_audio(tape, master).unwrap();
        song.set_cable_gain(id, 0.5).unwrap();
        let behind = insert(&mut song, id, effect).unwrap();
        let (first, second) = (song.cable(id).unwrap(), song.cable(behind).unwrap());
        assert_eq!((first.from, first.to, second.from, second.to), (tape, effect, effect, master));
        assert!(matches!(first.kind, CableKind::Audio { gain, .. } if gain == 0.5));
    }

    #[test]
    fn other_ends_are_refused_as_a_new_cable_would_be() {
        let (mut song, tape, effect, master) = song();
        song.connect_audio(tape, effect).unwrap();
        let one = song.connect_audio((effect, 0), master).unwrap();
        song.connect_audio((effect, 1), master).unwrap();
        let to = |port| move |cable: &mut Cable| cable.kind = CableKind::Audio { from_port: port, to_port: 0, gain: 1.0, pan: 0.0 };
        assert!(replug(&mut song.clone(), one, to(1)).is_err(), "there is one from that port already");
        assert!(replug(&mut song.clone(), one, to(2)).is_err(), "there is no such port");
        assert!(replug(&mut song.clone(), one, |cable| cable.to = tape).is_err());
    }
}
