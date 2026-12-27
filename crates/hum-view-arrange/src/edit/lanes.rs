//! Lanes, and patterns made for them.

use super::*;
use hum_song::TrackSpec;

/// An empty lane after this one, or at the end.
pub fn add_lane(song: &mut Song, after: Option<LaneId>) -> LaneId {
    let at = after.and_then(|after| song.lanes.iter().position(|lane| lane.id == after)).map_or(song.lanes.len(), |at| at + 1);
    let name = (1..).map(|n| format!("Lane {n}")).find(|name| song.lanes.iter().all(|lane| lane.name != *name));
    let name = name.expect("numbers do not end");
    let id = song.add_lane(&name);
    song.move_lane(id, at).expect("it is one of the places there are");
    id
}

pub fn remove_lane(song: &mut Song, id: LaneId) -> Done<()> {
    Ok(song.remove_lane(id)?)
}

pub fn move_lane(song: &mut Song, id: LaneId, by: i32) -> Done<()> {
    let at = song.lanes.iter().position(|lane| lane.id == id).ok_or("that lane is gone")?;
    let to = at as i32 + by;
    if to < 0 || to >= song.lanes.len() as i32 {
        return Err("it is already at the edge".into());
    }
    Ok(song.move_lane(id, to as usize)?)
}

/// An empty pattern of so many beats, with one track for an instrument.
pub fn add_pattern(song: &mut Song, length: f64, instrument: u8) -> Done<PatternId> {
    let rows = (length * f64::from(song.lpb.max(1))).round().clamp(1.0, 1024.0) as u32;
    let known = song.instrument(instrument);
    let track = TrackSpec::notes(known.map_or("", |known| &known.name), known.map_or(0, |known| known.number), 1);
    let name = format!("Pattern {:02X}", song.patterns.len());
    Ok(song.add_pattern(&name, rows, &[track])?)
}
