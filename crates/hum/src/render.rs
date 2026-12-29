//! `hum render`: a song as a sound file.

use crate::command::{say, Args, Command, Opt, Stop, Word};
use crate::pieces::{self, PLUGINS, RATE};
use hum_ops::Toolbox;
use serde_json::{json, Map, Value};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

pub const COMMAND: Command = Command {
    name: "render",
    about: "writes a song, a part of it or one pattern as a WAV file, faster than it plays",
    more: "\
It does what the tool \"render\" does and prints the same answer: length, peak and loudness, and what is wrong with the
sound. No sound card is opened. A file of that name is written over. The song itself is not changed.",
    words: &[Word { name: "SONG", needed: true, about: "the song: its folder, or its file" }],
    options: &[
        Opt::value("-o", "FILE", "the sound file to write; .wav is added if it is missing").needed(),
        Opt::value("--from", "BEAT", "where to start: a beat from 0, or words like \"bar 17\" or a marker's name"),
        Opt::value("--to", "BEAT", "where to end"),
        Opt::value("--tail", "SECONDS", "more at the end, for what rings on; 4 after the end of the song, else 0"),
        Opt::value("--rate", "HZ", "frames per second, 48000 if not given"),
        Opt::value("--bits", "16|24|32", "24 if not given; 32 are floating point"),
        Opt::value("--pattern", "NAME", "this pattern alone, once, instead of the song"),
        PLUGINS,
    ],
    examples: &["hum render songs/dub -o dub.wav", "hum render songs/dub -o drop.wav --from \"bar 17\" --to \"bar 25\" --bits 16"],
    run,
};

fn run(args: &Args) -> Result<(), Stop> {
    let song = PathBuf::from(args.word(0).unwrap_or_default());
    let mut call = Map::new();
    for name in ["--from", "--to"] {
        if let Some(value) = args.value(name) {
            if args.has("--pattern") {
                return Err(Stop::Usage(format!("--pattern is one pattern from its top to its end, so {name} has no place beside it.")));
            }
            call.insert(name[2..].into(), beat(value));
        }
    }
    if let Some(name) = args.value("--pattern") {
        call.insert("what".into(), name.to_string_lossy().into());
    }
    if let Some(tail) = args.number::<f64>("--tail", "a number of seconds, like 2.5")? {
        call.insert("tail".into(), json!(tail));
    }
    let rate = args.number::<u32>("--rate", "a whole number, like 44100")?.unwrap_or(RATE);
    if !(8_000..=384_000).contains(&rate) {
        return Err(Stop::Usage(format!("--rate must be from 8000 to 384000, not {rate}.")));
    }
    let format = match args.value("--bits").map(|bits| bits.to_string_lossy()).as_deref() {
        None | Some("24") => "wav24",
        Some("16") => "wav16",
        Some("32") => "wav32f",
        Some(other) => return Err(Stop::Usage(format!("--bits must be 16, 24 or 32, not \"{other}\"."))),
    };
    let (folder, file) = place(&args.path("-o").unwrap_or_default())?;
    call.extend([("format".into(), json!(format)), ("file".into(), json!(file)), ("overwrite".into(), json!(true))]);

    let mut open = pieces::workspace(args, Some(&song), &folder, rate)?;
    // -o is the person's own word for where the file goes.
    open.renders_to(&folder)?;
    let song = open.ws.song();
    let is_pattern = |name: &str| song.patterns.iter().any(|pattern| pattern.name.eq_ignore_ascii_case(name.trim()));
    match args.value("--pattern").map(|name| name.to_string_lossy()) {
        // The tool would take the name of a machine as well, and render the whole song there.
        Some(name) if !is_pattern(&name) => {
            let names = song.patterns.iter().map(|pattern| pattern.name.as_str()).collect::<Vec<_>>().join(", ");
            return Err(Stop::Failed(format!("the song has no pattern \"{name}\". Its patterns are: {names}.")));
        }
        // It would take the pattern for the song.
        None if is_pattern("song") => _ = call.insert("what".into(), song.master().name.as_str().into()),
        _ => {}
    }
    let answer = Toolbox::new().call(&mut open.ws, "render", &Value::Object(call));
    pieces::tell_news(&mut open.ws);
    match answer.is_error {
        true => Err(Stop::Failed(answer.reply.text)),
        false => Ok(say(&answer.reply.text)),
    }
}

/// A beat, or a place in words that the tool knows how to read.
fn beat(value: &OsStr) -> Value {
    let text = value.to_string_lossy();
    text.parse::<f64>().map_or_else(|_| json!(text), |beat| json!(beat))
}

/// The folder of the new file, and its whole name.
fn place(file: &Path) -> Result<(PathBuf, String), Stop> {
    let name = file.file_name().filter(|_| !file.is_dir());
    let name = name.ok_or_else(|| Stop::Usage(format!("-o needs the name of a file, and \"{}\" is a folder.", file.display())))?;
    let folder = file.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let failed = |error: std::io::Error| Stop::Failed(format!("there can be no file in \"{}\": {error}.", folder.display()));
    std::fs::create_dir_all(folder).map_err(failed)?;
    // Without links and dots, for the tool lets nobody out of the folder it is told about.
    let folder = folder.canonicalize().map_err(failed)?;
    let whole = folder.join(name).into_os_string().into_string();
    let whole = whole.map_err(|_| Stop::Usage("-o needs a name that is text (UTF-8).".into()))?;
    Ok((folder, whole))
}
