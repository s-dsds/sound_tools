//! `hum call`: one call of a tool from the shell.

use crate::command::{complain, say, Args, Command, Opt, Stop, Word};
use crate::pieces::{self, PLUGINS, RATE, SONG};
use hum_ops::{perform, Deed, Toolbox};
use serde_json::{json, Value};
use std::path::Path;

pub const COMMAND: Command = Command {
    name: "call",
    about: "calls one tool on a song and prints its answer",
    more: "\
The answer is the one an assistant would get. Without --save the song on disk stays as it is, but
for two tools that are there to write files: song_save writes the song, and render writes its sound.
Paths in the arguments that are not absolute count from the song's folder, or from the current one without a song.
Renders go into the song's folder, as in \"hum run\", or into the folder that --renders names.",
    words: &[
        Word { name: "TOOL", needed: true, about: "its name; \"hum tools\" lists them" },
        Word { name: "JSON", needed: false, about: "its arguments, an object like {\"name\": \"Bass\"}; without it, none" },
    ],
    options: &[
        SONG,
        Opt::switch("--save", "write the song back to where it came from if the tool changed it"),
        Opt::value("--png", "FILE", "write the picture here, if the answer has one"),
        Opt::value("--renders", "DIR", "write what the tool renders into this folder, and look for renders there"),
        PLUGINS,
    ],
    examples: &["hum call song_read --song songs/dub", "hum call song_set '{\"bpm\": 140}' --song songs/dub --save"],
    run,
};

fn run(args: &Args) -> Result<(), Stop> {
    let name = args.word(0).unwrap_or_default().to_string_lossy();
    let arguments = arguments(args)?;
    let save = args.has("--save");
    if save && !args.has(SONG.name) {
        return Err(Stop::Usage("--save writes back what --song opened, so it needs --song DIR.".into()));
    }
    let toolbox = Toolbox::new();
    let mut open = pieces::workspace(args, args.path(SONG.name).as_deref(), Path::new("."), RATE)?;
    if let Some(folder) = args.path("--renders") {
        open.renders_to(&folder)?;
    }
    let ws = &mut open.ws;
    let answer = toolbox.call(ws, &name, &arguments);
    pieces::tell_news(ws);
    if answer.is_error {
        return Err(Stop::Failed(answer.reply.text));
    }
    say(&answer.reply.text);
    match (&answer.reply.image, args.path("--png")) {
        (Some(png), Some(file)) => {
            std::fs::write(&file, png).map_err(|error| format!("the picture could not be written to {}: {error}.", file.display()))?;
        }
        (Some(_), None) => complain("note: the answer has a picture; --png FILE keeps it."),
        (None, Some(_)) => complain("note: the answer has no picture, so --png wrote nothing."),
        (None, None) => {}
    }
    match (ws.is_dirty(), save) {
        (true, true) => say(&perform(ws, Deed::SaveSong(None), &mut |_| true)?),
        (true, false) if ws.path.is_some() => complain("note: the song was changed but not saved; --save writes it back."),
        _ => {}
    }
    Ok(())
}

fn arguments(args: &Args) -> Result<Value, Stop> {
    let Some(text) = args.word(1) else { return Ok(json!({})) };
    match serde_json::from_str(&text.to_string_lossy()) {
        Ok(object @ Value::Object(_)) => Ok(object),
        Ok(_) => Err(Stop::Usage("the arguments must be a JSON object, like {\"name\": \"Bass\"}.".into())),
        Err(error) => Err(Stop::Usage(format!(
            "the arguments are no JSON: {error}. Put the whole object in single quotes: '{{\"name\": \"Bass\"}}'."
        ))),
    }
}
