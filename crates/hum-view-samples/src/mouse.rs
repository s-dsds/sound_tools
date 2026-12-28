//! The mouse: selecting, pulling ends and markers, drawing samples, zooming and scrolling.

use crate::commands::Need;
use crate::draw_wave::lanes;
use crate::process::Process;
use crate::record::tidy_slices;
use crate::{Over, SamplesView};
use hum_screen::input::{MouseButton, MouseEvent, MouseKind};
use hum_screen::widgets::Reply;
use hum_screen::{Font, Rect};
use hum_ui::Ctx;
use sample_ops::Channels;

/// Pixels on each side of a line that take hold of it.
const NEAR: i32 = 4;
/// From so many pixels for a frame on the mouse draws.
pub const PENCIL: f64 = 8.0;
/// One notch of the wheel.
const NOTCH: f64 = 1.25;

#[derive(Clone, Debug, PartialEq)]
pub enum Drag {
    /// One end of the selection follows, or the cursor.
    Select,
    Overview,
    /// A slice point, by where it is now, and how far beside its line it was taken.
    Slice(u64, i32),
    LoopStart,
    LoopEnd,
    Pencil { channels: Channels, lane: Rect, path: Vec<(usize, f32)> },
}

impl SamplesView {
    pub(crate) fn is_pencil(&self) -> bool {
        self.place.scale.px_per_frame() >= PENCIL && self.has(Need::Sound)
    }

    pub(crate) fn on_mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent) -> bool {
        if !matches!(self.over, Over::Nothing) {
            self.over_mouse(ctx, event);
            return true;
        }
        match event.kind {
            MouseKind::Down(MouseButton::Right) => {
                self.open_menu((event.x / 8, event.y / 16));
                true
            }
            MouseKind::Down(MouseButton::Left) => self.take(ctx, event),
            MouseKind::Move => self.pull(ctx, event),
            MouseKind::Up(MouseButton::Left) => self.let_go(ctx),
            MouseKind::Wheel { x, y } => self.wheel(event, f64::from(x), f64::from(y)),
            _ => false,
        }
    }

    fn over_mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent) {
        match &mut self.over {
            Over::Nothing => {}
            Over::Menu { menu, .. } => {
                let reply = menu.mouse(event);
                // A click beside the menu closes all of it.
                match reply {
                    Reply::Cancelled => self.over = Over::Nothing,
                    reply => self.menu_reply(ctx, reply),
                }
            }
            Over::Ask { ask, prompt } => {
                let (ask, reply) = (*ask, prompt.mouse(event));
                self.answered(ctx, ask, reply);
            }
            Over::Confirm { prompt, id } => {
                let (id, reply) = (*id, prompt.mouse(event));
                self.confirmed(ctx, id, reply);
            }
            Over::Effects(_) => self.effects_mouse(ctx, event),
        }
    }

    /// The left button went down.
    fn take(&mut self, ctx: &mut Ctx, event: &MouseEvent) -> bool {
        let layout = self.layout;
        let reply = self.pool.mouse(event);
        if reply != Reply::Ignored {
            self.in_pool = true;
            match reply {
                Reply::Changed(index) => self.choose(ctx, index),
                Reply::Chosen(_) => self.run(ctx, crate::commands::Cmd::PlayAll),
                _ => {}
            }
            return true;
        }
        if !self.has(Need::Sample) || self.frames == 0 {
            return false;
        }
        let inside = |rect: Rect| rect.contains(event.x, event.y);
        if inside(layout.more().pixels(Font::Tall)) && self.page_mark().is_some() {
            return self.turn_page(false);
        }
        if inside(layout.overview) {
            self.in_pool = false;
            self.drag = Some(Drag::Overview);
            return self.pull(ctx, event);
        }
        if inside(layout.flags) {
            self.in_pool = false;
            if let Some(flag) = self.flag_at(event.x) {
                if event.clicks > 1 {
                    let at = self.place.scale.nearest(event.x + NEAR - layout.wave.x, self.frames);
                    self.place.select(self.slice_at(at), self.frames);
                } else {
                    self.drag = Some(flag);
                }
                return true;
            }
        }
        if !inside(layout.flags) && !inside(layout.wave) && !inside(layout.ruler) {
            return false;
        }
        self.in_pool = false;
        let at = self.place.scale.nearest(event.x - layout.wave.x, self.frames);
        if event.clicks > 1 {
            self.place.select(self.slice_at(at), self.frames);
            return true;
        }
        if inside(layout.wave) && self.is_pencil() && !event.mods.shift {
            return self.start_pencil(ctx, event);
        }
        let x = |frame: usize| layout.wave.x + self.place.scale.x(frame);
        if let Some(range) = self.place.selection().filter(|_| !event.mods.shift) {
            // The end that is pulled becomes the cursor.
            for (end, other) in [(range.end, range.start), (range.start, range.end)] {
                if (x(end) - event.x).abs() <= NEAR {
                    (self.place.cursor, self.place.anchor) = (end, other);
                    self.drag = Some(Drag::Select);
                    return true;
                }
            }
        }
        self.place.go(at, event.mods.shift, self.frames);
        self.drag = Some(Drag::Select);
        true
    }

    /// The slice point or loop end whose line or number is under the pointer.
    fn flag_at(&self, x: i32) -> Option<Drag> {
        let sample = self.sample.as_ref()?;
        let line = |frame: usize| self.layout.wave.x + self.place.scale.x(frame);
        let off = |frame: usize| (line(frame) - x).abs();
        let slice = |(i, at): (usize, &u64)| {
            let beside = x - line(*at as usize);
            // The first slice has no line; its number is 1.
            let number = 4 + 8 * format!("{:X}", i + 2).len() as i32;
            let off = if (0..number).contains(&beside) { beside.min(NEAR) } else { beside.abs() };
            (off, Drag::Slice(*at, beside))
        };
        // Of two numbers that lie over each other the right one is on top.
        let mut found: Vec<(i32, Drag)> = sample.slices.iter().enumerate().rev().map(slice).collect();
        if let Some(turn) = self.turn() {
            found.extend([(off(turn.start), Drag::LoopStart), (off(turn.end), Drag::LoopEnd)]);
        }
        found.into_iter().filter(|(off, _)| *off <= NEAR).min_by_key(|(off, _)| *off).map(|(_, drag)| drag)
    }

    fn start_pencil(&mut self, ctx: &mut Ctx, event: &MouseEvent) -> bool {
        if !self.is_free(ctx) {
            return true;
        }
        let lanes = lanes(self.layout.wave, self.lane_count());
        let at = lanes.iter().position(|lane| event.y < lane.bottom()).unwrap_or(lanes.len() - 1);
        let channels = if lanes.len() > 1 { Channels::only(at) } else { Channels::ALL };
        self.drag = Some(Drag::Pencil { channels, lane: lanes[at], path: Vec::new() });
        self.pull(ctx, event)
    }

    /// The pointer moved.
    fn pull(&mut self, ctx: &mut Ctx, event: &MouseEvent) -> bool {
        let (scale, frames, left) = (self.place.scale, self.frames, self.layout.wave.x);
        let at = scale.nearest(event.x - left, frames);
        let tall = self.tall;
        match &mut self.drag {
            // The scroll bar of the list may be held.
            None => return self.pool.mouse(event) != Reply::Ignored,
            Some(Drag::Select) => {
                // Beyond the edge the picture follows.
                let beyond = (event.x - left).min(0) + (event.x - left - scale.width).max(0);
                if beyond != 0 {
                    self.place.scale = scale.moved(f64::from(beyond) * scale.per_px, frames);
                }
                self.place.cursor = at;
            }
            Some(Drag::Overview) => {
                let share = f64::from(event.x - left) / f64::from(self.layout.overview.w.max(1));
                self.place.scale = scale.centered(share.clamp(0.0, 1.0) * frames as f64, frames);
            }
            Some(Drag::Slice(was, beside)) => {
                let at = scale.nearest(event.x - *beside - left, frames);
                let (from, to) = (*was, at.clamp(1, frames.max(2) - 1) as u64);
                let taken = self.sample.as_ref().is_some_and(|sample| sample.slices.contains(&to));
                if to != from && !taken {
                    *was = to;
                    self.edit_sample(ctx, "Move slice point", true, |sample| {
                        let moved = sample.slices.iter().map(|at| if *at == from { to } else { *at } as usize);
                        sample.slices = tidy_slices(moved, frames);
                    });
                }
            }
            Some(end @ (Drag::LoopStart | Drag::LoopEnd)) => {
                let start = *end == Drag::LoopStart;
                self.edit_sample(ctx, "Move loop", true, |sample| {
                    if let Some(turn) = &mut sample.looping {
                        if start {
                            turn.start = (at as u64).min(turn.end.saturating_sub(1));
                        } else {
                            turn.end = (at as u64).max(turn.start + 1);
                        }
                    }
                });
            }
            Some(Drag::Pencil { lane, path, .. }) => {
                let at = at.min(frames.saturating_sub(1));
                let half = f64::from(lane.h / 2 - 2).max(1.0) * tall;
                let value = (f64::from(lane.y + lane.h / 2 - event.y) / half).clamp(-1.0, 1.0) as f32;
                match path.last_mut() {
                    Some(last) if last.0 == at => last.1 = value,
                    _ => path.push((at, value)),
                }
            }
        }
        true
    }

    fn let_go(&mut self, ctx: &mut Ctx) -> bool {
        match self.drag.take() {
            None => return self.pool.mouse(&MouseEvent::up(0, 0)) != Reply::Ignored,
            Some(Drag::Slice(..) | Drag::LoopStart | Drag::LoopEnd) => ctx.ws.settle(),
            Some(Drag::Pencil { channels, path, .. }) => self.process(ctx, Process::Draw(channels, path)),
            _ => {}
        }
        true
    }

    fn wheel(&mut self, event: &MouseEvent, x: f64, y: f64) -> bool {
        if self.pool.mouse(event) != Reply::Ignored {
            return true;
        }
        if self.layout.info.pixels(Font::Tall).contains(event.x, event.y) && y != 0.0 {
            return self.turn_page(y > 0.0);
        }
        let pictures = Rect { y: self.layout.overview.y, h: self.layout.wave.bottom() - self.layout.overview.y, ..self.layout.wave };
        if !pictures.contains(event.x, event.y) || self.frames == 0 {
            return false;
        }
        let sideways = if x != 0.0 { x } else { -y };
        if event.mods.ctrl {
            self.taller(NOTCH.powf(y));
        } else if event.mods.shift || x != 0.0 {
            let by = sideways * self.place.scale.span() / 10.0;
            self.place.scale = self.place.scale.moved(by, self.frames);
        } else {
            let at = self.place.scale.nearest(event.x - self.layout.wave.x, self.frames);
            self.zoom(NOTCH.powf(-2.0 * y), at);
        }
        true
    }
}
