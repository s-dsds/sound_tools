//! Sampler machines: machines of the plugin Layers, whose state is written and read here.
//!
//! The plugin keeps the paths of its files in its state, so whatever changes the file of a sample (an edit, saving
//! the song elsewhere) goes through here too, and the instruments follow.

use crate::pool::marks_of;
use crate::Workspace;
use hum_link::Template;
use hum_song::{sample_path, Blob, LoopMode, Machine, MachineId, MachineKind, Note, ParamTarget, Sample, Song};
use layers_engine::instrument::SLICES;
use layers_engine::{Instrument, Layer, State, LAYERS, PARAMS};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const FORMAT: &str = "clap";
pub(crate) const PLUGIN: &str = "com.dsds.layers";
/// Slices begin on this key, or lower if there are many.
const BASE: u8 = 36;
/// Keys of a pattern.
const KEYS: usize = 120;

pub(crate) struct Made {
    pub machine: MachineId,
    pub instrument: u8,
    /// The key of each slice, or of the whole sample if it has none.
    pub keys: Vec<u8>,
}

impl Made {
    pub fn line(&self, song: &Song) -> String {
        let name = song.machine(self.machine).map_or("?", |machine| &machine.name);
        format!("Instrument {:02X} \"{name}\" plays it on {}.", self.instrument, keys_words(&self.keys))
    }
}

/// `C-5`, or `the keys C-3 to D#4`.
pub(crate) fn keys_words(keys: &[u8]) -> String {
    match keys {
        [] => "no key".to_owned(),
        [key] => Note::Key(*key).to_string(),
        [first, .., last] => format!("the keys {} to {}", Note::Key(*first), Note::Key(*last)),
    }
}

/// All that a new machine needs, made before the song is changed.
pub(crate) struct Prepared {
    pub name: String,
    pub template: Template,
    pub state: State,
    pub keys: Vec<u8>,
}

/// An empty sampler of that name.
pub(crate) fn empty(ws: &mut Workspace, name: &str) -> Result<Prepared, String> {
    let template = ws.link().template(FORMAT, PLUGIN).map_err(|why| {
        let why = why.trim_end_matches('.');
        format!("The sampler plugin Layers could not be loaded ({why}): it is one of the plugins that come with Hum; install them and scan again.")
    })?;
    let instrument = Instrument { name: name.to_owned(), ..Instrument::default() };
    Ok(Prepared { name: name.to_owned(), template, state: State::new(instrument), keys: Vec::new() })
}

/// A sampler that plays a sample of the song: its slices on keys from C-3 up, or the whole of it at its root.
pub(crate) fn prepare(ws: &mut Workspace, sample: &Sample) -> Result<Prepared, String> {
    let layer = layer(ws, sample)?;
    let mut made = empty(ws, &sample.name)?;
    made.keys = if layer.slices.on {
        (layer.slices.base_key..).take(layer.slices.markers.len()).collect()
    } else {
        vec![sample.root.min(KEYS as u8 - 1)]
    };
    let slices_choke = f64::from(u8::from(layer.slices.on));
    made.state = State::new(Instrument::of(layer)).with("new_note_scope", slices_choke);
    Ok(made)
}

/// A sample as a layer: root, loop and slices as the song has them.
pub(crate) fn layer(ws: &Workspace, sample: &Sample) -> Result<Layer, String> {
    let mut layer = Layer::file(sample_path(&sample.file, ws.folder().unwrap_or(Path::new(""))));
    layer.name = sample.name.clone();
    marks(&mut layer, sample)?;
    if !sample.slices.is_empty() {
        slices(&mut layer, sample, None)?;
    }
    layer.sanitize();
    Ok(layer)
}

/// Root and loop of the sample.
fn marks(layer: &mut Layer, sample: &Sample) -> Result<(), String> {
    layer.root = sample.root;
    // A sample whose own pitch is a little above its key is played a little lower.
    layer.cents = -sample.cents;
    layer.main_loop = own_loop(sample);
    Ok(())
}

pub(crate) fn own_loop(sample: &Sample) -> layers_engine::Loop {
    let Some(l) = sample.looping else { return layers_engine::Loop::default() };
    let (start, end) = (l.start.min(u32::MAX.into()) as u32, l.end.min(u32::MAX.into()) as u32);
    if l.mode == LoopMode::PingPong { layers_engine::Loop::ping_pong(start, end) } else { layers_engine::Loop::forward(start, end) }
}

/// Puts the slices of the sample on keys, from `base` or the usual key up.
pub(crate) fn slices(layer: &mut Layer, sample: &Sample, base: Option<u8>) -> Result<(), String> {
    let markers: Vec<usize> = std::iter::once(0).chain(sample.slices.iter().map(|at| *at as usize)).collect();
    if markers.len() > SLICES.min(KEYS) {
        return Err(format!("\"{}\" has {} slices, and there are only {} keys: cut it into fewer, or into two samples.", sample.name, markers.len(), SLICES.min(KEYS)));
    }
    let highest = (KEYS - markers.len()) as u8;
    let base = match base {
        Some(base) if base > highest => {
            return Err(format!("{} slices do not fit above {}; begin at {} or lower.", markers.len(), Note::Key(base), Note::Key(highest)));
        }
        base => base.unwrap_or(BASE).min(highest),
    };
    layer.set_slices(&markers, base);
    Ok(())
}

/// The new machine with its number, cabled to the master.
pub(crate) fn add(song: &mut Song, made: Prepared) -> Result<Made, String> {
    let name = song.free_machine_name(&made.name);
    let Template { plugin, ports, params } = made.template;
    // To the right of what is there, in the second row.
    let place = (song.machines.iter().map(|machine| machine.place.0).max().unwrap_or(0) + 24, 6);
    let machine = song.add_plugin(&name, plugin, ports, params, place)?;
    if song.machine(machine).is_some_and(|machine| !machine.ports.audio_out.is_empty()) {
        song.connect_audio(machine, song.master_id())?;
    }
    let instrument = song.add_instrument(machine, None, "")?;
    write(song, machine, spelled_out(made.state))?;
    Ok(Made { machine, instrument, keys: made.keys })
}

/// The state with every parameter in it. The plugin starts with a ready-made instrument, whose filter and envelope
/// would otherwise stay in whatever a new state does not speak of.
fn spelled_out(state: State) -> State {
    PARAMS.iter().enumerate().fold(state, |state, (index, param)| {
        let value = f64::from(state.value(index));
        state.with(param.spec.key, value)
    })
}

pub(crate) fn is_sampler(machine: &Machine) -> bool {
    matches!(&machine.kind, MachineKind::Plugin(plugin) if plugin.format == FORMAT && plugin.id == PLUGIN)
}

/// What a sampler machine plays. One that was never saved or captured is empty. The values of its parameters are those
/// that the song has: a knob or a tool sets them there, and the plugin's own state may still have the ones before.
pub(crate) fn read(machine: &Machine) -> Result<State, String> {
    if !is_sampler(machine) {
        return Err(format!("\"{}\" is no sampler: only machines of the plugin Layers have layers of samples.", machine.name));
    }
    let Some(blob) = &machine.state else { return Ok(State::new(Instrument { layers: Vec::new(), ..Instrument::default() })) };
    let mut state = State::from_json(blob.as_bytes()).map_err(|why| format!("The state of \"{}\" cannot be read: {why}.", machine.name))?;
    for param in PARAMS.iter() {
        if let Some(now) = machine.param(param.id) {
            state.params.insert(param.spec.key.to_owned(), now.value);
        }
    }
    Ok(state)
}

/// Gives a sampler machine a state. Its parameters in the song say the same, so that neither undoes the other.
pub(crate) fn write(song: &mut Song, id: MachineId, mut state: State) -> Result<(), String> {
    state.instrument.sanitize();
    let known: Vec<(u32, f64)> = PARAMS.iter().filter_map(|param| state.params.get(param.spec.key).map(|value| (param.id, *value))).collect();
    for (param, value) in known {
        let target = ParamTarget { machine: id, param };
        if song.target(target).is_ok() {
            song.set_param(target, value)?;
        }
    }
    let machine = song.machine_mut(id).ok_or("That machine is not in the song any more.")?;
    machine.state = Some(Blob::from_bytes(state.to_json()));
    Ok(())
}

/// The files that the sampler machines of a song play, each once.
pub(crate) fn files(song: &Song) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    for machine in song.machines.iter().filter(|machine| is_sampler(machine)) {
        for layer in read(machine).map(|state| state.instrument.layers).unwrap_or_default() {
            files.extend(layer.source.path().filter(|path| !files.iter().any(|known| known == path)).map(Path::to_owned));
        }
    }
    files
}

/// The sampler machines with a layer that plays this file.
pub(crate) fn players<'a>(song: &'a Song, file: &Path) -> Vec<&'a Machine> {
    let plays = |machine: &&Arc<Machine>| {
        is_sampler(machine) && read(machine).is_ok_and(|state| state.instrument.layers.iter().any(|layer| layer.source.path() == Some(file)))
    };
    song.machines.iter().filter(plays).map(|machine| &**machine).collect()
}

/// Changes every layer of every sampler that plays a file for which `change` has something to do.
fn change_layers(song: &mut Song, mut change: impl FnMut(&mut Layer) -> bool) -> usize {
    let ids: Vec<MachineId> = song.machines.iter().filter(|machine| is_sampler(machine)).map(|machine| machine.id).collect();
    let mut changed = 0;
    for id in ids {
        let Some(Ok(mut state)) = song.machine(id).map(read) else { continue };
        let count = state.instrument.layers.iter_mut().filter_map(|layer| change(layer).then_some(())).count();
        if count > 0 && write(song, id, state).is_ok() {
            changed += count;
        }
    }
    changed
}

/// Files that lie somewhere else now.
pub(crate) fn repoint(song: &mut Song, moved: impl Fn(&Path) -> Option<PathBuf>) -> usize {
    change_layers(song, |layer| match layer.source.path().and_then(&moved) {
        Some(path) => {
            if let layers_engine::Source::File { path: old, .. } = &mut layer.source {
                *old = path;
            }
            true
        }
        None => false,
    })
}

/// A sample got new sound: the layers that play it play the new sound, with its slices where they had the old ones.
pub(crate) fn follow(song: &mut Song, folder: &Path, old: &Sample, new: &Sample) -> usize {
    let (before, after) = (sample_path(&old.file, folder), sample_path(&new.file, folder));
    if before == after && marks_of(old) == marks_of(new) {
        return 0;
    }
    change_layers(song, |layer| {
        if layer.source.path() != Some(&before) {
            return false;
        }
        layer.source = layers_engine::Source::file(&after);
        if layer.main_loop == own_loop(old) {
            layer.main_loop = own_loop(new);
        }
        if (layer.root, layer.cents) == (old.root, -old.cents) {
            (layer.root, layer.cents) = (new.root, -new.cents);
        }
        if layer.slices.on {
            let _ = slices(layer, new, Some(layer.slices.base_key));
        }
        true
    })
}

/// Every key that plays something, for a line about the instrument.
pub(crate) fn keys_of(layer: &Layer) -> (u8, u8) {
    match layer.slices.on {
        true => (layer.slices.base_key, layer.slices.base_key.saturating_add(layer.slices.markers.len().saturating_sub(1) as u8)),
        false => (layer.keys[0], layer.keys[1]),
    }
}

/// Room for one more?
pub(crate) fn check_count(layers: usize) -> Result<(), String> {
    if layers > LAYERS { Err(format!("A sampler has at most {LAYERS} layers, not {layers}. Make a second one.")) } else { Ok(()) }
}
