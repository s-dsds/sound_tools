//! The amps and effects, and how they are wired.
//!
//! For now a placeholder: a card for each box of the rig with its switch and its knobs, and the level of
//! each cable. The shelf, the canvas and the box in large come in its place.

use super::{widgets, Ctx, MARGIN};
use crate::core::Nudge;
use string_engine::params::{box_at, rig, RIG};
use string_engine::rig::{names, BOXES, KNOBS};
use ui_kit::{Rect, Ui};

const COLUMNS: usize = 3;
const ROWS: usize = BOXES.div_ceil(COLUMNS);
/// Rows of the cables.
const ROW: f32 = 31.0;
const THROW: usize = RIG.at(rig::THROW);

#[derive(Default)]
pub struct Page;

pub(super) struct Parts {
    boxes: Rect,
    cables: Rect,
    pub throw: Rect,
}

pub(super) fn parts(area: Rect) -> Parts {
    let mut boxes = area.inset_xy(MARGIN, 0.0);
    boxes.take_top(10.0);
    let mut cables = boxes.take_right(180.0);
    boxes.take_right(8.0);
    let throw = cables.take_bottom(26.0);
    cables.take_bottom(8.0);
    Parts { boxes, cables, throw }
}

impl super::Page for Page {
    fn frame(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
        let at = parts(area);
        let doc = ctx.doc.clone();
        let there = (0..BOXES).filter(|place| doc.rig.device(*place).is_some());
        for (i, place) in there.enumerate() {
            card(ui, at.boxes.row(i / COLUMNS, ROWS, 8.0).column(i % COLUMNS, COLUMNS, 8.0), ctx, place);
        }
        cables(ui, at.cables, ctx);
        ctx.momentary(ui, THROW, at.throw, "Throw");
    }
}

/// One box: its name, its switch, its knobs in two columns.
fn card(ui: &mut Ui, area: Rect, ctx: &mut Ctx, place: usize) {
    let name = names::box_name(&ctx.doc.rig, place).unwrap_or_default();
    widgets::card(ui, area, &name, "");
    ctx.switch(ui, box_at(place, 0), Rect::new(area.right() - 42.0, area.y + 5.0, 28.0, widgets::SLIDER), "");
    let room = Rect::new(area.x + 14.0, area.y + 34.0, area.w - 28.0, area.h - 38.0);
    let knobs = (1..=KNOBS).map(|offset| box_at(place, offset)).filter(|index| ctx.core.in_use(*index));
    let knobs: Vec<usize> = knobs.collect();
    for (i, index) in knobs.iter().copied().enumerate() {
        let cell = room.column(i % 2, 2, 16.0).row(i / 2, knobs.len().div_ceil(2).max(3), 3.0);
        let label = ctx.spec(index).name;
        ctx.control(ui, index, cell, label);
    }
}

fn cables(ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
    let room = widgets::card(ui, area, "Cables", "");
    let doc = ctx.doc.clone();
    let there = doc.rig.cables.iter().enumerate().filter_map(|(i, cable)| Some((i, (*cable)?)));
    for (row, (i, cable)) in there.enumerate().take((room.h / ROW) as usize) {
        let at = Rect::new(room.x, room.y + ROW * row as f32, room.w, widgets::SLIDER);
        let label = format!("{} \u{2192} {}", ctx.end_name(cable.from), ctx.end_name(cable.to));
        let text = format!("{:.0} %", cable.gain * 100.0);
        let slide = widgets::slider(ui, Ui::id_n(Ui::id("cable"), i), at, &label, &text, f64::from(cable.gain) / 2.0, 0.5);
        if slide.began {
            ctx.begin_gesture();
        }
        if let Some(to) = slide.value {
            ctx.nudge_rig(Nudge::Cable(i), "Cable level", |board| {
                if let Some(cable) = &mut board.rig.cables[i] {
                    cable.gain = 2.0 * to as f32;
                }
            });
        }
    }
}
