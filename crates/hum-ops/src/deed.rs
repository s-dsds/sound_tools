//! What the program can do beyond an edit of the song: files, sounds, renders, recordings.
//!
//! A view asks for one of these and the program carries it out with [`perform`]; the remote control for
//! assistants and scripts call the same function, so there is one way in which a sound enters the pool or a song
//! is written.
//!
//! Each deed is a function in one of the modules below, with an answer for programs; [`perform`] makes one line for
//! people of it. The tools in [`crate::sound_tools`] are made of the same functions.

mod record;
pub(crate) mod render;
pub(crate) mod rescue;
pub(crate) mod sampler;
pub(crate) mod slices;
pub(crate) mod song;
pub(crate) mod sounds;
pub(crate) mod stations;
pub(crate) mod through;

pub use rescue::mark_rescued;
pub use stations::{sounds_of, Station, MOST_STATIONS};

use crate::Workspace;
use hum_link::Point;
use hum_song::{ClipId, LaneId, PatternId, Sample, SampleId};
use sample_kit::raw::RawFormat;
use sample_kit::sample::SampleData;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

/// A stretch of the song to render.
#[derive(Clone, Debug, PartialEq)]
pub enum RenderWhat {
    /// From the start to the end of the last clip.
    Song,
    /// Beats of the arrangement.
    Range { from: f64, to: f64 },
    /// One pattern alone, once through, at the tempo that is set at the master.
    Pattern(PatternId),
    /// The same at the tempo that the song has at a beat: where a clip of the pattern begins.
    PatternAt { pattern: PatternId, beat: f64 },
    /// What plays during one clip, on all lanes.
    Clip { lane: LaneId, clip: ClipId },
}

/// Where a render goes.
#[derive(Clone, Debug, PartialEq)]
pub enum RenderTo {
    File(PathBuf),
    /// A new sample of the pool, under this name.
    Sample(String),
}

#[derive(Clone)]
pub enum Deed {
    /// An empty song. What is open is dropped: asking about unsaved changes is the asker's business.
    NewSong,
    OpenSong(PathBuf),
    /// Where it is, or somewhere else from now on. The samples of the pool go along.
    SaveSong(Option<PathBuf>),
    /// A sound file becomes a sample of the pool; with `raw`, any file does. `replace` gives an existing sample
    /// new sound instead; `place` also puts it on a lane as a clip at a beat.
    ImportSound { path: PathBuf, raw: Option<RawFormat>, replace: Option<SampleId>, place: Option<(LaneId, f64)> },
    /// Writes a sample, or a part of it, as a WAV file somewhere.
    ExportSound { sample: SampleId, frames: Option<Range<usize>>, path: PathBuf },
    /// Sound made by an edit becomes a file of the pool. `sample` is the whole record as it shall be (name, root,
    /// loop, slices) except for its file and id; with `replace` it takes that sample's place, otherwise it is new.
    /// One undo step under `label`.
    StoreSound { sound: Arc<SampleData>, sample: Sample, replace: Option<SampleId>, label: String },
    /// A new sampler machine with an instrument number. Its keys play the slices, or the whole sample if it has none.
    ToSampler(SampleId),
    /// One more layer of the sampler with this instrument number, in the same way.
    ToLayer(SampleId, u8),
    /// A new pattern that plays the slices in order at the song's tempo, on a sampler made as above.
    SlicesToPattern(SampleId),
    /// Each slice as a sample of its own.
    SlicesToSamples(SampleId),
    /// Plays a part of a sample through effects, one behind the other, offline, and puts the result in its place.
    /// What rings on after it is kept for up to `tail` seconds; at 0 it is cut.
    Through { sample: SampleId, frames: Range<usize>, chain: Vec<Station>, tail: f64 },
    Render { what: RenderWhat, point: Point, to: RenderTo, tail: f64 },
    /// Starts writing what passes a point into a file of the pool.
    RecordStart(Point),
    /// Ends it; the recording becomes a sample.
    RecordStop,
    /// Puts all boxes of the machine view in order. From then on the layout keeps them so, until one is moved by hand.
    Tidy,
}

/// Carries a deed out. Gives a line for the status bar. `progress` gets 0 to 1 during long work and returns false
/// to give up.
pub fn perform(ws: &mut Workspace, deed: Deed, progress: &mut dyn FnMut(f32) -> bool) -> Result<String, String> {
    match deed {
        Deed::NewSong => {
            song::new(ws);
            Ok("A new song.".to_owned())
        }
        Deed::OpenSong(path) => song::open(ws, &path).map(|opened| opened.line()),
        Deed::SaveSong(path) => song::save(ws, path.as_deref()).map(|saved| saved.line()),
        Deed::ImportSound { path, raw, replace, place } => sounds::import(ws, &path, raw.as_ref(), replace, place, progress),
        Deed::ExportSound { sample, frames, path } => sounds::export(ws, sample, frames, &path),
        Deed::StoreSound { sound, sample, replace, label } => sounds::store(ws, &sound, &sample, replace, &label),
        Deed::ToSampler(sample) => slices::to_instrument(ws, sample).map(|made| made.line(ws.song())),
        Deed::ToLayer(sample, instrument) => slices::to_layer(ws, sample, instrument),
        Deed::SlicesToPattern(sample) => slices::to_pattern(ws, sample, None).map(|made| made.line(ws.song())),
        Deed::SlicesToSamples(sample) => slices::to_samples(ws, sample).map(|made| made.line()),
        Deed::Through { sample, frames, chain, tail } => through::perform(ws, sample, frames, &chain, tail, progress),
        Deed::Render { what, point, to, tail } => render::perform(ws, &what, point, &to, tail, progress),
        Deed::RecordStart(point) => record::start(ws, point),
        Deed::RecordStop => record::stop(ws),
        Deed::Tidy => {
            ws.edit("Put the boxes in order", |song| Ok(song.tidy_up()))?;
            Ok("The boxes are in order.".to_owned())
        }
    }
}

#[cfg(test)]
mod tests;
