//! Listening to a file that `render` has written: the song need not be rendered again to be asked about its parts.

use super::args::Args;
use super::listen::Listen;
use super::render::{renders, target};
use crate::measure::{words, Report};
use crate::pool;
use crate::Workspace;
use sample_ops::{edit, Sound};

/// A file may be so much shorter than the part of the song it is taken for, in seconds.
const SHORT: f64 = 0.05;

pub(super) enum Heard {
    /// A part of the song, and how it sounds.
    Song(Listen, Sound),
    /// Nobody said which part of the song it is: what there is to say without bars.
    Alone(String),
}

pub(super) fn open(ws: &mut Workspace, args: &Args, file: &str) -> Result<Heard, String> {
    if let Some(more) = ["what", "at", "notes", "beats", "tail"].into_iter().find(|more| args.has(more)) {
        return Err(format!("\"{more}\" says what to render, and a \"file\" is rendered already: only \"from\" and \"to\" go with it."));
    }
    let renders = renders(ws)?;
    let path = target(ws, &renders, file)?;
    // A link could lead to any file of the computer.
    if !path.is_file() || path.is_symlink() {
        return Err(format!("There is no file \"{}\". render writes it: {{\"file\": \"{}\"}}.", path.display(), super::args::short(file)));
    }
    let mut sound = pool::read_file(&path)?;
    let (all, song) = (sound.duration(), ws.song().clone());
    let is_whole = all >= song.seconds_between(0.0, song.length()) - SHORT;
    if !is_whole && !args.has("from") {
        let report = Report::of(&sound);
        let mut lines = vec![format!("{}, {}", path.display(), report.size())];
        lines.push("shorter than the song: give \"from\", the bar at which it begins, to hear about its bars and sections".to_owned());
        lines.extend([report.loudness_line(), report.balance_line(), report.stereo_line()]);
        lines.extend(report.too_loud(&words::time).into_iter().chain(report.faults()).map(|fault| format!("warning: {fault}")));
        return Ok(Heard::Alone(lines.join("\n")));
    }
    let mut listen = Listen::parse(&song, args, 0.0)?;
    // A file of a part begins where the part does.
    let start = if is_whole { song.seconds_between(0.0, listen.from) } else { 0.0 };
    if all - start < listen.seconds() - SHORT {
        let (all, wanted) = (words::time(all), words::time(listen.seconds()));
        return Err(format!("The file is {all} long, and that part of the song {wanted}: give the \"from\" and \"to\" that it was rendered with."));
    }
    if listen.to_end || !is_whole {
        listen.tail = (all - start - listen.seconds()).max(0.0);
    }
    let frame = |seconds: f64| ((seconds * sound.sample_rate).round() as usize).min(sound.frames());
    let part = frame(start)..frame(start + listen.seconds() + listen.tail);
    if part != sound.all() {
        sound = edit::copy(&sound, part);
    }
    listen.note = Some(format!("read from {}, not rendered again", path.display()));
    Ok(Heard::Song(listen, sound))
}
