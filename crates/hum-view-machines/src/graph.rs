//! Changes of the song's machines and cables, each checked before it is made.
//!
//! These belong into hum-song; they are here until it has them.

use hum_link::Template;
use hum_song::{
    Cable, CableId, CableKind, Instrument, Machine, MachineId, MachineKind, MidiSource, Param, Ports, Song, Transfer,
};
use std::sync::Arc;

/// Knobs of a new macro.
const KNOBS: u32 = 8;

fn name_of(song: &Song, id: MachineId) -> Result<&Machine, String> {
    song.machine(id).ok_or_else(|| "that machine is gone".to_owned())
}

/// The name, or the name with a number if a machine already has it.
fn free_name(song: &Song, name: &str) -> String {
    let taken = |name: &str| song.machines.iter().any(|m| m.name == name);
    let numbered = (2..).map(|n| format!("{name} {n}"));
    std::iter::once(name.to_owned()).chain(numbered).find(|name| !taken(name)).unwrap_or_default()
}

fn add(song: &mut Song, name: &str, kind: MachineKind, ports: Ports, params: Vec<Param>, place: (i32, i32)) -> MachineId {
    let (id, name) = (MachineId(song.fresh_id()), free_name(song, name));
    let machine = Machine { id, name, kind, place, muted: false, bypassed: false, ports, params, state: None };
    song.machines.push(Arc::new(machine));
    id
}

pub fn add_plugin(song: &mut Song, template: &Template, place: (i32, i32)) -> MachineId {
    let kind = MachineKind::Plugin(template.plugin.clone());
    add(song, &template.plugin.name, kind, template.ports.clone(), template.params.clone(), place)
}

/// One of Hum's own machines, with the ports and knobs that its kind has.
pub fn add_own(song: &mut Song, kind: MachineKind, place: (i32, i32)) -> Result<MachineId, String> {
    let one = |name: &str| vec![name.to_owned()];
    let (name, ports, knobs) = match kind {
        MachineKind::Tape => ("Tape", Ports { audio_out: one("Out"), ..Ports::default() }, 0),
        MachineKind::Macro => ("Macro", Ports::default(), KNOBS),
        MachineKind::NoteHub => ("Note hub", Ports { note_in: one("Notes"), note_out: one("Notes"), ..Ports::default() }, 0),
        MachineKind::MidiIn(_) => ("MIDI in", Ports { note_out: one("Notes"), ..Ports::default() }, 0),
        MachineKind::Master => return Err("a song has one master".into()),
        MachineKind::Plugin(_) => return Err("a plugin is added from what it offers".into()),
    };
    let knob = |id: u32| Param {
        id,
        name: format!("Knob {}", id + 1),
        module: String::new(),
        min: 0.0,
        max: 1.0,
        default: 0.0,
        value: 0.0,
        stepped: false,
        hidden: false,
        automatable: true,
    };
    let params = (0..knobs).map(knob).collect();
    Ok(add(song, name, kind, ports, params, place))
}

/// Whether sound or notes that leave `from` can come to `to` along the cables there are.
fn leads(song: &Song, from: MachineId, to: MachineId, audio: bool) -> bool {
    let (mut seen, mut open) = (vec![from], vec![from]);
    while let Some(at) = open.pop() {
        if at == to {
            return true;
        }
        for cable in song.cables.iter().filter(|c| c.from == at && matches!(c.kind, CableKind::Audio { .. }) == audio) {
            if !matches!(cable.kind, CableKind::Control { .. }) && !seen.contains(&cable.to) {
                seen.push(cable.to);
                open.push(cable.to);
            }
        }
    }
    false
}

/// Checks that such a cable can be there, whatever else is.
fn check(song: &Song, from: MachineId, to: MachineId, kind: &CableKind) -> Result<(), String> {
    let (source, target) = (name_of(song, from)?, name_of(song, to)?);
    let has = |ports: &[String], port: u16| usize::from(port) < ports.len();
    match kind {
        CableKind::Audio { from_port, .. } if !has(&source.ports.audio_out, *from_port) => {
            Err(format!("{} gives no sound", source.name))
        }
        CableKind::Audio { to_port, .. } if !has(&target.ports.audio_in, *to_port) => Err(format!("{} takes no sound", target.name)),
        CableKind::Notes { from_port, .. } if !has(&source.ports.note_out, *from_port) => {
            Err(format!("{} gives no notes", source.name))
        }
        CableKind::Notes { to_port, .. } if !has(&target.ports.note_in, *to_port) => Err(format!("{} takes no notes", target.name)),
        CableKind::Control { knob, .. } if !source.params.iter().any(|p| p.id == *knob) => {
            Err(format!("{} has no such knob", source.name))
        }
        CableKind::Control { param, .. } if !target.params.iter().any(|p| p.id == *param) => {
            Err(format!("{} has no such parameter", target.name))
        }
        _ => Ok(()),
    }
}

/// Joins two machines. Refuses what would run in a circle, what is there already, and ports there are not.
pub fn connect(song: &mut Song, from: MachineId, to: MachineId, kind: CableKind) -> Result<CableId, String> {
    check(song, from, to, &kind)?;
    let (source, target) = (name_of(song, from)?.name.clone(), name_of(song, to)?.name.clone());
    let twin = |cable: &&Cable| {
        cable.from == from
            && cable.to == to
            && match (&cable.kind, &kind) {
                (CableKind::Audio { from_port: a, to_port: b, .. }, CableKind::Audio { from_port: c, to_port: d, .. })
                | (CableKind::Notes { from_port: a, to_port: b, .. }, CableKind::Notes { from_port: c, to_port: d, .. }) => {
                    (a, b) == (c, d)
                }
                (CableKind::Control { knob: a, param: b, .. }, CableKind::Control { knob: c, param: d, .. }) => (a, b) == (c, d),
                _ => false,
            }
    };
    if song.cables.iter().any(|cable| twin(&cable)) {
        return Err(format!("{source} already has that cable to {target}"));
    }
    match kind {
        CableKind::Control { knob, param, .. } if from == to && knob == param => {
            return Err(format!("a knob of {source} cannot move itself"));
        }
        CableKind::Control { .. } => {}
        _ if leads(song, to, from, matches!(kind, CableKind::Audio { .. })) => {
            return Err(format!("{source} to {target} would run in a circle"));
        }
        _ => {}
    }
    let id = CableId(song.fresh_id());
    song.cables.push(Cable { id, from, to, muted: false, kind });
    Ok(id)
}

pub fn plain_audio() -> CableKind {
    CableKind::Audio { from_port: 0, to_port: 0, gain: 1.0, pan: 0.0 }
}

pub fn plain_control(knob: u32, param: u32) -> CableKind {
    CableKind::Control { knob, param, transfer: Transfer::identity() }
}

pub fn cable(song: &Song, id: CableId) -> Option<&Cable> {
    song.cables.iter().find(|cable| cable.id == id)
}

pub fn change_cable(song: &mut Song, id: CableId, change: impl FnOnce(&mut Cable)) -> Result<(), String> {
    let at = song.cables.iter().position(|cable| cable.id == id).ok_or("that cable is gone")?;
    let mut next = song.cables[at].clone();
    change(&mut next);
    check(song, next.from, next.to, &next.kind)?;
    song.cables[at] = next;
    Ok(())
}

pub fn remove_cable(song: &mut Song, id: CableId) -> Result<(), String> {
    let at = song.cables.iter().position(|cable| cable.id == id).ok_or("that cable is gone")?;
    song.cables.remove(at);
    Ok(())
}

/// Takes the machine with its cables and its instrument numbers out of the song.
pub fn remove_machine(song: &mut Song, id: MachineId) -> Result<(), String> {
    if name_of(song, id)?.kind == MachineKind::Master {
        return Err("the master stays: every song has one".into());
    }
    song.machines.retain(|m| m.id != id);
    song.cables.retain(|cable| cable.from != id && cable.to != id);
    song.instruments.retain(|instrument| instrument.machine != id);
    for lane in song.lanes.iter_mut().filter(|lane| lane.tape == Some(id)) {
        Arc::make_mut(lane).tape = None;
    }
    Ok(())
}

/// Cuts an audio cable in two around an effect. The cable keeps its gain and now ends at the effect.
pub fn insert(song: &mut Song, id: CableId, effect: MachineId) -> Result<CableId, String> {
    let old = cable(song, id).ok_or("that cable is gone")?.clone();
    let CableKind::Audio { from_port, to_port, gain, pan } = old.kind else {
        return Err("only a cable that carries sound can take an effect".into());
    };
    check(song, old.from, effect, &CableKind::Audio { from_port, to_port: 0, gain, pan })?;
    check(song, effect, old.to, &CableKind::Audio { from_port: 0, to_port, gain, pan })?;
    remove_cable(song, id)?;
    connect(song, old.from, effect, CableKind::Audio { from_port, to_port: 0, gain, pan })?;
    connect(song, effect, old.to, CableKind::Audio { from_port: 0, to_port, gain: 1.0, pan: 0.0 })
}

/// Puts an effect right behind a machine: what went out of the machine now goes through the effect.
pub fn put_after(song: &mut Song, machine: MachineId, effect: MachineId) -> Result<(), String> {
    check(song, machine, effect, &plain_audio())?;
    let mut moved = false;
    for cable in &mut song.cables {
        if let CableKind::Audio { from_port, .. } = &mut cable.kind {
            if cable.from == machine && *from_port == 0 {
                cable.from = effect;
                moved = true;
            }
        }
    }
    connect(song, machine, effect, plain_audio())?;
    if !moved {
        let master = song.master().id;
        connect(song, effect, master, plain_audio())?;
    }
    Ok(())
}

/// Removes an effect and joins what came in with what went out.
pub fn take_out(song: &mut Song, id: MachineId) -> Result<(), String> {
    let audio = |cable: &&Cable| matches!(cable.kind, CableKind::Audio { .. });
    let coming: Vec<Cable> = song.cables.iter().filter(audio).filter(|c| c.to == id).cloned().collect();
    let going: Vec<Cable> = song.cables.iter().filter(audio).filter(|c| c.from == id).cloned().collect();
    if coming.is_empty() || going.is_empty() {
        return Err(format!("no sound passes through {}", name_of(song, id)?.name));
    }
    remove_machine(song, id)?;
    for a in &coming {
        for b in &going {
            if let (CableKind::Audio { from_port, gain, pan, .. }, CableKind::Audio { to_port, gain: more, .. }) = (&a.kind, &b.kind) {
                let kind = CableKind::Audio { from_port: *from_port, to_port: *to_port, gain: gain * more, pan: *pan };
                // Two ways that end up the same are one.
                let _ = connect(song, a.from, b.to, kind);
            }
        }
    }
    Ok(())
}

/// The number after the last one, or the first free one if that is taken.
pub fn next_number(song: &Song) -> Result<u8, String> {
    let last = song.instruments.iter().map(|i| i.number).max().unwrap_or(0);
    let free = || (1..=255).find(|n| song.instrument(*n).is_none());
    last.checked_add(1).or_else(free).ok_or_else(|| "all 255 instrument numbers are taken".to_owned())
}

pub fn number_of(song: &Song, machine: MachineId) -> Option<u8> {
    song.instruments.iter().filter(|i| i.machine == machine).map(|i| i.number).min()
}

/// Gives a machine a number that patterns can name. The number it had goes along.
pub fn give_number(song: &mut Song, machine: MachineId, number: u8) -> Result<(), String> {
    let target = name_of(song, machine)?;
    if target.ports.note_in.is_empty() {
        return Err(format!("{} takes no notes", target.name));
    }
    if number == 0 {
        return Err("instrument numbers go from 01 to FF".into());
    }
    if let Some(other) = song.instrument(number).filter(|i| i.machine != machine) {
        return Err(format!("number {number:02X} is {}", other.name));
    }
    let name = target.name.clone();
    match song.instruments.iter_mut().filter(|i| i.machine == machine).min_by_key(|i| i.number) {
        Some(instrument) => instrument.number = number,
        None => {
            song.instruments.push(Instrument { number, name, machine, transpose: 0, offset_param: None, z_param: None });
        }
    }
    song.instruments.sort_by_key(|i| i.number);
    Ok(())
}

pub fn drop_number(song: &mut Song, machine: MachineId) {
    song.instruments.retain(|i| i.machine != machine);
}

pub fn midi_all() -> MachineKind {
    MachineKind::MidiIn(MidiSource::All)
}
