//! Sounds into the pool and out of it.

use crate::pool::{self, Progress};
use crate::Workspace;
use hum_song::{LaneId, Sample, SampleId, Song};
use sample_kit::raw::RawFormat;
use sample_kit::sample::SampleData;
use sample_kit::wav::WavFormat;
use sample_ops::{edit, Sound};
use std::ops::Range;
use std::path::Path;

/// One undo step, with the clip.
pub(super) fn import(
    ws: &mut Workspace,
    path: &Path,
    raw: Option<&RawFormat>,
    replace: Option<SampleId>,
    place: Option<(LaneId, f64)>,
    progress: Progress,
) -> Result<String, String> {
    let import = pool::import(ws, path, raw, progress)?;
    let seconds = import.sample.frames as f64 / f64::from(import.sample.rate.max(1));
    let raw = if import.raw { ", read as raw bytes" } else { "" };
    let notes = if import.notes.is_empty() { String::new() } else { format!(", with {}", import.notes.join(", ")) };
    let label = if replace.is_some() { "Replace sample" } else { "Load sample" };
    let id = ws.edit(label, |song| put(song, import.sample, replace, place))?;
    let name = ws.song().sample(id).map(|sample| sample.name.clone()).unwrap_or_default();
    Ok(format!("Sample \"{name}\", {seconds:.2} s{raw}{notes}."))
}

/// Puts an imported sample into a song: as a new one, or as new sound for an old one, which keeps its name.
pub(crate) fn put(song: &mut Song, sample: Sample, replace: Option<SampleId>, place: Option<(LaneId, f64)>) -> Result<SampleId, String> {
    let id = match replace {
        Some(id) => {
            let old = song.sample(id).cloned().ok_or("That sample is not in the song any more.")?;
            pool::replace(song, Sample { id, name: old.name, ..sample })?;
            id
        }
        None => pool::add_sample(song, sample),
    };
    if let Some((lane, beat)) = place {
        song.add_audio_clip(lane, id, beat)?;
    }
    Ok(id)
}

pub(super) fn export(ws: &mut Workspace, id: SampleId, frames: Option<Range<usize>>, path: &Path) -> Result<String, String> {
    pool::check_over(ws, path)?;
    let (sample, sound) = pool::open(ws, id)?;
    let sound = match frames {
        Some(frames) => edit::copy(&sound, frames),
        None => sound,
    };
    if sound.frames() == 0 {
        return Err("Nothing is selected to write.".to_owned());
    }
    let over = sound.channels.iter().flatten().any(|v| v.abs() > 1.0);
    let format = if over { WavFormat::Float32 } else { WavFormat::Int24 };
    pool::write_file(path, &sound, format)?;
    let how = if over { "in 32 bit floats, since it is louder than full scale" } else { "in 24 bit" };
    Ok(format!("Wrote {:.2} s of \"{}\" to {} {how}.", sound.duration(), sample.name, path.display()))
}

pub(super) fn store(
    ws: &mut Workspace,
    sound: &SampleData,
    sample: &Sample,
    replace: Option<SampleId>,
    label: &str,
) -> Result<String, String> {
    let mut sound = Sound::new(sound.channels().to_vec(), sound.sample_rate());
    sound.marks = pool::marks_of(sample);
    let id = pool::store(ws, &sound, sample, replace, label)?;
    let sample = ws.song().sample(id).ok_or("The sample is gone.")?;
    Ok(format!("{label}: \"{}\", {:.2} s.", sample.name, sample.frames as f64 / f64::from(sample.rate.max(1))))
}
