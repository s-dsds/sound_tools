//! Which row of a pattern plays, worked out from the engine's status and the song's clips.

use hum_link::Status;
use hum_song::{Clip, ClipContent, LaneId, Pattern, PatternId, Song};

/// A beat that is a hair before a row belongs to that row.
const HAIR: f64 = 1e-6;

/// The row of `pattern` at a beat of a clip that plays it, with the way into the row as its fraction.
fn row_in(song: &Song, pattern: &Pattern, clip: &Clip, first_row: u32, beat: f64) -> f64 {
    let rows = (beat - clip.start).max(0.0) * f64::from(song.lpb_of(pattern));
    let row = (f64::from(first_row) + rows).rem_euclid(f64::from(pattern.rows.max(1)));
    // The end of the last row is the start of the first one.
    if row + HAIR >= f64::from(pattern.rows) { 0.0 } else { row }
}

/// The row at a beat of the song, where a pattern is heard there. `lane` is asked first if several play it.
pub fn row_at(song: &Song, id: PatternId, beat: f64, lane: Option<LaneId>) -> Option<f64> {
    let pattern = song.pattern(id)?;
    let rows = song.clips_at(beat + HAIR).into_iter().filter_map(|(on, clip)| match clip.content {
        ClipContent::Pattern { pattern: of, first_row } if of == id => Some((on, row_in(song, pattern, clip, first_row, beat))),
        _ => None,
    });
    // The first one wins among equals.
    rows.min_by_key(|(on, _)| Some(*on) != lane).map(|(_, row)| row)
}

/// The row of a pattern that plays by itself, at a beat from its top. It goes round.
pub fn row_alone(song: &Song, id: PatternId, beat: f64) -> Option<f64> {
    let pattern = song.pattern(id)?;
    let rows = f64::from(pattern.rows.max(1));
    let row = (beat * f64::from(song.lpb_of(pattern))).rem_euclid(rows);
    Some(if row + HAIR >= rows { 0.0 } else { row })
}

/// The row of a pattern that plays now, if it does.
pub fn row_now(song: &Song, status: &Status, id: PatternId, lane: Option<LaneId>) -> Option<f64> {
    if !status.playing {
        return None;
    }
    match status.pattern {
        Some((auditioned, row)) => (auditioned == id).then_some(row),
        None => row_at(song, id, status.beat, lane),
    }
}

/// The lane on which a pattern is heard at a beat.
pub fn lane_of(song: &Song, id: PatternId, beat: f64) -> Option<LaneId> {
    let plays = |clip: &Clip| matches!(clip.content, ClipContent::Pattern { pattern, .. } if pattern == id);
    song.clips_at(beat + HAIR).into_iter().find(|(_, clip)| plays(clip)).map(|(lane, _)| lane)
}

/// The pattern that a lane plays at a beat.
pub fn pattern_on(song: &Song, lane: LaneId, beat: f64) -> Option<PatternId> {
    song.clips_at(beat + HAIR).into_iter().filter(|(on, _)| *on == lane).find_map(|(_, clip)| match clip.content {
        ClipContent::Pattern { pattern, .. } => Some(pattern),
        _ => None,
    })
}

/// The lanes that play a pattern at a beat, each with it.
pub fn heard(song: &Song, beat: f64) -> impl Iterator<Item = (LaneId, PatternId)> + '_ {
    song.clips_at(beat + HAIR).into_iter().filter_map(|(lane, clip)| match clip.content {
        ClipContent::Pattern { pattern, .. } => Some((lane, pattern)),
        _ => None,
    })
}

/// The first of them; `lane` is asked before all others.
pub fn first_heard(song: &Song, beat: f64, lane: Option<LaneId>) -> Option<(LaneId, PatternId)> {
    heard(song, beat).min_by_key(|(on, _)| Some(*on) != lane)
}

/// A row and how late in it, in 256ths.
pub fn row_and_delay(row: f64) -> (u32, u8) {
    let late = (row + HAIR).max(0.0);
    (late as u32, ((late.fract()) * 256.0) as u8)
}

/// By how many beats the second pattern is ahead of the first where both are heard at once: that is what stands
/// side by side. None if no clips of theirs meet.
pub fn ahead(song: &Song, first: PatternId, second: PatternId) -> Option<f64> {
    let clips = |id: PatternId| {
        let lpb = song.pattern(id).map_or(1, |pattern| song.lpb_of(pattern));
        let all = song.lanes.iter().flat_map(|lane| &lane.clips).filter(|clip| !clip.muted);
        all.filter_map(move |clip| match clip.content {
            // The beat at which row 0 would have been.
            ClipContent::Pattern { pattern, first_row } if pattern == id => {
                Some((clip.start, clip.end(), clip.start - f64::from(first_row) / f64::from(lpb)))
            }
            _ => None,
        })
    };
    let others: Vec<_> = clips(second).collect();
    clips(first).find_map(|(start, end, top)| {
        let meets = |(other_start, other_end, _): &&(f64, f64, f64)| *other_start < end - HAIR && *other_end > start + HAIR;
        others.iter().find(meets).map(|(_, _, other_top)| top - other_top)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::{Builder, TrackSpec};

    fn song() -> (Song, PatternId, PatternId) {
        let mut b = Builder::new("Playing", 120.0);
        let track = [TrackSpec::notes("Drums", 0, 1)];
        let a = b.pattern("A", 16, &track, "");
        let bass = b.pattern("B", 32, &track, "");
        let (one, two) = (b.lane("One"), b.lane("Two"));
        b.clip(one, a, 0.0);
        b.clip(one, a, 8.0);
        b.clip(two, bass, 4.0);
        (b.build(), a, bass)
    }

    #[test]
    fn the_row_of_the_song_is_that_of_the_clip_under_the_beat() {
        let (song, a, bass) = song();
        assert_eq!(row_at(&song, a, 1.5, None), Some(6.0));
        assert_eq!(row_at(&song, a, 4.0, None), None);
        assert_eq!(row_at(&song, a, 8.25, None), Some(1.0));
        assert_eq!(row_at(&song, bass, 8.25, None), Some(17.0));
        assert_eq!(row_at(&song, bass, 7.9999999999, None).map(row_and_delay), Some((16, 0)));
    }

    #[test]
    fn a_clip_that_begins_inside_the_pattern_or_outlasts_it_goes_round() {
        let (mut song, a, _) = song();
        let lane = song.lanes[0].id;
        let clip = song.add_clip(lane, 20.0, 8.0, ClipContent::Pattern { pattern: a, first_row: 12 }).unwrap();
        assert_eq!(row_at(&song, a, 20.0, None), Some(12.0));
        assert_eq!(row_at(&song, a, 21.0, None), Some(0.0));
        assert_eq!(row_at(&song, a, 25.5, None), Some(2.0));
        song.clip_mut(clip).unwrap().muted = true;
        assert_eq!(row_at(&song, a, 20.0, None), None, "a muted clip plays nothing");
    }

    #[test]
    fn a_row_is_told_apart_from_the_way_into_it() {
        assert_eq!(row_and_delay(6.0), (6, 0));
        assert_eq!(row_and_delay(6.5), (6, 0x80));
        assert_eq!(row_and_delay(6.999), (6, 0xFF));
        assert_eq!(row_and_delay(5.9999999), (6, 0));
    }

    #[test]
    fn patterns_side_by_side_are_shifted_as_their_clips_are() {
        let (song, a, bass) = song();
        assert_eq!(ahead(&song, a, bass), Some(4.0), "A begins at beat 8, when B is four beats old");
        assert_eq!(ahead(&song, bass, a), Some(-4.0));
    }
}
