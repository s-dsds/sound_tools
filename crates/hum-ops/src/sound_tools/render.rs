//! `render`: sound into files, and back into the song as samples.

use super::args::{short, Args};
use super::listen::{properties, Listen, ARGS};
use super::read::one_line;
use super::steps::root_words;
use super::units::key;
use super::{cut, names};
use crate::deed::render::{new_sample, point_name, render_song, sound_of};
use crate::deed::sampler;
use crate::deed::sounds::put;
use crate::measure::parts::{alone, cable_alone};
use crate::measure::{held_too_long, words, Report};
use crate::pool::{self, fence};
use crate::toolbox::{Effect, Reply, Tool};
use crate::{RenderWhat, Workspace};
use hum_link::{Point, RunUp};
use hum_song::{Cable, CableId, CableKind, Column, MachineId, Note, SampleId, Song};
use sample_kit::wav::WavFormat;
use sample_ops::slices::{at_grid, at_hits, find_hits, mark};
use sample_ops::{edit, rate, Channels, Sound};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// Sides that differ by less are the same sound twice.
const ALIKE: f32 = 1e-5;
const MINE: [&str; 9] = ["file", "format", "stems", "overwrite", "loop", "to_sample", "root", "slice", "sampler"];

pub(super) fn tool() -> Tool {
    let mut properties = properties();
    let all = properties.as_object_mut().expect("it was written as an object");
    let mut add = |name: &str, value: Value| _ = all.insert(name.into(), value);
    add("file", json!({"type": "string", "description": "Name of the WAV file; without one it is called after what is rendered"}));
    add("format", json!({"type": "string", "enum": ["wav24", "wav32f", "wav16"], "default": "wav24"}));
    add("stems", json!({"type": "string", "enum": ["none", "machines", "buses"], "default": "none",
        "description": "machines: a file for everything that goes into the master, as loud as in the mix. buses: the same for what goes into the first machine of the chain before the master (the Desk), before its effects"}));
    add("overwrite", json!({"type": "boolean", "default": false, "description": "Write over a file, or give an old sample the new sound"}));
    add("loop", json!({"type": "boolean", "default": false, "description": "Lay the tail over the start, so that it loops without a gap"}));
    add("to_sample", json!({"type": "string", "description": "Make a sample of the song with this name instead of a file"}));
    add("root", json!({"type": ["string", "number"], "description": "With to_sample: the key at which it plays as it is. Left out, it is the note that was played, if it was one"}));
    add("slice", json!({"type": ["string", "integer"], "description": "With to_sample: \"hits\", or a number of equal parts"}));
    add("sampler", json!({"type": "boolean", "description": "With to_sample: also make a sampler machine that plays it, its slices on keys"}));
    Tool {
        name: "render",
        title: "Render to a file or a sample",
        description: "Write the song, a pattern or what one machine plays as a WAV file, faster than playing it, or with \"to_sample\" make a sample \
                      of it: the way to build your own breaks, stabs and textures. Play a chord on a synth with an effect behind it, take it as \
                      a sample, cut it, play it from a sampler. With \"notes\" no pattern is needed. Files go into the folder \"renders\" next to \
                      the song. The answer has the most important numbers of measure.\n\
                      Example: {\"what\": \"Pad\", \"notes\": [\"C-4\", \"D#4\", \"G-4\"], \"beats\": 2, \"at\": \"Room\", \"to_sample\": \"Stab\", \"sampler\": true}"
            .to_owned(),
        schema: json!({"type": "object", "additionalProperties": false, "properties": properties}),
        effect: Effect::Changes,
        idempotent: false,
        run,
    }
}

pub(super) fn run(ws: &mut Workspace, arguments: &Value) -> Result<Reply, String> {
    let args = Args::new(arguments, &[&ARGS[..], &MINE[..]].concat())?;
    let overwrite = args.flag("overwrite")? == Some(true);
    let looped = args.flag("loop")? == Some(true);
    ws.capture_quietly();
    // What rings on is what a loop needs from beyond its end.
    let mut listen = Listen::parse(ws.song(), &args, 4.0)?;
    if looped && !args.has("tail") {
        listen.tail = 4.0;
    }
    if looped {
        // The tail that is laid over the start is what would come from before.
        listen.run_up = RunUp::None;
    }
    match args.text("to_sample")? {
        Some(name) => {
            if let Some(more) = ["file", "stems", "format"].into_iter().find(|more| args.has(more)) {
                return Err(format!("\"to_sample\" makes a sample and no file, so \"{more}\" has no meaning with it."));
            }
            if name.is_empty() {
                return Err("\"to_sample\" is the name of the new sample.".to_owned());
            }
            sample(ws, &listen, &args, name, overwrite, looped)
        }
        None => {
            if let Some(more) = ["root", "slice", "sampler"].into_iter().find(|more| args.has(more)) {
                return Err(format!("\"{more}\" needs \"to_sample\": the name of a sample to make."));
            }
            file(ws, &listen, &args, overwrite, looped)
        }
    }
}

/// The first lines of an answer: what was heard, and what is wrong with it.
fn numbers(ws: &mut Workspace, listen: &Listen, sound: &Sound) -> String {
    let report = Report::of(sound);
    let mut lines = vec![listen.title()];
    lines.extend(listen.note.clone().into_iter().chain(listen.way_there()));
    if !report.is_silent() {
        lines.extend([report.loudness_line(), report.balance_line()]);
        lines.extend(report.tilt_line());
    }
    let mut faults = report.faults();
    faults.extend(report.too_loud(&|seconds| listen.place(seconds)));
    if listen.tail > 0.0 {
        faults.extend(report.cut_off());
    }
    faults.extend(listen.lost_words());
    if !listen.is_pattern() {
        faults.extend(held_too_long(ws, &listen.song, (listen.from, listen.to), |_| true));
    }
    lines.extend(faults.iter().map(|fault| format!("warning: {fault}")));
    lines.join("\n")
}

/// Lays all that comes after the end over the start.
fn fold(sound: &mut Sound, seconds: f64) {
    let frames = ((seconds * sound.sample_rate).round() as usize).clamp(1, sound.frames().max(1));
    for channel in &mut sound.channels {
        let tail = channel.split_off(frames.min(channel.len()));
        for (i, v) in tail.into_iter().enumerate() {
            channel[i % frames] += v;
        }
    }
}

fn sample(ws: &mut Workspace, listen: &Listen, args: &Args, name: &str, overwrite: bool, looped: bool) -> Result<Reply, String> {
    let name = short(name);
    let there = names::sample(ws.song(), &name).ok().map(|sample| sample.id);
    if there.is_some() && !overwrite {
        return Err(format!("There is a sample \"{name}\" already. Take another name, or call again with \"overwrite\": true to give it the new sound."));
    }
    let root = args.get("root").map(|root| key(root, "root")).transpose()?;
    let parts = match args.get("slice") {
        None => None,
        Some(Value::String(word)) if word.eq_ignore_ascii_case("hits") => Some(0),
        Some(_) => args.whole("slice", 2, 128).map_err(|_| "\"slice\" is \"hits\" or a number of equal parts, 2 to 128.".to_owned())?,
    };
    let with_sampler = args.flag("sampler")? == Some(true);

    let mut sound = listen.sound(ws)?;
    if looped {
        fold(&mut sound, listen.seconds());
    }
    let numbers = numbers(ws, listen, &sound);
    let peak = sound.channels.iter().flatten().fold(0.0f32, |peak, v| peak.max(v.abs()));
    if peak < 1e-5 {
        return Err(format!("{numbers}\nNo sample was made of silence. Do the notes reach the machine, and its sound the place you listen at?"));
    }
    // Silence behind the last sound only costs room.
    if !looped {
        let end = sound.channels.iter().filter_map(|channel| channel.iter().rposition(|v| v.abs() > peak * 1e-4)).max().unwrap_or(0) + 1;
        let end = end.max(((listen.seconds() * sound.sample_rate) as usize).min(sound.frames()));
        edit::crop(&mut sound, 0..end);
    }
    if sound.channels.len() == 2 && sound.channels[0].iter().zip(&sound.channels[1]).all(|(a, b)| (a - b).abs() < ALIKE) {
        sound.channels.truncate(1);
    }
    if let Some(root) = root.or_else(|| only_key(listen)) {
        sound.marks.root = root;
    }
    if let Some(parts) = parts {
        let all = sound.all();
        let cuts = match parts {
            0 => at_hits(&find_hits(&sound, all.clone(), &|_| true).map_err(|error| error.to_string())?, all, 0.5),
            count => at_grid(all, count as usize),
        };
        mark(&mut sound, &cuts);
    }
    let mut record = new_sample(&name);
    if let Some(old) = there.and_then(|id| ws.song().sample(id)) {
        record.name = old.name.clone();
    }
    let record = pool::keep(ws, &sound, &record)?;
    let machine = if with_sampler { Some(sampler::prepare(ws, &record)?) } else { None };
    let (id, made) = ws.edit("Render to sample", |song| {
        let id = put(song, record, there, None)?;
        Ok((id, machine.map(|machine| sampler::add(song, machine)).transpose()?))
    })?;
    let song = ws.song();
    let mut text = new_line(song, id);
    if let Some(made) = made {
        text += &format!("\n{}", made.line(song));
    }
    Ok(cut(format!("{text}\n\n{numbers}"), "sample_read shows the sample"))
}

fn new_line(song: &Song, id: SampleId) -> String {
    let Some(sample) = song.sample(id) else { return String::new() };
    format!("New sample {}  plays as it is on {}", one_line(song, sample), root_words(f64::from(sample.root) + f64::from(sample.cents) / 100.0))
}

/// The key that was played, if there was only one.
fn only_key(listen: &Listen) -> Option<f64> {
    if let Some((_, keys)) = &listen.keys {
        return if let [key] = keys[..] { Some(f64::from(key)) } else { None };
    }
    let RenderWhat::Pattern(id) = listen.what else { return None };
    let columns = listen.song.pattern(id)?.tracks.iter().flat_map(|track| &track.columns);
    let cells = columns.filter_map(|column| if let Column::Notes(notes) = column { Some(&notes.cells) } else { None }).flatten();
    let mut keys = cells.filter_map(|cell| if let Note::Key(key) = cell.note { Some(key) } else { None });
    let first = keys.next()?;
    keys.all(|key| key == first).then_some(f64::from(first))
}

fn file(ws: &mut Workspace, listen: &Listen, args: &Args, overwrite: bool, looped: bool) -> Result<Reply, String> {
    let format = match args.word("format", &["wav24", "wav32f", "wav16"])? {
        Some("wav32f") => WavFormat::Float32,
        Some("wav16") => WavFormat::Int16,
        _ => WavFormat::Int24,
    };
    let stems = args.word("stems", &["none", "machines", "buses"])?.filter(|stems| *stems != "none");
    if stems.is_some() && listen.point != Point::Master {
        return Err("Stems are the parts of the whole mix: leave \"at\" out.".to_owned());
    }
    let renders = renders(ws)?;
    fence::check_renders(ws, &renders)?;
    let base = match args.text("file")?.filter(|file| !file.is_empty()) {
        Some(file) => target(ws, &renders, file)?,
        None => pool::free_file(&renders, &usual_name(listen), "wav"),
    };
    // The stems are the parts of what is heard: who is cut off by a solo is none, and is in none.
    let mut parts = hum_song::Song::clone(&listen.song);
    parts.solo_to_mutes();
    let mut wanted: Vec<(PathBuf, Option<(CableId, String)>)> = vec![(base.clone(), None)];
    let mut before_desk = false;
    if let Some(which) = stems {
        let meeting = if which == "buses" { meeting(&parts) } else { parts.master_id() };
        before_desk = meeting != parts.master_id();
        let stem = base.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        wanted.extend(ways_into(&parts, meeting).into_iter().map(|(cable, name)| {
            (base.with_file_name(format!("{stem} - {}.wav", pool::plain_name(&name))), Some((cable, name)))
        }));
    }
    wanted.iter().try_for_each(|(path, _)| fence::check_render(ws, &renders, path).and_then(|()| pool::check_over(ws, path)))?;
    if let Some((path, _)) = wanted.iter().find(|(path, _)| path.exists() && !overwrite) {
        return Err(format!("\"{}\" is there already. Take another name, or call again with \"overwrite\": true.", path.display()));
    }
    if let Some((path, _)) = wanted.iter().find(|(path, _)| path.is_dir()) {
        return Err(format!("\"{}\" is a folder. Take another name.", path.display()));
    }

    let folder = base.parent().unwrap_or(&renders);
    std::fs::create_dir_all(folder).map_err(|error| format!("Cannot make the folder \"{}\": {error}.", folder.display()))?;
    let mut lines = Vec::new();
    let mut about = String::new();
    let mut set = Set::default();
    for (path, stem) in wanted {
        let mut sound = match &stem {
            None => listen.sound(ws)?,
            Some((cable, _)) => {
                let from = listen.song.cable(*cable).map(|cable| cable.from).ok_or("The cable is gone.")?;
                // Before the desk its cable has to stay, though the desk goes.
                let small = Arc::new(if before_desk { cable_alone(&parts, *cable) } else { alone(&parts, from) });
                let what = match listen.is_pattern() {
                    true => listen.what.clone(),
                    false => RenderWhat::Range { from: listen.from, to: listen.to },
                };
                // As long before as the mix, so that they are its parts.
                let run_up = listen.began.get().map_or(listen.run_up, RunUp::From);
                sound_of(ws.watched(|ws, watch| render_song(ws, small, &what, Point::Cable(*cable), listen.tail, None, run_up, watch))?)?
            }
        };
        if looped {
            fold(&mut sound, listen.seconds());
        }
        if format == WavFormat::Int16 {
            let all = sound.all();
            rate::reduce_bits(&mut sound, all, Channels::ALL, 16, rate::Dither::Triangular);
        }
        set.write(&path, &sound, format)?;
        match stem {
            None => {
                about = numbers(ws, listen, &sound);
                lines.push(format!("Wrote {} ({}).", path.display(), words::time(sound.duration())));
            }
            Some((_, name)) => {
                let loud = Report::of(&sound).loudness.integrated();
                lines.push(format!("  {name}: {}, {} LUFS", path.file_name().unwrap_or_default().to_string_lossy(), words::lufs(loud)));
            }
        }
    }
    set.finish()?;
    Ok(cut(format!("{}\n\n{about}", lines.join("\n")), "look into the folder"))
}

/// Files that belong together. They get their names once all of them are written: a set that is given up or fails
/// leaves nothing behind, and the files that it was to write over as they were.
#[derive(Default)]
struct Set(Vec<(PathBuf, PathBuf)>);

impl Set {
    fn write(&mut self, path: &Path, sound: &Sound, format: WavFormat) -> Result<(), String> {
        let (part, _) = hum_song::unfinished(path).map_err(|error| format!("Cannot write \"{}\": {error}.", path.display()))?;
        self.0.push((part.clone(), path.to_owned()));
        let shown = |path: &Path| path.display().to_string();
        pool::write_file(&part, sound, format).map_err(|why| why.replace(&shown(&part), &shown(path)))
    }

    fn finish(mut self) -> Result<(), String> {
        let mut done: Vec<String> = Vec::new();
        while let Some((part, path)) = self.0.first() {
            let (moved, path) = (std::fs::rename(part, path), path.display().to_string());
            if let Err(error) = moved {
                let done = if done.is_empty() { String::new() } else { format!(" These are written: {}.", done.join(", ")) };
                return Err(format!("Cannot write \"{path}\": {error}.{done}"));
            }
            done.push(path);
            self.0.remove(0);
        }
        Ok(())
    }
}

impl Drop for Set {
    fn drop(&mut self) {
        self.0.iter().for_each(|(part, _)| _ = std::fs::remove_file(part));
    }
}

/// Where the buses of a song meet: the master, or the machine that stands alone before it, or alone before that one.
fn meeting(song: &Song) -> MachineId {
    let mut here = song.master_id();
    for _ in 0..song.machines.len() {
        match &ways_into(song, here)[..] {
            [(cable, _)] => {
                let from = song.cable(*cable).map(|cable| cable.from).filter(|from| !ways_into(song, *from).is_empty());
                let Some(from) = from else { break };
                here = from;
            }
            _ => break,
        }
    }
    here
}

/// The sound cables into the first input of a machine that are on, with a name for each. A key at its other inputs is not heard.
fn ways_into(song: &Song, machine: MachineId) -> Vec<(CableId, String)> {
    let heard = |cable: &&Cable| matches!(cable.kind, CableKind::Audio { to_port: 0, .. });
    let cables = song.cables_into(machine).filter(heard).filter(|cable| !cable.muted && song.machine(cable.from).is_some_and(|from| !from.muted));
    let ports = cables.filter_map(|cable| match cable.kind {
        CableKind::Audio { from_port, .. } => Some((cable.id, Point::Machine { machine: cable.from, port: from_port })),
        _ => None,
    });
    ports.map(|(cable, point)| (cable, point_name(song, point))).collect()
}

fn usual_name(listen: &Listen) -> String {
    let song = &listen.song;
    let mut name = match listen.what {
        RenderWhat::Pattern(id) if listen.keys.is_none() => song.pattern(id).map(|pattern| pattern.name.clone()).unwrap_or_default(),
        _ if song.title.is_empty() => "song".to_owned(),
        _ => song.title.clone(),
    };
    if listen.point != Point::Master {
        name += &format!(" {}", point_name(song, listen.point));
    }
    name
}

/// The folder for renders: the one that was named for them, or next to the song, or where songs live while it has no
/// file.
pub(super) fn renders(ws: &mut Workspace) -> Result<PathBuf, String> {
    if let Some(folder) = &ws.places.renders {
        return Ok(folder.clone());
    }
    let base = match ws.file().and_then(Path::parent).map(Path::to_owned).or_else(|| ws.places.songs.clone()) {
        Some(folder) => folder,
        None => pool::folder(ws)?,
    };
    Ok(pool::renders_folder(&base))
}

/// Where a file of that name goes. Only the song's own folder and the folder for renders are written to; `places.songs`
/// stands for the first while the song has none. A script or a call never names another place: the person does, with
/// `--renders`.
pub(super) fn target(ws: &Workspace, renders: &Path, name: &str) -> Result<PathBuf, String> {
    fence::check_name(ws, name)?;
    let name = Path::new(name);
    let mut path = renders.join(name);
    if !path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("wav")) {
        let mut whole = path.file_name().ok_or("\"file\" is the name of a file.")?.to_owned();
        whole.push(".wav");
        path = path.with_file_name(whole);
    }
    if !path.components().any(|part| part == Component::ParentDir) {
        fence::check_render(ws, renders, &path)?;
    }
    let home = ws.file().and_then(Path::parent).map(Path::to_owned).or_else(|| ws.places.songs.clone());
    let roots: Vec<PathBuf> = home.into_iter().chain([renders.to_owned()]).collect();
    // Of a path that does not exist yet, the part that does decides, with links followed.
    let real = |path: &Path| path.ancestors().find_map(|path| path.canonicalize().ok());
    let folder = path.parent().unwrap_or(&path);
    let is_inside = |root: &PathBuf| path.starts_with(root) && real(folder).zip(real(root)).is_some_and(|(folder, root)| folder.starts_with(root));
    if path.components().any(|part| part == Component::ParentDir) || !roots.iter().any(is_inside) {
        return Err(format!("Renders are written to {} or below the song's folder, not to \"{}\". A plain name like \"mix.wav\" is enough; \
                            on the command line --renders FOLDER names another folder for them.", renders.display(), name.display()));
    }
    Ok(path)
}
