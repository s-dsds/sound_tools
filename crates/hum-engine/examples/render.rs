//! Plays a song file into a sound file: `cargo run --release -p hum-engine --example hum-render -- song.hum song.wav`

mod common;

use hum_link::{Point, Render};
use hum_song::{CableId, Song};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

const USAGE: &str = "render SONG WAV [options]
  --from BEAT, --to BEAT   a part of the song instead of all of it
  --pattern NAME           one pattern alone, by its name or number; --from and --to count from its top
  --at POINT               what to listen to: master, the name of a machine (with :1 for its second output),
                           or cable:ID for an audio cable, after its gain
  --rate HZ                48000 if not given
  --bits N                 16, 24 or 32 (float); 24 if not given
  --tail SECONDS           goes on for so long after the end; 2 if not given
  --plugins PATH           a folder of plugins or a plugin file, in place of those installed; more than once if need be";

struct Options {
    files: Vec<PathBuf>,
    from: f64,
    to: Option<f64>,
    pattern: Option<String>,
    at: String,
    rate: u32,
    bits: u8,
    tail: f64,
    plugins: Vec<PathBuf>,
}

fn options() -> Result<Options, String> {
    let mut o = Options {
        files: Vec::new(), from: 0.0, to: None, pattern: None, at: "master".to_owned(), rate: 48_000, bits: 24, tail: 2.0,
        plugins: Vec::new(),
    };
    fn number<T: std::str::FromStr>(name: &str, text: &str) -> Result<T, String> {
        text.parse().map_err(|_| format!("{name} needs a number, not \"{text}\""))
    }
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let name = arg.to_string_lossy().into_owned();
        if !name.starts_with("--") {
            o.files.push(arg.into());
            continue;
        }
        let given = args.next().ok_or(format!("{name} needs something after it"))?;
        let text = given.to_string_lossy();
        match &name[..] {
            "--from" => o.from = number(&name, &text)?,
            "--to" => o.to = Some(number(&name, &text)?),
            "--pattern" => o.pattern = Some(text.into_owned()),
            "--at" => o.at = text.into_owned(),
            "--rate" => o.rate = number(&name, &text)?,
            "--bits" => o.bits = number(&name, &text)?,
            "--tail" => o.tail = number(&name, &text)?,
            "--plugins" => o.plugins.push(given.into()),
            _ => return Err(format!("there is no option {name}")),
        }
    }
    if o.files.len() == 2 { Ok(o) } else { Err(USAGE.to_owned()) }
}

fn point(song: &Song, text: &str) -> Result<Point, String> {
    if text == "master" {
        return Ok(Point::Master);
    }
    if let Some(id) = text.strip_prefix("cable:") {
        return id.parse().map(|id| Point::Cable(CableId(id))).map_err(|_| format!("a cable goes by its number, not \"{id}\""));
    }
    let named = |name: &str| song.machines.iter().find(|machine| machine.name.eq_ignore_ascii_case(name)).map(|machine| machine.id);
    let (name, port) = match text.rsplit_once(':').and_then(|(name, port)| Some((name, port.parse().ok()?))) {
        Some((name, port)) if named(text).is_none() => (name, port),
        _ => (text, 0),
    };
    named(name).map(|machine| Point::Machine { machine, port }).ok_or(format!("the song has no machine \"{name}\""))
}

fn run() -> Result<(), String> {
    let o = options()?;
    let loaded = hum_song::load(&o.files[0]).map_err(|error| error.to_string())?;
    for problem in &loaded.repairs {
        eprintln!("repaired: {problem}");
    }
    let song = Arc::new(loaded.song);
    let pattern = match &o.pattern {
        None => None,
        Some(name) => {
            let is_it = |pattern: &&Arc<hum_song::Pattern>| pattern.name.eq_ignore_ascii_case(name) || pattern.id.0.to_string() == *name;
            Some(song.patterns.iter().find(is_it).ok_or(format!("the song has no pattern \"{name}\""))?)
        }
    };
    let to = o.to.unwrap_or_else(|| pattern.map_or(song.length(), |pattern| song.pattern_beats(pattern)));
    let what = Render {
        pattern: pattern.map(|pattern| pattern.id),
        from: o.from,
        run_up: hum_link::RunUp::Short,
        to,
        tail: o.tail,
        point: point(&song, &o.at)?,
        sample_rate: o.rate,
        file: Some(o.files[1].clone()),
        bits: o.bits,
        keep: false,
        song: song.clone(),
    };
    let mut engine = common::engine(o.plugins, o.rate);
    engine.set_song_folder(o.files[0].parent());
    common::render(&mut engine, &what).map(|_| ())
}

fn main() -> ExitCode {
    if common::was_scan() {
        return ExitCode::SUCCESS;
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
