//! A sample through one or more effects, offline.

use super::render::{render_song, sound_of};
use super::stations::{Station, MOST_STATIONS};
use crate::pool::{self, Progress};
use crate::{RenderWhat, Workspace};
use hum_link::{Point, RunUp};
use hum_song::{AudioClip, ClipContent, Machine, MachineId, ParamTarget, Song, MASTER_TEMPO};
use sample_ops::{edit, rate, Sound};
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

/// Sides this much alike or more are the same sound twice, so a mono sample stays mono.
const ALIKE: f32 = 1e-4;

/// How long the fade is of a tail that still rings where it has to end, in seconds.
const FADE: f64 = 0.05;

/// Plays the frames through copies of the effects, one behind the other, and gives the sound with the result in their
/// place, and what the effects are called. What rings on in the `tail` seconds after them is mixed into what follows.
pub(crate) fn through(
    ws: &mut Workspace,
    sound: &Sound,
    frames: Range<usize>,
    chain: &[Station],
    tail: f64,
    progress: Progress,
) -> Result<(Sound, String), String> {
    let frames = sound.clamp(frames);
    if frames.is_empty() {
        return Err("There is no sound in that part of the sample.".to_owned());
    }
    if chain.is_empty() {
        return Err("Choose an effect for the sample to go through.".to_owned());
    }
    if chain.len() > MOST_STATIONS {
        return Err(format!("At most {MOST_STATIONS} effects can stand in a row."));
    }
    ws.capture_quietly();
    let effects = chain.iter().map(|station| station.machine(ws)).collect::<Result<Vec<_>, _>>()?;
    let (effects, names): (Vec<_>, Vec<_>) = effects.into_iter().unzip();
    let engine_rate = f64::from(ws.link().status().sample_rate.max(8000));
    let mut piece = edit::copy(sound, frames.clone());
    piece.marks = Default::default();
    let _ = rate::resample(&mut piece, engine_rate, rate::Edges::Silence, &|_| true);

    // The input goes through a file, as all sound of a song does.
    let file = pool::write(ws, &piece, "through")?;
    let wet = play(ws, &piece, &file, effects, tail, progress);
    // It was made a moment ago for this, and no undo step knows of it.
    let _ = std::fs::remove_file(&file);
    let mut wet = wet?;

    let _ = rate::resample(&mut wet, sound.sample_rate, rate::Edges::Silence, &|_| true);
    end_softly(&mut wet, frames.len());
    Ok((put_back(sound, frames, wet), names.join(", ")))
}

/// A small song: the piece on a tape, into the effects, into the master.
fn play(
    ws: &mut Workspace,
    piece: &Sound,
    file: &Path,
    effects: Vec<Machine>,
    tail: f64,
    progress: Progress,
) -> Result<Sound, String> {
    let mut song = Song::new();
    let tempo = ws.song().tempo();
    song.set_param(ParamTarget { machine: song.master_id(), param: MASTER_TEMPO }, tempo)?;
    let mut ids = Vec::new();
    for mut effect in effects {
        (effect.id, effect.name) = (MachineId(song.fresh_id()), song.free_machine_name(&effect.name));
        (effect.muted, effect.bypassed, effect.solo) = (false, false, false);
        ids.push(effect.id);
        song.machines.push(Arc::new(effect));
    }
    let (Some(&first), Some(&last)) = (ids.first(), ids.last()) else { return Err("There is no effect.".to_owned()) };
    ids.windows(2).try_for_each(|pair| song.connect_audio(pair[0], pair[1]).map(|_| ()))?;
    song.connect_audio(last, song.master_id())?;
    let (frames, channels) = (piece.frames() as u64, piece.channels.len().min(2) as u8);
    let sample = song.add_sample("In", &pool::text_of(file)?, frames, piece.sample_rate.round() as u32, channels)?;
    let lane = song.add_lane("In");
    let beats = piece.duration() * tempo / 60.0;
    song.add_clip(lane, 0.0, beats, ClipContent::Audio(AudioClip::whole(sample)))?;
    let tape = song.tape_for(lane)?;
    song.connect_audio(tape, first)?;
    let what = RenderWhat::Range { from: 0.0, to: beats };
    let point = Point::Machine { machine: last, port: 0 };
    sound_of(render_song(ws, Arc::new(song), &what, point, tail, None, RunUp::None, progress)?)
}

/// A tail that still sounds at its last frame is faded out there.
fn end_softly(wet: &mut Sound, body: usize) {
    let tail = body.min(wet.frames())..wet.frames();
    let fade = ((FADE * wet.sample_rate) as usize).min(tail.len());
    if wet.channels.iter().any(|channel| channel.last().is_some_and(|v| v.abs() > ALIKE)) {
        for channel in &mut wet.channels {
            let from = channel.len().saturating_sub(fade);
            channel[from..].iter_mut().zip((0..fade).rev()).for_each(|(v, left)| *v *= left as f32 / fade as f32);
        }
    }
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
    chain: &[Station],
    tail: f64,
    progress: Progress,
) -> Result<String, String> {
    let (sample, sound) = pool::open(ws, id)?;
    let (wet, names) = through(ws, &sound, frames, chain, tail, progress)?;
    pool::store(ws, &wet, &sample, Some(id), &format!("Sample through {names}"))?;
    let longer = wet.frames().saturating_sub(sound.frames()) as f64 / sound.sample_rate;
    let rings = if longer >= 0.005 { format!(" and rings on for {longer:.2} s") } else { String::new() };
    Ok(format!("Sample \"{}\" went through {names}{rings}.", sample.name))
}
