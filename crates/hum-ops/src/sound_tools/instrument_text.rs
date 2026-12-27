//! A sampler instrument as text.

use super::args::short;
use super::instrument::{filter_word, numbers, of_layer, picked};
use crate::deed::sampler::{self, keys_of};
use crate::measure::words;
use crate::Workspace;
use hum_song::{MachineId, Note};
use layers_engine::{Clip, Envelope, Envelopes, Layer, Loop, LoopMode, Quality, Source, State, Trigger, Unit, PARAMS};

fn note(key: u8) -> String {
    Note::Key(key.min(119)).to_string()
}

/// `C-3`, `C-3 to B-4` or `all keys`.
fn range(low: u8, high: u8) -> String {
    match (low, high) {
        (0, 119..) => "all keys".to_owned(),
        _ if low == high => note(low),
        _ => format!("{} to {}", note(low), note(high)),
    }
}

/// The instrument as it is now, a line for each layer.
pub(super) fn describe(ws: &Workspace, id: MachineId) -> String {
    let song = ws.song();
    let Some(machine) = song.machine(id) else { return String::new() };
    let state = match sampler::read(machine) {
        Ok(state) => state,
        Err(why) => return why,
    };
    let numbers: Vec<String> = numbers(song, id).iter().map(|number| format!("{number:02X}")).collect();
    let number = if numbers.is_empty() { "without an instrument number, so no pattern can play it".to_owned() } else { format!("instrument {}", numbers.join(", ")) };
    let mut lines = vec![format!("sampler \"{}\", {number}{}", machine.name, picked(state.instrument.pick))];
    lines.push(format!("  {}", new_note(&state)));
    for (layer, number) in state.instrument.layers.iter().zip(1..) {
        lines.push(format!("  {number:>2}  {}", line(ws, layer)));
    }
    if state.instrument.layers.is_empty() {
        lines.push("  no layers: it is silent".to_owned());
    }
    lines.extend(turned(&state).map(|settings| format!("  parameters that are turned: {settings}")));
    let envelopes = &state.instrument.envelopes;
    lines.extend(drawn(envelopes).into_iter().map(|line| format!("  {line}")));
    if envelopes.fade_out > 0.0 {
        let unit = if envelopes.fade_unit == Unit::Beats { "beats" } else { "s" };
        lines.push(format!("  fades out over {} {unit} once the key is up", envelopes.fade_out));
    }
    lines.join("\n")
}

/// The parameters that are not as they are by default, for a filter or a short decay that nobody remembers explains
/// much. How new notes behave has a line of its own.
fn turned(state: &State) -> Option<String> {
    let own_line = |key: &str| key.starts_with("new_note");
    let all = PARAMS.iter().enumerate().filter(|(index, param)| !own_line(param.spec.key) && state.value(*index) != param.spec.default);
    let words: Vec<String> = all.map(|(index, param)| format!("{} {}", param.spec.name, param.spec.text(state.value(index)))).collect();
    (!words.is_empty()).then(|| words.join(", "))
}

/// A line for each envelope that is on.
fn drawn(envelopes: &Envelopes) -> Vec<String> {
    let all = [("volume", &envelopes.volume, ""), ("pan", &envelopes.pan, ""), ("pitch", &envelopes.pitch, " semitones"), ("filter", &envelopes.filter, " octaves")];
    all.into_iter().filter(|(_, envelope, _)| envelope.on).map(|(name, envelope, unit)| format!("{name} envelope: {}", curve(envelope, unit))).collect()
}

fn new_note(state: &State) -> String {
    let choice = |key: &str| state.params.get(key).copied().unwrap_or(0.0) as usize;
    let what = ["cuts", "leaves", "lets go of", "fades out"].get(choice("new_note")).copied().unwrap_or("cuts");
    let which = ["the old one on the same key", "the old one of the same layer", "the old one of the same track", "all old ones"];
    format!("a new note {what} {}", which.get(choice("new_note_scope")).copied().unwrap_or(which[0]))
}

fn line(ws: &Workspace, layer: &Layer) -> String {
    let sample = of_layer(ws, layer);
    let rate = sample.map_or(48_000.0, |sample| f64::from(sample.rate.max(1)));
    let time = |frame: u32| words::time(f64::from(frame) / rate);
    let mut parts = vec![match sample {
        Some(sample) => format!("\"{}\"", sample.name),
        None if layer.source.path().is_some() => format!("the file \"{}\", which is no sample of the song", short(&layer.source.name())),
        None => format!("wave {}", layer.source.name()),
    }];
    let (low, high) = keys_of(layer);
    if layer.slices.on {
        parts.push(format!("slices 1 to {} on {}", layer.slices.markers.len(), range(low, high)));
    } else {
        parts.push(format!("{}, root {}", range(low, high), note(layer.root)));
        // A wave goes round by nature: only another loop than its own is worth a word.
        let own = matches!(&layer.source, Source::Wave(wave) if wave.loops() == layer.main_loop);
        if layer.main_loop.is_on() && !own {
            parts.push(loop_words(&layer.main_loop, "loops", &time));
        }
        if layer.sustain_loop.is_on() {
            parts.push(loop_words(&layer.sustain_loop, "while held loops", &time));
        }
    }
    if layer.velocities != [1, 127] {
        parts.push(format!("velocity {} to {}", layer.velocities[0], layer.velocities[1]));
    }
    let tune = layer.tune + layer.cents / 100.0;
    if tune != 0.0 {
        parts.push(format!("tuned {tune:+.2}"));
    }
    if layer.gain != 0.0 {
        let into = match layer.clip {
            Clip::Hard => " into hard clipping",
            Clip::Soft => " into soft clipping",
            Clip::Fold => " folded back",
            Clip::Off => "",
        };
        parts.push(format!("gain {:+.1} dB{into}", layer.gain));
    }
    if layer.level != 0.0 {
        parts.push(format!("level {:+.1} dB", layer.level));
    }
    if layer.pan != 0.0 {
        parts.push(format!("pan {:+.2}", layer.pan));
    }
    if layer.start > 0 || layer.end.is_some() {
        parts.push(format!("from {} to {}", time(layer.start), layer.end.map_or("the end".to_owned(), time)));
    }
    if layer.stretch.on {
        parts.push(format!("stretched, speed {}, cycles of {} ms", layer.stretch.speed, layer.stretch.cycle));
    }
    if layer.key_tracking != 1.0 {
        parts.push(format!("tracking {}", layer.key_tracking));
    }
    if let Some(adsr) = &layer.adsr {
        parts.push(format!("its own attack {} s, decay {} s, sustain {}, release {} s", adsr.attack, adsr.decay, adsr.sustain, adsr.release));
    }
    if let Some(filter) = &layer.filter {
        parts.push(format!("its own filter {} at {} Hz, resonance {}, drive {} dB", filter_word(filter.kind), filter.cutoff, filter.resonance, filter.drive));
    }
    if let Some(envelopes) = &layer.envelopes {
        parts.push(format!("its own {}", drawn(envelopes).join(" and ")));
    }
    let quality = match layer.quality {
        Quality::Stepped => "stepped",
        Quality::Linear => "linear",
        Quality::Cubic => "cubic",
        Quality::Sinc => "",
    };
    let flags = [
        (layer.reverse, "backwards".to_owned()),
        (layer.trigger == Trigger::OneShot, "to its end whatever the key does".to_owned()),
        (!quality.is_empty(), quality.to_owned()),
        (layer.choke > 0, format!("choke group {}", layer.choke)),
        (layer.output > 0, format!("output {}", layer.output + 1)),
        (layer.mute, "muted".to_owned()),
    ];
    parts.extend(flags.into_iter().filter(|(on, _)| *on).map(|(_, words)| words));
    parts.join("  ")
}

fn loop_words(l: &Loop, word: &str, time: &dyn Fn(u32) -> String) -> String {
    let mode = if l.mode == LoopMode::PingPong { " back and forth" } else { "" };
    let fade = if l.crossfade > 0.0 { format!(", faded over {} ms", l.crossfade) } else { String::new() };
    format!("{word}{mode} from {} to {}{fade}", time(l.start), l.end.map_or("the end".to_owned(), time))
}

/// `0 s 1, 0.4 s 0; held at point 2`.
fn curve(envelope: &Envelope, unit: &str) -> String {
    let time = if envelope.unit == Unit::Beats { "beats" } else { "s" };
    let points: Vec<String> = envelope.points.iter().map(|point| format!("{} {time} {}{unit}", point.time, point.value)).collect();
    let mut line = points.join(", ");
    let part = |[first, last]: [usize; 2]| if first == last { format!("point {}", first + 1) } else { format!("points {} to {}", first + 1, last + 1) };
    if let Some(sustain) = envelope.sustain {
        line += &format!("; while held {}", part(sustain));
    }
    if let Some(repeat) = envelope.repeat {
        line += &format!("; repeats {}", part(repeat));
    }
    line
}
