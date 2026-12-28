//! `song_open` and `song_save`.

use super::args::{short, Args};
use super::cut;
use crate::deed::rescue::{forget_aside, put_aside};
use crate::deed::song::{new, open, save, song_file};
use crate::pool::fence;
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub(super) fn open_tool() -> Tool {
    Tool {
        name: "song_open",
        title: "Open a song",
        description: "Open a song file, or start an empty song when no path is given. The song that is open now is closed: if it has changes that \
                      are not saved the call is refused, unless \"discard\" is true. Undo does not reach back beyond it. What the user \
                      changed by hand and did not save is kept in a song file that the answer names. The answer also names sound files and \
                      plugins that the song misses. An assistant can open what lies in the folder of the song that the user opened \
                      and in Hum's own folder for songs.\nExample: {\"path\": \"dub/song.hum\"}"
            .to_owned(),
        schema: json!({"type": "object", "additionalProperties": false, "properties": {
            "path": {"type": "string", "description": "A .hum file, or a folder with a song.hum in it. A path that is not absolute counts from the open song's folder. Leave it out for an empty song"},
            "discard": {"type": "boolean", "default": false, "description": "Throw away unsaved changes of the open song"}}}),
        effect: Effect::CanLose,
        idempotent: true,
        run: open_run,
    }
}

pub(super) fn save_tool() -> Tool {
    Tool {
        name: "song_save",
        title: "Save the song",
        description: "Save the open song: to its own file, or with \"path\" to another one that it has from then on. Its sounds are copied into a \
                      folder next to the file. Another song's file is only written over with \"overwrite\": true, and never by an assistant, who can save \
                      in the folder of the song that the user opened and in Hum's own folder for songs; a plain name is enough.\n\
                      Example: {\"path\": \"dub-one.hum\"}"
            .to_owned(),
        schema: json!({"type": "object", "additionalProperties": false, "properties": {
            "path": {"type": "string", "description": "Name for the file; .hum is added if it is missing. A path that is not absolute counts from the open song's folder. Needed the first time"},
            "overwrite": {"type": "boolean", "default": false, "description": "Write over a file that is there and is not this song's"}}}),
        effect: Effect::CanLose,
        idempotent: true,
        run: save_run,
    }
}

/// Where a path that is not absolute begins: at the song's folder, or at the folder for songs while it has none.
pub(super) fn whole_path(ws: &Workspace, path: &str) -> Result<PathBuf, String> {
    fence::check_name(ws, path)?;
    let path = Path::new(path);
    if path.is_absolute() {
        return Ok(path.to_owned());
    }
    let base = ws.file().and_then(Path::parent).map(Path::to_owned).or_else(|| ws.places.songs.clone());
    base.map(|base| base.join(path)).ok_or_else(|| "The open song has no folder yet, so give a whole path that begins with /.".to_owned())
}

pub(super) fn open_run(ws: &mut Workspace, arguments: &Value) -> Result<Reply, String> {
    let args = Args::new(arguments, &["path", "discard"])?;
    let path = args.text("path")?.filter(|path| !path.is_empty()).map(|path| whole_path(ws, path)).transpose()?;
    if ws.link().status().recording.is_some() {
        let why = "it is part of no song before it is stopped, and the open song is to have it";
        return Err(format!("A recording is running: {why}. Whoever records stops it on the machine screen (Ctrl+Shift+R). Then call again."));
    }
    if ws.is_dirty() && args.flag("discard")? != Some(true) {
        let title = short(&ws.song().title);
        let whose = if ws.has_unsaved_of_user() { " Some of them are the user's own: ask them first." } else { "" };
        return Err(format!("The open song \"{title}\" has changes that are not saved. Save it with song_save, or call again with \"discard\": true.{whose}"));
    }
    let kept = put_aside(ws).map_err(|why| {
        format!("The open song has changes of the user's own that are not saved, and no copy of it could be made: {why} It is still open. Save it with song_save, or ask the user to.")
    })?;
    let opened = open_other(ws, &args, path);
    match (opened, kept) {
        (Ok(mut reply), Some(file)) => {
            let shown = file.display();
            reply.text += &format!("\nThe song that was open had changes of the user's own that were not saved. It is kept as it was in {shown}: tell them.");
            ws.rescued = Some(file);
            Ok(reply)
        }
        (Err(why), Some(file)) => {
            forget_aside(&file);
            Err(why)
        }
        (opened, None) => opened,
    }
}

/// Opens the song, or an empty one without a path. After an error the old one is still open.
fn open_other(ws: &mut Workspace, args: &Args, path: Option<PathBuf>) -> Result<Reply, String> {
    let Some(path) = path else {
        new(ws);
        return Ok(Reply::text("An empty song is open: a master at 125 beats per minute and nothing else."));
    };
    // A song that is only going to have a folder is read from where it came from.
    let elsewhere = args.text("path")?.into_iter().flat_map(|name| ws.folder().into_iter().chain(ws.places.songs.as_deref()).map(move |base| base.join(name)));
    let all: Vec<PathBuf> = std::iter::once(path.clone()).chain(elsewhere).collect();
    if ws.places.fenced {
        return opened(ws, fenced(ws, args.text("path")?.unwrap_or_default(), all)?);
    }
    // The name may have been given without its ending.
    let path = all.into_iter().flat_map(|path| [path.clone(), song_file(&path)]).find(|path| path.exists()).unwrap_or_else(|| song_file(&path));
    opened(ws, path)
}

/// The one of these files that an assistant may open. Only names of song files: what is wrong with another one would
/// tell what is in it.
fn fenced(ws: &Workspace, name: &str, all: Vec<PathBuf>) -> Result<PathBuf, String> {
    // As it was given first: to make a file name of it is to look whether it is a folder.
    let named = all.iter().map(|path| fence::check_song(ws, path, name, "open").map(|()| song_file(path)));
    let mut why = String::new();
    let mut found = Vec::new();
    for path in named.map(|path| path.and_then(|path| fence::check_open(ws, &path, name).map(|()| path))) {
        match path {
            Ok(path) => found.push(path),
            Err(error) if why.is_empty() => why = error,
            Err(_) => {}
        }
    }
    // Where nothing is, the first of the reasons is what there is to say.
    let there = found.iter().position(|path| path.exists());
    if there.is_none() && !why.is_empty() { Err(why) } else { Ok(found.swap_remove(there.unwrap_or(0))) }
}

fn opened(ws: &mut Workspace, path: PathBuf) -> Result<Reply, String> {
    let opened = open(ws, &path)?;
    let song = ws.song();
    let mut text = opened.line();
    text += &format!(
        "\n{} machines, {} patterns, {} lanes, {} samples, {} beats at {} beats per minute.",
        song.machines.len(), song.patterns.len(), song.lanes.len(), song.samples.len(), song.length(), song.tempo()
    );
    opened.warnings().iter().for_each(|warning| text += &format!("\nwarning: {warning}"));
    Ok(cut(text, "the other warnings are of the same kind"))
}

pub(super) fn save_run(ws: &mut Workspace, arguments: &Value) -> Result<Reply, String> {
    let args = Args::new(arguments, &["path", "overwrite"])?;
    let path = args.text("path")?.filter(|path| !path.is_empty()).map(|path| whole_path(ws, path)).transpose()?;
    if path.is_none() && ws.file().is_none() {
        return Err("The song was never saved: give a \"path\", like \"dub-one.hum\".".to_owned());
    }
    if let (Some(path), Some(name)) = (path.as_ref().filter(|path| ws.path.as_ref() != Some(path)), args.text("path")?) {
        fence::check_song(ws, path, name, "save")?;
    }
    let path = path.map(|path| song_file(&path));
    path.iter().try_for_each(|path| fence::check_save(ws, path))?;
    if let Some(path) = path.as_ref().filter(|path| path.exists() && ws.path.as_ref() != Some(path)) {
        if args.flag("overwrite")? != Some(true) {
            return Err(format!("\"{}\" is there already. Choose another name, or call again with \"overwrite\": true.", path.display()));
        }
    }
    save(ws, path.as_deref()).map(|saved| Reply::text(saved.line()))
}
