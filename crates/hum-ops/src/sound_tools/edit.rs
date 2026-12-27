//! `sample_edit`: work on a sample.

use super::args::{shown, Args};
use super::names::{self, nearest};
use super::read::{describe, one_line};
use super::steps::{self, OPS};
use crate::deed::{slices, MOST_STATIONS};
use crate::pool;
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use serde_json::{json, Map, Value};

/// Operations that are no change of the sound: each is a call of its own.
const ALONE: &[(&str, &[&str], &str)] = &[
    ("slices_to_samples", &[], "every slice becomes a sample of its own, named \"NAME 01\" and so on"),
    ("slices_to_sampler", &[], "a sampler instrument with a slice on each key"),
    ("slices_to_pattern", &["length"], "the same, and a new pattern that plays the slices in order at the song's tempo; length: beats the sample stands for, if it is not found right"),
    ("rename", &["to"], "to: the new name"),
    ("remove", &["with_clips"], "take the sample out of the song; its file stays"),
];

pub(super) fn tool() -> Tool {
    let ops = OPS.iter().chain(ALONE).map(|(name, _, about)| format!("- {name}: {about}")).collect::<Vec<_>>().join("\n");
    let description = format!(
        "Change a sample of the song: volume and distortion, cutting, slicing, looping, pitch, stretching, or sending it through \
         effects. Give \"op\" with its arguments, or \"steps\", a list of such objects that are done in order. All of it is one undo step, and \
         the old sound is kept for undo. With \"as\" the result becomes a new sample and the old one stays as it is.\n\
         Example: {{\"sample\": \"Kick\", \"steps\": [{{\"op\": \"gain\", \"db\": 18}}, {{\"op\": \"fade_out\", \"length\": \"60 ms\"}}], \"as\": \"Hard Kick\"}}\n\
         An operation works on all of the sample, on \"range\": [from, to], or on \"slice\": a number or [first, last]. Times are seconds, or \
         \"50 ms\", \"2 beats\", \"3 rows\", \"25%\", \"slice 5\", \"1200 frames\", \"end\".\n{ops}"
    );
    Tool {
        name: "sample_edit",
        title: "Edit a sample",
        description,
        schema: schema(),
        effect: Effect::Changes,
        idempotent: false,
        run,
    }
}

fn schema() -> Value {
    let ops: Vec<&str> = OPS.iter().chain(ALONE).map(|op| op.0).collect();
    let time = json!({"type": ["number", "string"]});
    let mut properties = json!({
        "sample": {"type": "string", "description": "Name of the sample"},
        "op": {"type": "string", "enum": ops},
        "steps": {"type": "array", "maxItems": 64, "items": {"type": "object", "required": ["op"]}, "description": "Several operations in order, each {op, ...}"},
        "as": {"type": "string", "description": "Keep the old sample and give the result this name"},
        "range": {"type": "array", "minItems": 2, "maxItems": 2, "items": time, "description": "[from, to]"},
        "slice": {"type": ["integer", "array"], "items": {"type": "integer"}, "description": "A slice from 1, or [first, last]"},
        "over": {"type": "string", "enum": ["clip", "soft", "none"]},
        "points": {"type": "array", "items": {"type": "array"}, "description": "[[time, db], ...]"},
        "params": {"type": "object", "additionalProperties": {"type": ["string", "number", "boolean"]}, "description": "Of the plugin, in their own unit: {\"Mix\": \"35%\"}"},
        "chain": {"type": "array", "maxItems": MOST_STATIONS, "items": {"type": ["object", "string"]}, "description": "Effects in a row, each {machine} or {plugin, sound, params}"},
        "find": {"type": "boolean"}, "off": {"type": "boolean"}, "keep_length": {"type": "boolean"}, "with_clips": {"type": "boolean"},
    });
    let numbers = ["semitones", "hits", "percent", "rate", "sensitivity", "width", "cycle", "fade", "lufs"];
    let whole = ["count", "times", "bits"];
    let texts = ["curve", "mode", "material", "machine", "plugin", "sound", "with", "from", "dither"];
    let either = ["db", "length", "margin", "crossfade", "to", "key", "beats", "tail"];
    let all = properties.as_object_mut().expect("it was written as an object");
    all.insert("at".into(), json!({"type": ["number", "string", "array"]}));
    numbers.iter().for_each(|name| _ = all.insert((*name).into(), json!({"type": "number"})));
    whole.iter().for_each(|name| _ = all.insert((*name).into(), json!({"type": "integer"})));
    texts.iter().for_each(|name| _ = all.insert((*name).into(), json!({"type": "string"})));
    either.iter().for_each(|name| _ = all.insert((*name).into(), json!({"type": ["number", "string"]})));
    json!({"type": "object", "additionalProperties": false, "required": ["sample"], "properties": properties})
}

fn known_op(op: &str) -> Result<&'static (&'static str, &'static [&'static str], &'static str), String> {
    let mut all = OPS.iter().chain(ALONE);
    let op = match op {
        "normalize" => "normalise",
        op => op,
    };
    all.clone().find(|known| known.0.eq_ignore_ascii_case(op)).ok_or_else(|| {
        let near = nearest(op, all.clone().map(|known| known.0), 3);
        let near = if near.is_empty() { all.by_ref().map(|known| known.0).collect() } else { near };
        format!("There is no operation \"{}\"; there is {}.", super::args::short(op), near.join(", "))
    })
}

pub(super) fn run(ws: &mut Workspace, arguments: &Value) -> Result<Reply, String> {
    let empty = Map::new();
    let given = arguments.as_object().unwrap_or(&empty);
    let head = ["sample", "as", "steps"];
    let name = match given.get("sample").and_then(Value::as_str) {
        Some(name) => name,
        None => return Err("\"sample\" is missing: the name of a sample; sample_find lists them.".to_owned()),
    };
    let id = names::sample(ws.song(), name)?.id;
    // One operation is a list of one.
    let steps: Vec<Value> = match (given.get("steps"), given.contains_key("op")) {
        (Some(_), true) => return Err("Give either \"op\" or \"steps\", not both.".to_owned()),
        (None, false) => return Err("Say what to do: \"op\", like \"gain\", or \"steps\", a list of operations.".to_owned()),
        (None, true) => vec![Value::Object(given.iter().filter(|(name, _)| !head.contains(&name.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect())],
        (Some(_), false) => {
            let more = given.keys().find(|name| !head.contains(&name.as_str()));
            if let Some(more) = more {
                return Err(format!("With \"steps\" the argument \"{}\" belongs into one of the steps.", super::args::short(more)));
            }
            Args::new(arguments, &head)?.list("steps").unwrap_or_default()
        }
    };
    if steps.is_empty() || steps.len() > 64 {
        return Err("\"steps\" is a list of 1 to 64 operations, like [{\"op\": \"reverse\"}].".to_owned());
    }
    let new_name = match given.get("as") {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) if !name.trim().is_empty() => Some(name.trim()),
        Some(other) => return Err(format!("\"as\" is the name of the new sample, not {}.", shown(other))),
    };

    let mut parsed = Vec::new();
    for (step, number) in steps.iter().zip(1..) {
        let within = |why: String| if steps.len() > 1 { format!("Step {number}: {why} Nothing was changed.") } else { why };
        let op = step.get("op").and_then(Value::as_str).ok_or_else(|| within(format!("{} has no \"op\".", shown(step))))?;
        let op = known_op(op).map_err(within)?;
        let known: Vec<&str> = std::iter::once("op").chain(op.1.iter().copied()).collect();
        parsed.push((op.0, Args::new(step, &known).map_err(|why| within(format!("{}: {why}", op.0)))?));
    }
    if let Some((op, args)) = parsed.iter().find(|(op, _)| ALONE.iter().any(|alone| alone.0 == *op)) {
        if parsed.len() > 1 || new_name.is_some() {
            return Err(format!("\"{op}\" is a call of its own, without other steps and without \"as\". Do the others first."));
        }
        return alone(ws, id, op, args);
    }

    let (sample, mut sound) = pool::open(ws, id)?;
    let mut done = Vec::new();
    for ((op, args), number) in parsed.iter().zip(1..) {
        let did = steps::step(ws, &mut sound, op, args);
        done.push(did.map_err(|why| if parsed.len() > 1 { format!("Step {number} ({op}): {why} Nothing was changed.") } else { why })?);
        if sound.frames() == 0 {
            return Err(format!("{op} leaves nothing of the sample. Nothing was changed."));
        }
    }
    let label = if parsed.len() == 1 { format!("Sample {}", parsed[0].0.replace('_', " ")) } else { "Sample edit".to_owned() };
    let mut record = sample.clone();
    if let Some(name) = new_name {
        record.name = name.to_owned();
    }
    let id = pool::store(ws, &sound, &record, new_name.is_none().then_some(id), &label)?;
    let made = ws.song().sample(id).map(|sample| sample.name.clone()).unwrap_or_default();
    let head = match new_name {
        Some(_) => format!("New sample \"{made}\" from \"{}\": {}.", sample.name, done.join("; ")),
        None => format!("\"{}\": {}.", sample.name, done.join("; ")),
    };
    Ok(Reply::text(format!("{head}\n\n{}", describe(ws, id, false)?)))
}

fn alone(ws: &mut Workspace, id: hum_song::SampleId, op: &str, args: &Args) -> Result<Reply, String> {
    match op {
        "slices_to_samples" => {
            let cut = slices::to_samples(ws, id)?;
            let song = ws.song();
            let lines = cut.names.iter().filter_map(|name| names::sample(song, name).ok()).map(|sample| one_line(song, sample));
            Ok(Reply::text(format!("{}\n\n{}", cut.line(), lines.collect::<Vec<_>>().join("\n"))))
        }
        "slices_to_sampler" => slices::to_sampler(ws, id).map(|made| Reply::text(made.line(ws.song()))),
        "slices_to_pattern" => {
            let made = slices::to_pattern(ws, id, args.number_in("length", 0.25, 1024.0)?)?;
            let pattern = ws.song().pattern(made.pattern).map(|pattern| pattern.to_text(hum_song::TextForm::Sparse)).unwrap_or_default();
            Ok(Reply::text(format!("{}\n\n{pattern}", made.line(ws.song()))))
        }
        "rename" => {
            let to = args.need_text("to", "the new name")?;
            let taken = names::sample(ws.song(), to).is_ok_and(|other| other.id != id);
            if taken {
                return Err(format!("There is a sample \"{}\" already.", super::args::short(to)));
            }
            ws.edit("Rename sample", |song| Ok(song.rename_sample(id, to)?))?;
            Ok(Reply::text(describe(ws, id, false)?))
        }
        _ => {
            let name = ws.song().sample(id).map(|sample| sample.name.clone()).unwrap_or_default();
            let with_clips = args.flag("with_clips")? == Some(true);
            ws.edit("Remove sample", |song| {
                song.remove_sample(id, with_clips).map_err(|why| format!("Not removed: {why}. With \"with_clips\": true the clips go too."))
            })?;
            Ok(Reply::text(format!("Sample \"{name}\" is out of the song; its file stays. {} samples are left.", ws.song().samples.len())))
        }
    }
}
