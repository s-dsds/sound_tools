//! Reads the lists a plugin offers into plain types. Main thread.

use crate::{AudioPort, NoteDialect, NoteName, NotePort, ParamFlags, ParamInfo};
use clack_extensions::audio_ports::{AudioPortFlags, AudioPortInfoBuffer, PluginAudioPorts};
use clack_extensions::note_name::{NoteNameBuffer, PluginNoteName};
use clack_extensions::note_ports::{self, NotePortInfoBuffer, PluginNotePorts};
use clack_extensions::params::{ParamInfoBuffer, ParamInfoFlags, PluginParams};
use clack_host::events::Match;
use clack_host::prelude::PluginMainThreadHandle;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// None for a port the plugin counts but does not describe: then nobody can know what buffer it wants.
pub(super) fn audio_ports(ext: Option<PluginAudioPorts>, plugin: &PluginMainThreadHandle, input: bool) -> Option<Vec<AudioPort>> {
    let Some(ext) = ext else { return Some(Vec::new()) };
    let mut buffer = AudioPortInfoBuffer::new();
    let ports = (0..ext.count(plugin, input)).map(|index| {
        let port = ext.get(plugin, index, input, &mut buffer)?;
        Some(AudioPort {
            id: port.id.get(),
            name: text(port.name),
            channels: port.channel_count as usize,
            main: port.flags.contains(AudioPortFlags::IS_MAIN),
        })
    });
    ports.collect()
}

pub(super) fn note_ports(ext: Option<PluginNotePorts>, plugin: &PluginMainThreadHandle, input: bool) -> Vec<NotePort> {
    const DIALECTS: [(note_ports::NoteDialect, NoteDialect); 4] = [
        (note_ports::NoteDialect::Clap, NoteDialect::Clap),
        (note_ports::NoteDialect::Midi, NoteDialect::Midi),
        (note_ports::NoteDialect::MidiMpe, NoteDialect::MidiMpe),
        (note_ports::NoteDialect::Midi2, NoteDialect::Midi2),
    ];
    let Some(ext) = ext else { return Vec::new() };
    let mut buffer = NotePortInfoBuffer::new();
    let mut ports = Vec::new();
    for index in 0..ext.count(plugin, input) {
        // Notes name their port by index, so one that is not described still takes its place.
        let port = ext.get(plugin, index, input, &mut buffer);
        ports.push(port.map_or(NotePort { id: u32::MAX, name: String::new(), dialects: Vec::new(), preferred: None }, |port| {
            let supported = |(theirs, ours): (_, NoteDialect)| port.supported_dialects.supports(theirs).then_some(ours);
            let preferred = DIALECTS.into_iter().find(|(theirs, _)| Some(*theirs) == port.preferred_dialect);
            NotePort {
                id: port.id.get(),
                name: text(port.name),
                dialects: DIALECTS.into_iter().filter_map(supported).collect(),
                preferred: preferred.map(|(_, ours)| ours),
            }
        }));
    }
    ports
}

pub(super) fn params(ext: Option<PluginParams>, plugin: &PluginMainThreadHandle) -> Vec<ParamInfo> {
    let Some(ext) = ext else { return Vec::new() };
    let mut buffer = ParamInfoBuffer::new();
    let mut params = Vec::new();
    for index in 0..ext.count(plugin) {
        let Some(param) = ext.get_info(plugin, index, &mut buffer) else { continue };
        let has = |flag| param.flags.contains(flag);
        params.push(ParamInfo {
            id: param.id.get(),
            name: text(param.name),
            module: text(param.module),
            min: param.min_value,
            max: param.max_value,
            default: param.default_value,
            flags: ParamFlags {
                automatable: has(ParamInfoFlags::IS_AUTOMATABLE),
                modulatable: has(ParamInfoFlags::IS_MODULATABLE),
                stepped: has(ParamInfoFlags::IS_STEPPED),
                choice: has(ParamInfoFlags::IS_ENUM),
                periodic: has(ParamInfoFlags::IS_PERIODIC),
                hidden: has(ParamInfoFlags::IS_HIDDEN),
                read_only: has(ParamInfoFlags::IS_READONLY),
                bypass: has(ParamInfoFlags::IS_BYPASS),
                requires_process: has(ParamInfoFlags::REQUIRES_PROCESS),
            },
        });
    }
    params
}

pub(super) fn note_names(ext: Option<PluginNoteName>, plugin: &PluginMainThreadHandle) -> Vec<NoteName> {
    let Some(ext) = ext else { return Vec::new() };
    let one = |which: Match<u16>| match which {
        Match::Specific(value) => Some(value),
        Match::All => None,
    };
    let mut buffer = NoteNameBuffer::new();
    let mut names = Vec::new();
    for index in 0..ext.count(plugin) as u32 {
        if let Some(name) = ext.get(plugin, index, &mut buffer) {
            names.push(NoteName { name: text(name.name), port: one(name.port), channel: one(name.channel), key: one(name.key) });
        }
    }
    names
}
