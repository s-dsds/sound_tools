//! A sample through an effect machine of the song, offline.

use super::render::{render_song, sound_of};
use crate::pool::{self, Progress};
use crate::{RenderWhat, Workspace};
use hum_link::Point;
use hum_song::{AudioClip, ClipContent, MachineId, ParamTarget, Song, MASTER_TEMPO};
use sample_ops::{edit, rate, Sound};
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

/// Sides this much alike or more are the same sound twice, so a mono sample stays mono.
const ALIKE: f32 = 1e-4;

/// Plays the frames through a copy of the machine with its settings of now, and gives the sound with the result in
/// their place. What rings on in the `tail` seconds after them is mixed into what follows.
pub(crate) fn through(
    ws: &mut Workspace,
    sound: &Sound,
    frames: Range<usize>,
    machine: MachineId,
    tail: f64,
    progress: Progress,
) -> Result<Sound, String> {
    let frames = sound.clamp(frames);
    if frames.is_empty() {
        return Err("There is no sound in that part of the sample.".to_owned());
    }
    ws.capture_quietly();
    let effect = ws.song().machines.iter().find(|m| m.id == machine).ok_or("That machine is not in the song any more.")?.clone();
    if effect.ports.audio_in.is_empty() || effect.ports.audio_out.is_empty() {
        return Err(format!("\"{}\" does not take sound in and give it out again; choose an effect.", effect.name));
    }
    let engine_rate = f64::from(ws.link().status().sample_rate.max(8000));
    let mut piece = edit::copy(sound, frames.clone());
    piece.marks = Default::default();
    let _ = rate::resample(&mut piece, engine_rate, rate::Edges::Silence, &|_| true);

    // The input goes through a file, as all sound of a song does.
    let file = pool::write(ws, &piece, "through")?;
    let wet = play(ws, &piece, &file, effect, tail, progress);
    // It was made a moment ago for this, and no undo step knows of it.
    let _ = std::fs::remove_file(&file);
    let mut wet = wet?;

    let _ = rate::resample(&mut wet, sound.sample_rate, rate::Edges::Silence, &|_| true);
    Ok(put_back(sound, frames, wet))
}

/// A small song: the piece on a tape, into the effect, into the master.
fn play(
    ws: &mut Workspace,
    piece: &Sound,
    file: &Path,
    effect: Arc<hum_song::Machine>,
    tail: f64,
    progress: Progress,
) -> Result<Sound, String> {
    let mut song = Song::new();
    let tempo = ws.song().tempo();
    song.set_param(ParamTarget { machine: song.master_id(), param: MASTER_TEMPO }, tempo)?;
    let mut copy = hum_song::Machine::clone(&effect);
    copy.id = MachineId(song.fresh_id());
    (copy.muted, copy.bypassed, copy.solo) = (false, false, false);
    let effect = copy.id;
    song.machines.push(Arc::new(copy));
    song.connect_audio(effect, song.master_id())?;
    let (frames, channels) = (piece.frames() as u64, piece.channels.len().min(2) as u8);
    let sample = song.add_sample("In", &pool::text_of(file)?, frames, piece.sample_rate.round() as u32, channels)?;
    let lane = song.add_lane("In");
    let beats = piece.duration() * tempo / 60.0;
    song.add_clip(lane, 0.0, beats, ClipContent::Audio(AudioClip::whole(sample)))?;
    let tape = song.tape_for(lane)?;
    song.connect_audio(tape, effect)?;
    let what = RenderWhat::Range { from: 0.0, to: beats };
    let point = Point::Machine { machine: effect, port: 0 };
    sound_of(render_song(ws, Arc::new(song), &what, point, tail, None, progress)?)
}

fn put_back(sound: &Sound, frames: Range<usize>, wet: Sound) -> Sound {
    let mut out = sound.clone();
    let mut wet = wet.channels;
    if out.channels.len() == 1 && wet.len() > 1 {
        if wet[0].iter().zip(&wet[1]).all(|(a, b)| (a - b).abs() <= ALIKE) {
            wet.truncate(1);
        } else {
            edit::to_stereo(&mut out);
        }
    }
    let long = wet.iter().map(Vec::len).max().unwrap_or(0).max(frames.len());
    // The last frames of a tail that say nothing do not make the sample longer.
    let rings = |i: &usize| wet.iter().any(|c| c.get(*i).is_some_and(|v| v.abs() > ALIKE));
    let kept = (frames.len()..long).rev().find(rings).map_or(frames.len(), |last| last + 1);
    let end = frames.start + kept;
    for (channel, wet) in out.channels.iter_mut().zip(wet.iter().cycle()) {
        if channel.len() < end {
            channel.resize(end, 0.0);
        }
        let at = |i: usize| wet.get(i).copied().unwrap_or(0.0);
        channel[frames.clone()].iter_mut().enumerate().for_each(|(i, v)| *v = at(i));
        channel[frames.end..end].iter_mut().enumerate().for_each(|(i, v)| *v += at(frames.len() + i));
    }
    let longest = out.frames();
    out.channels.iter_mut().for_each(|channel| channel.resize(longest, 0.0));
    out
}

pub(super) fn perform(
    ws: &mut Workspace,
    id: hum_song::SampleId,
    frames: Range<usize>,
    machine: MachineId,
    tail: f64,
    progress: Progress,
) -> Result<String, String> {
    let (sample, sound) = pool::open(ws, id)?;
    let name = ws.song().machine(machine).map(|machine| machine.name.clone()).unwrap_or_default();
    let wet = through(ws, &sound, frames, machine, tail, progress)?;
    pool::store(ws, &wet, &sample, Some(id), &format!("Sample through {name}"))?;
    Ok(format!("Sample \"{}\" went through {name}.", sample.name))
}
