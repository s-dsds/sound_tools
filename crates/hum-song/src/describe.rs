//! The song as a page of plain text, for whoever cannot see it: an assistant, a log, a test.

use crate::{Cable, CableKind, ClipContent, Column, EnvTarget, Instrument, Lane, Machine, MachineId, MachineKind, MidiSource};
use crate::{ParamTarget, Pattern, PortSide, Sample, Song, Transfer};
use std::fmt::Write;

/// Every part with its id, so that it can be named in an edit. Numbers in brackets are ids; instruments have their
/// own numbers, in hex as in the patterns.
pub fn describe(song: &Song) -> String {
    let mut page = String::new();
    let title = if song.title.is_empty() { "Untitled song".to_owned() } else { quoted(&song.title) };
    let author = if song.author.is_empty() { String::new() } else { format!(" by {}", one_line(&song.author)) };
    page.push_str(&format!("{title}{author}\n"));
    let length = song.length();
    page.push_str(&format!(
        "{} BPM, {} rows in a beat, {} ticks in a row, {} beats in a bar, {} beats long ({})\n",
        number(song.tempo()),
        song.lpb,
        song.tpl,
        song.beats_per_bar,
        number(length),
        clock(song.seconds_between(0.0, length)),
    ));
    if song.loop_on {
        page.push_str(&format!("Loop on, beat {} to {}\n", number(song.loop_start), number(song.loop_end)));
    }
    if !song.message.trim().is_empty() {
        page.push_str(&format!("Message: {}\n", one_line(song.message.trim())));
    }
    section(&mut page, "Machines", song.machines.iter().map(|machine| machine_line(machine)));
    section(&mut page, "Cables", song.cables.iter().map(|cable| cable_line(song, cable)));
    section(&mut page, "Instruments", song.instruments.iter().map(|instrument| instrument_line(song, instrument)));
    section(&mut page, "Patterns", song.patterns.iter().map(|pattern| pattern_line(song, pattern)));
    section(&mut page, "Lanes", song.lanes.iter().map(|lane| lane_lines(song, lane)));
    section(&mut page, "Samples", song.samples.iter().map(|sample| sample_line(sample)));
    let markers = song.markers.iter().map(|marker| format!("beat {}: {}", number(marker.at), one_line(&marker.name)));
    section(&mut page, "Markers", markers);
    page
}

/// One machine with all of its parameters and cables.
pub fn describe_machine(song: &Song, id: MachineId) -> Option<String> {
    let machine = song.machine(id)?;
    let mut page = format!("{}\n", machine_line(machine));
    let params = machine.params.iter().map(|param| {
        let module = if param.module.is_empty() { String::new() } else { format!("{}/", one_line(&param.module)) };
        let mut line = format!("{} {module}{}: {}", param.id, one_line(&param.name), number(param.value));
        // Writing to a text cannot fail.
        let _ = write!(line, " ({} to {}, default {}", number(param.min), number(param.max), number(param.default));
        line.push_str(if param.stepped { ", whole numbers" } else { "" });
        line.push_str(if param.automatable { ")" } else { ", cannot be automated)" });
        line
    });
    section(&mut page, "Parameters", params);
    let cables = song.cables.iter().filter(|cable| cable.from == id || cable.to == id);
    section(&mut page, "Cables", cables.map(|cable| cable_line(song, cable)));
    Some(page)
}

fn section(page: &mut String, title: &str, lines: impl Iterator<Item = String>) {
    let lines: Vec<_> = lines.collect();
    if lines.is_empty() {
        return page.push_str(&format!("\n{title}: none\n"));
    }
    page.push_str(&format!("\n{title}:\n"));
    lines.iter().for_each(|line| page.push_str(&format!("  {line}\n")));
}

fn machine_line(machine: &Machine) -> String {
    let kind = match &machine.kind {
        MachineKind::Plugin(plugin) => format!("plugin {}, {} {}", quoted(machine.kind.word()), plugin.format, plugin.id),
        MachineKind::MidiIn(MidiSource::All) => "MIDI in, every device".to_owned(),
        MachineKind::MidiIn(MidiSource::Device(name)) => format!("MIDI in, {}", quoted(name)),
        kind => kind.word().to_lowercase(),
    };
    let mut parts = vec![kind];
    for side in [PortSide::AudioIn, PortSide::AudioOut, PortSide::NoteIn, PortSide::NoteOut] {
        let names: Vec<_> = machine.ports.side(side).iter().map(|name| one_line(name)).collect();
        if !names.is_empty() {
            parts.push(format!("{side}: {}", names.join(", ")));
        }
    }
    if !machine.params.is_empty() {
        parts.push(count(machine.params.len(), "parameter"));
    }
    parts.extend(machine.muted.then(|| "muted".to_owned()));
    parts.extend(machine.bypassed.then(|| "bypassed".to_owned()));
    parts.extend(machine.solo.then(|| "solo".to_owned()));
    format!("[{}] {} ({})", machine.id.0, one_line(&machine.name), parts.join("; "))
}

fn cable_line(song: &Song, cable: &Cable) -> String {
    let end = |id: MachineId, side: PortSide, port: u16| match song.machine(id) {
        // The port is only worth a word where there is a choice.
        Some(machine) if machine.ports.side(side).len() > 1 => {
            let port = machine.ports.side(side).get(usize::from(port)).map_or("?".to_owned(), |name| one_line(name));
            format!("{}:{port}", one_line(&machine.name))
        }
        _ => machine_name(song, id),
    };
    let (from, to, mut rule) = match &cable.kind {
        CableKind::Audio { from_port, to_port, gain, pan } => {
            let pan = if *pan == 0.0 { String::new() } else { format!(", pan {}", number((*pan).into())) };
            let ends = (end(cable.from, PortSide::AudioOut, *from_port), end(cable.to, PortSide::AudioIn, *to_port));
            (ends.0, ends.1, format!("audio, {}{pan}", decibels(*gain)))
        }
        CableKind::Notes { from_port, to_port, rule } => {
            let mut text = "notes".to_owned();
            if (rule.key_low, rule.key_high) != (0, 127) {
                text.push_str(&format!(", keys {} to {}", rule.key_low, rule.key_high));
            }
            if rule.transpose != 0 {
                text.push_str(&format!(", {:+} semitones", rule.transpose));
            }
            if rule.velocity != Transfer::identity() {
                text.push_str(&format!(", velocity {}", transfer_text(&rule.velocity)));
            }
            text.extend(rule.channel.map(|channel| format!(", channel {channel}")));
            (end(cable.from, PortSide::NoteOut, *from_port), end(cable.to, PortSide::NoteIn, *to_port), text)
        }
        CableKind::Control { knob, param, transfer } => {
            let name = |machine, param| target_name(song, ParamTarget { machine, param });
            let rule = format!("control, {}", transfer_text(transfer));
            (name(cable.from, *knob), name(cable.to, *param), rule)
        }
    };
    rule.push_str(if cable.muted { ", muted" } else { "" });
    format!("[{}] {from} -> {to} ({rule})", cable.id.0)
}

fn transfer_text(transfer: &Transfer) -> String {
    let points = transfer.points.iter().map(|&(from, to)| format!("{} gives {}", number(from.into()), number(to.into())));
    let points: Vec<_> = points.collect();
    if points.is_empty() {
        "unchanged".to_owned()
    } else {
        points.join(", ")
    }
}

fn instrument_line(song: &Song, instrument: &Instrument) -> String {
    let transpose = if instrument.transpose == 0 { String::new() } else { format!(", {:+} semitones", instrument.transpose) };
    let target = |param| target_name(song, ParamTarget { machine: instrument.machine, param });
    let offset = instrument.offset_param.map_or(String::new(), |param| format!(", Oxx sets {}", target(param)));
    let free = instrument.z_param.map_or(String::new(), |param| format!(", Zxx sets {}", target_name(song, param)));
    let machine = machine_name(song, instrument.machine);
    format!("{:02X} {} -> {machine}{transpose}{offset}{free}", instrument.number, one_line(&instrument.name))
}

fn pattern_line(song: &Song, pattern: &Pattern) -> String {
    let (rows, beats) = (pattern.rows, number(song.pattern_beats(pattern)));
    let mut line = format!("[{}] {}: {rows} rows, {beats} beats", pattern.id.0, one_line(&pattern.name));
    line.push_str(&format!(", {}", count(pattern.note_count(), "note")));
    let clips = song.lanes.iter().flat_map(|lane| &lane.clips);
    let used = clips.filter(|clip| matches!(clip.content, ClipContent::Pattern { pattern: id, .. } if id == pattern.id)).count();
    line.push_str(&format!(", in {}", count(used, "clip")));
    let unknown = pattern.instruments().into_iter().filter(|&number| song.instrument(number).is_none());
    let unknown: Vec<_> = unknown.map(|number| format!("{number:02X}")).collect();
    if !unknown.is_empty() {
        line.push_str(&format!("; names instruments that do not exist: {}", unknown.join(", ")));
    }
    for (index, track) in pattern.tracks.iter().enumerate() {
        let columns = track.columns.iter().map(|column| match column {
            Column::Notes(_) => "notes".to_owned(),
            Column::Param(param) => target_name(song, param.target),
        });
        let columns: Vec<_> = columns.collect();
        let instrument = if track.instrument == 0 { String::new() } else { format!(", instrument {:02X}", track.instrument) };
        let muted = if track.muted { ", muted" } else { "" };
        line.push_str(&format!("\n      track {index} {}: {}{instrument}{muted}", one_line(&track.name), columns.join(" | ")));
    }
    for curve in &pattern.curves {
        line.push_str(&format!("\n      curve for {}, {}", target_name(song, curve.target), count(curve.points.len(), "point")));
    }
    line
}

fn lane_lines(song: &Song, lane: &Lane) -> String {
    let mut line = format!("[{}] {}", lane.id.0, one_line(&lane.name));
    line.extend(lane.tape.map(|tape| format!(", through {}", machine_name(song, tape))));
    line.push_str(if lane.muted { ", muted" } else { "" });
    line.push_str(if lane.solo { ", solo" } else { "" });
    let mut clips: Vec<_> = lane.clips.iter().collect();
    clips.sort_by(|a, b| a.start.total_cmp(&b.start));
    for clip in clips {
        let content = match &clip.content {
            ClipContent::Pattern { pattern, first_row } => {
                let name = song.pattern(*pattern).map_or("?".to_owned(), |pattern| one_line(&pattern.name));
                let from = if *first_row == 0 { String::new() } else { format!(" from row {first_row:02X}") };
                format!("pattern {name}{from}")
            }
            ClipContent::Audio(audio) => {
                let name = song.sample(audio.sample).map_or("?".to_owned(), |sample| one_line(&sample.name));
                let mut text = format!("sample {name}");
                if audio.offset != 0.0 {
                    text.push_str(&format!(" from {} s", number(audio.offset)));
                }
                if audio.gain != 1.0 {
                    text.push_str(&format!(", {}", decibels(audio.gain)));
                }
                if audio.pitch != 0.0 {
                    text.push_str(&format!(", {:+} semitones", audio.pitch));
                }
                text.push_str(if audio.reverse { ", reversed" } else { "" });
                text
            }
        };
        let muted = if clip.muted { ", muted" } else { "" };
        let (start, end) = (number(clip.start), number(clip.end()));
        line.push_str(&format!("\n      [{}] beat {start} to {end}: {content}{muted}", clip.id.0));
    }
    for envelope in &lane.envelopes {
        let target = match envelope.target {
            EnvTarget::Param(target) => target_name(song, target),
            EnvTarget::CableGain(id) => format!("the gain of cable {}", id.0),
        };
        line.push_str(&format!("\n      [{}] envelope for {target}, {}", envelope.id.0, count(envelope.points.len(), "point")));
    }
    line
}

fn sample_line(sample: &Sample) -> String {
    let seconds = sample.frames as f64 / f64::from(sample.rate.max(1));
    let name = one_line(&sample.name);
    let mut line = format!("[{}] {name}: {}, {} s", sample.id.0, one_line(&sample.file), number(seconds));
    line.push_str(&format!(", {} at {} Hz", count(sample.channels.into(), "channel"), sample.rate));
    line.push_str(if sample.looping.is_some() { ", looped" } else { "" });
    if !sample.slices.is_empty() {
        line.push_str(&format!(", {} slices", sample.slices.len() + 1));
    }
    line
}

fn machine_name(song: &Song, id: MachineId) -> String {
    song.machine(id).map_or_else(|| format!("missing machine {}", id.0), |machine| one_line(&machine.name))
}

/// `Bass.Cutoff`
fn target_name(song: &Song, target: ParamTarget) -> String {
    let param = song.target(target).map_or_else(|_| format!("parameter {}", target.param), |param| one_line(&param.name));
    format!("{}.{param}", machine_name(song, target.machine))
}

/// Names are free text; one with a line break in it must not look like a part of the page.
fn one_line(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", one_line(text))
}

/// At most three digits behind the point, and none that say nothing.
fn number(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

/// `1 clip`, `2 clips`
fn count(number: usize, what: &str) -> String {
    format!("{number} {what}{}", if number == 1 { "" } else { "s" })
}

fn decibels(gain: f32) -> String {
    if gain == 0.0 {
        return "silent".to_owned();
    }
    let level = format!("{} dB", number((f64::from(gain.abs()).log10() * 200.0).round() / 10.0));
    if gain < 0.0 {
        level + ", inverted"
    } else {
        level
    }
}

/// Minutes and seconds.
fn clock(seconds: f64) -> String {
    let seconds = seconds.round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
