//! Points that make a curve: those of an envelope over the song and of a curve over a pattern.

use crate::error::{finite, not_negative};
use crate::{Edit, EditError, Point, Shape};

/// The value of a curve at a place; nothing without points. Where two points stand at the same place the curve jumps,
/// and from there on the later one counts.
pub fn value_at(points: &[Point], at: f64) -> Option<f32> {
    let after = points.partition_point(|point| point.at <= at);
    let Some(from) = after.checked_sub(1).map(|i| points[i]) else { return points.first().map(|point| point.value) };
    let Some(to) = points.get(after) else { return Some(from.value) };
    let part = ((at - from.at) / (to.at - from.at)) as f32;
    let part = match from.shape {
        Shape::Line => part,
        Shape::Hold => 0.0,
        Shape::Smooth => part * part * (3.0 - 2.0 * part),
    };
    Some(from.value + (to.value - from.value) * part)
}

fn checked(point: Point) -> Edit<Point> {
    not_negative(point.at, "the place of a point")?;
    let value = finite(point.value.into(), "the value of a point")? as f32;
    if !(0.0..=1.0).contains(&value) {
        return Err(EditError::BadValue(format!("the value of a point goes from 0 to 1, not {value}")));
    }
    Ok(point)
}

/// Puts a point where it belongs, behind others at the same place, and says at which index.
pub fn add_point(points: &mut Vec<Point>, point: Point) -> Edit<usize> {
    let point = checked(point)?;
    let index = points.partition_point(|other| other.at <= point.at);
    points.insert(index, point);
    Ok(index)
}

/// Gives a point another place, value and shape. It may pass others; the answer is its index afterwards.
pub fn move_point(points: &mut Vec<Point>, index: usize, to: Point) -> Edit<usize> {
    let to = checked(to)?;
    if index >= points.len() {
        return Err(EditError::NoPoint(index));
    }
    // A point that does not pass another keeps its index, also among others at the same place.
    let before = index.checked_sub(1).map_or(f64::NEG_INFINITY, |i| points[i].at);
    let after = points.get(index + 1).map_or(f64::INFINITY, |point| point.at);
    if (before..=after).contains(&to.at) {
        points[index] = to;
        return Ok(index);
    }
    points.remove(index);
    add_point(points, to)
}

pub fn remove_point(points: &mut Vec<Point>, index: usize) -> Edit<Point> {
    if index >= points.len() {
        return Err(EditError::NoPoint(index));
    }
    Ok(points.remove(index))
}

/// Leaves out points that the curve does not need: it changes by no more than `tolerance` anywhere. Meant for curves
/// that were drawn by hand or recorded. The first and the last point, jumps and smooth points stay.
pub fn simplify(points: &mut Vec<Point>, tolerance: f32) {
    let mut keep = vec![true; points.len()];
    let mut start = 0;
    while start + 1 < points.len() {
        let end = match points[start].shape {
            Shape::Line => simplify_lines(points, &mut keep, start, tolerance),
            Shape::Hold => simplify_steps(points, &mut keep, start, tolerance),
            Shape::Smooth => start + 1,
        };
        start = end;
    }
    let mut kept = keep.into_iter();
    points.retain(|_| kept.next().unwrap_or(true));
}

/// Straight lines from `start` on. Splits at the point farthest from the line between the ends until all are near.
fn simplify_lines(points: &[Point], keep: &mut [bool], start: usize, tolerance: f32) -> usize {
    let mut end = start;
    while end + 1 < points.len() && points[end].shape == Shape::Line && points[end + 1].at > points[end].at {
        end += 1;
    }
    let mut open = vec![(start, end)];
    while let Some((a, b)) = open.pop() {
        if b < a + 2 {
            continue;
        }
        let ends = [Point { shape: Shape::Line, ..points[a] }, points[b]];
        let distance = |i: usize| value_at(&ends, points[i].at).map_or(0.0, |line| (line - points[i].value).abs());
        let far = (a + 1..b).fold(a + 1, |far, i| if distance(i) > distance(far) { i } else { far });
        if distance(far) > tolerance {
            open.extend([(a, far), (far, b)]);
        } else {
            keep[a + 1..b].fill(false);
        }
    }
    // A jump right here: go on behind it.
    end.max(start + 1)
}

fn simplify_steps(points: &[Point], keep: &mut [bool], start: usize, tolerance: f32) -> usize {
    let near = |i: usize| points[i].shape == Shape::Hold && (points[i].value - points[start].value).abs() <= tolerance;
    let end = (start + 1..points.len() - 1).find(|&i| !near(i)).unwrap_or(points.len() - 1);
    keep[start + 1..end].fill(false);
    end
}
