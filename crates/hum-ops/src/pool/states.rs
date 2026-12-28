//! The sound files that the plugins Pads and Scratch name in what they saved. They read them by themselves.
//!
//! Only what these plugins write is understood. They are more lenient, and take a list for an object for instance; so
//! whatever looks different is an error here, and never passes as a state without files.

use hum_song::{Machine, MachineKind, Song};
use serde_json::{Map, Value};
use std::path::PathBuf;

const PADS: &str = "com.dsds.pads";
const SCRATCH: &str = "com.dsds.scratch";
/// The newest form of both that is known.
const VERSION: u64 = 1;

/// The files that the machines of these plugins read when the song is opened. An error names a machine whose state
/// cannot be understood.
pub(super) fn files(song: &Song) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for machine in &song.machines {
        let found = files_of(machine);
        files.extend(found.ok_or_else(|| cannot_look_into(machine))?);
    }
    Ok(files)
}

pub(super) fn cannot_look_into(machine: &Machine) -> String {
    let name = machine.name.replace(char::is_control, "?");
    format!("What the plugin of the machine \"{name}\" saved cannot be looked into, and it may name any file. Only the user can open this song, in Hum.")
}

fn files_of(machine: &Machine) -> Option<Vec<PathBuf>> {
    let MachineKind::Plugin(plugin) = &machine.kind else { return Some(Vec::new()) };
    let (format, read): (_, fn(&Map<String, Value>) -> Option<Vec<PathBuf>>) = match plugin.id.as_str() {
        PADS => ("dsds.pads", pads),
        SCRATCH => ("dsds.scratch", scratch),
        _ => return Some(Vec::new()),
    };
    let Some(state) = &machine.state else { return Some(Vec::new()) };
    let state: Value = serde_json::from_slice(state.as_bytes()).ok()?;
    let state = state.as_object()?;
    let is_known = state.get("format")?.as_str()? == format && state.get("version")?.as_u64()? <= VERSION;
    is_known.then(|| state.get("doc")?.as_object().and_then(read)).flatten()
}

fn scratch(doc: &Map<String, Value>) -> Option<Vec<PathBuf>> {
    path(doc, "sample_path").map(|path| path.into_iter().collect())
}

fn pads(doc: &Map<String, Value>) -> Option<Vec<PathBuf>> {
    let mut files = Vec::new();
    for pad in objects(doc, "pads")? {
        for layer in objects(pad, "layers")? {
            match layer.get("sample") {
                None | Some(Value::Null) => {}
                Some(sample) => files.extend(path(sample.as_object()?, "path")?),
            }
        }
    }
    Some(files)
}

/// The objects of a list, none if there is no list.
fn objects<'a>(of: &'a Map<String, Value>, name: &str) -> Option<Vec<&'a Map<String, Value>>> {
    match of.get(name) {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(list) => list.as_array()?.iter().map(Value::as_object).collect(),
    }
}

fn path(of: &Map<String, Value>, name: &str) -> Option<Option<PathBuf>> {
    match of.get(name) {
        None | Some(Value::Null) => Some(None),
        Some(path) => path.as_str().map(|path| Some(path).filter(|path| !path.is_empty()).map(PathBuf::from)),
    }
}
