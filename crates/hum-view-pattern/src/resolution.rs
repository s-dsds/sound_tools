//! Twice as many rows for the same music, and back again.

use hum_song::{Clip, ClipContent, Column, Edit, EditError, NoteCell, ParamCell, PatternId, Song};
use std::sync::Arc;

fn refuse<T>(why: impl Into<String>) -> Edit<T> {
    Err(EditError::BadValue(why.into()))
}

/// Twice the rows and twice the rows in a beat. Every cell stays at its time: a delay of half a row or more
/// becomes the row between.
pub fn double(song: &mut Song, id: PatternId) -> Edit {
    let lpb = song.pattern(id).map(|pattern| song.lpb_of(pattern)).ok_or(EditError::NoPattern(id))?;
    let Some(lpb) = lpb.checked_mul(2) else { return refuse(format!("{lpb} rows in a beat are as many as there can be")) };
    song.edit_pattern(id, |pattern| {
        let old = pattern.clone();
        pattern.clear_all();
        pattern.resize(old.rows.saturating_mul(2))?;
        pattern.lpb = lpb;
        for (track, was) in pattern.tracks.iter_mut().zip(&old.tracks) {
            for (column, was) in track.columns.iter_mut().zip(&was.columns) {
                match (column, was) {
                    (Column::Notes(notes), Column::Notes(was)) => {
                        for (row, cell) in was.cells.iter().enumerate().filter(|(_, cell)| !cell.is_empty()) {
                            let late = usize::from(cell.delay) * 2;
                            notes.cells[row * 2 + late / 256] = NoteCell { delay: (late % 256) as u8, ..*cell };
                        }
                    }
                    (Column::Param(param), Column::Param(was)) => {
                        was.cells.iter().enumerate().for_each(|(row, cell)| param.cells[row * 2] = *cell);
                    }
                    _ => {}
                }
            }
        }
        pattern.curves.iter_mut().flat_map(|curve| &mut curve.points).for_each(|point| point.at *= 2.0);
        Ok(())
    })?;
    move_first_rows(song, id, |row| row * 2);
    Ok(())
}

/// Half the rows and half the rows in a beat, if every cell keeps its time: what stands on a row between goes to
/// the row before it with a delay, unless something is there already.
pub fn halve(song: &mut Song, id: PatternId) -> Edit {
    let lpb = song.pattern(id).map(|pattern| song.lpb_of(pattern)).ok_or(EditError::NoPattern(id))?;
    if lpb % 2 == 1 {
        return refuse(format!("{lpb} rows in a beat cannot be halved"));
    }
    let clips = || song.lanes.iter().flat_map(|lane| &lane.clips);
    if clips().any(|clip| first_row(clip, id).is_some_and(|row| row % 2 == 1)) {
        return refuse("a clip begins on a row that would be gone");
    }
    song.edit_pattern(id, |pattern| {
        if pattern.rows % 2 == 1 {
            return refuse(format!("{} rows cannot be halved", pattern.rows));
        }
        let old = pattern.clone();
        pattern.clear_all();
        pattern.resize(old.rows / 2)?;
        pattern.lpb = lpb / 2;
        for (index, (track, was)) in pattern.tracks.iter_mut().zip(&old.tracks).enumerate() {
            let lost = |row: usize| refuse(format!("row {row:02X} of track {} would be lost", index + 1));
            for (column, was) in track.columns.iter_mut().zip(&was.columns) {
                match (column, was) {
                    (Column::Notes(notes), Column::Notes(was)) => {
                        for (row, cell) in was.cells.iter().enumerate().filter(|(_, cell)| !cell.is_empty()) {
                            let late = usize::from(cell.delay) + 256 * (row % 2);
                            if late % 2 == 1 || !notes.cells[row / 2].is_empty() {
                                return lost(row);
                            }
                            notes.cells[row / 2] = NoteCell { delay: (late / 2) as u8, ..*cell };
                        }
                    }
                    (Column::Param(param), Column::Param(was)) => {
                        for (row, cell) in was.cells.iter().enumerate().filter(|(_, cell)| **cell != ParamCell::default()) {
                            if row % 2 == 1 {
                                return lost(row);
                            }
                            param.cells[row / 2] = *cell;
                        }
                    }
                    _ => {}
                }
            }
        }
        pattern.curves.iter_mut().flat_map(|curve| &mut curve.points).for_each(|point| point.at /= 2.0);
        Ok(())
    })?;
    move_first_rows(song, id, |row| row / 2);
    Ok(())
}

fn first_row(clip: &Clip, id: PatternId) -> Option<u32> {
    match clip.content {
        ClipContent::Pattern { pattern, first_row } if pattern == id && first_row > 0 => Some(first_row),
        _ => None,
    }
}

/// Clips that begin inside the pattern go on beginning at the same music.
fn move_first_rows(song: &mut Song, id: PatternId, to: impl Fn(u32) -> u32) {
    for lane in song.lanes.iter_mut().filter(|lane| lane.clips.iter().any(|clip| first_row(clip, id).is_some())) {
        for clip in Arc::make_mut(lane).clips.iter_mut() {
            if let (Some(row), ClipContent::Pattern { first_row, .. }) = (first_row(clip, id), &mut clip.content) {
                *first_row = to(row);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::{Builder, TextForm, TrackSpec};

    fn song(text: &str) -> (Song, PatternId) {
        let mut b = Builder::new("Resolution", 120.0);
        let bass = b.synth("Bass", &["Cutoff"]);
        let number = b.instrument(bass);
        let id = b.pattern("A", 8, &[TrackSpec::notes("Bass", number, 1).value(bass, 0)], text);
        b.play(id, 0.0);
        (b.build(), id)
    }

    fn text(song: &Song, id: PatternId) -> String {
        song.pattern(id).unwrap().to_text(TextForm::Sparse)
    }

    #[test]
    fn doubling_spreads_the_cells_and_keeps_their_times() {
        let (mut song, id) = song("00: C-5 01 7F\n01: D-5 .. .. .. 80\n02: E-5 .. .. .. 20  40~\n04: ...  80");
        let beats = song.pattern_beats(song.pattern(id).unwrap());
        double(&mut song, id).unwrap();
        assert_eq!(text(&song, id), "00: C-5 01 7F\n03: D-5\n04: E-5 .. .. .. 40  40~\n08: ...  80\n");
        let pattern = song.pattern(id).unwrap();
        assert_eq!((pattern.rows, pattern.lpb), (16, 8));
        assert_eq!(song.pattern_beats(pattern), beats);
    }

    #[test]
    fn halving_takes_back_what_doubling_did() {
        let (mut song, id) = song("00: C-5 01 7F\n01: D-5 .. .. .. 80\n02: E-5 .. .. .. 20  40~\n04: ...  80");
        let before = song.clone();
        double(&mut song, id).unwrap();
        halve(&mut song, id).unwrap();
        assert_eq!(text(&song, id), text(&before, id));
    }

    #[test]
    fn halving_refuses_when_something_would_be_lost_and_says_where() {
        let (mut song, id) = song("02: C-5\n03: D-5");
        let before = song.clone();
        assert_eq!(halve(&mut song, id).unwrap_err().to_string(), "row 03 of track 1 would be lost");
        assert_eq!(song, before);
    }

    #[test]
    fn a_clip_that_begins_inside_the_pattern_still_begins_at_the_same_music() {
        let (mut song, id) = song("04: C-5");
        let lane = song.lanes[0].id;
        let clip = song.add_clip(lane, 8.0, 1.0, ClipContent::Pattern { pattern: id, first_row: 4 }).unwrap();
        double(&mut song, id).unwrap();
        assert!(matches!(song.clip(clip).unwrap().1.content, ClipContent::Pattern { first_row: 8, .. }));
        halve(&mut song, id).unwrap();
        assert!(matches!(song.clip(clip).unwrap().1.content, ClipContent::Pattern { first_row: 4, .. }));
    }
}
