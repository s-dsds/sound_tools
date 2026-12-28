//! Sounds in and out of the pool, with the marks that a sample of the song and a WAV file both carry.

use super::{bring, fence, folder, free_file};
use crate::deed::sampler;
use crate::Workspace;
use hum_song::{sample_path, was_aside, LoopMode, Sample, SampleId, Song};
use sample_kit::loader::LoadError;
use sample_kit::raw::{RawEncoding, RawFormat};
use sample_kit::wav::{self, WavFormat};
use sample_kit::{open as files, Loop, LoopKind, Marker, Marks};
use sample_ops::Sound;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Told 0 to 1; answering no gives up.
pub(crate) type Progress<'a> = &'a mut dyn FnMut(f32) -> bool;

pub(crate) const STOPPED: &str = "Stopped; nothing was changed.";

/// What the song says about a sample, as the marks of a sound. The slice that begins at 0 is not listed in either.
pub fn marks_of(sample: &Sample) -> Marks {
    let kind = |mode| if mode == LoopMode::PingPong { LoopKind::PingPong } else { LoopKind::Forward };
    let loops = sample.looping.iter().map(|l| Loop { start: l.start as usize, end: l.end as usize, kind: kind(l.mode) });
    let markers = sample.slices.iter().zip(2..).map(|(&at, number)| Marker { frame: at as usize, name: format!("{number}") });
    let root = f64::from(sample.root) + f64::from(sample.cents) / 100.0;
    Marks { loops: loops.collect(), markers: markers.collect(), root }
}

/// `sample` as it is with this sound: length, rate, channels, loop, slices and root. Its name and file stay.
pub fn record(sample: &Sample, sound: &Sound) -> Sample {
    let frames = sound.frames() as u64;
    let mode = |kind| if kind == LoopKind::PingPong { LoopMode::PingPong } else { LoopMode::Forward };
    let looping = sound.marks.loops.first().map(|l| hum_song::Loop { start: l.start as u64, end: l.end as u64, mode: mode(l.kind) });
    let root = sound.marks.root.clamp(0.0, 127.0);
    let sample = Sample {
        frames,
        rate: sound.sample_rate.round() as u32,
        channels: sound.channels.len().min(2) as u8,
        root: root.round() as u8,
        cents: ((root - root.round()) * 100.0) as f32,
        looping,
        slices: sound.marks.markers.iter().map(|marker| marker.frame as u64).collect(),
        ..sample.clone()
    };
    tidy(sample)
}

/// Marks beyond the sound go, and slices are in order.
fn tidy(mut sample: Sample) -> Sample {
    sample.looping = sample.looping.map(|l| hum_song::Loop { end: l.end.min(sample.frames), ..l }).filter(|l| l.start < l.end);
    sample.slices.retain(|&at| at > 0 && at < sample.frames);
    sample.slices.sort_unstable();
    sample.slices.dedup();
    sample
}

/// Reads a sound file, whatever its length, with its marks.
pub fn read_file(path: &Path) -> Result<Sound, String> {
    let opened = files::open_audio(path, &|_, _| true).map_err(|error| cannot_read(path, &error))?;
    Ok(Sound::from_sample(opened.sample, opened.marks))
}

fn cannot_read(path: &Path, error: &LoadError) -> String {
    format!("Cannot read \"{}\": {error}.", path.display())
}

/// A sample of the pool with its sound, which carries the marks that the song has for it.
///
/// It is read from its file and not asked of the engine, which may still be loading it, or still hold what the
/// sample was before the last edit. Only a file that cannot be read is asked for there.
pub fn open(ws: &mut Workspace, id: SampleId) -> Result<(Sample, Sound), String> {
    let sample = ws.song().sample(id).cloned().ok_or("That sample is not in the song any more.")?;
    fence::check_sample(ws, &sample)?;
    let path = sample_path(&sample.file, ws.folder().unwrap_or(Path::new("")));
    if let Some(file) = was_aside(&path) {
        return Err(format!(
            "The file of sample \"{}\" lies elsewhere, neither with the song nor in a folder that is used for sounds, and was not read: {}. Load it \
             into the song by hand.",
            sample.name, file.display()
        ));
    }
    let mut sound = match (read_file(&path), ws.link().sound(id)) {
        (Ok(sound), _) => sound,
        (Err(_), Some(known)) => Sound::new(known.channels().to_vec(), known.sample_rate()),
        (Err(why), None) => return Err(format!("{why} Sample \"{}\" is silent until its file is back.", sample.name)),
    };
    // The song may be older than the file: what it says about places beyond the end is dropped.
    sound.marks = marks_of(&tidy(Sample { frames: sound.frames() as u64, ..sample.clone() }));
    Ok((sample, sound))
}

/// Writes a sound into the pool under a free name, in floats so that no edit loses anything.
pub fn write(ws: &mut Workspace, sound: &Sound, name: &str) -> Result<PathBuf, String> {
    if sound.frames() == 0 {
        return Err("There is no sound left in it.".to_owned());
    }
    let path = free_file(&folder(ws)?, name, "wav");
    write_file(&path, sound, WavFormat::Float32)?;
    Ok(path)
}

pub(crate) fn write_file(path: &Path, sound: &Sound, format: WavFormat) -> Result<(), String> {
    let cannot = |error| format!("Cannot write \"{}\": {error}.", path.display());
    wav::write(path, &sound.channels, sound.sample_rate, format, &sound.marks, &|_| true).map_err(cannot)
}

/// Refuses to write over a sound of the song. Files of the pool never change: undo only points back at them, and the
/// engine would go on playing the old sound until the song is opened again.
pub(crate) fn check_over(ws: &Workspace, path: &Path) -> Result<(), String> {
    let Ok(real) = path.canonicalize() else { return Ok(()) };
    let is_it = |file: &Path| file.canonicalize().is_ok_and(|file| file == real);
    let (folder, mut asked) = (ws.folder().unwrap_or(Path::new("")), HashSet::new());
    for sample in ws.songs().flat_map(|song| &song.samples) {
        if asked.insert(sample.file.as_str()) && is_it(&sample_path(&sample.file, folder)) {
            return Err(format!("\"{}\" is the sound of sample \"{}\", which would be lost. Take another name.", path.display(), sample.name));
        }
    }
    let sounds = ws.file().map(super::sounds_folder).into_iter().chain(ws.places.session.clone());
    let is_ours = sampler::files(ws.song()).iter().any(|file| is_it(file))
        || sounds.filter_map(|sounds| sounds.canonicalize().ok()).any(|sounds| real.starts_with(sounds));
    match is_ours {
        true => Err(format!("\"{}\" is one of the sounds of the song, which would be lost. Take another name.", path.display())),
        false => Ok(()),
    }
}

pub(crate) fn text_of(path: &Path) -> Result<String, String> {
    let text = path.to_str().ok_or_else(|| format!("The name \"{}\" is not valid text; rename it.", path.display()))?;
    Ok(text.to_owned())
}

/// `base`, or with a number behind it: tools call samples by their names, so no two shall have the same.
pub fn free_sample_name(song: &Song, base: &str) -> String {
    let base = base.trim();
    let base = if base.is_empty() { "Sample" } else { base };
    let taken = |name: &str| song.samples.iter().any(|sample| sample.name.to_lowercase() == name.to_lowercase());
    let numbered = (2..).map(|number| format!("{base} {number}"));
    std::iter::once(base.to_owned()).chain(numbered).find(|name| !taken(name)).unwrap_or_default()
}

/// Puts a sample into a song that may already be a copy in the middle of an edit. Its id and name are made free.
pub fn add_sample(song: &mut Song, sample: Sample) -> SampleId {
    let (id, name) = (SampleId(song.fresh_id()), free_sample_name(song, &sample.name));
    song.samples.push(std::sync::Arc::new(tidy(Sample { id, name, ..sample })));
    id
}

/// Sound made by an edit becomes a file of the pool. `sample` says all about it but its file and id. With `replace`
/// it takes that sample's place. One undo step.
pub fn store(ws: &mut Workspace, sound: &Sound, sample: &Sample, replace_id: Option<SampleId>, label: &str) -> Result<SampleId, String> {
    if let Some(id) = replace_id {
        ws.song().sample(id).ok_or("That sample is not in the song any more.")?;
    }
    let sample = keep(ws, sound, sample)?;
    if replace_id.is_some() {
        // A sampler is about to be told of it, by a change of the state it has now.
        ws.capture_quietly();
    }
    ws.edit(label, |song| match replace_id {
        Some(id) => {
            replace(song, Sample { id, ..sample })?;
            Ok(id)
        }
        None => Ok(add_sample(song, sample)),
    })
}

/// Puts a sample in the place of the one with its id. The sampler machines that play the old one play this.
pub(crate) fn replace(song: &mut Song, sample: Sample) -> Result<(), String> {
    let place = song.sample_mut(sample.id).ok_or("That sample is not in the song any more.")?;
    let old = std::mem::replace(place, sample.clone());
    // Both files are written with their whole path while a song is open.
    sampler::follow(song, Path::new(""), &old, &sample);
    Ok(())
}

/// Writes a sound into the pool and gives the record of the sample it is, which is not in the song yet.
pub(crate) fn keep(ws: &mut Workspace, sound: &Sound, sample: &Sample) -> Result<Sample, String> {
    let sample = record(sample, sound);
    let mut sound = std::borrow::Cow::Borrowed(sound);
    if sound.marks != marks_of(&sample) {
        sound.to_mut().marks = marks_of(&sample);
    }
    let file = text_of(&write(ws, &sound, &sample.name)?)?;
    Ok(Sample { file, ..sample })
}

/// A file that came into the pool.
pub struct Import {
    pub sample: Sample,
    /// Read as plain bytes.
    pub raw: bool,
    /// What a WAV file said about it that the song keeps.
    pub notes: Vec<String>,
}

/// Brings a file into the folder of the pool and says what sample it makes. The song is not changed yet.
pub fn import(ws: &mut Workspace, path: &Path, raw: Option<&RawFormat>, progress: Progress) -> Result<Import, String> {
    if !path.is_file() {
        return Err(format!("There is no file \"{}\".", path.display()));
    }
    let (stopped, progress) = (Cell::new(false), RefCell::new(progress));
    // How long a file is shows only at its end, so this creeps towards 1.
    let go_on = |frames: usize, rate: f64| {
        let seconds = frames as f64 / rate.max(1.0);
        stopped.set(stopped.get() || !(progress.borrow_mut())((seconds / (seconds + 60.0)) as f32));
        !stopped.get()
    };
    let opened = match raw {
        Some(raw) => files::open_any(path, raw, &go_on),
        None => files::open_audio(path, &go_on),
    };
    let opened = opened.map_err(|error| match raw {
        Some(_) => cannot_read(path, &error),
        None => format!("{} Any file can be loaded as raw sound: ask for it as raw.", cannot_read(path, &error)),
    })?;
    if stopped.get() {
        return Err(STOPPED.to_owned());
    }
    let name = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let sound = Sound::from_sample(opened.sample, opened.marks);
    let pool = folder(ws)?;
    let file = if opened.raw {
        // The pool has only files that say themselves what they are.
        let file = free_file(&pool, &name, "wav");
        write_file(&file, &sound, raw_as_wav(raw))?;
        file
    } else if path.parent().is_some_and(|parent| parent == pool) {
        path.to_owned()
    } else {
        bring(path, &pool).map_err(|error| format!("Cannot copy \"{}\" to the song: {error}.", path.display()))?
    };
    let blank = Sample {
        id: SampleId(0),
        name,
        file: text_of(&file)?,
        frames: 0,
        rate: 0,
        channels: 0,
        root: 60,
        cents: 0.0,
        looping: None,
        slices: Vec::new(),
    };
    let sample = record(&blank, &sound);
    let mut notes = Vec::new();
    if !sample.slices.is_empty() {
        notes.push(format!("{} slices", sample.slices.len() + 1));
    }
    if sample.looping.is_some() {
        notes.push("a loop".to_owned());
    }
    if sound.marks.loops.iter().any(|l| l.kind == LoopKind::Backward) {
        notes.push("its loop ran backwards and runs forwards here".to_owned());
    }
    Ok(Import { sample, raw: opened.raw, notes })
}

/// The smallest WAV format that holds every value of a raw one.
fn raw_as_wav(raw: Option<&RawFormat>) -> WavFormat {
    match raw.map_or(RawEncoding::Int8, |raw| raw.encoding) {
        RawEncoding::Int8 | RawEncoding::Int16 => WavFormat::Int16,
        RawEncoding::Int24 => WavFormat::Int24,
        RawEncoding::Int32 | RawEncoding::Float32 => WavFormat::Float32,
    }
}
