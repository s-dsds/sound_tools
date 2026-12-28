//! Carries out the commands: moving, marking, clips, time, lanes and the view itself.

use crate::commands::Cmd;
use crate::edit::{self, Done};
use crate::grid::{self, Step};
use crate::layout;
use crate::state::{lane_index, ArrangeView, Mark};
use hum_song::{ClipContent, ClipId, LaneId, PatternId, Song};
use hum_ui::{Ctx, Which};

/// Beats of the smallest nudge: five thousandths of a second at a middling tempo.
const HAIR: f64 = 1.0 / 96.0;

/// The lane of the cursor, or a first one in a song that has none.
pub fn lane_or_new(song: &mut Song, lane: Option<LaneId>) -> LaneId {
    lane.filter(|id| song.lane(*id).is_some()).unwrap_or_else(|| edit::add_lane(song, None))
}

impl ArrangeView {
    pub(crate) fn run(&mut self, ctx: &mut Ctx, cmd: Cmd) {
        let song = ctx.ws.song().clone();
        let step = self.step.beats(&song);
        let page = (4.0 * edit::bar(&song)).max(4.0 * step);
        let beat = ctx.session.beat;
        let row_before = if grid::down(beat, step) < beat - edit::SAME { grid::down(beat, step) } else { beat - step };
        match cmd {
            Cmd::Earlier => self.go(ctx, None, row_before),
            Cmd::Later => self.go(ctx, None, grid::down(beat, step) + step),
            Cmd::LaneBefore => self.go_lane(ctx, -1),
            Cmd::LaneAfter => self.go_lane(ctx, 1),
            Cmd::PageBack => self.go(ctx, None, grid::down((beat - page).max(0.0), step)),
            Cmd::PageOn => self.go(ctx, None, grid::down(beat + page, step)),
            Cmd::SongStart => self.go(ctx, None, 0.0),
            Cmd::SongEnd => self.go(ctx, None, grid::down(song.length(), step)),
            Cmd::EdgeBefore | Cmd::EdgeAfter => self.go_edge(ctx, cmd == Cmd::EdgeAfter),
            Cmd::MarkerBefore | Cmd::MarkerAfter => {
                let places = song.markers.iter().map(|marker| marker.at).collect();
                self.go_among(ctx, places, cmd == Cmd::MarkerAfter, "marker");
            }
            Cmd::MarkEarlier => self.mark_to(ctx, 0, row_before),
            Cmd::MarkLater => self.mark_to(ctx, 0, grid::down(beat, step) + step),
            Cmd::MarkLaneBefore => self.mark_to(ctx, -1, beat),
            Cmd::MarkLaneAfter => self.mark_to(ctx, 1, beat),
            Cmd::MarkPageBack => self.mark_to(ctx, 0, grid::down((beat - page).max(0.0), step)),
            Cmd::MarkPageOn => self.mark_to(ctx, 0, grid::down(beat + page, step)),
            Cmd::Pick => {
                if let Some(id) = self.clip_here(&song, ctx.session) {
                    self.pick(id);
                }
            }
            Cmd::PickAll => self.pick_all(ctx),
            Cmd::Unmark => self.unmark(),
            Cmd::Open => self.open(ctx),
            Cmd::ChoosePattern => self.ask_pattern(ctx),
            Cmd::NewPattern => self.new_pattern(ctx),
            Cmd::OwnPattern => self.own_pattern(ctx),
            Cmd::Cut | Cmd::Copy => self.copy(ctx, cmd == Cmd::Cut),
            Cmd::Paste => self.paste(ctx),
            Cmd::Duplicate => self.duplicate(ctx),
            Cmd::Delete => {
                self.on_clips(ctx, "Delete clips", false, edit::remove_clips);
                self.picks.clear();
            }
            Cmd::Split => {
                let across = |song: &Song, id: &ClipId| {
                    edit::find_clip(song, *id).is_some_and(|(_, clip)| clip.start < beat && edit::end(clip) > beat)
                };
                let lane = |id: &LaneId| song.lane(*id).map(|lane| lane.clips.iter().map(|clip| clip.id).collect());
                // One clip begins in the cursor's cell and another ends there: the one that ends is meant.
                let all: Vec<ClipId> = if self.picks.is_empty() && self.mark.is_none() {
                    ctx.session.lane.as_ref().and_then(lane).unwrap_or_default()
                } else {
                    self.chosen(&song, ctx.session)
                };
                let all: Vec<ClipId> = all.into_iter().filter(|id| across(&song, id)).collect();
                if ctx.edit("Split clips", |song| edit::split_clips(song, &all, beat)).is_some() {
                    self.clicked = None;
                }
            }
            Cmd::Mute => {
                self.on_clips(ctx, "Mute clips", false, edit::toggle_mute);
            }
            Cmd::Details => self.ask_details(ctx),
            Cmd::MoveEarlier | Cmd::MoveLater | Cmd::NudgeEarlier | Cmd::NudgeLater => {
                let by = if matches!(cmd, Cmd::NudgeEarlier | Cmd::NudgeLater) { HAIR } else { step };
                self.shift(ctx, if matches!(cmd, Cmd::MoveEarlier | Cmd::NudgeEarlier) { -by } else { by }, 0);
            }
            Cmd::MoveLaneBefore => self.shift(ctx, 0.0, -1),
            Cmd::MoveLaneAfter => self.shift(ctx, 0.0, 1),
            Cmd::Shorter | Cmd::Longer => {
                let by = if cmd == Cmd::Longer { step } else { -step };
                self.on_clips(ctx, "Clip length", true, |song, ids| lengthen(song, ids, by));
            }
            Cmd::OwnLength => {
                self.on_clips(ctx, "Clip length", false, |song, ids| {
                    edit::each(song, ids, |song, clip| {
                        clip.length = edit::own_length(song, clip).ok_or("what it plays is gone")?;
                        Ok(())
                    })
                });
            }
            Cmd::InsertHere | Cmd::RemoveHere | Cmd::InsertAll | Cmd::RemoveAll => self.change_time(ctx, cmd),
            Cmd::LoopHere => match self.stretch(&song, ctx.session) {
                Some((from, to)) => {
                    ctx.edit("Loop", |song| edit::set_loop(song, from, to));
                }
                None => ctx.say("Mark a block first, or go to a clip"),
            },
            Cmd::LoopOnOff => {
                ctx.edit("Loop on or off", |song| Ok(song.loop_on = !song.loop_on));
            }
            Cmd::Marker => self.ask_marker(ctx),
            Cmd::RemoveMarker => match song.markers.iter().find(|marker| self.in_cell(marker.at, beat, step)) {
                Some(marker) => {
                    let at = marker.at;
                    ctx.edit("Remove marker", |song| Ok(edit::set_marker(song, at, "")));
                }
                None => ctx.say("There is no marker here"),
            },
            Cmd::AddLane => {
                let after = ctx.session.lane;
                if let Some(id) = ctx.edit("Add lane", |song| Ok(edit::add_lane(song, after))) {
                    self.go(ctx, Some(id), beat);
                }
            }
            Cmd::RemoveLane => self.remove_lane(ctx),
            Cmd::RenameLane => self.ask_lane_name(ctx),
            Cmd::LaneEarlier | Cmd::LaneLater => {
                self.on_lane(ctx, "Move lane", |song, id| edit::move_lane(song, id, if cmd == Cmd::LaneLater { 1 } else { -1 }));
                self.reveal = true;
            }
            Cmd::MuteLane => self.on_lane(ctx, "Mute lane", |song, id| edit::lane(song, id).map(|lane| lane.muted = !lane.muted)),
            Cmd::SoloLane => self.on_lane(ctx, "Solo lane", |song, id| edit::lane(song, id).map(|lane| lane.solo = !lane.solo)),
            Cmd::LaneSmaller => self.resize_lane(ctx, -1),
            Cmd::LaneLarger => self.resize_lane(ctx, 1),
            Cmd::Import | Cmd::ChooseSample | Cmd::Louder | Cmd::Softer | Cmd::FadeIn | Cmd::FadeOut | Cmd::Reverse => {
                self.run_sound(ctx, cmd)
            }
            Cmd::ClipToSample | Cmd::ClipToFile | Cmd::PatternToSample | Cmd::PatternToFile | Cmd::RangeToSample
            | Cmd::RangeToFile | Cmd::SongToSample | Cmd::SongToFile => self.render(ctx, cmd),
            Cmd::AddEnvelope | Cmd::NextEnvelope | Cmd::HideEnvelope | Cmd::RemoveEnvelope | Cmd::SetPoint | Cmd::Shape
            | Cmd::RemovePoint => self.run_lines(ctx, cmd),
            Cmd::Finer => self.set_step(ctx, self.step.finer(&song)),
            Cmd::Coarser => self.set_step(ctx, self.step.coarser(&song)),
            Cmd::ZoomIn => self.zoom_by(ctx, 1.5, None),
            Cmd::ZoomOut => self.zoom_by(ctx, 1.0 / 1.5, None),
            Cmd::WholeSong => self.whole_song(&song),
            Cmd::Follow => ctx.session.follow = !ctx.session.follow,
            Cmd::Turn => ctx.session.horizontal = !ctx.session.horizontal,
        }
    }

    pub(crate) fn in_cell(&self, at: f64, beat: f64, step: f64) -> bool {
        at > beat - edit::SAME && at < beat + step - edit::SAME
    }

    /// An edit of the lane at the cursor.
    fn on_lane(&mut self, ctx: &mut Ctx, label: &str, change: impl FnOnce(&mut Song, LaneId) -> Done<()>) {
        match ctx.session.lane {
            Some(id) => {
                ctx.edit(label, |song| change(song, id));
            }
            None => ctx.say("There is no lane yet"),
        }
    }

    /// An edit of the chosen clips. `more`: repeats of the key are one undo step.
    pub(crate) fn on_clips<T>(
        &mut self, ctx: &mut Ctx, label: &str, more: bool, change: impl FnOnce(&mut Song, &[ClipId]) -> Done<T>,
    ) -> Option<T> {
        let ids = self.chosen_or_say(ctx)?;
        if more { ctx.edit_more(label, |song| change(song, &ids)) } else { ctx.edit(label, |song| change(song, &ids)) }
    }

    fn go_lane(&mut self, ctx: &mut Ctx, by: i32) {
        let song = ctx.ws.song().clone();
        let beat = ctx.session.beat;
        self.go(ctx, neighbour(&song, ctx.session.lane, by), beat);
        let lane = ctx.session.lane;
        // An envelope is edited on its own lane only.
        self.envelope = self.envelope.filter(|id| edit::envelope(&song, *id).is_some_and(|(at, _)| Some(song.lanes[at].id) == lane));
    }

    fn go_edge(&mut self, ctx: &mut Ctx, on: bool) {
        let song = ctx.ws.song().clone();
        let points = self.envelope.and_then(|id| edit::envelope(&song, id)).map(|(_, envelope)| &envelope.points);
        let places = match (points, ctx.session.lane.and_then(|id| song.lane(id))) {
            (Some(points), _) => points.iter().map(|point| point.at).collect(),
            (None, Some(lane)) => lane.clips.iter().flat_map(|clip| [clip.start, edit::end(clip)]).collect(),
            _ => Vec::new(),
        };
        self.go_among(ctx, places, on, if self.envelope.is_some() { "point" } else { "clip" });
    }

    /// To the closest of some places in time before or after the cursor.
    fn go_among(&mut self, ctx: &mut Ctx, places: Vec<f64>, on: bool, what: &str) {
        let beat = ctx.session.beat;
        let next = match on {
            true => places.into_iter().filter(|at| *at > beat + edit::SAME).reduce(f64::min),
            false => places.into_iter().filter(|at| *at < beat - edit::SAME).reduce(f64::max),
        };
        match next {
            Some(at) => self.go(ctx, None, at),
            None => ctx.say(format!("No {what} {} here", if on { "after" } else { "before" })),
        }
    }

    /// Moves the cursor and stretches the block from where it was begun to the cursor's cell.
    fn mark_to(&mut self, ctx: &mut Ctx, lanes: i32, beat: f64) {
        let song = ctx.ws.song().clone();
        let Some(lane) = ctx.session.lane else { return };
        let to_lane = neighbour(&song, Some(lane), lanes).unwrap_or(lane);
        let beat = beat.max(0.0);
        let (first, anchor) = self.mark.map_or((lane, ctx.session.beat), |mark| (mark.lanes.0, mark.anchor));
        let step = self.step.beats(&song);
        self.go(ctx, Some(to_lane), beat);
        self.picks.clear();
        self.mark = Some(Mark { lanes: (first, to_lane), from: anchor.min(beat), to: anchor.max(beat) + step, anchor });
    }

    pub(crate) fn pick(&mut self, id: ClipId) {
        match self.picks.iter().position(|picked| *picked == id) {
            Some(at) => {
                self.picks.remove(at);
            }
            None => self.picks.push(id),
        }
        self.mark = None;
    }

    fn pick_all(&mut self, ctx: &mut Ctx) {
        let song = ctx.ws.song().clone();
        let lane: Vec<ClipId> =
            ctx.session.lane.and_then(|id| song.lane(id)).map_or(Vec::new(), |lane| lane.clips.iter().map(|clip| clip.id).collect());
        let again = self.picks == lane;
        self.unmark();
        self.picks = if again { song.lanes.iter().flat_map(|lane| lane.clips.iter().map(|clip| clip.id)).collect() } else { lane };
    }

    pub(crate) fn open(&mut self, ctx: &mut Ctx) {
        let song = ctx.ws.song().clone();
        match self.clip_here(&song, ctx.session).and_then(|id| edit::find_clip(&song, id)).map(|(_, clip)| &clip.content) {
            Some(ClipContent::Pattern { pattern, .. }) => {
                ctx.session.pattern = Some(*pattern);
                ctx.show(Which::Pattern);
            }
            Some(ClipContent::Audio(audio)) => {
                ctx.session.sample = Some(audio.sample);
                ctx.show(Which::Samples);
            }
            None => self.ask_pattern(ctx),
        }
    }

    /// Puts a pattern at the cursor, or all over the block, and goes on to where it ends.
    pub(crate) fn place(&mut self, ctx: &mut Ctx, pattern: PatternId) {
        let step = self.step.beats(ctx.ws.song());
        let (lane, beat) = (ctx.session.lane, ctx.session.beat);
        let (mark, lanes) = (self.mark, self.marked_lanes(ctx));
        let done = ctx.edit("Place pattern", |song| match mark {
            Some(Mark { from, to, .. }) => {
                for lane in &lanes {
                    edit::place_pattern(song, *lane, from, step, pattern, Some(to - from))?;
                }
                Ok((lanes[0], to))
            }
            None => {
                let lane = lane_or_new(song, lane);
                let id = edit::place_pattern(song, lane, beat, step, pattern, None)?;
                Ok((lane, edit::find_clip(song, id).map_or(beat, |(_, clip)| edit::end(clip))))
            }
        });
        if let Some((lane, end)) = done {
            let next = grid::down(end - edit::LEAST, step) + step;
            self.go(ctx, Some(lane), next);
            self.picks.clear();
        }
    }

    /// The lanes of the block, or the one at the cursor.
    fn marked_lanes(&self, ctx: &Ctx) -> Vec<LaneId> {
        let song = ctx.ws.song();
        match self.mark {
            Some(mark) => {
                let (first, last) = mark.places(song);
                song.lanes[first..=last].iter().map(|lane| lane.id).collect()
            }
            None => ctx.session.lane.into_iter().collect(),
        }
    }

    fn new_pattern(&mut self, ctx: &mut Ctx) {
        let step = self.step.beats(ctx.ws.song());
        let (lane, beat, instrument) = (ctx.session.lane, ctx.session.beat, ctx.session.instrument);
        let (from, length) = match self.mark {
            Some(mark) => (mark.from, mark.to - mark.from),
            None => (beat, 4.0 * edit::bar(ctx.ws.song())),
        };
        let done = ctx.edit("New pattern", |song| {
            let lane = lane_or_new(song, lane);
            let pattern = edit::add_pattern(song, length, instrument)?;
            edit::place_pattern(song, lane, from, step, pattern, None)?;
            Ok((lane, pattern))
        });
        if let Some((lane, pattern)) = done {
            self.go(ctx, Some(lane), from);
            ctx.session.pattern = Some(pattern);
            ctx.show(Which::Pattern);
        }
    }

    /// The clip gets a copy of its pattern, so that editing it leaves the other clips alone.
    fn own_pattern(&mut self, ctx: &mut Ctx) {
        let song = ctx.ws.song().clone();
        let clip = self.clip_here(&song, ctx.session).and_then(|id| edit::find_clip(&song, id)).map(|(_, clip)| clip);
        let Some((clip, pattern)) = clip.and_then(|clip| match clip.content {
            ClipContent::Pattern { pattern, .. } => Some((clip.id, pattern)),
            _ => None,
        }) else {
            return ctx.say("There is no pattern clip here");
        };
        let new = ctx.edit("Copy pattern", |song| {
            let name = format!("{} copy", song.pattern(pattern).ok_or("that pattern is gone")?.name);
            let id = song.copy_pattern(pattern).map_err(|error| error.to_string())?;
            song.rename_pattern(id, name.trim()).map_err(|error| error.to_string())?;
            // At the end, so that the others keep their numbers.
            if let Some(at) = song.patterns.iter().position(|pattern| pattern.id == id) {
                let copy = song.patterns.remove(at);
                song.patterns.push(copy);
            }
            if let ClipContent::Pattern { pattern, .. } = &mut edit::clip_mut(song, clip)?.content {
                *pattern = id;
            }
            Ok(id)
        });
        if let Some(number) = new.and_then(|id| edit::pattern_number(ctx.ws.song(), id)) {
            ctx.say(format!("The clip plays pattern {number:02X} now, a copy"));
        }
    }

    fn copy(&mut self, ctx: &mut Ctx, cut: bool) {
        let Some(ids) = self.chosen_or_say(ctx) else { return };
        self.held = edit::copy_clips(ctx.ws.song(), &ids);
        if cut {
            ctx.edit("Cut clips", |song| edit::remove_clips(song, &ids));
        }
        let word = if ids.len() == 1 { "clip" } else { "clips" };
        ctx.say(format!("{} {word} {}", ids.len(), if cut { "cut" } else { "copied" }));
    }

    fn paste(&mut self, ctx: &mut Ctx) {
        if self.held.is_empty() {
            return ctx.say("Nothing has been copied");
        }
        let (lane, beat, held) = (ctx.session.lane, ctx.session.beat, self.held.clone());
        let done = ctx.edit("Paste clips", |song| {
            let lane = lane_or_new(song, lane);
            Ok((lane, edit::paste_clips(song, lane, beat, &held)?))
        });
        if let Some((lane, ids)) = done {
            self.go(ctx, Some(lane), beat);
            self.picks = if ids.len() > 1 { ids } else { Vec::new() };
        }
    }

    fn duplicate(&mut self, ctx: &mut Ctx) {
        let song = ctx.ws.song().clone();
        let Some(ids) = self.chosen_or_say(ctx) else { return };
        let Some((from, to)) = self.stretch(&song, ctx.session) else { return };
        let by = to - from;
        let Some(new) = ctx.edit("Duplicate clips", |song| edit::duplicate_clips(song, &ids, by)) else { return };
        ctx.session.beat += by;
        self.reveal = true;
        if let Some(mark) = &mut self.mark {
            (mark.from, mark.to, mark.anchor) = (mark.from + by, mark.to + by, mark.anchor + by);
        } else if self.picks.is_empty() {
            self.clicked = new.first().copied();
        } else {
            self.picks = new;
        }
    }

    /// Moves the chosen clips, or the point at the cursor while an envelope is edited, and the cursor with them.
    fn shift(&mut self, ctx: &mut Ctx, by: f64, lanes: i32) {
        if self.envelope.is_some() {
            return self.shift_point(ctx, by);
        }
        let Some((by, lanes)) = self.on_clips(ctx, "Move clips", true, |song, ids| edit::move_clips(song, ids, by, lanes)) else {
            return;
        };
        ctx.session.beat = (ctx.session.beat + by).max(0.0);
        let song = ctx.ws.song().clone();
        ctx.session.lane = neighbour(&song, ctx.session.lane, lanes);
        if let Some(mark) = &mut self.mark {
            (mark.from, mark.to, mark.anchor) = (mark.from + by, mark.to + by, mark.anchor + by);
            let moved = [mark.lanes.0, mark.lanes.1].map(|lane| neighbour(&song, Some(lane), lanes).unwrap_or(lane));
            mark.lanes = (moved[0], moved[1]);
        }
        self.reveal = true;
    }

    fn change_time(&mut self, ctx: &mut Ctx, cmd: Cmd) {
        let step = self.step.beats(ctx.ws.song());
        let (at, length) = self.mark.map_or((ctx.session.beat, step), |mark| (mark.from, mark.to - mark.from));
        let insert = matches!(cmd, Cmd::InsertHere | Cmd::InsertAll);
        let all = matches!(cmd, Cmd::InsertAll | Cmd::RemoveAll);
        let lanes: Vec<Option<LaneId>> = if all { vec![None] } else { self.marked_lanes(ctx).into_iter().map(Some).collect() };
        let label = if insert { "Insert time" } else { "Take out time" };
        ctx.edit(label, |song| {
            for lane in lanes {
                if insert { edit::insert_time(song, lane, at, length)? } else { edit::remove_time(song, lane, at, length)? }
            }
            Ok(())
        });
        self.clicked = None;
    }

    fn remove_lane(&mut self, ctx: &mut Ctx) {
        let song = ctx.ws.song().clone();
        let next = neighbour(&song, ctx.session.lane, 1).filter(|id| Some(*id) != ctx.session.lane);
        let next = next.or(neighbour(&song, ctx.session.lane, -1));
        self.on_lane(ctx, "Remove lane", edit::remove_lane);
        ctx.session.lane = next;
        self.reveal = true;
    }

    pub(crate) fn resize_lane(&mut self, ctx: &mut Ctx, by: i32) {
        let song = ctx.ws.song().clone();
        let Some((id, at)) = ctx.session.lane.zip(lane_index(&song, ctx.session)) else { return };
        let mut size = self.size(&song.lanes[at]);
        if self.across {
            size.rows = (size.rows + by).clamp(1, 30);
        } else {
            size.cols = (size.cols + by * 2).clamp(8, 60);
        }
        self.sizes.insert(id, size);
        self.reveal = true;
    }

    pub(crate) fn set_step(&mut self, ctx: &mut Ctx, step: Step) {
        let song = ctx.ws.song().clone();
        if step == self.step {
            return ctx.say(format!("Rows of a {} are as far as it goes", step.name()));
        }
        // The cursor's row stays where it is on the screen.
        let above = (ctx.session.beat - self.from) / self.step.beats(&song);
        self.step = step;
        if !self.across {
            self.from = (ctx.session.beat - above.max(0.0) * step.beats(&song)).max(0.0);
        }
        self.clicked = None;
        self.reveal = true;
        ctx.say(format!("Rows of a {}", step.name()));
    }

    /// Larger or smaller around a beat, or around the cursor.
    pub(crate) fn zoom_by(&mut self, ctx: &mut Ctx, by: f64, around: Option<f64>) {
        let song = ctx.ws.song().clone();
        if !self.across {
            let step = if by > 1.0 { self.step.finer(&song) } else { self.step.coarser(&song) };
            return self.set_step(ctx, step);
        }
        let layout = self.layout(&song, self.area);
        let smallest = (layout::whole_song(&song, layout.body_px()) / 2.0).min(2.0);
        let zoom = (self.zoom * by).clamp(smallest, 480.0);
        let cursor = ctx.session.beat;
        let seen = cursor >= self.from && cursor <= self.from + layout.span();
        let around = around.unwrap_or(if seen { cursor } else { self.from });
        self.from = (around - (around - self.from) * self.zoom / zoom).max(0.0);
        self.zoom = zoom;
        self.before = None;
    }

    fn whole_song(&mut self, song: &Song) {
        if let Some((zoom, step)) = self.before.take() {
            (self.zoom, self.step, self.reveal) = (zoom, step, true);
            return;
        }
        self.before = Some((self.zoom, self.step));
        self.from = 0.0;
        if self.across {
            self.zoom = layout::whole_song(song, self.layout(song, self.area).body_px());
        } else {
            let rows = f64::from(self.layout(song, self.area).body.rows.max(1));
            let fits = |step: &Step| step.beats(song) * rows >= song.length();
            // Longer rows than one would choose for work, if the song takes them.
            self.step = Step::all(song).chain([32, 64, 128].map(Step::Bars)).find(fits).unwrap_or(Step::Bars(255));
        }
    }
}

/// Clips that would end up shorter than a hair are left alone together with all others.
fn lengthen(song: &mut Song, ids: &[ClipId], by: f64) -> Done<()> {
    let shortest = ids.iter().filter_map(|id| edit::find_clip(song, *id)).map(|(_, clip)| clip.length).fold(f64::MAX, f64::min);
    if shortest + by < edit::LEAST {
        return Err("it cannot be shorter than that; choose shorter rows".into());
    }
    edit::move_ends(song, ids, by)
}

/// The lane so many places further, or the last one there is.
pub fn neighbour(song: &Song, lane: Option<LaneId>, by: i32) -> Option<LaneId> {
    let at = song.lanes.iter().position(|other| Some(other.id) == lane)? as i32 + by;
    song.lanes.get(at.clamp(0, song.lanes.len() as i32 - 1) as usize).map(|lane| lane.id)
}
