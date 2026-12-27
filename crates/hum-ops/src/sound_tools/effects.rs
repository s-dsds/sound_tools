//! `apply_machine` of `sample_edit`: the effects that a sample goes through, as they are written.

use super::args::{short, shown, Args};
use super::names;
use crate::deed::{Station, MOST_STATIONS};
use crate::text::machine::{self, Choice};
use crate::Workspace;
use serde_json::{Map, Value};

/// The arguments that name one effect.
const ONE: [&str; 4] = ["machine", "plugin", "sound", "params"];
/// Up to here "keep" waits for silence, in seconds.
const KEEP: f64 = 30.0;

/// The effects in their order: one, or those of `chain`.
pub(super) fn chain(ws: &mut Workspace, args: &Args) -> Result<Vec<Station>, String> {
    let Some(list) = args.list("chain") else { return Ok(vec![one(ws, args)?]) };
    if let Some(name) = ONE.iter().find(|name| args.has(name)) {
        return Err(format!("With \"chain\", \"{name}\" belongs into one of its effects."));
    }
    if list.is_empty() || list.len() > MOST_STATIONS {
        return Err(format!("\"chain\" is a list of 1 to {MOST_STATIONS} effects, like [{{\"plugin\": \"NAME\", \"sound\": \"NAME\"}}, {{\"machine\": \"NAME\"}}]."));
    }
    list.iter().map(|item| match item {
        // A name alone: a machine of the song, or else a plugin.
        Value::String(name) if names::machine(ws.song(), name).is_ok() => one(ws, &Args::new(&named("machine", name), &ONE)?),
        Value::String(name) => one(ws, &Args::new(&named("plugin", name), &ONE)?),
        item => one(ws, &Args::new(item, &ONE).map_err(|why| format!("In \"chain\": {why}"))?),
    }).collect()
}

fn named(key: &str, name: &str) -> Value {
    Value::Object(Map::from_iter([(key.to_owned(), Value::String(name.to_owned()))]))
}

fn one(ws: &mut Workspace, args: &Args) -> Result<Station, String> {
    if let Some(name) = args.text("plugin")? {
        if args.has("machine") {
            return Err("Give \"machine\", an effect of the song, or \"plugin\", one that is not in it; for both in a row, \"chain\".".to_owned());
        }
        let Choice::Plugin(plugin) = machine::choice(&ws.link().plugins(), name)? else {
            return Err(format!("\"{}\" is built into Hum and is no effect; machine_types with kind=effect lists those there are.", short(name)));
        };
        let sound = args.text("sound")?.filter(|sound| !sound.is_empty()).map(str::to_owned);
        return Ok(Station::Plugin { id: plugin.id, sound, params: params(args)? });
    }
    let name = args.need_text("machine", "the name of an effect machine of the song; or \"plugin\", any effect plugin")?;
    if let Some(alone) = ["sound", "params"].iter().find(|name| args.has(name)) {
        return Err(format!("\"{alone}\" goes with \"plugin\". A machine of the song sounds as it is set there: machine_set changes it."));
    }
    names::machine(ws.song(), name).map(|machine| Station::Machine(machine.id)).map_err(|why| match machine::choice(&ws.link().plugins(), name) {
        Ok(Choice::Plugin(plugin)) => format!("{why} There is a plugin of that name: \"plugin\": \"{}\".", plugin.name),
        _ => why,
    })
}

fn params(args: &Args) -> Result<Vec<(String, String)>, String> {
    let text = |value: &Value| match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(on) => Some(if *on { "on" } else { "off" }.to_owned()),
        _ => None,
    };
    let form = |value: &Value| format!("\"params\" is an object of names and values, like {{\"Mix\": \"35%\"}}, not {}.", shown(value));
    match args.get("params") {
        None => Ok(Vec::new()),
        Some(all @ Value::Object(params)) => {
            params.iter().map(|(name, value)| Some((name.clone(), text(value)?))).collect::<Option<_>>().ok_or_else(|| form(all))
        }
        Some(other) => Err(form(other)),
    }
}

/// Seconds that ring on after the part, or "keep" for all of it.
pub(super) fn tail(args: &Args) -> Result<f64, String> {
    match args.get("tail") {
        Some(Value::String(text)) if text.trim().eq_ignore_ascii_case("keep") => Ok(KEEP),
        Some(Value::String(text)) if text.trim().eq_ignore_ascii_case("cut") => Ok(0.0),
        Some(Value::String(text)) if text.trim().parse::<f64>().is_err() => {
            Err(format!("\"tail\" is \"keep\", \"cut\" or seconds from 0 to 60, not \"{}\".", short(text)))
        }
        _ => Ok(args.number_in("tail", 0.0, 60.0)?.unwrap_or(0.0)),
    }
}
