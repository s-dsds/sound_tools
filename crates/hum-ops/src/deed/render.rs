//! Rendering: a pattern, a clip, a range or the whole song, as heard at the master, at a machine or on a cable.

use crate::pool::{self, Progress};
use crate::{RenderTo, RenderWhat, Workspace};
use hum_link::{Point, Render, Rendered, RunUp};
use hum_song::{CableKind, MachineId, ParamTarget, PatternId, Sample, SampleId, Song, MASTER_TEMPO};
use sample_ops::Sound;
use std::path::PathBuf;
use std::sync::Arc;

/// Longest tail, in seconds.
const MAX_TAIL: f64 = 600.0;
const LOWEST_RATE: u32 = 8000;

/// What part of which time line that is: the pattern if one plays alone, and beats from and to.
pub(crate) fn span(song: &Song, what: &RenderWhat) -> Result<(Option<PatternId>, f64, f64), String> {
    let (pattern, from, to) = match what {
        RenderWhat::Song => (None, 0.0, song.length()),
        RenderWhat::Range { from, to } => (None, *from, *to),
        RenderWhat::Pattern(id) | RenderWhat::PatternAt { pattern: id, .. } => {
            let pattern = song.pattern(*id).ok_or("That pattern is not in the song any more.")?;
            (Some(*id), 0.0, song.pattern_beats(pattern))
        }
        RenderWhat::Clip { clip, .. } => {
            let (_, clip) = song.clip(*clip).ok_or("That clip is not in the song any more.")?;
            (None, clip.start, clip.end())
        }
    };
    if *what == RenderWhat::Song && to <= 0.0 {
        return Err("The song has no clips yet, so there is nothing to render: put a pattern on a lane, or render a pattern alone.".into());
    }
    if !(from >= 0.0 && to > from && to.is_finite()) {
        return Err(format!("A render goes from one beat to a later one, not from {from} to {to}."));
    }
    Ok((pattern, from, to))
}

/// As the machine view would call it.
pub(crate) fn point_name(song: &Song, point: Point) -> String {
    let name = |id: MachineId| song.machine(id).map_or("?", |machine| &machine.name).to_owned();
    match point {
        Point::Master => song.master().name.clone(),
        Point::Machine { machine, port } => match song.machine(machine).and_then(|m| m.ports.audio_out.get(usize::from(port))) {
            Some(output) if port > 0 => format!("{} ({output})", name(machine)),
            _ => name(machine),
        },
        Point::Cable(id) => song.cable(id).map_or("?".to_owned(), |cable| format!("{} -> {}", name(cable.from), name(cable.to))),
    }
}

/// The song, with the machine that is listened to not muted, and nothing kept from it because others are solo: whoever
/// asks for its sound wants to have it, and the machines that are only there to be sampled are usually muted.
pub(crate) fn heard(song: &Arc<Song>, point: Point) -> Result<Arc<Song>, String> {
    let machine = match point {
        Point::Master => return Ok(song.clone()),
        Point::Machine { machine, .. } => machine,
        Point::Cable(id) => {
            let cable = song.cable(id).ok_or("That cable is not in the song any more.")?;
            if !matches!(cable.kind, CableKind::Audio { .. }) {
                return Err("That cable carries no sound.".to_owned());
            }
            cable.from
        }
    };
    let of = song.machine(machine).ok_or("That machine is not in the song any more.")?;
    if of.ports.audio_out.is_empty() {
        return Err(format!("\"{}\" has no sound output, so there is nothing to hear at it.", of.name));
    }
    let cable = matches!(point, Point::Cable(id) if song.cable(id).is_some_and(|cable| cable.muted));
    if !of.muted && !cable && song.solo_names().is_empty() {
        return Ok(song.clone());
    }
    let mut song = Song::clone(song);
    song.clear_solo();
    song.machine_mut(machine).ok_or("That machine is not in the song any more.")?.muted = false;
    if let Point::Cable(id) = point {
        song.mute_cable(id, false)?;
    }
    Ok(Arc::new(song))
}

/// Renders the open song. The plugins are asked first for what they hold now.
pub(crate) fn render(
    ws: &mut Workspace,
    what: &RenderWhat,
    point: Point,
    tail: f64,
    file: Option<(PathBuf, u8)>,
    progress: Progress,
) -> Result<Rendered, String> {
    ws.capture_quietly();
    let song = heard(ws.song(), point)?;
    render_song(ws, song, what, point, tail, file, RunUp::Short, progress)
}

/// Renders a song that need not be the open one. With a file, sound is not kept in memory.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_song(
    ws: &mut Workspace,
    song: Arc<Song>,
    what: &RenderWhat,
    point: Point,
    tail: f64,
    file: Option<(PathBuf, u8)>,
    run_up: RunUp,
    progress: Progress,
) -> Result<Rendered, String> {
    let (pattern, from, to) = span(&song, what)?;
    let song = if let RenderWhat::PatternAt { beat, .. } = what { at_tempo(&song, song.tempo_at(*beat))? } else { song };
    let sample_rate = ws.link().status().sample_rate.max(LOWEST_RATE);
    let tail = if tail.is_finite() { tail.clamp(0.0, MAX_TAIL) } else { 0.0 };
    let (file, bits) = file.map_or((None, 32), |(path, bits)| (Some(path), bits));
    let keep = file.is_none();
    let render = Render { song, pattern, from, run_up, to, tail, point, sample_rate, file, bits, keep };
    ws.link().render(&render, progress).map_err(|why| format!("The render failed: {why}."))
}

/// The song with another tempo at its master. A pattern alone hears nothing of the envelopes over it.
pub(crate) fn at_tempo(song: &Arc<Song>, tempo: f64) -> Result<Arc<Song>, String> {
    if tempo == song.tempo() {
        return Ok(song.clone());
    }
    let mut song = Song::clone(song);
    song.set_param(ParamTarget { machine: song.master_id(), param: MASTER_TEMPO }, tempo)?;
    Ok(Arc::new(song))
}

/// The sound of a render that was kept in memory.
pub(crate) fn sound_of(rendered: Rendered) -> Result<Sound, String> {
    let sound = rendered.sound.ok_or("The render gave no sound back.")?;
    let rate = sound.sample_rate();
    let channels = Arc::try_unwrap(sound).map_or_else(|shared| shared.channels().to_vec(), |own| own.into_channels());
    Ok(Sound::new(channels, rate))
}

/// A record for sound that is new. Its lengths are filled in when it is stored.
pub(crate) fn new_sample(name: &str) -> Sample {
    Sample {
        id: SampleId(0),
        name: name.to_owned(),
        file: String::new(),
        frames: 0,
        rate: 48_000,
        channels: 2,
        root: 60,
        cents: 0.0,
        looping: None,
        slices: Vec::new(),
    }
}

/// For whoever has left a solo on: what is missing in the sound of the whole song, and why.
pub(crate) fn only_solo(song: &Song, point: Point) -> Option<String> {
    let solo = song.solo_names();
    (point == Point::Master && !solo.is_empty()).then(|| format!("only what passes through {} is heard: solo is on there", solo.join(" or ")))
}

pub(super) fn perform(
    ws: &mut Workspace,
    what: &RenderWhat,
    point: Point,
    to: &RenderTo,
    tail: f64,
    progress: Progress,
) -> Result<String, String> {
    let from = point_name(ws.song(), point);
    let solo = only_solo(ws.song(), point).map_or(String::new(), |why| format!(" In it, {why}."));
    match to {
        RenderTo::File(path) => {
            pool::check_over(ws, path)?;
            let rendered = render(ws, what, point, tail, Some((path.clone(), 24)), progress)?;
            let seconds = rendered.frames as f64 / f64::from(rendered.sample_rate.max(1));
            let peak = if rendered.peak > 0.0 { format!("{:.1} dB", 20.0 * rendered.peak.log10()) } else { "silence".to_owned() };
            let warning = if rendered.peak > 1.0 { ": it clips, turn the master down" } else { "" };
            Ok(format!("Rendered {seconds:.1} s of {from} to {}, peak {peak}{warning}.{solo}", path.display()))
        }
        RenderTo::Sample(name) => {
            let sound = sound_of(render(ws, what, point, tail, None, progress)?)?;
            let name = if name.trim().is_empty() { &from } else { name };
            let id = pool::store(ws, &sound, &new_sample(name), None, "Render to sample")?;
            let name = ws.song().sample(id).map(|sample| sample.name.clone()).unwrap_or_default();
            Ok(format!("Rendered {:.2} s of {from} into sample \"{name}\".{solo}", sound.duration()))
        }
    }
}
