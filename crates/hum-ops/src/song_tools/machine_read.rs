//! `machine_read`: one machine with its cables, its sounds and all of its parameters.

use super::args::{page, reads, Args};
use super::read::kind_in_words;
use crate::text::find::{self, machine_name, param_labels};
use crate::text::names::{list, loose, quote};
use crate::text::value::Scale;
use crate::text::{cable, song_out};
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use hum_song::{Machine, MachineId, Param, ParamTarget, PortSide};
use serde_json::{json, Value};

pub fn tool() -> Tool {
    Tool {
        name: "machine_read",
        title: "Read a machine",
        description: "One machine: its line as in the song text, instrument number, cables, inputs and outputs, the sounds (presets) it has, and every \
                      parameter with its value now, its range or its choices, in its own unit. find=TEXT shows only parameters and sounds like it: \
                      find=filter. machine_set takes the values as they are written here."
            .into(),
        schema: reads(
            json!({
                "machine": {"type": "string", "description": "Its name"},
                "find": {"type": "string", "description": "Only parameters and sounds with these words in name or group"},
                "changed": {"type": "boolean", "default": false, "description": "Only parameters that are not at their defaults"},
                "from_line": {"type": "integer", "minimum": 1, "description": "Go on with a long answer from this line"}
            }),
            &["machine"],
        ),
        effect: Effect::Reads,
        idempotent: true,
        run,
    }
}

fn run(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["machine", "find", "changed", "from_line"])?;
    let id = find::machine(ws.song(), &args.need("machine", "Bass")?)?;
    let from = args.whole("from_line", 1, 10_000_000)?.unwrap_or(1);
    let search = args.text("find")?.filter(|text| !text.trim().is_empty());
    let text = describe(ws, id, search.as_deref(), args.flag("changed")?.unwrap_or(false))?;
    let how = format!("machine_read machine={}{}", machine_name(ws.song(), id), search.map_or(String::new(), |search| format!(" find={}", quote(&search))));
    Ok(page(&text, from, &how).into())
}

/// All that is to say about a machine, or what fits a search.
pub fn describe(ws: &mut Workspace, id: MachineId, search: Option<&str>, changed: bool) -> Result<String, String> {
    let sounds = ws.link().sounds(id);
    let (song, mut link) = ws.parts();
    let machine = song.machine(id).ok_or("the machine is gone")?;
    let plugins = link.plugins();
    let words: Vec<String> = search.unwrap_or("").split_whitespace().map(loose).collect();
    let fits = |text: &str| words.iter().all(|word| loose(text).contains(word.as_str()));
    let mut lines = Vec::new();
    if search.is_none() {
        lines.extend(song_out::machine_line(song, &mut link, &plugins, machine));
        lines.push(about(song, machine));
        let cables = song.cables.iter().filter(|cable| cable.from == id || cable.to == id);
        lines.extend(cables.map(|cable| format!("cable {}", cable::show(song, &mut link, cable))));
    }
    let shown: Vec<_> = sounds.iter().filter(|sound| fits(&format!("{} {}", sound.0, sound.1))).collect();
    if !shown.is_empty() {
        lines.push(format!("sounds {}, chosen by name with sound=\"Name\" or \"Group/Name\":", shown.len()));
        let mut groups: Vec<(&str, Vec<String>)> = Vec::new();
        for (group, name) in shown {
            match groups.iter_mut().find(|known| known.0 == group) {
                Some(known) => known.1.push(name.clone()),
                None => groups.push((group, vec![name.clone()])),
            }
        }
        lines.extend(groups.iter().map(|(group, names)| if group.is_empty() { format!("  {}", names.join(", ")) } else { format!("  {group}: {}", names.join(", ")) }));
    } else if search.is_none() {
        lines.push("no sounds to choose from".into());
    }
    let labels = param_labels(machine);
    let is_shown = |(param, label): &(&Param, &String)| {
        !param.hidden && (!changed || param.value != param.default) && fits(&format!("{} {label}", param.module))
    };
    let params: Vec<_> = machine.params.iter().zip(&labels).filter(is_shown).collect();
    if !params.is_empty() {
        lines.push(format!("parameters {}: name = value now (range, default)", params.len()));
        let mut group = "";
        for (param, label) in params {
            if param.module != group {
                group = &param.module;
                lines.push(format!("  [{group}]"));
            }
            let mut scale = Scale::new(song, &mut link, ParamTarget { machine: id, param: param.id })?;
            lines.push(format!("  {}", param_line(&mut scale, param, label)));
        }
    } else if let Some(search) = search {
        lines.push(format!("No parameter of {} is like \"{search}\".", machine_name(song, id)));
    }
    Ok(lines.join("\n"))
}

fn about(song: &hum_song::Song, machine: &Machine) -> String {
    let mut parts = vec![kind_in_words(machine)];
    parts.push(if machine.ports.note_in.is_empty() { "takes no notes".into() } else { "plays notes".into() });
    let numbers = song.instruments.iter().filter(|instrument| instrument.machine == machine.id);
    parts.extend(numbers.map(|instrument| format!("instrument {:02X} {}", instrument.number, crate::text::names::in_quotes(&instrument.name))));
    for (side, word) in [(PortSide::AudioIn, "inputs"), (PortSide::AudioOut, "outputs")] {
        let ports = machine.ports.side(side);
        if ports.len() > 1 {
            let names: Vec<_> = ports.iter().enumerate().map(|(index, name)| format!("{}:{} {name}", machine_name(song, machine.id), index + 1)).collect();
            parts.push(format!("{word} {}", names.join(", ")));
        }
    }
    format!("; {}", parts.join("; "))
}

/// `Cutoff = 800 Hz (20 Hz to 20.0 kHz, default 1.00 kHz)`
fn param_line(scale: &mut Scale, param: &Param, label: &str) -> String {
    const MOST_CHOICES: f64 = 24.0;
    let steps = param.max - param.min;
    let now = scale.show(param.value);
    let default = if param.value == param.default { "the default".to_owned() } else { format!("default {}", scale.show(param.default)) };
    let name = quote(label);
    if param.stepped && (1.0..=MOST_CHOICES).contains(&steps) {
        let mut choices: Vec<String> = (0..=steps as u32).map(|step| scale.show(param.min + f64::from(step))).collect();
        choices.dedup();
        // Numbers in a row say as much as their ends.
        let are_numbers = choices.len() > 4 && choices.iter().all(|choice| choice.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+'));
        if !are_numbers {
            return format!("{name} = {now} (one of {}; {default})", list(&choices));
        }
    }
    let fixed = if param.automatable { "" } else { "; not for automation" };
    format!("{name} = {now} ({}, {default}{fixed})", scale.range())
}
