//! `instrument_set`: what a sampler machine plays.

use super::args::{shown, short, Args};
use super::instrument_text::describe;
use super::units::{db, key, Clock};
use super::{cut, names};
use crate::deed::sampler::{self, check_count};
use crate::text::cable::{self, CableLine};
use crate::text::find::machine_name;
use crate::text::names::split;
use crate::text::value::Voice;
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use hum_song::{Machine, MachineId, Note, Sample, SampleId, Song};
use layers_engine::{Adsr, Clip, Envelope, Envelopes, Filter, FilterKind, Instrument, Layer, Loop, LoopMode, Pick, Point, Quality, Source, State, Trigger, Unit, Wave};
use serde_json::{json, Value};
use std::path::Path;

/// What a layer can be told, besides which one it is.
const LAYER: [&str; 27] = [
    "sample", "wave", "name", "keys", "velocity", "root", "tune", "gain", "clip", "level", "pan", "start", "end", "reverse", "loop", "sustain_loop",
    "slices", "one_shot", "quality", "stretch", "choke", "output", "mute", "tracking", "adsr", "filter", "envelopes",
];
const NEW_NOTES: [&str; 4] = ["cut", "continue", "off", "fade"];
const SCOPES: [&str; 4] = ["key", "layer", "channel", "all"];
const HEAD: [&str; 14] =
    ["machine", "rename", "to", "layers", "add", "change", "remove", "kit", "from_key", "pick", "envelopes", "fade_out", "new_note", "scope"];
const PICKS: [&str; 3] = ["all", "turn", "random"];
const FILTERS: [(&str, FilterKind); 7] = [
    ("off", FilterKind::Off), ("low12", FilterKind::Low12), ("low24", FilterKind::Low24), ("high12", FilterKind::High12),
    ("high24", FilterKind::High24), ("band12", FilterKind::Band12), ("band24", FilterKind::Band24),
];

pub(super) fn tool() -> Tool {
    let layer = json!({"type": "array", "items": {"type": "object"}, "maxItems": 16});
    let with = |about: &str| {
        let mut list = layer.clone();
        list["description"] = json!(about);
        list
    };
    Tool {
        name: "instrument_set",
        title: "Set up a sampler",
        description: "Say what a sampler machine (plugin Layers) plays: up to 16 layers of samples with key and velocity ranges, gain into clipping, \
                      loops, slices on keys, envelopes, and what a new note does to the old one. A name that no machine has makes a new sampler, \
                      with an instrument number and a cable to the master, or to what \"to\" names. Give only what changes. With \"machine\" alone it shows the \
                      instrument. Its filter, short envelope, glide and so on are ordinary parameters: use machine_set.\n\
                      A drum kit: {\"machine\": \"Kit\", \"kit\": [\"Kick\", \"Snare\", \"Hat\"], \"from_key\": \"C-3\"} puts each on a key of its own.\n\
                      A layer: sample (or wave: sine, triangle, saw, square, noise, kick, click); keys \"C-3\" or \"C-3 to B-4\"; velocity [1, 127]; root \
                      \"C-5\"; tune in semitones; gain in dB into the clipper, clip: hard, soft, fold, off; level in dB after it; pan -1 to 1; start, end \
                      (times, or \"slice 3\"); reverse; loop: \"sample\" (as the sample has it), \"off\", or {from, to, mode: forward or pingpong, crossfade \
                      in ms}; sustain_loop: the same, only while the key is held; slices: true, false or the key of the first one; one_shot: \
                      play to the end whatever the key does; quality: stepped (gritty when low), linear, cubic, sinc; stretch: {speed, cycle in \
                      ms, crossfade 0 to 1, keep_time} or \"off\"; choke: layers of the same number silence each other; output 1 to 8; mute; \
                      tracking: 1, or 0 for the same pitch on all keys. Of its own instead of the instrument's: adsr: {attack, decay, sustain, \
                      release} in seconds, sustain 0 to 1; filter: {kind: low12, low24, high12, high24, band12, band24, cutoff in Hz, resonance \
                      0 to 1, drive in dB, velocity: octaves darker when soft}; envelopes: as below. \"off\" takes each away.\n\
                      Example: {\"machine\": \"Stab\", \"layers\": [{\"sample\": \"Stab\", \"gain\": 6}, {\"sample\": \"Stab\", \"tune\": 0.1, \"pan\": 0.4}], \
                      \"envelopes\": {\"volume\": {\"points\": [[0, 1], [0.4, 0]]}}, \"new_note\": \"fade\"}"
            .to_owned(),
        schema: json!({"type": "object", "additionalProperties": false, "required": ["machine"], "properties": {
            "machine": {"type": "string", "description": "Name of the sampler; a new one is made if there is none"},
            "rename": {"type": "string"},
            "to": {"type": ["string", "array"], "items": {"type": "string"}, "description": "For a new one: where its sound goes, \"Bus gain=-3dB, Echo gain=-12dB\", or none"},
            "layers": with("All its layers, in place of those it has"),
            "add": with("More layers"),
            "change": with("Changes to layers, each with \"layer\": its number or name"),
            "remove": {"type": "array", "items": {"type": ["integer", "string"]}, "description": "Layers to take out, by number or name"},
            "kit": {"type": "array", "items": {"type": "string"}, "maxItems": 16, "description": "Samples to add, each on its own key"},
            "from_key": {"type": "string", "default": "C-3", "description": "Key of the first sample of the kit"},
            "pick": {"type": "string", "enum": PICKS, "description": "Which of the layers that fit a note play: all, one in turn, or one at random: for hits that are never twice the same"},
            "envelopes": {"type": "object", "additionalProperties": false, "description": "volume (0 to 1), pan (-1 to 1), pitch (semitones), filter (octaves): each \"off\" or {points: [[time, value, bend], ...], unit: \"seconds\" or \"beats\", sustain: point number, or [first, last] to repeat while held, loop: [first, last]}. Points count from 1; bend -1 to 1",
                "properties": {"volume": {}, "pan": {}, "pitch": {}, "filter": {}}},
            "fade_out": {"type": "number", "description": "Seconds a note takes to fade once its key is up, 0 for not at all"},
            "new_note": {"type": "string", "enum": NEW_NOTES, "description": "What a new note does to the old one"},
            "scope": {"type": "string", "enum": SCOPES, "description": "Which old one: on the same key, of the same layer (slices of a break), of the same track, or all"}}}),
        effect: Effect::Changes,
        idempotent: false,
        run,
    }
}

/// The sampler instruments that play a sample, in words.
pub(super) fn players(song: &Song, id: SampleId, folder: Option<&Path>) -> Vec<String> {
    let Some(sample) = song.sample(id) else { return Vec::new() };
    let file = hum_song::sample_path(&sample.file, folder.unwrap_or(Path::new("")));
    let name = |machine: &Machine| match numbers(song, machine.id).first() {
        Some(number) => format!("instrument {number:02X} \"{}\"", machine.name),
        None => format!("sampler \"{}\"", machine.name),
    };
    sampler::players(song, &file).into_iter().map(name).collect()
}

pub(super) fn numbers(song: &Song, machine: MachineId) -> Vec<u8> {
    song.instruments.iter().filter(|instrument| instrument.machine == machine).map(|instrument| instrument.number).collect()
}

pub(super) fn run(ws: &mut Workspace, arguments: &Value) -> Result<Reply, String> {
    let args = Args::new(arguments, &HEAD)?;
    let name = args.need_text("machine", "the name of a sampler, or of a new one")?;
    ws.capture_quietly();
    let song = ws.song().clone();
    let there = song.machines.iter().find(|machine| machine.name.to_lowercase() == name.to_lowercase());
    let changes = HEAD[1..].iter().any(|name| args.has(name));
    let old = there.map(|machine| sampler::read(machine).map(|state| (machine.id, state))).transpose()?;
    if !changes {
        let Some((id, _)) = old else {
            // The nearest names, as for any machine.
            return Err(format!("{} To make a new sampler give it \"layers\" or a \"kit\".", names::machine(&song, name).err().unwrap_or_default()));
        };
        return Ok(cut(describe(ws, id), "ask for fewer layers"));
    }

    let to = cables_to(&args)?;
    if to.is_some() && old.is_some() {
        return Err(format!("\"to\" is for a new sampler, and \"{}\" is there: change its cables with cable_set and cable_remove.", short(name)));
    }

    let mut state = match &old {
        Some((_, state)) => state.clone(),
        None => State::new(Instrument { name: name.to_owned(), layers: Vec::new(), ..Instrument::default() }),
    };
    let done = change(ws, &mut state, &args)?;
    if old.is_none() && state.instrument.layers.is_empty() {
        return Err(format!("There is no machine \"{}\"; for a new sampler give it \"layers\" or a \"kit\".", short(name)));
    }
    check_count(state.instrument.layers.len())?;
    state.instrument.sanitize();
    let new = if old.is_none() { Some(sampler::empty(ws, &short(name))?) } else { None };
    let rename = args.text("rename")?.filter(|name| !name.is_empty()).map(short);
    let id = ws.edit_linked(if old.is_some() { "Set up sampler" } else { "New sampler" }, |song, mut link| {
        let id = match (old, new) {
            (Some((id, _)), _) => {
                sampler::write(song, id, state)?;
                id
            }
            (None, Some(mut new)) => {
                new.state = state;
                let id = sampler::add(song, new)?.machine;
                if let Some(to) = &to {
                    wire(song, &mut link, id, to)?;
                }
                id
            }
            (None, None) => return Err("There is nothing to change.".to_owned()),
        };
        if let Some(name) = rename {
            song.rename_machine(id, &name)?;
        }
        Ok(id)
    })?;
    let head = if done.is_empty() { "Changed.".to_owned() } else { format!("{}.", done.join("; ")) };
    Ok(cut(format!("{head}\n\n{}", describe(ws, id)), "call it with \"machine\" alone"))
}

/// Where the sound of a new sampler goes, a text for each cable; none if nothing is said about it.
fn cables_to(args: &Args) -> Result<Option<Vec<String>>, String> {
    let Some(list) = args.list("to") else { return Ok(None) };
    let texts = list.iter().map(|one| one.as_str().ok_or("\"to\" names machines, like \"Bus gain=-3dB, Echo gain=-12dB\"."));
    let texts = texts.collect::<Result<Vec<_>, _>>()?;
    let all = texts.into_iter().flat_map(|text| split(text, ',')).filter(|to| !to.is_empty() && !to.eq_ignore_ascii_case("none"));
    Ok(Some(all.map(str::to_owned).collect()))
}

/// These cables in place of the one to the master that a new sampler has.
fn wire(song: &mut Song, voice: &mut dyn Voice, id: MachineId, to: &[String]) -> Result<(), String> {
    let first: Vec<_> = song.cables_out_of(id).map(|cable| cable.id).collect();
    first.into_iter().try_for_each(|cable| song.disconnect(cable).map(|_| ()))?;
    let name = machine_name(song, id);
    to.iter().try_for_each(|to| cable::put(song, voice, &CableLine::read(&format!("{name} -> {to}"))?).map(|_| ()))
}

/// Carries all changes out on a state, and says what they were.
fn change(ws: &Workspace, state: &mut State, args: &Args) -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    let mut layers = std::mem::take(&mut state.instrument.layers);
    if let Some(list) = args.list("layers") {
        layers = list.iter().zip(1..).map(|(value, number)| new_layer(ws, value).map_err(|why| format!("Layer {number}: {why}"))).collect::<Result<_, _>>()?;
        done.push(format!("{} layers", layers.len()));
    }
    for value in args.list("change").unwrap_or_default() {
        let which = value.get("layer").ok_or("Each \"change\" says which \"layer\", by its number or name.")?;
        let at = find(&layers, which)?;
        let known: Vec<&str> = LAYER.iter().copied().chain(["layer"]).collect();
        set(ws, &mut layers[at], &Args::new(&value, &known)?).map_err(|why| format!("Layer {}: {why}", at + 1))?;
        done.push(format!("layer {} changed", at + 1));
    }
    let gone = args.list("remove").unwrap_or_default().iter().map(|which| find(&layers, which)).collect::<Result<Vec<_>, _>>()?;
    if !gone.is_empty() {
        let mut at = 0;
        layers.retain(|_| {
            at += 1;
            !gone.contains(&(at - 1))
        });
        done.push(format!("{} layers taken out", gone.len()));
    }
    let more = args.list("add").unwrap_or_default();
    for value in &more {
        layers.push(new_layer(ws, value)?);
    }
    if !more.is_empty() {
        done.push(format!("{} layers added", more.len()));
    }
    if let Some(kit) = args.list("kit") {
        let from = args.get("from_key").map_or(Ok(36.0), |from| key(from, "from_key"))? as u8;
        for (name, k) in kit.iter().zip(from..) {
            if k > 119 {
                return Err("The kit does not fit: begin at a lower \"from_key\".".to_owned());
            }
            let name = name.as_str().ok_or("\"kit\" is a list of names of samples.")?;
            let mut layer = sampler::layer(ws, names::sample(ws.song(), name)?)?;
            layer.slices.on = false;
            (layer.keys, layer.root, layer.cents) = ([k, k], k, 0.0);
            layers.push(layer);
        }
        done.push(format!("{} samples on keys from {}", kit.len(), Note::Key(from)));
    } else if args.has("from_key") {
        return Err("\"from_key\" is where a \"kit\" begins, and there is none.".to_owned());
    }
    state.instrument.layers = layers;

    if let Some(word) = args.word("pick", &PICKS)? {
        state.instrument.pick = match word {
            "turn" => Pick::Turn,
            "random" => Pick::Random,
            _ => Pick::All,
        };
        done.push(format!("pick: {word}"));
    }
    if let Some(value) = args.get("envelopes") {
        done.extend(set_envelopes(&mut state.instrument.envelopes, value)?);
    }
    if let Some(seconds) = args.number_in("fade_out", 0.0, 120.0)? {
        (state.instrument.envelopes.fade_out, state.instrument.envelopes.fade_unit) = (seconds as f32, Unit::Seconds);
        done.push(format!("fades out over {seconds} s"));
    }
    for (name, words, param) in [("new_note", NEW_NOTES, "new_note"), ("scope", SCOPES, "new_note_scope")] {
        if let Some(word) = args.word(name, &words)? {
            let value = words.iter().position(|known| *known == word).unwrap_or(0);
            state.params.insert(param.to_owned(), value as f64);
            done.push(format!("{}: {word}", name.replace('_', " ")));
        }
    }
    Ok(done)
}

/// Says what became of each that is named.
fn set_envelopes(envelopes: &mut Envelopes, value: &Value) -> Result<Vec<String>, String> {
    let args = Args::new(value, &["volume", "pan", "pitch", "filter"])?;
    let mut done = Vec::new();
    for (name, envelope) in
        [("volume", &mut envelopes.volume), ("pan", &mut envelopes.pan), ("pitch", &mut envelopes.pitch), ("filter", &mut envelopes.filter)]
    {
        if let Some(value) = args.get(name) {
            *envelope = envelope_of(value, envelope, name)?;
            done.push(format!("{name} envelope {}", if envelope.on { "set" } else { "off" }));
        }
    }
    Ok(done)
}

fn is_off(value: &Value) -> bool {
    *value == Value::Bool(false) || value.as_str().is_some_and(|word| word.trim().eq_ignore_ascii_case("off"))
}

/// What a layer has of its own in place of the instrument's: the plain envelope, the filter, the drawn envelopes.
fn set_own(layer: &mut Layer, args: &Args) -> Result<(), String> {
    match args.get("adsr") {
        None => {}
        Some(value) if is_off(value) => layer.adsr = None,
        Some(value) => {
            let args = Args::new(value, &["attack", "decay", "sustain", "release"]).map_err(|why| format!("In \"adsr\": {why}"))?;
            let adsr = layer.adsr.get_or_insert_with(Adsr::default);
            for (name, place, most) in
                [("attack", &mut adsr.attack, 10.0), ("decay", &mut adsr.decay, 20.0), ("sustain", &mut adsr.sustain, 1.0), ("release", &mut adsr.release, 20.0)]
            {
                *place = args.number_in(name, 0.0, most)?.unwrap_or(f64::from(*place)) as f32;
            }
        }
    }
    match args.get("filter") {
        None => {}
        Some(value) if is_off(value) => layer.filter = None,
        Some(value) => {
            let args = Args::new(value, &["kind", "cutoff", "resonance", "drive", "velocity"]).map_err(|why| format!("In \"filter\": {why}"))?;
            let fresh = Filter { kind: FilterKind::Low12, ..Filter::default() };
            let filter = layer.filter.get_or_insert(fresh);
            if let Some(word) = args.word("kind", &FILTERS.map(|kind| kind.0))? {
                filter.kind = FILTERS.iter().find(|kind| kind.0 == word).map_or(FilterKind::Off, |kind| kind.1);
            }
            for (name, place, [least, most]) in [
                ("cutoff", &mut filter.cutoff, [20.0, 20_000.0]), ("resonance", &mut filter.resonance, [0.0, 1.0]),
                ("drive", &mut filter.drive, [0.0, 36.0]), ("velocity", &mut filter.velocity, [-8.0, 8.0]),
            ] {
                *place = args.number_in(name, least, most)?.unwrap_or(f64::from(*place)) as f32;
            }
        }
    }
    match args.get("envelopes") {
        None => {}
        Some(value) if is_off(value) => layer.envelopes = None,
        Some(value) => {
            set_envelopes(layer.envelopes.get_or_insert_with(Envelopes::default), value)?;
        }
    }
    Ok(())
}

/// By its number from 1, or by its name.
fn find(layers: &[Layer], which: &Value) -> Result<usize, String> {
    let number = which.as_u64().or_else(|| which.as_str().and_then(|text| text.trim().parse().ok()));
    let by_number = number.and_then(|number| (number as usize).checked_sub(1)).filter(|at| *at < layers.len());
    let by_name = || which.as_str().and_then(|name| layers.iter().position(|layer| layer.label().to_lowercase() == name.trim().to_lowercase()));
    by_number.or_else(by_name).ok_or_else(|| {
        let names: Vec<String> = layers.iter().zip(1..).map(|(layer, number)| format!("{number} \"{}\"", short(&layer.label()))).collect();
        format!("There is no layer {}; there are: {}.", shown(which), if names.is_empty() { "none".to_owned() } else { names.join(", ") })
    })
}

/// A layer from its description: an object, or only the name of a sample.
fn new_layer(ws: &Workspace, value: &Value) -> Result<Layer, String> {
    if let Some(name) = value.as_str() {
        return sampler::layer(ws, names::sample(ws.song(), name)?);
    }
    let args = Args::new(value, &LAYER)?;
    if !args.has("sample") && !args.has("wave") {
        return Err("It needs a \"sample\" of the song, or a \"wave\" like \"sine\".".to_owned());
    }
    let mut layer = Layer::default();
    set(ws, &mut layer, &args)?;
    Ok(layer)
}

/// Changes what the arguments name.
fn set(ws: &Workspace, layer: &mut Layer, args: &Args) -> Result<(), String> {
    if let Some(name) = args.text("sample")? {
        let new = sampler::layer(ws, names::sample(ws.song(), name)?)?;
        // Another sample in the same place: what belongs to the sound is new, the rest stays.
        *layer = match layer.source {
            Source::None => new,
            _ => Layer {
                name: new.name, source: new.source, root: new.root, cents: new.cents, main_loop: new.main_loop, slices: new.slices,
                start: 0, end: None, sustain_loop: Loop::default(), ..layer.clone()
            },
        };
    }
    if let Some(name) = args.text("wave")? {
        if args.has("sample") {
            return Err("It is a \"sample\" or a \"wave\", not both.".to_owned());
        }
        let wave = Wave::ALL.into_iter().find(|wave| wave.name().eq_ignore_ascii_case(name));
        let all: Vec<&str> = Wave::ALL.iter().map(|wave| wave.name()).collect();
        let wave = wave.ok_or_else(|| format!("There is no wave \"{}\"; there are: {}.", short(name), all.join(", ")))?;
        *layer = Layer { source: Source::Wave(wave), ..Layer::wave(wave) };
    }
    // The record that belongs to its file, for times and slices.
    let sample = of_layer(ws, layer);
    let clock = sample.map(|sample| Clock::new(ws.song(), sample));
    let time = |name: &str| -> Result<Option<u32>, String> {
        let Some(value) = args.get(name) else { return Ok(None) };
        let clock = clock.as_ref().ok_or_else(|| format!("\"{name}\" needs a layer that plays a sample of the song."))?;
        clock.frames_in(value, name).map(|frames| Some(frames.min(u32::MAX as usize) as u32))
    };
    if let Some(name) = args.text("name")? {
        layer.name = short(name);
    }
    if let Some(value) = args.get("keys") {
        layer.keys = keys(value)?;
    }
    if let Some(range) = args.list("velocity") {
        let number = |value: &Value| value.as_u64().filter(|number| (1..=127).contains(number)).map(|number| number as u8);
        layer.velocities = match &range.iter().map(number).collect::<Vec<_>>()[..] {
            [Some(low), Some(high)] if low <= high => [*low, *high],
            _ => return Err("\"velocity\" is [lowest, highest] from 1 to 127.".to_owned()),
        };
    }
    if let Some(root) = args.get("root") {
        let root = key(root, "root")?;
        (layer.root, layer.cents) = (root.round() as u8, -((root - root.round()) * 100.0) as f32);
    }
    if let Some(tune) = args.number_in("tune", -96.0, 96.0)? {
        layer.tune = tune as f32;
    }
    if let Some(gain) = args.get("gain") {
        layer.gain = within(db(gain, "gain")?, "gain", -60.0, 36.0)?;
    }
    if let Some(level) = args.get("level") {
        layer.level = within(db(level, "level")?, "level", -60.0, 12.0)?;
    }
    if let Some(clip) = args.word("clip", &["hard", "soft", "fold", "off"])? {
        layer.clip = match clip {
            "soft" => Clip::Soft,
            "fold" => Clip::Fold,
            "off" => Clip::Off,
            _ => Clip::Hard,
        };
    }
    if let Some(pan) = args.number_in("pan", -1.0, 1.0)? {
        layer.pan = pan as f32;
    }
    if let Some(start) = time("start")? {
        layer.start = start;
    }
    if let Some(end) = time("end")? {
        if end <= layer.start {
            return Err("\"end\" is not after \"start\".".to_owned());
        }
        layer.end = Some(end);
    }
    if let Some(reverse) = args.flag("reverse")? {
        layer.reverse = reverse;
    }
    if let Some(value) = args.get("loop") {
        layer.main_loop = loop_of(value, sample, clock.as_ref())?;
    }
    if let Some(value) = args.get("sustain_loop") {
        layer.sustain_loop = loop_of(value, sample, clock.as_ref())?;
    }
    match args.get("slices") {
        None => {}
        Some(Value::Bool(false)) => layer.slices.on = false,
        Some(value) => {
            let base = if *value == Value::Bool(true) { None } else { Some(key(value, "slices")?.round() as u8) };
            let sample = sample.ok_or("Only a sample of the song has slices.")?;
            if sample.slices.is_empty() {
                return Err(format!("\"{}\" has no slices yet: cut it with sample_edit first.", sample.name));
            }
            sampler::slices(layer, sample, base)?;
        }
    }
    if let Some(one_shot) = args.flag("one_shot")? {
        layer.trigger = if one_shot { Trigger::OneShot } else { Trigger::Gated };
    }
    if let Some(quality) = args.word("quality", &["stepped", "linear", "cubic", "sinc"])? {
        layer.quality = match quality {
            "stepped" => Quality::Stepped,
            "linear" => Quality::Linear,
            "cubic" => Quality::Cubic,
            _ => Quality::Sinc,
        };
    }
    match args.get("stretch") {
        None => {}
        Some(Value::String(word)) if word.eq_ignore_ascii_case("off") => layer.stretch.on = false,
        Some(Value::Bool(on)) => layer.stretch.on = *on,
        Some(value) => {
            let args = Args::new(value, &["speed", "cycle", "crossfade", "keep_time"])?;
            let stretch = &mut layer.stretch;
            stretch.on = true;
            stretch.speed = args.number_in("speed", 0.25, 4.0)?.unwrap_or(f64::from(stretch.speed)) as f32;
            stretch.cycle = args.number_in("cycle", 2.0, 500.0)?.unwrap_or(f64::from(stretch.cycle)) as f32;
            stretch.crossfade = args.number_in("crossfade", 0.0, 1.0)?.unwrap_or(f64::from(stretch.crossfade)) as f32;
            stretch.keep_time = args.flag("keep_time")?.unwrap_or(stretch.keep_time);
        }
    }
    if let Some(tracking) = args.number_in("tracking", -2.0, 2.0)? {
        layer.key_tracking = tracking as f32;
    }
    set_own(layer, args)?;
    if let Some(choke) = args.whole("choke", 0, 16)? {
        layer.choke = choke as u8;
    }
    if let Some(output) = args.whole("output", 1, 8)? {
        layer.output = output as u8 - 1;
    }
    if let Some(mute) = args.flag("mute")? {
        layer.mute = mute;
    }
    Ok(())
}

fn within(value: f64, name: &str, from: f64, to: f64) -> Result<f32, String> {
    if (from..=to).contains(&value) { Ok(value as f32) } else { Err(format!("\"{name}\" goes from {from} to {to} dB, not {value:.1}.")) }
}

/// The sample of the song that has the file of the layer.
pub(super) fn of_layer<'a>(ws: &'a Workspace, layer: &Layer) -> Option<&'a Sample> {
    let path = layer.source.path()?;
    let folder = ws.folder().unwrap_or(Path::new(""));
    ws.song().samples.iter().find(|sample| hum_song::sample_path(&sample.file, folder) == path).map(|sample| &**sample)
}

/// `C-3`, `C-3 to B-4`, `["C-3", "B-4"]` or `all`.
fn keys(value: &Value) -> Result<[u8; 2], String> {
    let one = |value: &Value| key(value, "keys").map(|key| key.round() as u8);
    let pair = |low: u8, high: u8| if low <= high { Ok([low, high]) } else { Err("The first of the \"keys\" is the lower one.".to_owned()) };
    match value {
        Value::Array(ends) => match &ends[..] {
            [low, high] => pair(one(low)?, one(high)?),
            _ => Err("\"keys\" is one key, or a range like \"C-3 to B-4\".".to_owned()),
        },
        Value::String(text) if text.trim().eq_ignore_ascii_case("all") => Ok([0, 127]),
        Value::String(text) => match text.split_once(" to ").or_else(|| text.split_once("..")) {
            Some((low, high)) => pair(one(&json!(low))?, one(&json!(high))?),
            None => one(value).map(|key| [key, key]),
        },
        _ => one(value).map(|key| [key, key]),
    }
}

fn loop_of(value: &Value, sample: Option<&Sample>, clock: Option<&Clock>) -> Result<Loop, String> {
    let sample = sample.ok_or("Only a layer that plays a sample of the song can be given a loop.")?;
    let args = match value {
        Value::Bool(false) => return Ok(Loop::default()),
        Value::String(word) if word.eq_ignore_ascii_case("off") => return Ok(Loop::default()),
        Value::Bool(true) | Value::String(_) => {
            if sample.looping.is_none() {
                return Err(format!("\"{}\" has no loop of its own: set one with sample_edit, or give {{\"from\": ..., \"to\": ...}}.", sample.name));
            }
            return Ok(sampler::own_loop(sample));
        }
        value => Args::new(value, &["from", "to", "mode", "crossfade"])?,
    };
    let clock = clock.ok_or("Only a layer that plays a sample of the song can be given a loop.")?;
    let from = args.get("from").map_or(Ok(0), |from| clock.frames_in(from, "from"))?;
    let to = args.get("to").map_or(Ok(clock.frames), |to| clock.frames_in(to, "to"))?.min(clock.frames);
    if from >= to {
        return Err("The loop ends before it begins, or behind the sample.".to_owned());
    }
    let mode = if args.word("mode", &["forward", "pingpong"])? == Some("pingpong") { LoopMode::PingPong } else { LoopMode::Forward };
    let crossfade = args.number_in("crossfade", 0.0, 1000.0)?.unwrap_or(0.0) as f32;
    Ok(Loop { mode, start: from as u32, end: Some(to as u32), crossfade })
}

fn envelope_of(value: &Value, old: &Envelope, name: &str) -> Result<Envelope, String> {
    let args = match value {
        Value::Bool(false) => return Ok(Envelope { on: false, ..old.clone() }),
        Value::String(word) if word.eq_ignore_ascii_case("off") => return Ok(Envelope { on: false, ..old.clone() }),
        value => Args::new(value, &["points", "unit", "sustain", "loop"]).map_err(|why| format!("Envelope {name}: {why}"))?,
    };
    let points = args.list("points").ok_or_else(|| format!("Envelope {name} needs \"points\": [[time, value], ...], like [[0, 1], [0.4, 0]]."))?;
    let point = |point: &Value| {
        let numbers: Option<Vec<f64>> = point.as_array().map(|parts| parts.iter().filter_map(Value::as_f64).collect());
        match numbers.as_deref() {
            Some([time, value]) if *time >= 0.0 => Ok(Point::new(*time as f32, *value as f32)),
            Some([time, value, bend]) if *time >= 0.0 && bend.abs() <= 1.0 => Ok(Point::curved(*time as f32, *value as f32, *bend as f32)),
            _ => Err(format!("Envelope {name}: each point is [time, value] or [time, value, bend from -1 to 1], not {}.", shown(point))),
        }
    };
    let points = points.iter().map(point).collect::<Result<Vec<_>, _>>()?;
    if points.is_empty() || points.len() > layers_engine::envelope::POINTS || points.windows(2).any(|pair| pair[1].time < pair[0].time) {
        return Err(format!("Envelope {name}: 1 to {} points, each later than the one before.", layers_engine::envelope::POINTS));
    }
    let part = |what: &str| -> Result<Option<[usize; 2]>, String> {
        let Some(list) = args.list(what) else { return Ok(None) };
        let number = |value: &Value| value.as_u64().map(|number| number as usize).filter(|number| (1..=points.len()).contains(number)).map(|number| number - 1);
        match &list.iter().map(number).collect::<Vec<_>>()[..] {
            [Some(one)] => Ok(Some([*one, *one])),
            [Some(first), Some(last)] if first <= last => Ok(Some([*first, *last])),
            _ => Err(format!("Envelope {name}: \"{what}\" names points from 1 to {}, one or [first, last].", points.len())),
        }
    };
    let (sustain, repeat) = (part("sustain")?, part("loop")?);
    let unit = if args.word("unit", &["seconds", "beats"])? == Some("beats") { Unit::Beats } else { Unit::Seconds };
    let mut envelope = Envelope { on: true, unit, points, sustain, repeat };
    let (low, high) = match name {
        "volume" => (0.0, 1.0),
        "pan" => (-1.0, 1.0),
        "pitch" => (-layers_engine::envelope::PITCH_RANGE, layers_engine::envelope::PITCH_RANGE),
        _ => (-layers_engine::envelope::FILTER_RANGE, layers_engine::envelope::FILTER_RANGE),
    };
    if envelope.points.iter().any(|point| !(low..=high).contains(&point.value)) {
        return Err(format!("Envelope {name}: values go from {low} to {high}."));
    }
    envelope.sanitize(low, high);
    Ok(envelope)
}

pub(super) fn filter_word(kind: FilterKind) -> &'static str {
    FILTERS.iter().find(|known| known.1 == kind).map_or("off", |known| known.0)
}

/// So that a rack of samples that are picked in turn can be told from a stack.
pub(super) fn picked(pick: Pick) -> &'static str {
    match pick {
        Pick::All => "",
        Pick::Turn => ", its layers play in turn",
        Pick::Random => ", one of its layers plays at random",
    }
}
