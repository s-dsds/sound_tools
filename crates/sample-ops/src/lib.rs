//! What a sample editor does to a sample. No window, no files, no sound card: samples in, samples
//! out, the same every time.
//!
//! Every operation works on a [`Sound`], on the frames of a range (cut to the sound, so any range is
//! safe) and, where it makes sense, on [`Channels`] of choice. Loops and markers follow the edits.
//! Operations that can take long are told a [`Progress`] and leave the sound as it was when it says
//! stop.
//!
//! * [`level`]: gain, normalising, fades, drawn envelopes, DC, inverting, silencing.
//! * [`edit`]: copy, cut, paste, delete, crop, reverse, trim, mono and stereo.
//! * [`rate`]: sample rate, pitch by resampling, bit depth.
//! * [`stretch`]: length without pitch and pitch without length.
//! * [`repair`]: redrawing a click, smoothing, the pencil.
//! * [`clicks`]: finding clicks and repairing them all.
//! * [`find`]: zero crossings, loop ends, loop cross-fades, silences.
//! * [`slices`]: slice points from hits, a grid or a tempo, and cutting at them.
//! * [`measure`]: peak, RMS, loudness, clipping, tempo, root note.
//! * [`apply`]: any effect that works block by block, on a range.

pub mod apply;
pub mod clicks;
pub mod edit;
pub mod find;
pub mod level;
pub mod measure;
pub mod rate;
pub mod repair;
pub mod slices;
pub mod stretch;

mod linear;
mod share;
#[cfg(test)]
mod signals;

pub use sample_kit::{Loop, LoopKind, Marker, Marks};

use sample_kit::SampleData;
use std::fmt;
use std::ops::Range;

/// Told how far a long operation is, from 0 to 1; answering no stops it. `&|_| true` just lets it run.
pub type Progress<'a> = &'a dyn Fn(f64) -> bool;

/// A long operation was stopped by its [`Progress`]. The sound is as it was before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

impl fmt::Display for Cancelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cancelled")
    }
}

impl std::error::Error for Cancelled {}

/// A sample being edited. All channels have the same length.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub channels: Vec<Vec<f32>>,
    pub sample_rate: f64,
    pub marks: Marks,
}

impl Sound {
    /// Channels are cut to the shortest.
    pub fn new(mut channels: Vec<Vec<f32>>, sample_rate: f64) -> Self {
        let frames = channels.iter().map(Vec::len).min().unwrap_or(0);
        channels.iter_mut().for_each(|c| c.truncate(frames));
        let sample_rate = if sample_rate > 0.0 && sample_rate.is_finite() { sample_rate } else { 44_100.0 };
        Self { channels, sample_rate, marks: Marks::default() }
    }

    /// Takes over a loaded sample, without copying it.
    pub fn from_sample(sample: SampleData, marks: Marks) -> Self {
        let sample_rate = sample.sample_rate();
        Self { marks, ..Self::new(sample.into_channels(), sample_rate) }
    }

    /// Hands the sound to whatever plays it, without copying it. The first two channels are kept.
    pub fn into_sample(self) -> (SampleData, Marks) {
        (SampleData::new(self.channels, self.sample_rate), self.marks)
    }

    pub fn frames(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }

    pub fn duration(&self) -> f64 {
        self.frames() as f64 / self.sample_rate
    }

    /// The range of everything.
    pub fn all(&self) -> Range<usize> {
        0..self.frames()
    }

    /// `range` cut to the sound; an inverted range is empty.
    pub fn clamp(&self, range: Range<usize>) -> Range<usize> {
        let start = range.start.min(self.frames());
        start..range.end.clamp(start, self.frames())
    }

    /// The chosen channels over `range`, for reading: what peaks and onsets are made from.
    pub fn view(&self, range: Range<usize>, channels: Channels) -> Vec<&[f32]> {
        let range = self.clamp(range);
        self.channels.iter().enumerate().filter(|(i, _)| channels.has(*i)).map(|(_, c)| &c[range.clone()]).collect()
    }

    /// The same for changing them in place.
    pub fn view_mut(&mut self, range: Range<usize>, channels: Channels) -> impl Iterator<Item = &mut [f32]> {
        let range = self.clamp(range);
        self.channels.iter_mut().enumerate().filter(move |(i, _)| channels.has(*i)).map(move |(_, c)| &mut c[range.clone()])
    }

    /// A sound of the same kind with other samples and no marks.
    pub(crate) fn like(&self, channels: Vec<Vec<f32>>) -> Self {
        Self { channels, sample_rate: self.sample_rate, marks: Marks { root: self.marks.root, ..Marks::default() } }
    }
}

/// Which channels an operation works on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channels(u32);

impl Channels {
    pub const ALL: Self = Self(u32::MAX);
    pub const LEFT: Self = Self(1);
    pub const RIGHT: Self = Self(2);

    /// One channel alone, counted from 0 (up to 31).
    pub fn only(channel: usize) -> Self {
        Self(1u32.checked_shl(channel as u32).unwrap_or(0))
    }

    /// Channels beyond the 32nd belong to `ALL` only.
    pub fn has(self, channel: usize) -> bool {
        self == Self::ALL || (channel < 32 && self.0 >> channel & 1 == 1)
    }
}

/// A level in dB as a factor.
pub fn from_db(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// A factor as a level in dB.
pub fn to_db(factor: f64) -> f64 {
    20.0 * factor.log10()
}

/// The mix of some channels at a frame.
pub(crate) fn mixed(view: &[&[f32]], i: usize) -> f32 {
    view.iter().map(|c| c[i]).sum::<f32>()
}
