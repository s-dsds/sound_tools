//! What the panel lists for a machine or a cable, from the song as it is.

use crate::commands::Cmd;
use crate::text;
use hum_song::{CableId, CableKind, MachineId, MachineKind, Song};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selected {
    Machine(MachineId),
    Cable(CableId),
}

/// A line of the panel that the cursor can stand on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    // Of a machine.
    Name,
    /// The devices that a MIDI input hears.
    Source,
    Number,
    Sound,
    Mute,
    Solo,
    Bypass,
    Param(u32),
    /// A cable from or to the machine: its gain can be set from here.
    Cable(CableId),
    /// A control cable, listed under the knob it leaves.
    Rule(CableId),
    // Of a cable.
    FromPort,
    ToPort,
    Gain,
    Pan,
    Low,
    High,
    Transpose,
    Channel,
    Knob,
    Target,
    CableMute,
    Curve,
    /// A command, as a line to press.
    Do(Cmd),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// A bar across the panel: a title and something at its right end.
    Head(String, String),
    /// A group of parameters.
    Group(String),
    /// A label and a value that cannot be changed.
    Fact(&'static str, String),
    Field(Field),
}

pub fn lines(song: &Song, selected: Selected, sounds: usize, editor: bool) -> Vec<Line> {
    match selected {
        Selected::Machine(id) => machine(song, id, sounds, editor),
        Selected::Cable(id) => cable(song, id),
    }
}

fn machine(song: &Song, id: MachineId, sounds: usize, editor: bool) -> Vec<Line> {
    let Some(machine) = song.machine(id) else { return Vec::new() };
    let mut lines = vec![Line::Field(Field::Name)];
    let kind = match &machine.kind {
        MachineKind::Plugin(plugin) => format!("{}, {}", text::kind(machine), plugin.name),
        _ => text::kind(machine).to_owned(),
    };
    lines.push(Line::Fact("Kind", kind));
    lines.push(Line::Fact("Ports", text::ports(machine)));
    if matches!(machine.kind, MachineKind::MidiIn(_)) {
        lines.push(Line::Field(Field::Source));
    }
    if !machine.ports.note_in.is_empty() {
        lines.push(Line::Field(Field::Number));
    }
    if sounds > 0 {
        lines.push(Line::Field(Field::Sound));
    }
    if machine.kind != MachineKind::Macro {
        lines.push(Line::Field(Field::Mute));
    }
    if song.can_be_solo(id) {
        lines.push(Line::Field(Field::Solo));
    }
    if matches!(machine.kind, MachineKind::Plugin(_)) && !machine.ports.audio_in.is_empty() {
        lines.push(Line::Field(Field::Bypass));
    }
    if editor {
        lines.push(Line::Field(Field::Do(Cmd::Open)));
    }

    let under_a_knob = |c: &&hum_song::Cable| c.from == id && matches!(c.kind, CableKind::Control { .. });
    let cables = song.cables.iter().filter(|c| (c.from == id || c.to == id) && !under_a_knob(c));
    let count = cables.clone().count();
    if count > 0 {
        lines.push(Line::Head("Cables".into(), count.to_string()));
        // What comes in stands above what goes out.
        let (coming, going): (Vec<_>, Vec<_>) = cables.partition(|c| c.to == id);
        lines.extend(coming.iter().chain(&going).map(|c| Line::Field(Field::Cable(c.id))));
    }

    let shown = machine.params.iter().filter(|p| !p.hidden);
    let count = shown.clone().count();
    if count > 0 {
        let title = if machine.kind == MachineKind::Macro { "Knobs" } else { "Parameters" };
        lines.push(Line::Head(title.into(), count.to_string()));
    }
    let mut group = "";
    for param in shown {
        if param.module != group {
            group = &param.module;
            lines.push(Line::Group(if group.is_empty() { "Others".into() } else { group.to_owned() }));
        }
        lines.push(Line::Field(Field::Param(param.id)));
        let leaving = song.cables.iter().filter(under_a_knob);
        let of_it = leaving.filter(|c| matches!(c.kind, CableKind::Control { knob, .. } if knob == param.id));
        lines.extend(of_it.map(|c| Line::Field(Field::Rule(c.id))));
    }
    lines
}

fn cable(song: &Song, id: CableId) -> Vec<Line> {
    let Some(cable) = song.cable(id) else { return Vec::new() };
    let fields: &[Field] = match cable.kind {
        CableKind::Audio { .. } => {
            &[Field::FromPort, Field::ToPort, Field::Gain, Field::Pan, Field::CableMute, Field::Do(Cmd::InsertEffect), Field::Do(Cmd::Record)]
        }
        CableKind::Notes { .. } => &[
            Field::FromPort,
            Field::ToPort,
            Field::Low,
            Field::High,
            Field::Transpose,
            Field::Channel,
            Field::CableMute,
            Field::Curve,
        ],
        CableKind::Control { .. } => &[Field::Knob, Field::Target, Field::CableMute, Field::Curve],
    };
    let mut lines: Vec<Line> = fields.iter().map(|field| Line::Field(*field)).collect();
    if let CableKind::Control { knob: of, .. } = cable.kind {
        let twin = |c: &&hum_song::Cable| c.id != id && matches!(c.kind, CableKind::Control { knob, .. } if knob == of);
        let others: Vec<Line> = song.cables_out_of(cable.from).filter(twin).map(|c| Line::Field(Field::Rule(c.id))).collect();
        if !others.is_empty() {
            // Before the curve, which is drawn below all lines.
            let at = lines.len() - 1;
            let head = Line::Head("The same knob moves".into(), others.len().to_string());
            lines.splice(at..at, std::iter::once(head).chain(others));
        }
    }
    lines
}
