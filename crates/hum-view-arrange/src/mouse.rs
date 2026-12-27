//! The mouse: what lies under it, and what pressing, pulling and letting go does.

use crate::commands::Cmd;
use crate::drag::{Drag, Grab, Spot, DEAD};
use crate::edit;
use crate::grid;
use crate::layout::{Layout, Slot};
use crate::pictures::pieces;
use crate::state::{ArrangeView, Mark};
use hum_screen::input::{MouseButton, MouseEvent, MouseKind};
use hum_screen::widgets::Reply;
use hum_screen::Cells;
use hum_song::{ClipContent, ClipId, EnvelopeId, LaneId, Song};
use hum_ui::Ctx;

/// How close to a line or an edge counts as on it, in pixels.
const NEAR: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Under {
    Nothing,
    Ruler,
    Name(LaneId),
    Mute(LaneId),
    Solo(LaneId),
    /// The far edge of a lane's name, by which the lane is made larger.
    LaneEdge(LaneId),
    Point { envelope: EnvelopeId, index: usize },
    /// A line, and the place in the list that a point made there gets.
    Line { envelope: EnvelopeId, index: usize },
    Clip(ClipId, Part),
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Body,
    Start,
    End,
    FadeIn,
    FadeOut,
    Gain,
}

impl ArrangeView {
    pub(crate) fn on_mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent, area: Cells) -> bool {
        self.area = area;
        if self.ask.is_some() {
            self.ask_mouse(ctx, event);
            return true;
        }
        let song = ctx.ws.song().clone();
        let layout = self.layout(&song, area);
        if self.drag.is_none() && self.beside(ctx, &song, &layout, event) {
            return true;
        }
        let spot = spot(&layout, event);
        match event.kind {
            MouseKind::Down(MouseButton::Left) => self.press(ctx, &song, &layout, spot, event),
            MouseKind::Down(MouseButton::Right) => self.press_right(ctx, &song, &layout, spot),
            MouseKind::Move => return self.pull(&song, &layout, spot, event),
            MouseKind::Up(MouseButton::Left) => return self.let_go(ctx),
            MouseKind::Wheel { x, y } => self.wheel(ctx, &layout, event, (x, y)),
            _ => return false,
        }
        true
    }

    /// The scroll bar and the list of patterns.
    fn beside(&mut self, ctx: &mut Ctx, song: &Song, layout: &Layout, event: &MouseEvent) -> bool {
        let bar = &mut self.scroll[usize::from(self.across)];
        match bar.mouse(event) {
            Reply::Changed(position) => {
                self.from = position as f64 * scroll_unit(song, self.step.beats(song), self.across);
                return true;
            }
            Reply::Ignored => {}
            _ => return true,
        }
        let Some(side) = layout.side.filter(|side| layout.px(*side).contains(event.x, event.y)) else { return false };
        let _ = side;
        match self.patterns.mouse(event) {
            Reply::Chosen(index) => {
                if let Some(pattern) = song.patterns.get(index) {
                    self.place(ctx, pattern.id);
                }
            }
            Reply::Changed(index) => ctx.session.pattern = song.patterns.get(index).map(|pattern| pattern.id),
            _ => {}
        }
        true
    }

    pub(crate) fn under(&self, song: &Song, layout: &Layout, x: i32, y: i32) -> Under {
        let within = |cells: Cells| layout.px(cells).contains(x, y);
        if within(layout.ruler) {
            return Under::Ruler;
        }
        if within(layout.heads) {
            let Some(slot) = layout.slots.iter().find(|slot| within(slot.head)) else { return Under::Nothing };
            let (mute, solo) = layout.switches(slot);
            let head = layout.px(slot.head);
            let edge = if layout.across { head.bottom() - y } else { head.right() - x };
            return match () {
                _ if within(mute) => Under::Mute(slot.id),
                _ if within(solo) => Under::Solo(slot.id),
                _ if edge <= NEAR => Under::LaneEdge(slot.id),
                _ => Under::Name(slot.id),
            };
        }
        let Some(slot) = layout.slots.iter().find(|slot| within(slot.clips) || within(slot.lines)) else {
            return if within(layout.body) { Under::Empty } else { Under::Nothing };
        };
        self.line_under(song, layout, slot, x, y).or_else(|| clip_under(song, layout, slot, x, y)).unwrap_or(Under::Empty)
    }

    /// Points before lines, and the envelope that is edited before others.
    fn line_under(&self, song: &Song, layout: &Layout, slot: &Slot, x: i32, y: i32) -> Option<Under> {
        if !layout.px(slot.lines).contains(x, y) {
            return None;
        }
        // Over clips no more is taken away from them than has to be; beside the lane there is nothing else to hit.
        let reach = if layout.across { NEAR + 1 } else { 2 * NEAR + 1 };
        let envelopes = || song.lanes[slot.index].envelopes.iter().filter(|envelope| envelope.shown);
        let points = envelopes().flat_map(|envelope| {
            envelope.points.iter().enumerate().map(|(index, point)| {
                let (px, py) = layout.point(slot, point.at, point.value);
                let off = (px - x).abs().max((py - y).abs());
                (f64::from(off), envelope.id, Under::Point { envelope: envelope.id, index })
            })
        });
        let lines = envelopes().flat_map(|envelope| {
            pieces(layout, slot, &envelope.points).into_iter().map(|piece| {
                let under = Under::Line { envelope: envelope.id, index: piece.from.map_or(0, |from| from + 1) };
                (distance((x, y), piece.ends), envelope.id, under)
            })
        });
        self.closest(points, reach).or_else(|| self.closest(lines, reach))
    }

    /// Of several that are close enough the closest, but rather the one that is edited.
    fn closest(&self, found: impl Iterator<Item = (f64, EnvelopeId, Under)>, reach: i32) -> Option<Under> {
        let favour = |id| if Some(id) == self.envelope { f64::from(NEAR) } else { 0.0 };
        let close = found.filter(|(off, ..)| *off <= f64::from(reach)).map(|(off, id, under)| (off - favour(id), under));
        // Of points in the same place the last: it can be pulled on.
        close.reduce(|best, next| if next.0 <= best.0 { next } else { best }).map(|(_, under)| under)
    }

    fn press(&mut self, ctx: &mut Ctx, song: &Song, layout: &Layout, spot: Spot, event: &MouseEvent) {
        let step = self.step.beats(song);
        let beat = grid::down(spot.beat, step);
        self.typed = None;
        let under = self.under(song, layout, spot.x, spot.y);
        let double = event.clicks >= 2;
        let mut lead = None;
        let grab = match under {
            Under::Nothing => return,
            Under::Ruler if double => {
                self.go(ctx, None, beat);
                return self.run(ctx, Cmd::Marker);
            }
            Under::Ruler => Grab::Loop,
            Under::Mute(id) | Under::Solo(id) => {
                ctx.session.lane = Some(id);
                return self.run(ctx, if under == Under::Mute(id) { Cmd::MuteLane } else { Cmd::SoloLane });
            }
            Under::Name(id) => {
                let beat = ctx.session.beat;
                self.go(ctx, Some(id), beat);
                self.reveal = false;
                if double {
                    self.run(ctx, Cmd::RenameLane);
                }
                return;
            }
            Under::LaneEdge(id) => {
                let Some(size) = song.lane(id).map(|lane| self.size(lane)) else { return };
                Grab::LaneSize(id, if layout.across { size.rows } else { size.cols })
            }
            Under::Point { envelope, index } => {
                let at = edit::envelope(song, envelope).map_or(beat, |(_, envelope)| envelope.points[index].at);
                self.go(ctx, spot.lane, at);
                self.envelope = Some(envelope);
                Grab::Point { envelope, index }
            }
            Under::Line { envelope, index } => {
                self.go(ctx, spot.lane, beat);
                self.envelope = Some(envelope);
                Grab::NewPoint { envelope, index }
            }
            Under::Clip(id, part) => {
                lead = Some(id);
                let chosen = self.chosen(song, ctx.session);
                let (ids, single) = if chosen.contains(&id) { (chosen, false) } else { (vec![id], true) };
                let mark = self.mark.filter(|_| !single);
                self.go(ctx, spot.lane, beat);
                (self.mark, self.clicked, self.envelope) = (mark, Some(id), None);
                if single && !event.mods.shift {
                    self.picks.clear();
                }
                if double {
                    return self.open(ctx);
                }
                match part {
                    Part::Body => Grab::Clips { ids, copy: event.mods.ctrl },
                    Part::Start => Grab::Starts(ids),
                    Part::End => Grab::Ends(ids),
                    Part::FadeIn => Grab::FadeIn(id),
                    Part::FadeOut => Grab::FadeOut(id),
                    Part::Gain => Grab::Gain(ids),
                }
            }
            Under::Empty => {
                self.go(ctx, spot.lane, beat);
                if !event.mods.shift {
                    self.unmark();
                }
                self.envelope = None;
                if double {
                    return self.run(ctx, Cmd::ChoosePattern);
                }
                Grab::Block
            }
        };
        self.reveal = false;
        let step = (!event.mods.shift).then_some(step);
        self.drag = Some(Drag { grab, lead, from: spot, now: spot, step, moved: false });
    }

    fn press_right(&mut self, ctx: &mut Ctx, song: &Song, layout: &Layout, spot: Spot) {
        let beat = grid::down(spot.beat, self.step.beats(song));
        let under = self.under(song, layout, spot.x, spot.y);
        match under {
            Under::Point { envelope, index } => {
                self.envelope = Some(envelope);
                ctx.edit("Remove point", |song| edit::remove_point(song, envelope, index));
                return;
            }
            Under::Clip(id, _) if !self.chosen(song, ctx.session).contains(&id) => {
                self.unmark();
                self.go(ctx, spot.lane, beat);
                (self.clicked, self.envelope) = (Some(id), None);
            }
            Under::Clip(..) => {}
            Under::Line { envelope, .. } => {
                self.go(ctx, spot.lane, beat);
                self.envelope = Some(envelope);
            }
            Under::Empty | Under::Ruler => {
                // The menu may be wanted for the block that is marked: only a click outside of it forgets it.
                if self.mark.is_none_or(|mark| spot.beat < mark.from || spot.beat >= mark.to) {
                    let lane = if under == Under::Empty { spot.lane } else { None };
                    self.unmark();
                    self.go(ctx, lane, beat);
                }
            }
            Under::Name(id) | Under::LaneEdge(id) | Under::Mute(id) | Under::Solo(id) => ctx.session.lane = Some(id),
            Under::Nothing => {}
        }
        self.reveal = false;
        self.open_menu(ctx, Some(layout.cell(spot.x, spot.y)));
    }

    fn pull(&mut self, song: &Song, layout: &Layout, spot: Spot, event: &MouseEvent) -> bool {
        let step = self.step.beats(song);
        let Some(drag) = &mut self.drag else { return false };
        drag.moved |= (spot.x - drag.from.x).abs() >= DEAD || (spot.y - drag.from.y).abs() >= DEAD;
        drag.step = (!event.mods.shift).then_some(step);
        if drag.moved {
            drag.now = spot;
        }
        // Going along time with a point that is only pulled up a little should not move it aside.
        if let Grab::Point { .. } = drag.grab {
            let aside = if layout.across { spot.x - drag.from.x } else { spot.y - drag.from.y };
            if aside.abs() < DEAD * 2 {
                drag.now.beat = drag.from.beat;
            }
        }
        let drag = drag.clone();
        if !drag.moved {
            return true;
        }
        match (&drag.grab, drag.from.lane, drag.now.lane) {
            (Grab::Block, Some(first), Some(last)) => {
                let (a, b) = (drag.from.beat.min(spot.beat), drag.from.beat.max(spot.beat));
                let up = |beat: f64| grid::down(beat, step) + step;
                let (from, to) = if event.mods.shift { (a, b.max(a + edit::LEAST)) } else { (grid::down(a, step), up(b)) };
                self.mark = Some(Mark { lanes: (first, last), from, to, anchor: grid::down(drag.from.beat, step) });
            }
            (Grab::LaneSize(id, before), ..) => {
                let Some(mut size) = song.lane(*id).map(|lane| self.size(lane)) else { return true };
                let (x, y) = (spot.x - drag.from.x, spot.y - drag.from.y);
                let by = |px: i32, cell: i32| (f64::from(px) / f64::from(cell)).round() as i32;
                match layout.across {
                    true => size.rows = (before + by(y, self.font.height())).clamp(1, 30),
                    false => size.cols = (before + by(x, self.font.width())).clamp(8, 60),
                }
                self.sizes.insert(*id, size);
            }
            _ => {}
        }
        // Past the edge the view goes along.
        let body = layout.body_px();
        let (at, low, high) = if layout.across { (spot.x, body.x, body.right()) } else { (spot.y, body.y, body.bottom()) };
        if !matches!(drag.grab, Grab::LaneSize(..)) && (at < low || at >= high) {
            let by = (layout.span() / 40.0).max(step.min(layout.span() / 4.0));
            self.from = (self.from + if at < low { -by } else { by }).max(0.0);
        }
        true
    }

    fn let_go(&mut self, ctx: &mut Ctx) -> bool {
        let Some(drag) = self.drag.take() else { return false };
        if !drag.moved && !matches!(drag.grab, Grab::NewPoint { .. }) {
            match drag.lead {
                // Shift was held: one clip more, or one less.
                Some(id) if drag.step.is_none() => self.pick(id),
                Some(id) => {
                    self.unmark();
                    self.clicked = Some(id);
                }
                None if drag.grab == Grab::Loop => {
                    let beat = grid::down(drag.from.beat, self.step.beats(ctx.ws.song()));
                    self.go(ctx, None, beat);
                }
                None => {}
            }
            return true;
        }
        if matches!(drag.grab, Grab::Block | Grab::LaneSize(..)) {
            if let (Grab::Block, Some(mark)) = (&drag.grab, self.mark) {
                (ctx.session.lane, ctx.session.beat) = (Some(mark.lanes.0), mark.anchor);
            }
            return true;
        }
        if let Some((new, by)) = ctx.edit(drag.label(), |song| drag.apply(song)) {
            if let Grab::Point { .. } | Grab::NewPoint { .. } = &drag.grab {
                ctx.session.beat = by;
            }
            if let Grab::Clips { ids, .. } = &drag.grab {
                ctx.session.beat = (ctx.session.beat + by).max(0.0);
                ctx.session.lane = drag.now.lane.or(ctx.session.lane);
                self.mark = None;
                let ids = if new.is_empty() { ids.clone() } else { new };
                self.clicked = ids.first().copied().filter(|_| ids.len() == 1).or(drag.lead);
                self.picks = if ids.len() > 1 { ids } else { Vec::new() };
            }
        }
        true
    }

    fn wheel(&mut self, ctx: &mut Ctx, layout: &Layout, event: &MouseEvent, (x, y): (f32, f32)) {
        let over_heads = layout.across && layout.px(layout.heads).contains(event.x, event.y);
        if event.mods.ctrl {
            return self.zoom_by(ctx, 1.25f64.powf(f64::from(y)), Some(layout.beat_at(event.x, event.y)));
        }
        if event.mods.shift || over_heads {
            let last = ctx.ws.song().lanes.len().saturating_sub(1) as i32;
            self.first_lane = (self.first_lane as i32 - y.signum() as i32).clamp(0, last) as usize;
            return;
        }
        let lines = f64::from(if x != 0.0 { x } else { -y });
        let by = if layout.across { layout.span() / 12.0 } else { 3.0 * self.step.beats(ctx.ws.song()) };
        self.from = (self.from + lines * by).max(0.0);
    }
}

fn spot(layout: &Layout, event: &MouseEvent) -> Spot {
    let slot = layout.slot_at(event.x, event.y);
    let value = slot.map_or(0.0, |slot| layout.value_at(slot, event.x, event.y));
    Spot { x: event.x, y: event.y, beat: layout.beat_at(event.x, event.y), lane: slot.map(|slot| slot.id), value }
}

/// How far a pixel is from a straight line, in pixels.
fn distance((x, y): (i32, i32), (a, b): ((i32, i32), (i32, i32))) -> f64 {
    let (dx, dy) = (f64::from(b.0) - f64::from(a.0), f64::from(b.1) - f64::from(a.1));
    let (px, py) = (f64::from(x) - f64::from(a.0), f64::from(y) - f64::from(a.1));
    let along = ((px * dx + py * dy) / (dx * dx + dy * dy).max(1.0)).clamp(0.0, 1.0);
    (px - along * dx).hypot(py - along * dy)
}

/// Beats of one step of the scroll bar.
pub fn scroll_unit(song: &Song, step: f64, across: bool) -> f64 {
    if across { edit::bar(song) / 4.0 } else { step }
}

/// The uppermost clip under a pixel, and which part of it.
fn clip_under(song: &Song, layout: &Layout, slot: &Slot, x: i32, y: i32) -> Option<Under> {
    let mut clips: Vec<_> = song.lanes[slot.index].clips.iter().collect();
    clips.sort_by(|a, b| b.start.total_cmp(&a.start));
    let place = |clip: &hum_song::Clip| layout.box_of(slot, clip.start, clip.length);
    let clip = clips.into_iter().find(|clip| place(clip).contains(x, y))?;
    let place = place(clip);
    let (after, before) =
        if layout.across { (x - place.x, place.right() - 1 - x) } else { (y - place.y, place.bottom() - 1 - y) };
    let part = match &clip.content {
        _ if after + before < NEAR * 3 => Part::Body,
        ClipContent::Audio(audio) if layout.across => {
            let picture = layout.picture_of(place);
            let top = y - place.y < NEAR || (y - picture.y).abs() <= NEAR;
            let px = |seconds: f64| (clip.length * seconds / edit::lasts(song, clip) * layout.px_per_beat).round() as i32;
            match () {
                _ if top && (after - px(audio.fade_in)).abs() <= NEAR + 2 => Part::FadeIn,
                _ if top && (before - px(audio.fade_out)).abs() <= NEAR + 2 => Part::FadeOut,
                _ if after < NEAR => Part::Start,
                _ if before < NEAR => Part::End,
                _ if top => Part::Gain,
                _ => Part::Body,
            }
        }
        _ if after < NEAR => Part::Start,
        _ if before < NEAR => Part::End,
        _ => Part::Body,
    };
    Some(Under::Clip(clip.id, part))
}
