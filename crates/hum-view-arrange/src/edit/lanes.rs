//! Lanes, and the tape machine that a lane needs for sound.

use super::*;
use hum_song::{Cable, CableId, CableKind, Machine, MachineId, MachineKind, Pattern, NoteCell, NoteColumn, Column, Shown, Track, Ports};
use std::sync::Arc;

/// An empty lane after this one, or at the end.
pub fn add_lane(song: &mut Song, after: Option<LaneId>) -> LaneId {
    let id = LaneId(song.fresh_id());
    let at = after.and_then(|after| song.lanes.iter().position(|lane| lane.id == after)).map_or(song.lanes.len(), |at| at + 1);
    let name = (1..).map(|n| format!("Lane {n}")).find(|name| song.lanes.iter().all(|lane| lane.name != *name));
    let name = name.expect("numbers do not end");
    let lane = Lane { id, name, muted: false, solo: false, tape: None, clips: Vec::new(), envelopes: Vec::new() };
    song.lanes.insert(at, Arc::new(lane));
    id
}

pub fn remove_lane(song: &mut Song, id: LaneId) -> Done<()> {
    let at = song.lanes.iter().position(|lane| lane.id == id).ok_or("that lane is gone")?;
    song.lanes.remove(at);
    Ok(())
}

pub fn move_lane(song: &mut Song, id: LaneId, by: i32) -> Done<()> {
    let at = song.lanes.iter().position(|lane| lane.id == id).ok_or("that lane is gone")?;
    let to = at as i32 + by;
    if to < 0 || to >= song.lanes.len() as i32 {
        return Err("it is already at the edge".into());
    }
    let lane = song.lanes.remove(at);
    song.lanes.insert(to as usize, lane);
    Ok(())
}

/// The machine that plays the lane's sound clips. Made and wired to the master if there is none.
pub fn tape_for(song: &mut Song, id: LaneId) -> Done<MachineId> {
    let wanted = song.lane(id).ok_or("that lane is gone")?;
    if let Some(tape) = wanted.tape.filter(|tape| song.machine(*tape).is_some()) {
        return Ok(tape);
    }
    let name = format!("Tape {}", wanted.name);
    let (tape, cable, master) = (MachineId(song.fresh_id()), CableId(song.fresh_id()), song.master());
    let (to, place) = (master.id, (master.place.0, master.place.1 - 8));
    let taken = |place: (i32, i32)| song.machines.iter().any(|m| (m.place.0 - place.0).abs() < 14 && (m.place.1 - place.1).abs() < 4);
    let place = (0..).map(|n| (place.0 + n * 16, place.1)).find(|place| !taken(*place)).unwrap_or(place);
    song.machines.push(Arc::new(Machine {
        id: tape,
        name,
        kind: MachineKind::Tape,
        place,
        muted: false,
        bypassed: false,
        ports: Ports { audio_out: vec!["Out".into()], ..Ports::default() },
        params: Vec::new(),
        state: None,
    }));
    let kind = CableKind::Audio { from_port: 0, to_port: 0, gain: 1.0, pan: 0.0 };
    song.cables.push(Cable { id: cable, from: tape, to, muted: false, kind });
    lane(song, id)?.tape = Some(tape);
    Ok(tape)
}

/// An empty pattern of so many beats, with one track for an instrument.
pub fn add_pattern(song: &mut Song, length: f64, instrument: u8) -> PatternId {
    let id = PatternId(song.fresh_id());
    let rows = (length * f64::from(song.lpb.max(1))).round().clamp(1.0, 1024.0) as u32;
    let known = song.instrument(instrument);
    let track = Track {
        name: known.map(|known| known.name.clone()).unwrap_or_default(),
        instrument: known.map_or(0, |known| known.number),
        muted: false,
        collapsed: false,
        columns: vec![Column::Notes(NoteColumn { cells: vec![NoteCell::default(); rows as usize], shown: Shown::default() })],
    };
    let name = format!("Pattern {:02X}", song.patterns.len());
    song.patterns.push(Arc::new(Pattern { id, name, rows, lpb: 0, tracks: vec![track], curves: Vec::new() }));
    id
}
