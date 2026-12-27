//! What the mouse holds. The song is changed when the button comes up, in one step; until then the view draws a
//! copy of the song that the same change was made to.

use crate::edit::{self, Done};
use crate::grid;
use crate::sound::edit_gain;
use hum_song::{ClipContent, ClipId, EnvelopeId, LaneId, Point, Song};

/// Decibels for a pixel, and pixels before a press becomes a drag.
const DB_PER_PX: f64 = 0.2;
pub const DEAD: i32 = 3;

#[derive(Clone, Debug, PartialEq)]
pub enum Grab {
    /// Clips by their bodies. Ctrl leaves them and moves copies.
    Clips { ids: Vec<ClipId>, copy: bool },
    Starts(Vec<ClipId>),
    Ends(Vec<ClipId>),
    FadeIn(ClipId),
    FadeOut(ClipId),
    Gain(Vec<ClipId>),
    Loop,
    Block,
    Point { envelope: EnvelopeId, index: usize },
    /// A point that will have this place in the list.
    NewPoint { envelope: EnvelopeId, index: usize },
    LaneSize(LaneId, i32),
}

/// A place under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    pub beat: f64,
    pub lane: Option<LaneId>,
    /// Where it lies between the lowest and the highest value of an envelope.
    pub value: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    pub grab: Grab,
    /// The clip that was taken hold of: it is the one that keeps to the grid.
    pub lead: Option<ClipId>,
    pub from: Spot,
    pub now: Spot,
    /// Beats of the grid, if it counts.
    pub step: Option<f64>,
    pub moved: bool,
}

impl Drag {
    pub fn is_possible(&self, song: &Song) -> bool {
        let clip = |id: &ClipId| edit::find_clip(song, *id).is_some();
        let lane = |spot: &Spot| spot.lane.is_none_or(|id| song.lane(id).is_some());
        lane(&self.from) && lane(&self.now) && match &self.grab {
            Grab::Clips { ids, .. } | Grab::Starts(ids) | Grab::Ends(ids) | Grab::Gain(ids) => ids.iter().all(clip),
            Grab::FadeIn(id) | Grab::FadeOut(id) => clip(id),
            Grab::Point { envelope, index } => {
                edit::envelope(song, *envelope).is_some_and(|(_, envelope)| *index < envelope.points.len())
            }
            Grab::NewPoint { envelope, index } => {
                edit::envelope(song, *envelope).is_some_and(|(_, envelope)| *index <= envelope.points.len())
            }
            Grab::LaneSize(id, _) => song.lane(*id).is_some(),
            Grab::Loop | Grab::Block => true,
        }
    }

    pub fn snap(&self, beat: f64) -> f64 {
        self.step.map_or(beat, |step| grid::near(beat, step)).max(0.0)
    }

    /// How far to go so that what was at `beat` comes to lie on the grid.
    fn way(&self, beat: f64) -> f64 {
        self.snap(beat + self.now.beat - self.from.beat) - beat
    }

    pub fn label(&self) -> &'static str {
        match self.grab {
            Grab::Clips { copy: false, .. } => "Move clips",
            Grab::Clips { copy: true, .. } => "Copy clips",
            Grab::Starts(_) | Grab::Ends(_) => "Clip length",
            Grab::FadeIn(_) | Grab::FadeOut(_) => "Fade",
            Grab::Gain(_) => "Clip gain",
            Grab::Loop => "Loop",
            Grab::Point { .. } => "Move point",
            Grab::NewPoint { .. } => "Add point",
            Grab::Block | Grab::LaneSize(..) => "",
        }
    }

    /// The change that letting go now would make. Gives the clips that are new, and how far clips went in time
    /// or where a point is now.
    pub fn apply(&self, song: &mut Song) -> Done<(Vec<ClipId>, f64)> {
        let lead = self.lead.and_then(|id| edit::find_clip(song, id)).map(|(_, clip)| (clip.start, edit::end(clip)));
        let lead = || lead.ok_or("that clip is gone");
        let mut done = (Vec::new(), 0.0);
        match &self.grab {
            Grab::Clips { ids, copy } => {
                let place = |lane| song.lanes.iter().position(|other| Some(other.id) == lane).unwrap_or(0) as i32;
                let (by, lanes) = (self.way(lead()?.0), place(self.now.lane) - place(self.from.lane));
                if *copy {
                    let held = edit::copy_clips(song, ids);
                    let first = ids.iter().filter_map(|id| edit::find_clip(song, *id)).map(|(at, clip)| (at, clip.start));
                    let (lane, beat) = first.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1))).ok_or("that clip is gone")?;
                    let lane = (lane as i32 + lanes).clamp(0, song.lanes.len() as i32 - 1) as usize;
                    done = (edit::paste_clips(song, song.lanes[lane].id, (beat + by).max(0.0), &held)?, by);
                } else {
                    done.1 = edit::move_clips(song, ids, by, lanes)?.0;
                }
            }
            Grab::Starts(ids) => edit::move_starts(song, ids, self.way(lead()?.0))?,
            Grab::Ends(ids) => edit::move_ends(song, ids, self.way(lead()?.1))?,
            Grab::FadeIn(id) | Grab::FadeOut(id) => {
                let (start, end) = lead()?;
                let into = matches!(self.grab, Grab::FadeIn(_));
                let beats = if into { self.now.beat - start } else { end - self.now.beat };
                let fade = edit::seconds(song, if into { start } else { self.now.beat }, beats.max(0.0));
                edit::each_sound(song, &[*id], |_, audio, whole| match into {
                    true => audio.fade_in = fade.min(whole - audio.fade_out),
                    false => audio.fade_out = fade.min(whole - audio.fade_in),
                })?;
            }
            Grab::Gain(ids) => {
                let db = f64::from(self.from.y - self.now.y) * DB_PER_PX;
                edit::each(song, ids, |_, clip| {
                    if let ClipContent::Audio(audio) = &mut clip.content {
                        audio.gain = edit_gain(audio.gain, db);
                    }
                    Ok(())
                })?;
            }
            Grab::Loop => edit::set_loop(song, self.snap(self.from.beat), self.snap(self.now.beat))?,
            Grab::Point { envelope, index } => {
                let point = edit::envelope(song, *envelope).ok_or("that envelope is gone")?.1.points[*index];
                let value = point.value + self.now.value - self.from.value;
                // Only up and down keeps its time, on the grid or not.
                let aside = (self.now.beat - self.from.beat).abs() > edit::SAME;
                let at = if aside { self.snap(point.at + self.now.beat - self.from.beat) } else { point.at };
                done.1 = edit::move_point(song, *envelope, *index, at, value)?;
            }
            Grab::NewPoint { envelope, index } => {
                let points = &edit::envelope(song, *envelope).ok_or("that envelope is gone")?.1.points;
                let at = between(points, *index, self.snap(self.now.beat), self.now.beat);
                let on_line = edit::value_at(points, at).unwrap_or(self.now.value);
                edit::set_point(song, *envelope, at, if self.moved { self.now.value } else { on_line })?;
                done.1 = at;
            }
            Grab::Block | Grab::LaneSize(..) => {}
        }
        Ok(done)
    }
}

/// Where in time a new point goes: on the grid, unless that is on one of its neighbours or beyond it.
fn between(points: &[Point], index: usize, on_grid: f64, free: f64) -> f64 {
    let low = index.checked_sub(1).and_then(|before| points.get(before)).map_or(-1.0, |point| point.at);
    let high = points.get(index).map_or(f64::MAX, |point| point.at);
    let gap = edit::LEAST.min((high - low) / 4.0);
    let at = if on_grid >= low + gap && on_grid <= high - gap { on_grid } else { free.clamp(low + gap, high - gap) };
    at.max(0.0)
}
