//! `hum run`: a song made by a script of tool calls.

use crate::command::{complain, say, Args, Command, Opt, Stop, Word};
use crate::pieces::{self, PLUGINS, RATE, SONG};
use hum_ops::{perform, script, Deed, Toolbox};
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const COMMAND: Command = Command {
    name: "run",
    about: "runs a script of tool calls: makes a song, or changes one, and renders it",
    more: "\
A script is a text of calls like these, one after the other; what stands below a call is its text:

    # A line that begins with # is a comment.
    @song_set title=\"First Light\" bpm=140
    @pattern_write pattern=Riff rows=16
    line Bass step=2  D-3 . F-3 D-3
    @render file=riff.wav overwrite=true

\"hum tools\" lists the calls, \"hum tools NAME\" explains one, and \"hum call guide\" says how to go about it. Each call is
printed with its answer. The first one that is refused ends the script. With --save the song belongs into that folder
from the first call on: its sounds and its folder \"renders\" are made there. Without it, paths that are not absolute
count from the folder that the song is in, and for a song without a file from the folder that the script is in. Files
are written over only where the script says so (overwrite=true).",
    words: &[Word { name: "SCRIPT", needed: true, about: "the script; \"-\" reads it from standard input" }],
    options: &[
        SONG,
        Opt::value("--save", "DIR", "save the song in this folder at the end, over the one that may be there; its renders go there too"),
        Opt::value("--renders", "DIR", "write what the script renders into this folder"),
        Opt::switch("--keep-going", "go on after a call that was refused; Hum still ends with 1, and saves"),
        Opt::switch("--quiet", "print only what went wrong"),
        PLUGINS,
    ],
    examples: &["hum run songs/scripts/steppers-dawn.hum.txt --save songs/hum/steppers-dawn", "hum run louder.txt --song songs/dub --save songs/dub"],
    run,
};

fn run(args: &Args) -> Result<(), Stop> {
    let name = args.word(0).unwrap_or_default();
    let (mut text, base) = read(name)?;
    let (keep_going, quiet) = (args.has("--keep-going"), args.has("--quiet"));
    let mut open = pieces::workspace(args, args.path(SONG.name).as_deref(), &base, RATE)?;
    if let Some(place) = args.path("--save") {
        open.is_for(&place)?;
    }
    if let Some(folder) = args.path("--renders") {
        open.renders_to(&folder)?;
    }
    let ws = &mut open.ws;
    let toolbox = Toolbox::new();
    let (mut calls, mut mistakes) = (0, 0);
    loop {
        let ran = script::run(&toolbox, ws, &text, &mut |name, answer| {
            if !quiet {
                say(&format!("@{name}\n{answer}\n"));
            }
        });
        pieces::tell_news(ws);
        calls += ran.calls;
        let Some((_, line, why)) = ran.failed else { break };
        mistakes += 1;
        if !keep_going {
            let kept = if args.has("--save") { " Nothing was saved by --save." } else { "" };
            return Err(Stop::Failed(format!("line {line}: {why}\nThe script was stopped there, at call {calls}.{kept}")));
        }
        complain(&format!("hum run: line {line}: {why}"));
        text = rest_of(&text, line);
    }
    if calls == 0 && mistakes == 0 {
        return Err(Stop::Failed("the script calls nothing. A call is a line like: @song_set bpm=140".into()));
    }
    if let Some(folder) = args.path("--save") {
        let line = save(&mut open, &folder)?;
        if !quiet {
            say(&line);
        }
    } else if open.ws.is_dirty() {
        complain("note: the song was not saved after its last change; --save DIR does it, or song_save at the end of the script.");
    }
    match mistakes {
        0 if quiet => Ok(()),
        0 => Ok(say(&format!("{calls} {}, all went well.", if calls == 1 { "call" } else { "calls" }))),
        _ => Err(Stop::Failed(format!("{mistakes} of the script's lines failed, as said above; the others were carried out."))),
    }
}

/// The script, and the folder from which its paths count.
fn read(name: &OsStr) -> Result<(String, PathBuf), Stop> {
    let shown = if name == "-" { "standard input".into() } else { format!("\"{}\"", name.to_string_lossy()) };
    let (bytes, base) = if name == "-" {
        let mut bytes = Vec::new();
        (std::io::stdin().lock().read_to_end(&mut bytes).map(|_| bytes), PathBuf::from("."))
    } else {
        let parent = Path::new(name).parent().filter(|parent| !parent.as_os_str().is_empty());
        (std::fs::read(name), parent.unwrap_or(Path::new(".")).to_owned())
    };
    let bytes = bytes.map_err(|error| Stop::Failed(format!("the script {shown} cannot be read: {error}.")))?;
    let text = String::from_utf8(bytes).map_err(|_| Stop::Failed(format!("the script {shown} is no text (UTF-8).")))?;
    Ok((text, base))
}

/// What comes after the call that failed at a line. The lines before it stay as empty ones, so that their numbers do
/// not change. An `@expect` right behind it goes as well: it asks about an answer that there is not.
fn rest_of(script: &str, line: usize) -> String {
    let lines: Vec<&str> = script.lines().collect();
    let next = lines.iter().skip(line).position(|line| line.starts_with('@') && !line.starts_with("@expect"));
    let next = next.map_or(lines.len(), |next| line + next);
    "\n".repeat(next) + &lines[next..].join("\n")
}

/// A folder is made for the song, unless a file is named.
fn save(open: &mut pieces::Open, folder: &Path) -> Result<String, Stop> {
    if folder.extension().is_none_or(|extension| extension != "hum") {
        std::fs::create_dir_all(folder).map_err(|error| format!("cannot make the folder \"{}\": {error}.", folder.display()))?;
    }
    Ok(perform(&mut open.ws, Deed::SaveSong(Some(folder.to_owned())), &mut |_| true)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_comes_after_a_mistake_keeps_its_line_numbers() {
        let script = "@one\n@two\ntext\n# note\n@expect x\n@three\nmore\n@four";
        assert_eq!(rest_of(script, 2), "\n\n\n\n\n@three\nmore\n@four");
        assert_eq!(rest_of(script, 6), "\n\n\n\n\n\n\n@four");
        assert_eq!(rest_of(script, 8).trim(), "");
    }
}
