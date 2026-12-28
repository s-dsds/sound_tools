//! `sample_load`: files into the pool.

use super::args::{shown, short, Args};
use super::read::one_line;
use super::song::whole_path;
use super::{cut, names, units};
use crate::deed::sounds::put;
use crate::pool::{self, fence};
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use hum_song::{LaneId, SampleId, Song};
use sample_kit::raw::{RawEncoding, RawFormat};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const FILES: usize = 64;

pub(super) fn tool() -> Tool {
    Tool {
        name: "sample_load",
        title: "Load sound files",
        description: "Bring sound files (WAV, AIFF, FLAC, MP3, Ogg) into the song as samples. Each file is copied to the song; loops and slice \
                      markers in a WAV file come along. With \"raw\" any file at all is read as sound, byte for byte, as the old trackers could: \
                      programs, pictures and texts make noise of their own kind. Only files in the sample folders and in the folders of the song's sounds \
                      and renders can be read; sample_find shows them. One undo step for a call.\n\
                      Example: {\"files\": [{\"path\": \"breaks/one.wav\", \"name\": \"Break\"}]}"
            .to_owned(),
        schema: json!({"type": "object", "additionalProperties": false, "required": ["files"], "properties": {
            "files": {"type": "array", "minItems": 1, "maxItems": FILES, "items": {"type": ["object", "string"], "additionalProperties": false, "properties": {
                "path": {"type": "string", "description": "As sample_find gives it, or absolute"},
                "name": {"type": "string", "description": "Name of the sample; without it the file's"},
                "root": {"type": ["string", "number"], "description": "The key at which it plays as it is, like \"C-5\""},
                "replace": {"type": "string", "description": "A sample that gets this sound instead of its own"},
                "lane": {"type": "string", "description": "Also put it on this lane as an audio clip; a new lane if there is none of that name"},
                "at": {"type": ["string", "number"], "description": "Where on the lane: a beat, or \"bar 17\""}}}},
            "raw": {"type": ["object", "boolean"], "additionalProperties": false, "description": "Read any file as bytes. true: 8 bit, signed, mono, 8363 Hz", "properties": {
                "bits": {"type": "integer", "enum": [8, 16, 24, 32]}, "float": {"type": "boolean"}, "signed": {"type": "boolean"},
                "big_endian": {"type": "boolean"}, "channels": {"type": "integer", "enum": [1, 2]},
                "rate": {"type": "number"}, "skip": {"type": "integer", "description": "Bytes left out at the start"}}}}}),
        effect: Effect::Changes,
        idempotent: false,
        run,
    }
}

/// One file with all that was asked about it, checked.
struct Wanted {
    path: PathBuf,
    name: Option<String>,
    root: Option<f64>,
    replace: Option<SampleId>,
    lane: Option<(String, f64)>,
}

pub(super) fn run(ws: &mut Workspace, arguments: &Value) -> Result<Reply, String> {
    let args = Args::new(arguments, &["files", "raw"])?;
    let raw = raw(&args)?;
    let files = args.list("files").filter(|files| !files.is_empty());
    let files = files.ok_or("\"files\" is missing: a list like [{\"path\": \"breaks/one.wav\"}].")?;
    if files.len() > FILES {
        return Err(format!("At most {FILES} files in one call."));
    }
    // All are looked at before the first one is loaded.
    let wanted = files.iter().map(|file| wanted(ws, file)).collect::<Result<Vec<_>, _>>()?;
    let imports = wanted.iter().map(|file| pool::import(ws, &file.path, raw.as_ref(), &mut |_| true)).collect::<Result<Vec<_>, _>>()?;
    let added = ws.edit(if wanted.len() == 1 { "Load sample" } else { "Load samples" }, |song| {
        let mut added = Vec::new();
        for (import, file) in imports.into_iter().zip(wanted) {
            let mut sample = import.sample;
            if let Some(name) = file.name {
                sample.name = name;
            }
            if let Some(root) = file.root {
                sample.root = root.round().clamp(0.0, 127.0) as u8;
                sample.cents = ((root - root.round()) * 100.0) as f32;
            }
            let place = file.lane.map(|(name, beat)| (lane(song, &name), beat));
            added.push((put(song, sample, file.replace, place)?, import.raw, import.notes));
        }
        Ok(added)
    })?;
    let song = ws.song();
    let lines = added.iter().map(|(id, raw, notes)| {
        let mut line = song.sample(*id).map(|sample| one_line(song, sample)).unwrap_or_default();
        if *raw {
            line += "  read as raw bytes";
        }
        if !notes.is_empty() {
            line += &format!("  the file brought {}", notes.join(", "));
        }
        line
    });
    let (count, lines) = (added.len(), lines.collect::<Vec<_>>().join("\n"));
    let text = format!("Loaded {count} {}.\n\n{lines}", if count == 1 { "sample" } else { "samples" });
    Ok(cut(text, "sample_find lists the samples of the song"))
}

fn lane(song: &mut Song, name: &str) -> LaneId {
    let there = song.lanes.iter().find(|lane| lane.name.eq_ignore_ascii_case(name)).map(|lane| lane.id);
    there.unwrap_or_else(|| song.add_lane(name))
}

fn wanted(ws: &Workspace, file: &Value) -> Result<Wanted, String> {
    if let Some(path) = file.as_str() {
        return Ok(Wanted { path: allowed(ws, path)?, name: None, root: None, replace: None, lane: None });
    }
    if !file.is_object() {
        return Err(format!("Each of the \"files\" is like {{\"path\": \"breaks/one.wav\"}}, not {}.", shown(file)));
    }
    let args = Args::new(file, &["path", "name", "root", "replace", "lane", "at"])?;
    let song = ws.song();
    let replace = args.text("replace")?.map(|name| names::sample(song, name).map(|sample| sample.id)).transpose()?;
    let at = args.get("at").map(|at| units::beat(song, at, "at")).transpose()?;
    let lane = args.text("lane")?.filter(|lane| !lane.is_empty()).map(|lane| (lane.to_owned(), at.unwrap_or(0.0)));
    if at.is_some() && lane.is_none() {
        return Err("\"at\" needs a \"lane\" to put the sound on.".to_owned());
    }
    Ok(Wanted {
        path: allowed(ws, args.need_text("path", "the file, as sample_find gives it")?)?,
        name: args.text("name")?.filter(|name| !name.is_empty()).map(short),
        root: args.get("root").map(|root| units::key(root, "root")).transpose()?,
        replace,
        lane,
    })
}

/// Finds a file and makes sure that it lies in a folder from which sounds may be read. Raw bytes of any file could
/// carry what is in it out of the computer, so this is asked before anything is read, and with links followed.
fn allowed(ws: &Workspace, path: &str) -> Result<PathBuf, String> {
    if ws.places.fenced {
        return fence::sound_file(ws, path).map(|(_, found)| found);
    }
    let places = &ws.places;
    let mut folders: Vec<PathBuf> = Vec::new();
    let of_song = ws.file().and_then(Path::parent).into_iter().chain(ws.folder()).map(Path::to_owned);
    for folder in places.samples.iter().cloned().chain(of_song).chain(places.songs.iter().chain(&places.renders).cloned()) {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    let whole: Vec<PathBuf> = match Path::new(path).is_absolute() {
        true => vec![PathBuf::from(path)],
        false => folders.iter().map(|folder| folder.join(path)).chain(whole_path(ws, path).ok()).collect(),
    };
    let found = whole.iter().find_map(|path| path.canonicalize().ok().filter(|path| path.is_file()));
    let there: Vec<String> = folders.iter().map(|folder| folder.display().to_string()).collect();
    let there = if there.is_empty() { "none is set".to_owned() } else { there.join(", ") };
    let Some(found) = found else {
        return Err(format!("There is no file \"{}\" in the folders that sounds may come from ({there}). sample_find searches them.", short(path)));
    };
    let inside = folders.iter().filter_map(|folder| folder.canonicalize().ok()).any(|folder| found.starts_with(folder));
    if !inside {
        return Err(format!(
            "\"{}\" is outside the folders that sounds may come from ({there}). Copy the file into one of them, or load it in Hum's window.",
            short(path)
        ));
    }
    Ok(found)
}

fn raw(args: &Args) -> Result<Option<RawFormat>, String> {
    let value = match args.get("raw") {
        None | Some(Value::Bool(false)) => return Ok(None),
        Some(Value::Bool(true)) => return Ok(Some(RawFormat::default())),
        Some(value) => value,
    };
    let args = Args::new(value, &["bits", "float", "signed", "big_endian", "channels", "rate", "skip"]).map_err(|why| format!("In \"raw\": {why}"))?;
    let usual = RawFormat::default();
    let encoding = match (args.whole("bits", 8, 32)?.unwrap_or(8), args.flag("float")? == Some(true)) {
        (32, true) => RawEncoding::Float32,
        (_, true) => return Err("Floats have 32 bits.".to_owned()),
        (8, _) => RawEncoding::Int8,
        (16, _) => RawEncoding::Int16,
        (24, _) => RawEncoding::Int24,
        (32, _) => RawEncoding::Int32,
        (bits, _) => return Err(format!("\"bits\" is one of 8, 16, 24, 32, not {bits}.")),
    };
    Ok(Some(RawFormat {
        encoding,
        signed: args.flag("signed")?.unwrap_or(usual.signed),
        big_endian: args.flag("big_endian")?.unwrap_or(usual.big_endian),
        channels: args.whole("channels", 1, 2)?.unwrap_or(1) as usize,
        sample_rate: args.number_in("rate", 100.0, 384_000.0)?.unwrap_or(usual.sample_rate),
        skip: args.whole("skip", 0, i64::from(i32::MAX))?.unwrap_or(0) as usize,
    }))
}
