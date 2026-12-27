//! Placing, moving, trimming, splitting and copying clips.

use super::*;
use hum_song::SampleId;

/// A copied clip: where it was, counted from the first lane and the earliest beat of all that were copied.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub lane: usize,
    pub at: f64,
    pub clip: Clip,
}

/// Puts a pattern on a lane as a tracker does: it takes the place of what begins within `cell` beats there, ends
/// what still plays, and lasts for its own length or until the next clip. With `length` it lasts that long.
pub fn place_pattern(song: &mut Song, at: LaneId, beat: f64, cell: f64, pattern: PatternId, length: Option<f64>) -> Done<ClipId> {
    let own = pattern_beats(song, pattern).ok_or("that pattern is gone")?;
    let span = length.unwrap_or(own);
    let id = ClipId(song.fresh_id());
    let lane = lane(song, at)?;
    let taken = beat + length.unwrap_or(cell).max(LEAST);
    lane.clips.retain(|clip| clip.start < beat - SAME || clip.start >= taken - SAME);
    for clip in lane.clips.iter_mut().filter(|clip| clip.start < beat && end(clip) > beat) {
        clip.length = beat - clip.start;
    }
    let next = lane.clips.iter().map(|clip| clip.start).filter(|start| *start > beat).fold(f64::MAX, f64::min);
    let content = ClipContent::Pattern { pattern, first_row: 0 };
    lane.clips.push(Clip { id, start: beat, length: span.min(next - beat), muted: false, content });
    Ok(id)
}

/// Puts a whole sample of the pool on a lane. The lane gets a tape machine if it has none.
pub fn place_sample(song: &mut Song, at: LaneId, beat: f64, sample: SampleId) -> Done<ClipId> {
    let audio = AudioClip { sample, offset: 0.0, gain: 1.0, fade_in: 0.0, fade_out: 0.0, pitch: 0.0, reverse: false };
    let length = sample_seconds(song, &audio).ok_or("that sample is gone")?;
    let length = beats(song, length).max(LEAST);
    tape_for(song, at)?;
    let id = ClipId(song.fresh_id());
    lane(song, at)?.clips.push(Clip { id, start: beat, length, muted: false, content: ClipContent::Audio(audio) });
    Ok(id)
}

pub fn remove_clips(song: &mut Song, ids: &[ClipId]) -> Done<()> {
    for at in lanes_of(song, ids)? {
        lane(song, at)?.clips.retain(|clip| !ids.contains(&clip.id));
    }
    Ok(())
}

/// The lanes that hold any of these clips.
fn lanes_of(song: &Song, ids: &[ClipId]) -> Done<Vec<LaneId>> {
    let holds = |lane: &Lane| lane.clips.iter().any(|clip| ids.contains(&clip.id));
    let lanes: Vec<LaneId> = song.lanes.iter().filter(|lane| holds(lane)).map(|lane| lane.id).collect();
    if lanes.is_empty() { Err("there is no clip here".into()) } else { Ok(lanes) }
}

/// Moves clips in time and across lanes, all by the same way and never out of the song. Gives the way they went.
pub fn move_clips(song: &mut Song, ids: &[ClipId], by: f64, lanes: i32) -> Done<(f64, i32)> {
    let found: Vec<(usize, f64)> = ids.iter().filter_map(|id| find_clip(song, *id)).map(|(at, clip)| (at, clip.start)).collect();
    let earliest = found.iter().map(|(_, start)| *start).fold(f64::MAX, f64::min);
    let (Some(first), Some(last)) = (found.iter().map(|f| f.0 as i32).min(), found.iter().map(|f| f.0 as i32).max()) else {
        return Err("there is no clip here".into());
    };
    let by = by.max(-earliest);
    let lanes = lanes.clamp(-first, song.lanes.len() as i32 - 1 - last);
    let mut moved = Vec::new();
    for at in lanes_of(song, ids)? {
        let index = song.lanes.iter().position(|lane| lane.id == at).unwrap_or(0) as i32;
        let clips = &mut lane(song, at)?.clips;
        for clip in clips.iter_mut().filter(|clip| ids.contains(&clip.id)) {
            clip.start += by;
        }
        if lanes != 0 {
            let to = (index + lanes) as usize;
            moved.extend(clips.extract_if(.., |clip| ids.contains(&clip.id)).map(|clip| (to, clip)));
        }
    }
    for (to, clip) in moved {
        put(song, to, clip)?;
    }
    Ok((by, lanes))
}

/// Puts a finished clip on a lane by the lane's place. Sound needs a tape machine there.
fn put(song: &mut Song, at: usize, clip: Clip) -> Done<()> {
    let id = song.lanes.get(at).map(|lane| lane.id).ok_or("there is no lane there")?;
    if matches!(clip.content, ClipContent::Audio(_)) {
        tape_for(song, id)?;
    }
    lane(song, id)?.clips.push(clip);
    Ok(())
}

pub fn copy_clips(song: &Song, ids: &[ClipId]) -> Vec<Held> {
    let found: Vec<(usize, &Clip)> = ids.iter().filter_map(|id| find_clip(song, *id)).collect();
    let lane = found.iter().map(|(at, _)| *at).min().unwrap_or(0);
    let beat = found.iter().map(|(_, clip)| clip.start).fold(f64::MAX, f64::min);
    found.iter().map(|(at, clip)| Held { lane: at - lane, at: clip.start - beat, clip: (*clip).clone() }).collect()
}

/// Puts copied clips down with their first lane and beat here, in the place of what is there. Lanes are added if
/// there are too few.
pub fn paste_clips(song: &mut Song, at: LaneId, beat: f64, held: &[Held]) -> Done<Vec<ClipId>> {
    let first = song.lanes.iter().position(|lane| lane.id == at).ok_or("that lane is gone")?;
    let there = |held: &&Held| match &held.clip.content {
        ClipContent::Pattern { pattern, .. } => song.pattern(*pattern).is_some(),
        ClipContent::Audio(audio) => song.sample(audio.sample).is_some(),
    };
    let held: Vec<&Held> = held.iter().filter(there).collect();
    let Some(last) = held.iter().map(|held| first + held.lane).max() else {
        return Err("nothing to put down".into());
    };
    while song.lanes.len() <= last {
        add_lane(song, None);
    }
    for Held { lane, at, clip } in &held {
        clear_span(song, first + lane, beat + at, beat + at + clip.length)?;
    }
    let mut ids = Vec::new();
    for Held { lane, at, clip } in held {
        let id = ClipId(song.fresh_id());
        put(song, first + lane, Clip { id, start: beat + at, ..clip.clone() })?;
        ids.push(id);
    }
    Ok(ids)
}

/// Makes a stretch of a lane empty: clips inside are gone, clips that reach into it are cut at its edges.
fn clear_span(song: &mut Song, lane: usize, from: f64, to: f64) -> Done<()> {
    let clips = &song.lanes.get(lane).ok_or("there is no lane there")?.clips;
    let touched: Vec<(ClipId, f64, f64)> = clips
        .iter()
        .filter(|clip| clip.start < to - SAME && end(clip) > from + SAME)
        .map(|clip| (clip.id, clip.start, end(clip)))
        .collect();
    for (id, start, end) in touched {
        let (sticks_out_before, sticks_out_after) = (start < from - LEAST, end > to + LEAST);
        let after = match (sticks_out_before, sticks_out_after) {
            (true, true) => split_clips(song, &[id], from)?.first().copied(),
            (false, true) => Some(id),
            _ => None,
        };
        if let Some(after) = after {
            let start = find_clip(song, after).map_or(to, |(_, clip)| clip.start);
            move_starts(song, &[after], to - start)?;
        }
        if sticks_out_before && !sticks_out_after {
            move_ends(song, &[id], from - end)?;
        }
        if !sticks_out_before && !sticks_out_after {
            remove_clips(song, &[id])?;
        }
    }
    Ok(())
}

/// Copies clips to a place later by so many beats, on the same lanes.
pub fn duplicate_clips(song: &mut Song, ids: &[ClipId], by: f64) -> Done<Vec<ClipId>> {
    let held = copy_clips(song, ids);
    let first = ids.iter().filter_map(|id| find_clip(song, *id)).map(|(at, clip)| (at, clip.start));
    let (lane, beat) = first.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1))).ok_or("there is no clip here")?;
    paste_clips(song, song.lanes[lane].id, beat + by, &held)
}

/// Moves the ends of clips. A pattern goes on repeating, sound stops where its sample does.
pub fn move_ends(song: &mut Song, ids: &[ClipId], by: f64) -> Done<()> {
    each(song, ids, |song, clip| {
        let mut length = (clip.length + by).max(LEAST);
        if let ClipContent::Audio(audio) = &mut clip.content {
            let (rate, second) = (speed(audio), beats(song, 1.0));
            let whole = sample_seconds(song, audio).unwrap_or(f64::MAX);
            if audio.reverse {
                // Backwards the end of the clip is the beginning of the piece.
                let played = clip.length / second * rate;
                length = length.min((audio.offset + played) / rate * second);
                audio.offset = (audio.offset + played - length / second * rate).max(0.0);
            } else if by > 0.0 {
                length = length.min(((whole - audio.offset) / rate * second).max(clip.length));
            }
        }
        clip.length = length;
        Ok(())
    })
}

/// Moves the beginnings of clips while what they play stays where it is in time.
pub fn move_starts(song: &mut Song, ids: &[ClipId], by: f64) -> Done<()> {
    each(song, ids, |song, clip| {
        let mut by = by.max(-clip.start).min(clip.length - LEAST);
        match &mut clip.content {
            ClipContent::Pattern { pattern, first_row } => {
                let pattern = song.pattern(*pattern).ok_or("that pattern is gone")?;
                let (lpb, rows) = (f64::from(song.lpb_of(pattern)), i64::from(pattern.rows.max(1)));
                // A pattern can only begin with a whole row.
                let moved = (by * lpb).round();
                by = (moved / lpb).min(clip.length - LEAST);
                *first_row = (i64::from(*first_row) + moved as i64).rem_euclid(rows) as u32;
            }
            ClipContent::Audio(audio) => {
                let (rate, second) = (speed(audio), beats(song, 1.0));
                if audio.reverse {
                    let whole = sample_seconds(song, audio).unwrap_or(f64::MAX);
                    let room = whole - audio.offset - clip.length / second * rate;
                    by = by.max(-(room.max(0.0) / rate * second));
                } else {
                    by = by.max(-audio.offset / rate * second);
                    audio.offset = (audio.offset + by / second * rate).max(0.0);
                }
            }
        }
        clip.start += by;
        clip.length -= by;
        Ok(())
    })
}

/// Changes clips one by one with the song at hand to read.
pub fn each(song: &mut Song, ids: &[ClipId], change: impl Fn(&Song, &mut Clip) -> Done<()>) -> Done<()> {
    lanes_of(song, ids)?;
    let before = song.clone();
    for id in ids {
        if let Ok(clip) = clip_mut(song, *id) {
            change(&before, clip)?;
            keep_fades(&before, clip);
        }
    }
    Ok(())
}

/// Fades never reach past each other or the clip.
fn keep_fades(song: &Song, clip: &mut Clip) {
    let whole = seconds(song, clip.length);
    if let ClipContent::Audio(audio) = &mut clip.content {
        audio.fade_in = audio.fade_in.clamp(0.0, whole);
        audio.fade_out = audio.fade_out.clamp(0.0, whole - audio.fade_in);
    }
}

/// Cuts every one of these clips that plays at `beat` in two. Gives the later halves.
pub fn split_clips(song: &mut Song, ids: &[ClipId], beat: f64) -> Done<Vec<ClipId>> {
    let mut halves = Vec::new();
    for id in ids {
        let Some((at, clip)) = find_clip(song, *id) else { continue };
        let mut beat = beat;
        if let ClipContent::Pattern { pattern, .. } = clip.content {
            let lpb = song.pattern(pattern).map_or(4.0, |pattern| f64::from(song.lpb_of(pattern)));
            beat = clip.start + ((beat - clip.start) * lpb).round() / lpb;
        }
        let (into, left) = (beat - clip.start, end(clip) - beat);
        if into < LEAST || left < LEAST {
            continue;
        }
        let mut later = clip.clone();
        later.id = ClipId(song.fresh_id());
        halves.push(later.id);
        put(song, at, later)?;
        each(song, &[*id], |_, clip| Ok(without_fade(clip, false)))?;
        each(song, &halves[halves.len() - 1..], |_, clip| Ok(without_fade(clip, true)))?;
        move_ends(song, &[*id], -left)?;
        move_starts(song, &halves[halves.len() - 1..], into)?;
    }
    if halves.is_empty() { Err("no clip plays across the cursor".into()) } else { Ok(halves) }
}

fn without_fade(clip: &mut Clip, into: bool) {
    if let ClipContent::Audio(audio) = &mut clip.content {
        *(if into { &mut audio.fade_in } else { &mut audio.fade_out }) = 0.0;
    }
}

/// Mutes them all, or if all are muted wakes them.
pub fn toggle_mute(song: &mut Song, ids: &[ClipId]) -> Done<bool> {
    let mute = ids.iter().filter_map(|id| find_clip(song, *id)).any(|(_, clip)| !clip.muted);
    each(song, ids, |_, clip| {
        clip.muted = mute;
        Ok(())
    })?;
    Ok(mute)
}

/// Changes the sound clips among these.
pub fn each_sound(song: &mut Song, ids: &[ClipId], change: impl Fn(&Song, &mut AudioClip, f64)) -> Done<()> {
    let sounds = |id: &ClipId| find_clip(song, *id).is_some_and(|(_, clip)| matches!(clip.content, ClipContent::Audio(_)));
    let ids: Vec<ClipId> = ids.iter().copied().filter(sounds).collect();
    if ids.is_empty() {
        return Err("there is no sound clip here".into());
    }
    each(song, &ids, |song, clip| {
        let length = seconds(song, clip.length);
        if let ClipContent::Audio(audio) = &mut clip.content {
            change(song, audio, length);
        }
        Ok(())
    })
}
