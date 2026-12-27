//! A whole song as text, which [`song_in`](super::song_in) makes the same song of.
//!
//! ```text
//! song "Night Bus" bpm=172 lpb=4 volume=-3dB
//! machine Bass type=Growl ins=01 Cutoff=800Hz
//! cable Bass -> Master gain=-6dB
//! pattern Riff rows=64
//! row: Bass
//! 00:  D-3
//! end
//! lane Bass
//!   Riff x8
//! end
//! ```

use super::cable;
use super::find::{machine_name, param_label, pattern_name, sample_name, target_name};
use super::grid::{self, View};
use super::machine::{changed_params, type_word};
use super::names::{in_quotes, quote};
use super::sequence::{show_lane, LanePart};
use super::units::{show_gain, show_key, time_text};
use super::value::{Scale, Voice};
use hum_link::PluginChoice;
use hum_song::{Instrument, LoopMode, Machine, MachineKind, MidiSource, ParamTarget, Pattern, Sample, Song, MASTER_VOLUME};

/// All of the song.
pub fn show(song: &Song, voice: &mut dyn Voice, plugins: &[PluginChoice]) -> String {
    let mut lines = settings(song, voice);
    let mut part = |lines_of_part: Vec<String>| {
        if !lines_of_part.is_empty() {
            lines.push(String::new());
            lines.extend(lines_of_part);
        }
    };
    part(machines(song, voice, plugins));
    part(instruments(song));
    part(song.cables.iter().map(|cable| format!("cable {}", cable::show(song, voice, cable))).collect());
    part(song.samples.iter().map(|sample| sample_line(song, sample)).collect());
    song.patterns.iter().for_each(|pattern| part(vec![pattern_block(song, voice, pattern)]));
    song.lanes.iter().for_each(|lane| part(vec![show_lane(song, voice, lane, LanePart::Both)]));
    lines.join("\n")
}

/// Title, tempo, loop and markers.
pub fn settings(song: &Song, voice: &mut dyn Voice) -> Vec<String> {
    let level = ParamTarget { machine: song.master_id(), param: MASTER_VOLUME };
    let mut line = format!("song {}", in_quotes(&song.title));
    if !song.author.is_empty() {
        line.push_str(&format!(" author={}", in_quotes(&song.author)));
    }
    let volume = song.master().param(MASTER_VOLUME).map_or(1.0, |param| param.value);
    let volume = Scale::new(song, voice, level).map_or(volume.to_string(), |mut scale| scale.exact(volume));
    line.push_str(&format!(" bpm={} lpb={} tpl={} beats_per_bar={} volume={volume}", song.tempo(), song.lpb, song.tpl, song.beats_per_bar));
    let mut lines = vec![line];
    if !song.message.is_empty() {
        lines.push(format!("message {}", in_quotes(&song.message)));
    }
    if (song.loop_on, song.loop_start, song.loop_end) != (false, 0.0, 16.0) {
        let on = if song.loop_on { "on" } else { "off" };
        lines.push(format!("loop {} {} {on}", time_text(song, song.loop_start), time_text(song, song.loop_end)));
    }
    lines.extend(song.markers.iter().map(|marker| format!("marker {} {}", time_text(song, marker.at), in_quotes(&marker.name))));
    lines
}

/// Whether the machine's line alone gives back this instrument.
fn is_plain(song: &Song, machine: &Machine, instrument: &Instrument) -> bool {
    let offset = machine.params.iter().find(|param| param.name.trim().eq_ignore_ascii_case("offset")).map(|param| param.id);
    let is_only = song.instruments.iter().filter(|other| other.machine == machine.id).count() == 1;
    let extras = (instrument.transpose, instrument.offset_param, instrument.z_param);
    is_only && instrument.name == machine.name && !machine.name.is_empty() && extras == (0, offset, None)
}

pub fn machines(song: &Song, voice: &mut dyn Voice, plugins: &[PluginChoice]) -> Vec<String> {
    song.machines.iter().filter_map(|machine| machine_line(song, voice, plugins, machine)).collect()
}

/// Nothing for a master that is as in every new song.
pub fn machine_line(song: &Song, voice: &mut dyn Voice, plugins: &[PluginChoice], machine: &Machine) -> Option<String> {
    let is_master = machine.kind == MachineKind::Master;
    let is_usual = machine.name == "Master" && machine.place == (0, 0) && !machine.muted && !machine.bypassed;
    if is_master && is_usual {
        return None;
    }
    let mut line = format!("machine {} type={}", machine_name(song, machine.id), type_word(plugins, machine));
    if let MachineKind::MidiIn(MidiSource::Device(device)) = &machine.kind {
        line.push_str(&format!(" device={}", in_quotes(device)));
    }
    // The layout finds its own places again; those of a person have to be said.
    if !song.tidy {
        line.push_str(&format!(" at={},{}", machine.place.0, machine.place.1));
    }
    if !machine.ports.note_in.is_empty() {
        let plain = song.instruments.iter().find(|instrument| instrument.machine == machine.id && is_plain(song, machine, instrument));
        line.push_str(&plain.map_or(" ins=none".to_owned(), |instrument| format!(" ins={:02X}", instrument.number)));
    }
    line.push_str(if machine.muted { " muted" } else { "" });
    line.push_str(if machine.bypassed { " bypassed" } else { "" });
    line.push_str(if machine.solo { " solo" } else { "" });
    if machine.kind == MachineKind::Macro {
        line.extend(knobs(machine).map(|names| format!(" knobs={}", in_quotes(&names))));
    }
    if !is_master {
        line.extend(changed_params(song, voice, machine).into_iter().map(|setting| format!(" {setting}")));
    }
    if crate::deed::sampler::is_sampler(machine) {
        line.push_str("   ; a sampler. What it plays is not in this text: instrument_set with its name alone tells");
    }
    Some(line)
}

/// The names of a macro's knobs, as far as they were given some.
fn knobs(machine: &Machine) -> Option<String> {
    let usual = MachineKind::Macro.params();
    let named = |(param, usual): (&hum_song::Param, &hum_song::Param)| if param.name == usual.name { String::new() } else { param.name.replace(',', "\\,") };
    let names: Vec<_> = machine.params.iter().zip(&usual).map(named).collect();
    let last = names.iter().rposition(|name| !name.is_empty())?;
    Some(names[..=last].join(", "))
}

/// Those that the lines of the machines do not say.
pub fn instruments(song: &Song) -> Vec<String> {
    let line = |instrument: &Instrument| {
        let machine = song.machine(instrument.machine)?;
        if is_plain(song, machine, instrument) {
            return None;
        }
        let mut line = format!("instrument {:02X} {} name={}", instrument.number, machine_name(song, machine.id), in_quotes(&instrument.name));
        if instrument.transpose != 0 {
            line.push_str(&format!(" transpose={:+}", instrument.transpose));
        }
        line.push_str(&format!(" offset={}", instrument.offset_param.map_or("none".to_owned(), |id| quote(&param_label(machine, id)))));
        line.extend(instrument.z_param.map(|target| format!(" z={}", target_name(song, target))));
        Some(line)
    };
    song.instruments.iter().filter_map(line).collect()
}

pub fn sample_line(song: &Song, sample: &Sample) -> String {
    let mut line = format!("sample {} file={}", sample_name(song, sample.id), in_quotes(&sample.file));
    line.push_str(&format!(" frames={} rate={} channels={}", sample.frames, sample.rate, sample.channels));
    if sample.root != 60 {
        line.push_str(&format!(" root={}", show_key(sample.root)));
    }
    if sample.cents != 0.0 {
        line.push_str(&format!(" cents={}", sample.cents));
    }
    if let Some(looping) = &sample.looping {
        let mode = if looping.mode == LoopMode::PingPong { " pingpong" } else { "" };
        line.push_str(&format!(" loop={}-{}{mode}", looping.start, looping.end));
    }
    if !sample.slices.is_empty() {
        let slices: Vec<_> = sample.slices.iter().map(u64::to_string).collect();
        line.push_str(&format!(" slices={}", slices.join(",")));
    }
    line
}

/// `pattern Beat rows=64`
pub fn pattern_head(song: &Song, pattern: &Pattern) -> String {
    let lpb = if pattern.lpb == 0 { String::new() } else { format!(" lpb={}", pattern.lpb) };
    format!("pattern {} rows={}{lpb}", pattern_name(song, pattern.id), pattern.rows)
}

pub fn pattern_block(song: &Song, voice: &mut dyn Voice, pattern: &Pattern) -> String {
    let body = grid::show(song, voice, pattern, &View { all: true, ..View::default() });
    format!("{}\n{body}{}end", pattern_head(song, pattern), if body.is_empty() { "" } else { "\n" })
}

/// What the loudness of the song is, for the overview.
pub fn volume_in_words(song: &Song) -> String {
    song.master().param(MASTER_VOLUME).map_or(String::new(), |param| show_gain(param.value as f32).split('@').next().unwrap_or("").replace("dB", " dB"))
}
