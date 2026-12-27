//! `cable_set`, `cable_remove` and `modulation_set`.

use super::args::{change, changes, Args, Done};
use crate::text::cable::{self, CableLine};
use crate::text::find::{self, cable_name, machine_name, target, target_name};
use crate::text::names::{cut, find_outside, list, nearest, setting, short, unknown, unquote, without_comment, words};
use crate::text::pattern::{lines, Line};
use crate::text::units::gain_in_words;
use crate::text::value::{Scale, Voice};
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use hum_song::{CableId, CableKind, MachineKind, ParamTarget, PortSide, Song, MACRO_KNOBS};
use serde_json::{json, Value};

pub fn set_tool() -> Tool {
    Tool {
        name: "cable_set",
        title: "Make or change cables",
        description: "Connect machines, or change cables that are there: only what a line says changes. One cable in a line:\n\
                      Drums -> Echo gain=-14dB pan=-0.3\n\
                      Bass -> Master gain=-6dB muted=off\n\
                      Hub -> Bass notes keys=C-3..B-4 transpose=+12\n\
                      Heat.Filter -> Bass.Cutoff 0%=200Hz 75%=1kHz 100%=8kHz\n\
                      Gains are in dB, off is silence, inverted turns the wave over. This is where the loudness of a machine is set. Drums:2 -> Echo takes \
                      the second output. A new cable does not take the old ones away: the answer says who still goes to Master too. For one knob that moves many parameters modulation_set is shorter."
            .into(),
        schema: changes(
            json!({
                "text": {"type": "string", "description": "One cable in a line: From -> To with its settings"},
                "cables": {"type": "array", "items": {"type": "string"}, "description": "The same as a list: [\"Drums -> Echo gain=-14dB\"]"}
            }),
            &[],
        ),
        effect: Effect::Changes,
        idempotent: true,
        run: run_set,
    }
}

/// The lines that say something, without the word "cable" that the song text puts before them.
fn useful(text: &str) -> Vec<Line<'_>> {
    let lines = lines(text).into_iter().map(|(number, line)| (number, without_comment(line)));
    lines.map(|(number, line)| (number, line.strip_prefix("cable ").unwrap_or(line).trim())).filter(|(_, line)| !line.is_empty()).collect()
}

fn gain_of(song: &Song, id: CableId) -> Option<f32> {
    song.cable(id).and_then(|cable| if let CableKind::Audio { gain, .. } = cable.kind { Some(gain) } else { None })
}

/// Who got a new way out here and still has the one to the master beside it, which nobody spoke of: twice as loud if the
/// new one leads to a bus. As it should be for a send, so it is no warning.
fn both_ways(song: &Song, new: &[CableId], said: &[CableId]) -> Option<String> {
    let master = song.master_id();
    let goes_on = |cable: &&hum_song::Cable| !cable.muted && matches!(cable.kind, CableKind::Audio { to_port: 0, gain, .. } if gain != 0.0);
    let mut names = Vec::new();
    for cable in new.iter().filter_map(|&id| song.cable(id)).filter(goes_on).filter(|cable| cable.to != master) {
        let name = machine_name(song, cable.from);
        let old = song.cables_out_of(cable.from).filter(goes_on).any(|old| old.to == master && !said.contains(&old.id));
        if old && !names.contains(&name) {
            names.push(name);
        }
    }
    let go = if names.len() == 1 { "goes" } else { "go" };
    (!names.is_empty()).then(|| format!(" {} also still {go} to Master (cable_remove ends that).", list(&names)))
}

fn run_set(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["text", "cables"])?;
    let text = [args.text("text")?.unwrap_or_default(), args.list("cables")?.join("\n")].join("\n");
    change(ws, &args, "Set cables", |ws| {
        ws.edit_linked("Set cables", |song, mut link| {
            let (mut done, mut ids, mut new) = (Vec::new(), Vec::new(), Vec::new());
            for (number, line) in useful(&text) {
                let old = song.clone();
                let (id, is_new) = CableLine::read(line).and_then(|line| cable::put(song, &mut link, &line)).map_err(|why| format!("Line {number}: {why}"))?;
                let name = cable_name(song, id);
                let gain = gain_of(song, id).map(gain_in_words);
                let before = gain_of(&old, id).map(gain_in_words).filter(|before| Some(before) != gain.as_ref());
                done.push(match (is_new, before, gain) {
                    (true, _, gain) => format!("new {name}{}", gain.map_or(String::new(), |gain| format!(" at {gain}"))),
                    (false, Some(before), Some(gain)) => format!("{name} {gain} (was {before})"),
                    _ => name,
                });
                ids.push(id);
                new.extend(is_new.then_some(id));
            }
            if ids.is_empty() {
                return Err("There is no cable in the text. Write one in a line: Drums -> Echo gain=-14dB".into());
            }
            let state: Vec<_> = song.cables.iter().filter(|cable| ids.contains(&cable.id)).map(|cable| cable::show(song, &mut link, cable)).collect();
            let both = both_ways(song, &new, &ids).unwrap_or_default();
            Ok(Done { what: format!("Cables: {}.{both}", done.join("; ")), warnings: Vec::new(), state: state.join("\n") })
        })
    })
}

pub fn remove_tool() -> Tool {
    Tool {
        name: "cable_remove",
        title: "Remove cables",
        description: "Take cables away: cables=[\"Drums -> Echo\", \"Heat.Filter -> Bass.Cutoff\"]. Envelopes that moved the gain of one go too. To silence a \
                      cable for a while, cable_set \"Drums -> Echo muted\"."
            .into(),
        schema: changes(
            json!({"cables": {"type": "array", "items": {"type": "string"}, "description": "From -> To, as song_read part=cables names them"}}),
            &["cables"],
        ),
        effect: Effect::Changes,
        idempotent: false,
        run: run_remove,
    }
}

/// All cables that a name stands for: between two machines, or from parameter to parameter.
fn find_cables(song: &Song, raw: &str) -> Result<Vec<CableId>, String> {
    let (from, to) = cut(raw, "->").ok_or_else(|| format!("\"{}\" is not a cable: write it as Drums -> Echo.", short(raw, 60)))?;
    let found: Vec<CableId> = match (find::end(song, from), find::end(song, to)) {
        (Ok(from), Ok(to)) => {
            let wires = song.cables.iter().filter(|cable| cable.from == from.machine && cable.to == to.machine);
            let fits = |cable: &&hum_song::Cable| match cable.kind {
                CableKind::Audio { from_port, to_port, .. } => {
                    from.fits(song, PortSide::AudioOut, from_port) && to.fits(song, PortSide::AudioIn, to_port)
                }
                CableKind::Notes { from_port, to_port, .. } => from.fits(song, PortSide::NoteOut, from_port) && to.fits(song, PortSide::NoteIn, to_port),
                CableKind::Control { .. } => false,
            };
            wires.filter(fits).map(|cable| cable.id).collect()
        }
        _ => {
            let ends = target(song, from).ok().zip(target(song, to).ok());
            let is_it = |cable: &&hum_song::Cable| {
                let CableKind::Control { knob, param, .. } = cable.kind else { return false };
                ends == Some((ParamTarget { machine: cable.from, param: knob }, ParamTarget { machine: cable.to, param }))
            };
            song.cables.iter().filter(is_it).map(|cable| cable.id).collect()
        }
    };
    if found.is_empty() {
        let names: Vec<_> = song.cables.iter().map(|cable| cable_name(song, cable.id)).collect();
        return Err(unknown("cable", raw, &names));
    }
    Ok(found)
}

fn run_remove(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["cables"])?;
    let names: Vec<_> = args.list("cables")?.iter().map(|name| without_comment(name).trim_start_matches("cable ").to_owned()).filter(|name| !name.is_empty()).collect();
    if names.is_empty() {
        return Err("Say which: cables=[\"Drums -> Echo\"].".into());
    }
    change(ws, &args, "Remove cables", |ws| {
        ws.edit("Remove cables", |song| {
            let mut ids: Vec<CableId> = Vec::new();
            for name in &names {
                let found = find_cables(song, name)?;
                ids.extend(found.into_iter().filter(|id| !ids.contains(id)).collect::<Vec<_>>());
            }
            let gone: Vec<_> = ids.iter().map(|&id| cable_name(song, id)).collect();
            for id in ids {
                song.disconnect(id)?;
            }
            Ok(Done { what: format!("Removed {}.", list(&gone)), ..Done::default() })
        })
    })
}

pub fn modulation_tool() -> Tool {
    Tool {
        name: "modulation_set",
        title: "Let one knob move many parameters",
        description: "Tie a knob of a macro (or any parameter) to parameters of other machines, each by its own rule: 75% here can be 1 kHz there and 33% \
                      somewhere else. One target in a line of text, with points \"what the knob shows\"=\"what the parameter then shows\"; between points \
                      it goes in straight lines:\n\
                      source=Heat.Filter text=\n\
                      Bass.Cutoff 0%=200Hz 75%=1kHz 100%=8kHz\n\
                      Echo.Mix 0%=0% 100%=60%\n\
                      Bass.Drive 0%=40% 100%=0%\n\
                      \"Bass.Cutoff remove\" unties one. If there is no machine called Heat, a macro of that name is made with a knob Filter. value says \
                      where the knob stands now, and the parameters go there; otherwise they stay until it is moved. Move the \
                      knob with value, machine_set, a pattern column Heat.Filter, or automation_write. Answers with a table of what the parameters show."
            .into(),
        schema: changes(
            json!({
                "source": {"type": "string", "description": "Machine.Parameter: \"Heat.Filter\""},
                "text": {"type": "string", "description": "One target in a line: Machine.Parameter with its points"},
                "value": {"type": "string", "description": "Where the knob stands now: \"30%\""}
            }),
            &["source"],
        ),
        effect: Effect::Changes,
        idempotent: true,
        run: run_modulation,
    }
}

/// The knob that a source names. If its machine is not there, a macro is made; if a macro has no such knob, a free one
/// gets the name.
fn knob(song: &mut Song, raw: &str, made: &mut Vec<String>) -> Result<ParamTarget, String> {
    let why = match target(song, raw) {
        Ok(target) => return Ok(target),
        Err(why) => why,
    };
    let Some(at) = find_outside(raw, ".") else { return Err(why) };
    let (machine, name) = (unquote(&raw[..at]), unquote(&raw[at + 1..]));
    if machine.is_empty() || name.is_empty() {
        return Err(why);
    }
    let id = match find::machine(song, &raw[..at]) {
        Ok(id) => id,
        Err(why) => {
            // A slip of the pen, and not a new macro: something is called nearly so and has that very knob.
            let names: Vec<_> = song.machines.iter().map(|machine| machine_name(song, machine.id)).collect();
            if nearest(&machine, &names).iter().any(|near| target(song, &format!("{near}.{}", &raw[at + 1..])).is_ok()) {
                return Err(why);
            }
            made.push(format!("macro {machine}"));
            song.add_machine(&machine, MachineKind::Macro, crate::text::machine::free_place(song, true))?
        }
    };
    if song.machine(id).is_none_or(|machine| machine.kind != MachineKind::Macro) {
        return Err(why);
    }
    let usual = MachineKind::Macro.params();
    let is_used = |param: u32| song.cables_out_of(id).any(|cable| matches!(cable.kind, CableKind::Control { knob, .. } if knob == param));
    let free = song.machine(id).and_then(|machine| {
        let mut free = machine.params.iter().zip(&usual).filter(|(param, usual)| param.name == usual.name && !is_used(param.id));
        free.next().map(|(param, _)| param.id)
    });
    let param = free.ok_or_else(|| format!("{why} All {MACRO_KNOBS} knobs are in use."))?;
    let machine = song.machine_mut(id).ok_or("the machine is gone")?;
    machine.params.iter_mut().filter(|known| known.id == param).for_each(|known| known.name.clone_from(&name));
    made.push(format!("knob {}", target_name(song, ParamTarget { machine: id, param })));
    Ok(ParamTarget { machine: id, param })
}

fn run_modulation(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["source", "text", "value"])?;
    let source = args.need("source", "Heat.Filter")?;
    let text = args.text("text")?.unwrap_or_default();
    let now = args.text("value")?;
    if useful(&text).is_empty() && now.is_none() {
        return Err("Give the targets as text, one in a line: Bass.Cutoff 0%=200Hz 100%=8kHz".into());
    }
    change(ws, &args, &format!("Tie {source}"), |ws| {
        ws.edit_linked("Tie", |song, mut link| {
            let mut made = Vec::new();
            let from = knob(song, &source, &mut made)?;
            let name = target_name(song, from);
            let mut done = Vec::new();
            for (number, line) in useful(&text) {
                let all = words(line);
                let count = all.iter().take_while(|word| setting(word).is_none() && !word.eq_ignore_ascii_case("remove") && !word.eq_ignore_ascii_case("direct")).count();
                let to = all[..count].join(" ");
                if cut(&to, "->").is_some() {
                    return Err(format!(
                        "Line {number}: no knob moves the gain of a cable. Draw it with automation_write target=\"{to}\", or put a machine with a level \
                         into the cable and tie that level."
                    ));
                }
                let result = if all[count..].iter().any(|word| word.eq_ignore_ascii_case("remove")) {
                    find_cables(song, &format!("{name} -> {to}")).and_then(|ids| {
                        ids.into_iter().try_for_each(|id| song.disconnect(id).map(|_| ()))?;
                        done.push(format!("untied {to}"));
                        Ok(())
                    })
                } else {
                    let cable = target(song, &to).and_then(|_| CableLine::read(&format!("{name} -> {line}")));
                    cable.and_then(|cable| cable::put(song, &mut link, &cable)).map(|(id, _)| {
                        let to = song.cable(id).and_then(|cable| if let CableKind::Control { param, .. } = cable.kind { Some(ParamTarget { machine: cable.to, param }) } else { None });
                        done.extend(to.map(|to| target_name(song, to)));
                    })
                };
                result.map_err(|why| format!("Line {number}: {why}"))?;
            }
            if let Some(now) = &now {
                let mut scale = Scale::new(song, &mut link, from)?;
                let plain = scale.read(now)?;
                done.push(format!("{name} stands at {}", scale.show(plain)));
                song.set_param(from, plain)?;
            }
            let made = if made.is_empty() { String::new() } else { format!(" Made {}.", list(&made)) };
            Ok(Done { what: format!("{name}: {}.{made}", done.join(", ")), warnings: Vec::new(), state: table(song, &mut link, from) })
        })
    })
}

/// What every tied parameter shows for some places of the knob, and the lines that make the cables.
fn table(song: &Song, voice: &mut dyn Voice, from: ParamTarget) -> String {
    const PLACES: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];
    let mut words = |target: ParamTarget, share: f32| {
        let param = song.target(target).map(|param| param.plain(share.into())).unwrap_or(0.0);
        Scale::new(song, voice, target).map_or(String::new(), |mut scale| scale.show(param))
    };
    let mut rows = vec![std::iter::once(target_name(song, from)).chain(PLACES.map(|place| words(from, place))).collect::<Vec<_>>()];
    let mine = |cable: &&hum_song::Cable| cable.from == from.machine && matches!(cable.kind, CableKind::Control { knob, .. } if knob == from.param);
    for cable in song.cables.iter().filter(mine) {
        let CableKind::Control { param, transfer, .. } = &cable.kind else { continue };
        let to = ParamTarget { machine: cable.to, param: *param };
        rows.push(std::iter::once(target_name(song, to)).chain(PLACES.map(|place| words(to, transfer.at(place)))).collect());
    }
    let widths: Vec<usize> = (0..=PLACES.len()).map(|column| rows.iter().map(|row| row[column].chars().count()).max().unwrap_or(0)).collect();
    let line = |row: &Vec<String>| row.iter().zip(&widths).map(|(cell, &width)| format!("{cell:<width$}")).collect::<Vec<_>>().join("  ").trim_end().to_owned();
    let mut lines: Vec<String> = rows.iter().map(line).collect();
    if lines.len() == 1 {
        lines.push("; it moves nothing".into());
    }
    lines.join("\n")
}
