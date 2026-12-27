//! `machine_types`, `machine_add`, `machine_set` and `machine_remove`. Adding and changing go the way of the song text
//! ([`song_in`](crate::text::song_in)): what a line of that text can say of a machine, these tools can.

use super::args::{change, changes, page, reads, Args, Done};
use super::machine_read::describe;
use crate::text::cable::{self, CableLine};
use crate::text::find::{self, machine_name};
use crate::text::machine::{self, own_kinds, read_knobs, Choice, MachineLine, Number};
use crate::text::names::{list, loose, quote, unquote};
use crate::text::song_in::{self, Part};
use crate::text::song_out;
use crate::text::units::{count, read_instrument};
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use hum_song::{CableKind, Column, EnvTarget, MachineId, MachineKind, PortSide, Song};
use serde_json::{json, Value};

pub fn types_tool() -> Tool {
    Tool {
        name: "machine_types",
        title: "What machines there are",
        description: "The plugins and built-in machines that machine_add and song_build can use, with what they are: \"plays notes\" makes sound from notes, \
                      \"effect\" changes sound. find=TEXT searches name, maker and features. type=NAME looks into one of them, without adding it: its \
                      sounds (presets) by name, and its parameters with their units and ranges. Look there before you choose a sound."
            .into(),
        schema: reads(
            json!({
                "find": {"type": "string", "description": "Only those with these words in name, maker or features"},
                "kind": {"type": "string", "enum": ["any", "notes", "effect", "own"], "default": "any", "description": "notes: plays notes. own: built into Hum (macro, note_hub, midi_in, tape)"},
                "type": {"type": "string", "description": "Look into this one: sounds and parameters"},
                "from_line": {"type": "integer", "minimum": 1, "description": "Go on with a long answer from this line"}
            }),
            &[],
        ),
        effect: Effect::Reads,
        idempotent: true,
        run: run_types,
    }
}

fn run_types(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["find", "kind", "type", "from_line"])?;
    let from = args.whole("from_line", 1, 10_000_000)?.unwrap_or(1);
    if let Some(kind) = args.text("type")? {
        return Ok(page(&look_into(ws, &kind)?, from, &format!("machine_types type={}", quote(&kind))).into());
    }
    let kind = args.choice("kind", &["any", "notes", "effect", "own"], "any")?;
    let words: Vec<String> = args.text("find")?.unwrap_or_default().split_whitespace().map(loose).collect();
    let fits = |text: &str| words.iter().all(|word| loose(text).contains(word.as_str()));
    let plugins = ws.link().plugins();
    let mut lines = Vec::new();
    for plugin in plugins.iter().filter(|plugin| kind == "any" || kind == if plugin.instrument { "notes" } else { "effect" }) {
        let all = format!("{} {} {} {}", plugin.name, plugin.vendor, plugin.id, plugin.features.join(" "));
        if fits(&all) {
            let role = if plugin.instrument { "plays notes" } else { "effect" };
            let is_only = plugins.iter().filter(|other| other.name.eq_ignore_ascii_case(&plugin.name)).count() == 1;
            let id = if is_only { String::new() } else { format!(", id {}", plugin.id) };
            let features = if plugin.features.is_empty() { String::new() } else { format!(" ({})", plugin.features.join(", ")) };
            lines.push(format!("{}: {role}, by {}{id}{features}", quote(&plugin.name), plugin.vendor));
        }
    }
    if kind == "any" || kind == "own" {
        lines.extend(own_kinds().filter(|(name, what)| fits(&format!("{name} {what}"))).map(|(name, what)| format!("{name}: built in, {what}")));
    }
    if lines.is_empty() {
        let known: Vec<_> = plugins.iter().map(|plugin| plugin.name.clone()).collect();
        return Ok(format!("Nothing fits. There are {}: {}.", count(plugins.len(), "plugin"), list(&known)).into());
    }
    let hint = "machine_types type=NAME shows the sounds and parameters of one.";
    Ok(page(&format!("{}\n; {hint}", lines.join("\n")), from, "machine_types").into())
}

/// Adds the machine, reads it and takes it back: only a plugin that is loaded knows its sounds and its words.
fn look_into(ws: &mut Workspace, kind: &str) -> Result<String, String> {
    if let Choice::Own(own) = machine::choice(&ws.link().plugins(), kind)? {
        let what = own_kinds().find(|(name, _)| machine::choice(&[], name) == Ok(Choice::Own(own.clone()))).map_or("", |kind| kind.1);
        let params: Vec<_> = own.params().iter().map(|param| quote(&param.name)).collect();
        return Ok(format!("{kind}: built in, {what}\nparameters: {}", list(&params)));
    }
    let line = MachineLine { name: kind.to_owned(), kind: Some(kind.to_owned()), number: Number::None, ..MachineLine::default() };
    let mut found = None;
    let result: Result<(), String> = ws.together("Look", |ws| {
        let id = ws.edit_linked("Look", |song, link| machine::add(song, link, &line, None))?;
        found = Some(describe(ws, id, None, false)?);
        Err("only a look".into())
    });
    found.ok_or_else(|| result.err().unwrap_or_default())
}

const MACHINE: [&str; 13] = ["type", "name", "sound", "params", "to", "from", "insert", "instrument", "at", "muted", "bypassed", "solo", "knobs"];

/// What is the same for adding and changing.
fn shared_properties() -> Value {
    json!({
        "sound": {"type": "string", "description": "A sound (preset) of the plugin by its name, \"Name\" or \"Group/Name\"; machine_read lists them"},
        "params": {"type": "object", "additionalProperties": {"type": ["string", "number", "boolean"]}, "description": "Parameters by name, in their own unit: {\"Cutoff\": \"800 Hz\", \"Mix\": \"35%\", \"Wave\": \"Saw\"}. Set on top of the sound"},
        "instrument": {"type": "string", "description": "Its number in patterns, two hex digits. New machines get the next free one"},
        "at": {"type": "string", "description": "Place in the machine view: \"x,y\". Best left out: the boxes are kept in order by themselves until one gets a place by hand"},
        "muted": {"type": "boolean"},
        "bypassed": {"type": "boolean", "description": "Sound goes through unchanged"},
        "solo": {"type": "boolean", "description": "Only sound that passes through a machine that is solo gets to the master: what feeds it and the effects behind it stay"},
        "knobs": {"type": "string", "description": "Names for the knobs of a macro: \"Filter, Dirt, Space\""}
    })
}

fn with(mut all: Value, more: Value) -> Value {
    if let (Some(all), Some(more)) = (all.as_object_mut(), more.as_object()) {
        all.extend(more.clone());
    }
    all
}

pub fn add_tool() -> Tool {
    let first = json!({
        "type": {"type": "string", "description": "Name or id of a plugin, or macro, note_hub, midi_in, tape"},
        "name": {"type": "string", "description": "What to call it in this song: Bass, Echo. The type's name if left out"},
        "to": {"type": "array", "items": {"type": "string"}, "description": "Where its sound goes, with the cable's settings: [\"Master gain=-6dB\", \"Echo gain=-14dB\"]. [\"Master\"] if left out; none for nowhere"},
        "from": {"type": "array", "items": {"type": "string"}, "description": "For an effect: what goes into it: [\"Drums gain=-12dB\"]"},
        "insert": {"type": "string", "description": "For an effect: put it into this cable: \"Drums -> Master\""}
    });
    let text = json!({"text": {"type": "string", "description": "Several machines at once, one in a line: Bass type=NAME sound=\"Deep\" Cutoff=800Hz to=\"Master gain=-6dB\""}});
    Tool {
        name: "machine_add",
        title: "Add a machine",
        description: "Add an instrument, an effect or a built-in machine, choose its sound, set parameters and wire it. A machine that makes sound goes to \
                      Master unless \"to\" says otherwise; one that takes notes gets an instrument number and can be used in patterns by its name at \
                      once. Examples: type=Growl name=Bass sound=\"Deep Sub\" to=[\"Master gain=-6dB\"]; type=Dubwise name=Echo from=[\"Drums \
                      gain=-14dB\"]; type=macro name=Heat knobs=\"Filter, Dirt\". Several at once: text, one machine in a line, with to=\"Bus gain=-3dB, Echo gain=-14dB\" for two \
                      cables and to=none for no cable."
            .into(),
        schema: changes(with(with(first, shared_properties()), text), &[]),
        effect: Effect::Changes,
        idempotent: false,
        run: run_add,
    }
}

/// The machine that the arguments beside `text` describe.
fn line_from(args: &Args, name: String) -> Result<MachineLine, String> {
    let number = match args.text("instrument")? {
        None => Number::Free,
        Some(text) if text.eq_ignore_ascii_case("none") => Number::None,
        Some(text) => Number::This(read_instrument(&text)?),
    };
    Ok(MachineLine {
        name,
        kind: args.text("type")?.map(|kind| unquote(&kind)),
        number,
        at: args.text("at")?.map(|at| machine::read_place(&at)).transpose()?,
        muted: args.flag("muted")?,
        bypassed: args.flag("bypassed")?,
        solo: args.flag("solo")?,
        sound: args.text("sound")?,
        knobs: args.text("knobs")?.map(|names| read_knobs(&names)).transpose()?.unwrap_or_default(),
        params: args.settings("params")?,
        ..MachineLine::default()
    })
}

/// Machine lines with the numbers they have in the text.
fn lines_from(text: &str) -> Result<Vec<(usize, MachineLine)>, String> {
    let mut lines = Vec::new();
    for (number, line) in crate::text::pattern::lines(text) {
        let line = crate::text::names::without_comment(line);
        let line = line.strip_prefix("machine ").unwrap_or(line);
        if !line.is_empty() {
            lines.push((number, MachineLine::read(line).map_err(|why| format!("Line {number}: {why}"))?));
        }
    }
    Ok(lines)
}

/// The refusal without the number of a line that nobody wrote.
fn plain(why: String) -> String {
    why.strip_prefix("Line 0: ").map_or(why.clone(), str::to_owned)
}

fn state_of(ws: &mut Workspace, ids: &[MachineId], cables: bool) -> String {
    let (song, mut link) = ws.parts();
    let plugins = link.plugins();
    let mut lines = Vec::new();
    for machine in ids.iter().filter_map(|&id| song.machine(id)) {
        lines.extend(song_out::machine_line(song, &mut link, &plugins, machine));
    }
    let mine = song.cables.iter().filter(|cable| cables && (ids.contains(&cable.from) || ids.contains(&cable.to)));
    lines.extend(mine.map(|cable| format!("cable {}", cable::show(song, &mut link, cable))));
    lines.join("\n")
}

fn run_add(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let names: Vec<&str> = MACHINE.into_iter().chain(["text"]).collect();
    let args = Args::new(value, &names)?;
    let mut lines = lines_from(&args.text("text")?.unwrap_or_default())?;
    let insert = args.text("insert")?;
    if args.has("type") {
        let kind = args.need("type", "Growl")?;
        let name = match args.text("name")?.filter(|name| !name.trim().is_empty()) {
            Some(name) => name,
            None => {
                let base = match machine::choice(&ws.link().plugins(), &kind)? {
                    Choice::Plugin(plugin) => plugin.name,
                    Choice::Own(MachineKind::NoteHub) => "Hub".into(),
                    Choice::Own(MachineKind::MidiIn(_)) => "Keys".into(),
                    Choice::Own(kind) => kind.word().to_owned(),
                };
                quote(&ws.song().free_machine_name(&base))
            }
        };
        let mut line = line_from(&args, name)?;
        line.to = if args.has("to") { Some(args.list("to")?) } else if insert.is_some() { Some(Vec::new()) } else { None };
        lines.push((0, line));
    } else if lines.is_empty() {
        return Err("Say what to add: type=NAME (machine_types shows what there is), or text with a machine in each line.".into());
    }
    for (number, line) in &mut lines {
        let song = ws.song();
        if let Ok(there) = find::machine(song, &line.name) {
            let name = machine_name(song, there);
            return Err(plain(format!("Line {number}: There is a machine {name} already. machine_set changes it; a second one needs another name.")));
        }
        let makes_sound = match machine::choice(&ws.link().plugins(), line.kind.as_deref().unwrap_or("")) {
            Ok(Choice::Own(kind)) => !kind.ports().audio_out.is_empty(),
            _ => true,
        };
        if line.to.is_none() && makes_sound {
            line.to = Some(vec!["Master".into()]);
        }
    }
    let mut parts: Vec<(usize, Part)> = Vec::new();
    let mut wires = Vec::new();
    if let Some((_, line)) = lines.last().filter(|line| line.0 == 0) {
        for from in args.list("from")? {
            let (from, settings) = split_end(&from);
            wires.push((0, Part::Cable(CableLine::read(&format!("{from} -> {} {settings}", line.name))?)));
        }
    } else if args.has("from") || insert.is_some() {
        return Err("from and insert go with type=; in text, write the cables with cable_set afterwards.".into());
    }
    let names: Vec<String> = lines.iter().map(|(_, line)| line.name.clone()).collect();
    parts.extend(lines.into_iter().map(|(number, line)| (number, Part::Machine(line))));
    parts.extend(wires);
    change(ws, &args, &format!("Add {}", list(&names)), |ws| {
        let built = song_in::build_parts(ws, &parts, false).map_err(plain)?;
        let ids = names.iter().map(|name| find::machine(ws.song(), name)).collect::<Result<Vec<_>, _>>()?;
        if let Some(cable) = insert {
            ws.edit("Insert", |song| put_into(song, &cable, ids[ids.len() - 1]))?;
        }
        let mut notes = Vec::new();
        for &id in &ids {
            let song = ws.song();
            let number = find::instrument_of(song, id).map_or(String::new(), |number| format!(" with instrument {number:02X}"));
            notes.push(format!("{}{number}", machine_name(song, id)));
        }
        let hint = format!("\n; machine_read machine={} shows its sounds and parameters", machine_name(ws.song(), ids[0]));
        Ok(Done { what: format!("Added {}.", list(&notes)), warnings: built.warnings, state: state_of(ws, &ids, true) + &hint })
    })
}

/// `Drums gain=-12dB`: the machine and the settings of the cable.
fn split_end(text: &str) -> (String, String) {
    let words = crate::text::names::words(text);
    let is_setting = |word: &&&str| crate::text::names::setting(word).is_some() || ["muted", "inverted"].contains(&word.to_lowercase().as_str());
    let name = words.iter().take_while(|word| !is_setting(word)).count();
    (words[..name].join(" "), words[name..].join(" "))
}

/// Puts a machine into a cable, whose gain then stands before it.
fn put_into(song: &mut Song, cable: &str, id: MachineId) -> Result<(), String> {
    let old = song.cable(find::audio_cable(song, cable)?).cloned().ok_or("the cable is gone")?;
    let machine = song.machine(id).ok_or("the machine is gone")?;
    for side in [PortSide::AudioIn, PortSide::AudioOut] {
        if machine.ports.side(side).is_empty() {
            return Err(format!("{} has no {side}, so it cannot stand in a cable.", machine.name));
        }
    }
    let CableKind::Audio { from_port, to_port, gain, pan } = old.kind else { return Err("not a cable for sound".into()) };
    let there = song.cables.iter().find(|cable| cable.from == id && cable.to == old.to).map(|cable| cable.id);
    // The way to Master that a new machine gets by itself is the way out of the pair.
    if let Some(there) = there {
        song.disconnect(there)?;
    }
    song.connect(old.from, id, CableKind::Audio { from_port, to_port: 0, gain, pan })?;
    song.connect(id, old.to, CableKind::Audio { from_port: 0, to_port, gain: 1.0, pan: 0.0 })?;
    song.disconnect(old.id)?;
    Ok(())
}

pub fn set_tool() -> Tool {
    let first = json!({
        "machine": {"type": "string", "description": "Its name"},
        "name": {"type": "string", "description": "A new name for it; tracks and cables follow"}
    });
    let text = json!({"text": {"type": "string", "description": "Several machines at once, one in a line: Bass Cutoff=800Hz \"Osc 1 Level\"=-6dB muted"}});
    Tool {
        name: "machine_set",
        title: "Change machines",
        description: "Change parameters, the sound, the name or the switches of one machine, or of many with text. Values are in the parameter's own unit \
                      as machine_read shows them: 800Hz, 35%, -6dB, Saw, on; also default, min and max. How loud a machine is stands on its cables: \
                      cable_set. Example: machine=Bass params={\"Cutoff\": \"800 Hz\", \"Drive\": \"20%\"}. Answers with the old values too."
            .into(),
        schema: changes(with(with(first, shared_properties()), text), &[]),
        effect: Effect::Changes,
        idempotent: true,
        run: run_set,
    }
}

fn run_set(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["machine", "name", "sound", "params", "instrument", "at", "muted", "bypassed", "solo", "knobs", "text"])?;
    let mut lines = lines_from(&args.text("text")?.unwrap_or_default())?;
    if args.has("machine") {
        let name = quote(&unquote(&args.need("machine", "Bass")?));
        // The number of a second machine of that name stands outside of the quotes.
        let name = args.text("machine")?.filter(|raw| find::machine(ws.song(), raw).is_ok()).unwrap_or(name);
        lines.push((0, MachineLine { rename: args.text("name")?, ..line_from(&args, name)? }));
    } else if lines.is_empty() {
        return Err("Say which machine: machine=NAME with params, sound, name, muted; or text with a machine in each line.".into());
    } else if let Some(alone) = ["name", "sound", "params", "instrument", "at", "muted", "bypassed", "solo", "knobs"].iter().find(|key| args.has(key)) {
        return Err(format!("{alone} needs machine=NAME. In text, a line says all of its machine: Bass Cutoff=800Hz muted."));
    }
    let mut ids = Vec::new();
    for (number, line) in &lines {
        ids.push(find::machine(ws.song(), &line.name).map_err(|why| plain(format!("Line {number}: {why}")))?);
        if line.at.is_none() && line.params.is_empty() && is_empty(line) {
            return Err(plain(format!("Line {number}: There is nothing to set for {}: give params, sound, name, muted, bypassed or solo.", line.name)));
        }
    }
    let names: Vec<_> = ids.iter().map(|&id| machine_name(ws.song(), id)).collect();
    let parts: Vec<_> = lines.into_iter().map(|(number, line)| (number, Part::Machine(line))).collect();
    change(ws, &args, &format!("Set {}", list(&names)), |ws| {
        let old = ws.song().clone();
        let built = song_in::build_parts(ws, &parts, false).map_err(plain)?;
        let mut done: Vec<String> = ids.iter().flat_map(|&id| switched(&old, ws.song(), id)).collect();
        done.extend(built.changes);
        let what = if done.is_empty() { format!("Set {}.", list(&names)) } else { format!("{}.", done.join("; ")) };
        Ok(Done { what, warnings: built.warnings, state: state_of(ws, &ids, false) })
    })
}

/// What is no longer as it was, besides parameters.
fn switched(old: &Song, new: &Song, id: MachineId) -> Vec<String> {
    let (Some(before), Some(after)) = (old.machine(id), new.machine(id)) else { return Vec::new() };
    let (was, name) = (machine_name(old, id), machine_name(new, id));
    let mut changes = Vec::new();
    if was != name {
        changes.push(format!("{was} is now called {name}"));
    }
    let switches =
        [(before.muted, after.muted, "muted"), (before.bypassed, after.bypassed, "bypassed"), (before.solo, after.solo, "solo")];
    for (before, after, word) in switches {
        if before != after {
            changes.push(format!("{name} is {}{word}", if after { "" } else { "no longer " }));
        }
    }
    let number = |song: &Song| find::instrument_of(song, id).map_or("none".to_owned(), |number| format!("{number:02X}"));
    if number(old) != number(new) {
        changes.push(format!("{name} is instrument {} (was {})", number(new), number(old)));
    }
    let renamed = before.params.iter().zip(&after.params).filter(|(before, after)| before.name != after.name);
    changes.extend(renamed.map(|(before, after)| format!("knob \"{}\" of {name} is now \"{}\"", before.name, after.name)));
    changes
}

fn is_empty(line: &MachineLine) -> bool {
    let switches = line.muted.or(line.bypassed).or(line.solo).is_none();
    let words = [&line.rename, &line.sound, &line.device, &line.kind].iter().all(|word| word.is_none());
    switches && words && line.number == Number::Free && line.knobs.is_empty() && line.to.is_none()
}

pub fn remove_tool() -> Tool {
    Tool {
        name: "machine_remove",
        title: "Remove machines",
        description: "Remove machines with their cables, their parameter columns in patterns and their envelopes. Their notes stay in the patterns, silent. \
                      bridge=true joins what went into a machine with what it went to, for an effect that sat between two others. Example: \
                      machines=[\"Echo\"] bridge=true."
            .into(),
        schema: changes(
            json!({
                "machines": {"type": "array", "items": {"type": "string"}, "description": "Their names"},
                "bridge": {"type": "boolean", "default": false, "description": "Join what was before a machine with what was behind it"}
            }),
            &["machines"],
        ),
        effect: Effect::Changes,
        idempotent: false,
        run: run_remove,
    }
}

/// What else goes with a machine.
fn losses(song: &Song, id: MachineId) -> Vec<String> {
    let columns = song.patterns.iter().flat_map(|pattern| &pattern.tracks).flat_map(|track| &track.columns);
    let columns = columns.filter(|column| matches!(column, Column::Param(param) if param.target.machine == id)).count();
    let envelopes = song.lanes.iter().flat_map(|lane| &lane.envelopes);
    let is_mine = |cable| song.cable(cable).is_some_and(|cable| cable.from == id || cable.to == id);
    let envelopes = envelopes.filter(|envelope| match envelope.target {
        EnvTarget::Param(target) => target.machine == id,
        EnvTarget::CableGain(cable) => is_mine(cable),
    });
    let numbers: Vec<u8> = song.instruments.iter().filter(|instrument| instrument.machine == id).map(|instrument| instrument.number).collect();
    let silent = song.patterns.iter().filter(|pattern| numbers.iter().any(|&number| pattern.names_instrument(number))).count();
    let mut losses = Vec::new();
    for (number, what) in [(columns, "column"), (envelopes.count(), "envelope")] {
        if number > 0 {
            losses.push(format!("{} for {} went too.", count(number, what), machine_name(song, id)));
        }
    }
    if silent > 0 {
        losses.push(format!("the notes of {} in {} have no machine now and are silent.", machine_name(song, id), count(silent, "pattern")));
    }
    losses
}

fn run_remove(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["machines", "bridge"])?;
    let raw = args.list("machines")?;
    if raw.is_empty() {
        return Err("Say which: machines=[\"Echo\"].".into());
    }
    let mut ids = Vec::new();
    for name in &raw {
        let id = find::machine(ws.song(), name)?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let names: Vec<_> = ids.iter().map(|&id| machine_name(ws.song(), id)).collect();
    let bridge = args.flag("bridge")?.unwrap_or(false);
    // So that undo brings them back as they sounded.
    ws.capture_quietly();
    change(ws, &args, &format!("Remove {}", list(&names)), |ws| {
        ws.edit("Remove", |song| {
            let mut warnings = Vec::new();
            for &id in &ids {
                warnings.extend(losses(song, id));
                if bridge {
                    join_around(song, id)?;
                }
                song.remove_machine(id)?;
            }
            Ok(Done { what: format!("Removed {}.", list(&names)), warnings, state: String::new() })
        })
    })
}

/// Cables from everything that goes into a machine to everything it goes to, with both gains.
fn join_around(song: &mut Song, id: MachineId) -> Result<(), String> {
    let audio = |cable: &hum_song::Cable| matches!(cable.kind, CableKind::Audio { .. });
    let into: Vec<_> = song.cables_into(id).filter(|cable| audio(cable)).cloned().collect();
    let out: Vec<_> = song.cables_out_of(id).filter(|cable| audio(cable)).cloned().collect();
    for from in &into {
        for to in &out {
            let (CableKind::Audio { from_port, gain: first, pan, .. }, CableKind::Audio { to_port, gain: second, .. }) = (&from.kind, &to.kind) else { continue };
            let kind = CableKind::Audio { from_port: *from_port, to_port: *to_port, gain: first * second, pan: *pan };
            // Where there is a cable already, it stays as it is.
            if let Ok(new) = song.connect(from.from, to.to, kind) {
                song.mute_cable(new, from.muted || to.muted)?;
            }
        }
    }
    Ok(())
}
