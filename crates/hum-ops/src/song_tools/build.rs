//! `song_build` and `song_set`: a whole song from text, and the settings of the open one.

use super::args::{change, changes, Args, Done};
use super::read;
use crate::text::names::in_quotes;
use crate::text::settings::{read_loop, read_marker, set_song};
use crate::text::song_in;
use crate::text::song_out;
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use serde_json::{json, Value};

pub fn build_tool() -> Tool {
    Tool {
        name: "song_build",
        title: "Build a song from text",
        description: "Make a song, or parts of one, from one text: machines, cables, patterns and what plays when. The best way to begin: write the whole \
                      tune at once instead of calling a tool for each part. mode=new replaces the open song (one undo brings it back), mode=add keeps it \
                      and adds or changes what the text names. dry_run=true only checks and tells every mistake with its line. Example:\n\
                      song \"First Light\" bpm=168\n\
                      machine Bass type=NAME_FROM_machine_types sound=\"A SOUND\" Cutoff=800Hz to=\"Master gain=-6dB\"\n\
                      cable Bass -> Echo gain=-14dB\n\
                      pattern Riff rows=32\n\
                      line Bass step=4  D-3 . F-3 D-3 | A-2 . . ===\n\
                      end\n\
                      lane Bass: Riff x8\n\
                      The whole notation: guide with topic=song_text."
            .into(),
        schema: changes(
            json!({
                "text": {"type": "string", "description": "The song text, one thing in a line; patterns and lanes go on until end"},
                "mode": {"type": "string", "enum": ["add", "new"], "default": "add", "description": "add to the open song, or make it anew from this text"},
                "dry_run": {"type": "boolean", "default": false, "description": "Check the text and change nothing"}
            }),
            &["text"],
        ),
        effect: Effect::Changes,
        idempotent: false,
        run: run_build,
    }
}

fn run_build(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["text", "mode", "dry_run"])?;
    let text = args.need("text", "\"machine Bass type=...\"")?;
    let anew = args.choice("mode", &["add", "new"], "add")? == "new";
    // What the plugins hold now belongs to the song that undo brings back.
    ws.capture_quietly();
    let work = |ws: &mut Workspace| {
        let built = song_in::build(ws, &text, anew)?;
        let done = if built.done.is_empty() { "the settings of the song".to_owned() } else { built.done.join("; ") };
        Ok(Done { what: format!("Built {done}."), warnings: built.warnings, state: read::overview(ws) })
    };
    if !args.flag("dry_run")?.unwrap_or(false) {
        return change(ws, &args, if anew { "Build a song" } else { "Build from text" }, work);
    }
    // Done for once and taken back, so that it finds the same mistakes.
    let mut found = None;
    let result: Result<(), String> = ws.together("Dry run", |ws| {
        found = Some(work(ws)?);
        Err("dry run".into())
    });
    match (found, result) {
        (Some(done), _) => {
            let warnings: String = done.warnings.iter().map(|warning| format!("\nWarning: {warning}")).collect();
            Ok(format!("The text is right. Nothing was changed. It would make this song:{warnings}\n\n{}", done.state).into())
        }
        (None, Err(why)) => Err(why),
        (None, Ok(())) => Err("The dry run came to nothing.".into()),
    }
}

const SETTINGS: [&str; 8] = ["title", "author", "message", "bpm", "lpb", "tpl", "beats_per_bar", "volume"];

pub fn set_tool() -> Tool {
    Tool {
        name: "song_set",
        title: "Set title, tempo and volume",
        description: "Change the settings of the song: title, author, message, tempo, rows in a beat, volume, loop and markers. Only what is given \
                      changes. Example: bpm=172 volume=\"-3 dB\" loop=\"b17 b33 on\" markers=\"b1 Intro\\nb17 \\\"The Drop\\\"\"."
            .into(),
        schema: changes(
            json!({
                "title": {"type": "string"},
                "author": {"type": "string"},
                "message": {"type": "string", "description": "Notes about the song, for whoever opens it"},
                "bpm": {"type": "number", "minimum": 20, "maximum": 999, "description": "Beats (quarter notes) per minute"},
                "lpb": {"type": "integer", "minimum": 1, "maximum": 255, "description": "Rows in a beat, for patterns that have no number of their own; 4 is usual"},
                "tpl": {"type": "integer", "minimum": 1, "maximum": 255, "description": "Ticks in a row: how finely effect commands slide; 6 is usual"},
                "beats_per_bar": {"type": "integer", "minimum": 1, "maximum": 255},
                "volume": {"type": "string", "description": "Of the whole song, in dB: \"-3 dB\""},
                "loop": {"type": "string", "description": "\"b5 b9 on\" repeats bars 5 to 8 while playing; \"off\""},
                "tidy": {"type": "boolean", "description": "true puts the boxes of the machine view in order and keeps them so. Only if the user asks: it moves what they placed by hand"},
                "markers": {"type": "string", "description": "One in a line: a time and a name, \"b17 Drop\"; \"b17 remove\" takes one away"}
            }),
            &[],
        ),
        effect: Effect::Changes,
        idempotent: true,
        run: run_set,
    }
}

fn run_set(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let names: Vec<&str> = SETTINGS.into_iter().chain(["loop", "tidy", "markers"]).collect();
    let args = Args::new(value, &names)?;
    change(ws, &args, "Song settings", |ws| {
        ws.edit_linked("Song settings", |song, mut link| {
            let mut changed = Vec::new();
            for key in SETTINGS {
                if let Some(value) = args.text(key)? {
                    changed.push(set_song(song, &mut link, key, &value)?);
                }
            }
            if let Some(text) = args.text("loop")? {
                read_loop(song, &text)?;
                changed.push("loop".into());
            }
            if args.flag("tidy")? == Some(true) {
                song.tidy_up();
                changed.push("the machine view in order".into());
            }
            for (number, line) in (1..).zip(args.text("markers")?.unwrap_or_default().lines()).filter(|(_, line)| !line.trim().is_empty()) {
                let line = line.trim().strip_prefix("marker ").unwrap_or(line.trim());
                read_marker(song, line, false).map_err(|why| format!("markers, line {number}: {why}"))?;
                changed.push(format!("marker {}", in_quotes(line)));
            }
            if changed.is_empty() {
                return Err(format!("Nothing to set was given. There are: {}.", names.join(", ")));
            }
            Ok(Done { what: format!("Set {}.", changed.join(", ")), warnings: Vec::new(), state: song_out::settings(song, &mut link).join("\n") })
        })
    })
}
