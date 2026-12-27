//! Making room in time, and taking time out.

use super::*;
use hum_song::Marker;

/// What begins at `at` or later goes later by `length`: on one lane, or on all with the markers and the loop.
pub fn insert_time(song: &mut Song, only: Option<LaneId>, at: f64, length: f64) -> Done<()> {
    let late = |beat: &mut f64| {
        if *beat >= at - SAME {
            *beat += length;
        }
    };
    for lane in lanes_mut(song, only)? {
        lane.clips.iter_mut().for_each(|clip| late(&mut clip.start));
        lane.envelopes.iter_mut().flat_map(|envelope| &mut envelope.points).for_each(|point| late(&mut point.at));
    }
    if only.is_none() {
        song.markers.iter_mut().for_each(|marker| late(&mut marker.at));
        late(&mut song.loop_start);
        if song.loop_end > at + SAME {
            song.loop_end += length;
        }
    }
    Ok(())
}

/// Takes a stretch out. What begins in it is gone, what plays into it gets shorter, what comes later moves up.
pub fn remove_time(song: &mut Song, only: Option<LaneId>, at: f64, length: f64) -> Done<()> {
    let after = at + length;
    let inside = |beat: f64| beat >= at - SAME && beat < after - SAME;
    let up = |beat: f64| if beat >= after - SAME { beat - length } else { beat.min(at) };
    let mut shorter = Vec::new();
    for lane in lanes_mut(song, only)? {
        lane.clips.retain(|clip| !inside(clip.start));
        for clip in &mut lane.clips {
            let end = up(end(clip));
            if clip.start < at && end - clip.start < clip.length - SAME {
                shorter.push(clip.id);
            }
            clip.start = if clip.start < at { clip.start } else { up(clip.start) };
            clip.length = (end - clip.start).max(LEAST);
        }
        for envelope in &mut lane.envelopes {
            envelope.points.retain(|point| !inside(point.at));
            envelope.points.iter_mut().filter(|point| point.at > at).for_each(|point| point.at -= length);
        }
    }
    fit_fades(song, &shorter);
    if only.is_none() {
        song.markers.retain(|marker| !inside(marker.at));
        song.markers.iter_mut().filter(|marker| marker.at > at).for_each(|marker| marker.at -= length);
        song.loop_start = if song.loop_start > at { up(song.loop_start) } else { song.loop_start };
        song.loop_end = if song.loop_end > at { up(song.loop_end) } else { song.loop_end };
        if song.loop_end <= song.loop_start + SAME {
            song.loop_on = false;
            song.loop_end = song.loop_start + bar(song);
        }
    }
    Ok(())
}

fn lanes_mut(song: &mut Song, only: Option<LaneId>) -> Done<Vec<&mut Lane>> {
    match only {
        Some(id) => Ok(vec![lane(song, id)?]),
        None => Ok(song.lanes.iter_mut().map(std::sync::Arc::make_mut).collect()),
    }
}

pub fn set_loop(song: &mut Song, from: f64, to: f64) -> Done<()> {
    let (from, to) = (from.min(to).max(0.0), from.max(to));
    if to - from < LEAST {
        return Err("a loop needs a length".into());
    }
    (song.loop_start, song.loop_end, song.loop_on) = (from, to, true);
    Ok(())
}

/// A marker with this name at a beat; an empty name takes the marker there away.
pub fn set_marker(song: &mut Song, at: f64, name: &str) {
    song.markers.retain(|marker| (marker.at - at).abs() > SAME);
    if !name.trim().is_empty() {
        song.markers.push(Marker { at, name: name.trim().to_owned() });
        song.markers.sort_by(|a, b| a.at.total_cmp(&b.at));
    }
}
