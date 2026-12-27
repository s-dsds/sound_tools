//! Envelopes: curves over the song's time.

use super::*;
use hum_song::{CableKind, EnvTarget, Envelope, EnvelopeId, Param, Point, Shape};

/// The value of a curve at a place in time. None if it has no points.
pub fn value_at(points: &[Point], at: f64) -> Option<f32> {
    let after = points.partition_point(|point| point.at <= at);
    let Some(from) = after.checked_sub(1).map(|i| points[i]) else {
        return points.first().map(|first| first.value);
    };
    let Some(to) = points.get(after) else {
        return Some(from.value);
    };
    let t = ((at - from.at) / (to.at - from.at).max(1e-12)) as f32;
    let t = match from.shape {
        Shape::Line => t,
        Shape::Hold => 0.0,
        Shape::Smooth => t * t * (3.0 - 2.0 * t),
    };
    Some(from.value + (to.value - from.value) * t)
}

pub fn envelope(song: &Song, id: EnvelopeId) -> Option<(usize, &Envelope)> {
    let find = |lane: &'_ std::sync::Arc<Lane>| lane.envelopes.iter().position(|envelope| envelope.id == id);
    let (at, index) = song.lanes.iter().enumerate().find_map(|(at, lane)| Some((at, find(lane)?)))?;
    Some((at, &song.lanes[at].envelopes[index]))
}

pub fn envelope_mut(song: &mut Song, id: EnvelopeId) -> Done<&mut Envelope> {
    let lane = envelope(song, id).map(|(at, _)| song.lanes[at].id).ok_or("that envelope is gone")?;
    self::lane(song, lane)?.envelopes.iter_mut().find(|envelope| envelope.id == id).ok_or_else(|| "that envelope is gone".into())
}

/// The parameter an envelope moves, if the song still has it.
pub fn param(song: &Song, target: EnvTarget) -> Option<&Param> {
    match target {
        EnvTarget::Param(target) => song.machine(target.machine)?.params.iter().find(|param| param.id == target.param),
        EnvTarget::CableGain(_) => None,
    }
}

/// A cable's gain in decibels for a value of its envelope: 0.5 is unity, 1 is +12.
pub fn gain_db(value: f32) -> f64 {
    40.0 * f64::from(value * 2.0).max(1e-6).log10()
}

pub fn gain_value(db: f64) -> f32 {
    (10f64.powf(db / 40.0) / 2.0).clamp(0.0, 1.0) as f32
}

/// What the envelope's target stands at in the song, 0 to 1.
pub fn target_value(song: &Song, target: EnvTarget) -> f32 {
    match target {
        EnvTarget::Param(_) => param(song, target).map_or(0.5, |param| param.normalized(param.value) as f32),
        EnvTarget::CableGain(id) => match song.cables.iter().find(|cable| cable.id == id).map(|cable| &cable.kind) {
            Some(CableKind::Audio { gain, .. }) => (gain.max(0.0).sqrt() / 2.0).min(1.0),
            _ => 0.5,
        },
    }
}

/// An envelope on a lane that begins with the value the target has now. One that the lane has already is shown.
pub fn add_envelope(song: &mut Song, at: LaneId, target: EnvTarget) -> Done<EnvelopeId> {
    let first = Point { at: 0.0, value: target_value(song, target), shape: Shape::Line };
    let id = EnvelopeId(song.fresh_id());
    let lane = lane(song, at)?;
    if let Some(there) = lane.envelopes.iter_mut().find(|envelope| envelope.target == target) {
        there.shown = true;
        return Ok(there.id);
    }
    lane.envelopes.push(Envelope { id, target, points: vec![first], shown: true });
    Ok(id)
}

pub fn remove_envelope(song: &mut Song, id: EnvelopeId) -> Done<()> {
    let at = envelope(song, id).map(|(at, _)| song.lanes[at].id).ok_or("that envelope is gone")?;
    lane(song, at)?.envelopes.retain(|envelope| envelope.id != id);
    Ok(())
}

/// Sets the value at a place: of the point that is there, or of a new one. Gives the point's place in the list.
pub fn set_point(song: &mut Song, id: EnvelopeId, at: f64, value: f32) -> Done<usize> {
    let points = &mut envelope_mut(song, id)?.points;
    let (at, value) = (at.max(0.0), value.clamp(0.0, 1.0));
    if let Some(index) = points.iter().position(|point| (point.at - at).abs() < SAME) {
        points[index].value = value;
        return Ok(index);
    }
    let index = points.partition_point(|point| point.at < at);
    let shape = index.checked_sub(1).map_or(Shape::Line, |before| points[before].shape);
    points.insert(index, Point { at, value, shape });
    Ok(index)
}

/// Moves a point, no further in time than its neighbours are.
pub fn move_point(song: &mut Song, id: EnvelopeId, index: usize, at: f64, value: f32) -> Done<()> {
    let points = &mut envelope_mut(song, id)?.points;
    let before = index.checked_sub(1).and_then(|i| points.get(i)).map_or(0.0, |point| point.at);
    let after = points.get(index + 1).map_or(f64::MAX, |point| point.at);
    let point = points.get_mut(index).ok_or("that point is gone")?;
    (point.at, point.value) = (at.max(before).min(after), value.clamp(0.0, 1.0));
    Ok(())
}

pub fn remove_point(song: &mut Song, id: EnvelopeId, index: usize) -> Done<()> {
    let points = &mut envelope_mut(song, id)?.points;
    if index >= points.len() {
        return Err("that point is gone".into());
    }
    if points.len() == 1 {
        return Err("the last point stays; the envelope itself can be removed".into());
    }
    points.remove(index);
    Ok(())
}

/// Line, hold, smooth, line.
pub fn next_shape(song: &mut Song, id: EnvelopeId, index: usize) -> Done<Shape> {
    let point = envelope_mut(song, id)?.points.get_mut(index).ok_or("that point is gone")?;
    point.shape = match point.shape {
        Shape::Line => Shape::Hold,
        Shape::Hold => Shape::Smooth,
        Shape::Smooth => Shape::Line,
    };
    Ok(point.shape)
}
