//! Changes of the arrangement, as plain functions on a song. Both orientations, the keys and the mouse use these,
//! so that the same wish gives the same song.

mod clips;
mod curves;
mod lanes;
mod time;

pub use clips::*;
pub use curves::*;
pub use lanes::*;
pub use time::*;

use hum_song::{AudioClip, Clip, ClipContent, ClipId, Lane, LaneId, PatternId, Song};

pub type Done<T> = Result<T, String>;

/// Beats closer than this are the same place.
pub const SAME: f64 = 1e-6;
/// The shortest clip there is, in beats.
pub const LEAST: f64 = 1.0 / 96.0;

pub fn lane<'a>(song: &'a mut Song, id: LaneId) -> Done<&'a mut Lane> {
    song.lane_mut(id).ok_or_else(|| "that lane is gone".into())
}

/// The lane's place in the song and the clip.
pub fn find_clip(song: &Song, id: ClipId) -> Option<(usize, &Clip)> {
    song.lanes.iter().enumerate().find_map(|(at, lane)| Some((at, lane.clips.iter().find(|clip| clip.id == id)?)))
}

pub fn clip_mut(song: &mut Song, id: ClipId) -> Done<&mut Clip> {
    let lane = find_clip(song, id).map(|(at, _)| song.lanes[at].id).ok_or("that clip is gone")?;
    self::lane(song, lane)?.clips.iter_mut().find(|clip| clip.id == id).ok_or_else(|| "that clip is gone".into())
}

pub fn end(clip: &Clip) -> f64 {
    clip.start + clip.length
}

/// Where the last clip ends.
pub fn song_end(song: &Song) -> f64 {
    song.lanes.iter().flat_map(|lane| &lane.clips).map(end).fold(0.0, f64::max)
}

pub fn bar(song: &Song) -> f64 {
    f64::from(song.beats_per_bar.max(1))
}

/// Seconds that so many beats take at the tempo the song starts with.
pub fn seconds(song: &Song, beats: f64) -> f64 {
    beats * 60.0 / song.tempo().max(1.0)
}

pub fn beats(song: &Song, seconds: f64) -> f64 {
    seconds * song.tempo().max(1.0) / 60.0
}

/// How many times faster than recorded an audio clip runs.
pub fn speed(audio: &AudioClip) -> f64 {
    2f64.powf(f64::from(audio.pitch) / 12.0)
}

/// Seconds of its sample.
pub fn sample_seconds(song: &Song, audio: &AudioClip) -> Option<f64> {
    song.sample(audio.sample).map(|sample| sample.frames as f64 / f64::from(sample.rate.max(1)))
}

/// The length of one pass of a pattern in beats.
pub fn pattern_beats(song: &Song, id: PatternId) -> Option<f64> {
    song.pattern(id).map(|pattern| f64::from(pattern.rows.max(1)) / f64::from(song.lpb_of(pattern)))
}

/// The number a pattern is called by: its place in the song's list.
pub fn pattern_number(song: &Song, id: PatternId) -> Option<usize> {
    song.patterns.iter().position(|pattern| pattern.id == id)
}

/// The length a clip has by itself: its pattern once through, or what its sample holds from the offset on.
pub fn own_length(song: &Song, clip: &Clip) -> Option<f64> {
    match &clip.content {
        ClipContent::Pattern { pattern, .. } => pattern_beats(song, *pattern),
        ClipContent::Audio(audio) => {
            let left = sample_seconds(song, audio)? - if audio.reverse { 0.0 } else { audio.offset };
            Some(beats(song, left / speed(audio)).max(LEAST))
        }
    }
}
