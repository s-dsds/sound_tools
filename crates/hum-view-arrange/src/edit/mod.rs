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

pub fn bar(song: &Song) -> f64 {
    f64::from(song.beats_per_bar.max(1))
}

/// Seconds that so many beats take from a place on, as the tempo is there; negative for beats before it.
pub fn seconds(song: &Song, from: f64, beats: f64) -> f64 {
    song.seconds_between(from, from + beats)
}

/// The beats that take so many seconds from a place on: the other way round.
pub fn beats(song: &Song, from: f64, seconds: f64) -> f64 {
    let mut beats = seconds * song.tempo_at(from) / 60.0;
    // At a steady tempo this is it already; under a tempo envelope each round comes closer.
    for _ in 0..40 {
        let off = seconds - self::seconds(song, from, beats);
        if off.abs() < 1e-9 {
            break;
        }
        beats += off * song.tempo_at(from + beats) / 60.0;
    }
    beats
}

/// Seconds of a clip.
pub fn lasts(song: &Song, clip: &Clip) -> f64 {
    seconds(song, clip.start, clip.length)
}

/// Turns the piece of the sample that a clip plays round. Backwards the offset counts from the sample's end.
pub fn turn(song: &Song, audio: &mut AudioClip, lasts: f64) {
    let whole = sample_seconds(song, audio).unwrap_or(0.0);
    audio.offset = (whole - audio.offset - lasts * audio.speed()).max(0.0);
    audio.reverse = !audio.reverse;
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
            let left = sample_seconds(song, audio)? - audio.offset;
            Some(beats(song, clip.start, left / audio.speed()).max(LEAST))
        }
    }
}
