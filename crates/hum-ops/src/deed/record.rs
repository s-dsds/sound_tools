//! Recording what passes a place of the song into the pool.

use super::render::{new_sample, point_name};
use crate::pool::{self, free_file, folder};
use crate::Workspace;
use hum_link::Point;

const LANE: &str = "Recordings";

pub(super) fn start(ws: &mut Workspace, point: Point) -> Result<String, String> {
    if ws.link().status().recording.is_some() {
        return Err("A recording is running already: stop it first.".to_owned());
    }
    let name = point_name(ws.song(), point);
    let file = free_file(&folder(ws)?, &format!("{name} take"), "wav");
    ws.link().record_start(point, &file).map_err(|why| format!("Cannot record: {why}."))?;
    Ok(format!("Recording {name}."))
}

/// The recording becomes a sample. If the song was playing it also lies on a lane where it was made, but muted: it
/// comes from this very song and would be heard twice. One undo step takes both away.
pub(super) fn stop(ws: &mut Workspace) -> Result<String, String> {
    let point = ws.link().status().recording.map(|(point, _)| point).ok_or("No recording is running.")?;
    let name = point_name(ws.song(), point);
    let recorded = ws.link().record_stop().map_err(|why| format!("The recording failed: {why}."))?;
    if recorded.frames == 0 {
        return Err("The recording is empty.".to_owned());
    }
    let sound = pool::read_file(&recorded.file)?;
    let sample = hum_song::Sample { file: pool::text_of(&recorded.file)?, ..new_sample(&format!("{name} take")) };
    let sample = pool::record(&sample, &sound);
    let (name, place) = ws.edit("Record", |song| {
        let id = pool::add_sample(song, sample);
        let name = song.sample(id).map(|sample| sample.name.clone()).unwrap_or_default();
        let Some(beat) = recorded.started_at else { return Ok((name, None)) };
        let there = song.lanes.iter().find(|lane| lane.name == LANE).map(|lane| lane.id);
        let lane = there.unwrap_or_else(|| song.add_lane(LANE));
        let clip = song.add_audio_clip(lane, id, beat.max(0.0))?;
        song.clip_mut(clip).ok_or("The clip is gone.")?.muted = true;
        Ok((name, Some(beat)))
    })?;
    let place = place.map(|beat| format!("; it lies muted on lane \"{LANE}\" at beat {beat:.2}"));
    Ok(format!("Recorded {:.1} s as sample \"{name}\"{}.", sound.duration(), place.unwrap_or_default()))
}
