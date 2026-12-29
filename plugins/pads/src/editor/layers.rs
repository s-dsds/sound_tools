//! The selected pad's layers, one row per layer in slot order (the order Round robin plays
//! them in): what it plays, mute, level and velocity range; drag a row to reorder. Under the
//! rows, a place to drop more samples and buttons to add a drum or a sample. An empty pad gets
//! an invitation instead.

use super::browser_panel::Purpose;
use super::colors::{layer_color, model_color};
use super::controls::{caption, fit, select_box, spinner};
use super::glyphs::{drum_glyph, sample_glyph, source_glyph};
use super::pads::{drum_at, drum_items, is_drag};
use super::{pad_code, Editor};
use crate::doc::{DropAs, LayerDoc, SourceDoc};
use crate::pool::SampleStatus;
use drum_synth::{Family, Model, Sound};
use pads_engine::{layer_index, LAYERS, LAYER_MODES, LAYER_SPECS};
use std::sync::Arc;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

const ROW_H: f32 = 46.0;
const ROW_GAP: f32 = 4.0;
const ADD_DRUM: &str = "add-drum";
/// How close to an end of the velocity bar a press grabs that end, in pixels.
const GRAB: f32 = 7.0;

/// The mouse holding a layer row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerPress {
    pub slot: usize,
    pub dragging: bool,
}

/// Which part of a velocity range a drag moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grab {
    Low,
    High,
    Both,
}

/// A velocity range being dragged, and where it was when the drag began.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VelocityGrab {
    slot: usize,
    grab: Grab,
    lo: f32,
    hi: f32,
}

/// Where velocity `v` (1..=127) sits along `bar`.
pub fn velocity_x(bar: Rect, v: f32) -> f32 {
    bar.x + (v.clamp(1.0, 127.0) - 1.0) / 126.0 * bar.w
}

/// What a press at `x` on the velocity bar of a layer playing `lo..=hi` takes hold of: the
/// nearer end when close to one, the whole range when inside it, else the end on that side.
pub fn velocity_grab(bar: Rect, lo: f32, hi: f32, x: f32) -> Grab {
    let (xl, xh) = (velocity_x(bar, lo), velocity_x(bar, hi));
    let (dl, dh) = ((x - xl).abs(), (x - xh).abs());
    if dl <= GRAB || dh <= GRAB {
        if dl < dh || (dl == dh && x < xl) {
            Grab::Low
        } else {
            Grab::High
        }
    } else if x > xl && x < xh {
        Grab::Both
    } else if x <= xl {
        Grab::Low
    } else {
        Grab::High
    }
}

/// The range after dragging `grab` of `lo..=hi` by `dv` velocity steps: an end stops at the
/// other one, the whole range keeps its width and stays within 1..=127.
pub fn velocity_move(grab: Grab, lo: f32, hi: f32, dv: f32) -> (f32, f32) {
    let dv = dv.round();
    match grab {
        Grab::Low => ((lo + dv).clamp(1.0, hi), hi),
        Grab::High => (lo, (hi + dv).clamp(lo, 127.0)),
        Grab::Both => {
            let shift = dv.clamp(1.0 - lo, 127.0 - hi);
            (lo + shift, hi + shift)
        }
    }
}

/// Where the text of a velocity range `w` wide starts on `bar`: inside the range when it fits,
/// else in the wider space beside it.
pub fn label_x(bar: Rect, xl: f32, xh: f32, w: f32) -> f32 {
    let (left, right) = (xl - bar.x, bar.right() - xh);
    let x = if xh - xl >= w + 8.0 {
        (xl + xh - w) * 0.5
    } else if left >= right {
        (bar.x + xl - w) * 0.5
    } else {
        (xh + bar.right() - w) * 0.5
    };
    x.clamp(bar.x, (bar.right() - w).max(bar.x))
}

/// The row a dragged layer lands on when let go at `y`, for `rows` rows from `top`.
pub fn row_at(top: f32, rows: usize, y: f32) -> usize {
    let at = ((y - top) / (ROW_H + ROW_GAP)).floor();
    (at.max(0.0) as usize).min(rows.saturating_sub(1))
}

impl Editor {
    /// What a layer is called: the factory sound it is, else its model; or its file.
    pub(super) fn layer_name(&self, layer: &LayerDoc) -> String {
        match &layer.source {
            SourceDoc::Synth(sound) => match self.sounds.iter().find(|(_, s)| s == sound) {
                Some((name, _)) => (*name).to_owned(),
                None => format!("{} (edited)", sound.model.name()),
            },
            SourceDoc::Sample { .. } => layer.source.name(),
        }
    }

    pub(super) fn layer_list(&mut self, ui: &mut Ui, area: Rect, pad: usize, selected: usize) {
        let t = ui.theme;
        let doc = Arc::clone(&self.doc);
        let p = &doc.pads[pad];
        let drop = ui.drop_target(area);
        if !drop.files.is_empty() {
            let first = p.free_slot();
            if self.core.drop_files(pad, &drop.files, DropAs::Layers) == 0 {
                self.notify("Nothing added: no audio files there, or all eight layers are in use", true);
            } else if let Some(slot) = first {
                self.layer_of[pad] = slot;
            }
        }
        ui.panel(area);
        if drop.hovered {
            ui.p.rrect_stroke(area, t.radius + 2.0, 2.0, t.accent2);
        }
        let mut inner = area.inset(10.0);
        let mut head = inner.take_top(24.0);
        let mode_key = pads_engine::pad_index("mode");
        let mode = mode_key.map_or(0.0, |i| p.values[i]) as usize;
        let mode_rect = head.take_right(112.0).centered(112.0, 22.0);
        let count = p.layer_count();
        caption(ui, head, &format!("LAYERS  {count}/{LAYERS}"));
        let id = Ui::id("layer-mode");
        let accent = if mode > 0 { t.accent2 } else { t.text_dim };
        if mode > 0 {
            ui.p.rrect(mode_rect.inset(-1.0), t.radius, t.accent2.alpha(0.35));
        }
        if select_box(ui, id, mode_rect, LAYER_MODES.get(mode).copied().unwrap_or(""), accent, false) {
            ui.open_menu(id, mode_rect, LAYER_MODES.iter().map(|s| (*s).to_owned()).collect(), Some(mode));
        }
        if let (Some(choice), Some(index)) = (ui.menu_result(id), mode_key) {
            self.core.edit(|d| d.pads[pad].values[index] = choice as f32);
        }
        if let Some(index) = mode_key {
            self.hover(ui, mode_rect, pads_engine::PAD_SPECS[index].hint);
        }
        inner.take_top(8.0);

        let slots: Vec<usize> = (0..LAYERS).filter(|&s| p.layers[s].is_some()).collect();
        let top = inner.y;
        for (n, &slot) in slots.iter().enumerate() {
            let row = Rect::new(inner.x, top + n as f32 * (ROW_H + ROW_GAP), inner.w, ROW_H);
            if let Some(layer) = &p.layers[slot] {
                self.layer_row(ui, pad, slot, n, row, slot == selected, layer, mode > 0);
            }
        }
        // A row being dragged: where it would land, and landing it.
        if let Some(press) = self.layer_press.filter(|p| p.dragging) {
            let to = row_at(top, slots.len(), ui.input.mouse.y);
            let from = slots.iter().position(|&s| s == press.slot).unwrap_or(to);
            if to != from {
                let y = if to > from { top + (to + 1) as f32 * (ROW_H + ROW_GAP) - ROW_GAP * 0.5 } else { top + to as f32 * (ROW_H + ROW_GAP) - ROW_GAP * 0.5 };
                ui.p.rrect(Rect::new(inner.x, y - 1.0, inner.w, 2.0), 1.0, t.accent2);
            }
            ui.set_cursor(MouseCursor::Move);
            self.hint = "Drop the layer where it should go: the order is the order Round robin plays them in.".to_owned();
            if ui.input.released || !ui.input.down {
                if to != from && !ui.input.let_go {
                    let target = slots[to];
                    self.core.edit(|d| d.move_layer(pad, press.slot, target));
                    self.layer_of[pad] = target;
                }
                self.layer_press = None;
            }
        }
        let used = slots.len() as f32 * (ROW_H + ROW_GAP);
        let rest = Rect::new(inner.x, top + used + 4.0, inner.w, (inner.bottom() - top - used - 4.0).max(0.0));
        if p.free_slot().is_some() {
            self.add_zone(ui, rest, pad, drop.hovered);
        } else {
            ui.p.text_in(Rect::new(rest.x, rest.y, rest.w, 24.0), "All eight layers are in use.", Text::new(t.font_small, t.text_faint).align(Align::Center));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn layer_row(&mut self, ui: &mut Ui, pad: usize, slot: usize, n: usize, row: Rect, selected: bool, layer: &LayerDoc, ordered: bool) {
        let t = ui.theme;
        let color = layer_color(layer);
        let mut line = Rect::new(row.x + 8.0, row.y + 4.0, row.w - 12.0, 20.0);
        let remove = line.take_right(20.0);
        line.take_right(4.0);
        let mute = line.take_right(20.0);
        line.take_right(6.0);
        let number = line.take_left(14.0);
        let glyph = line.take_left(18.0);
        line.take_left(4.0);
        let name_rect = line;
        let mut lower = Rect::new(row.x + 8.0 + 36.0, row.y + 27.0, row.w - 12.0 - 36.0, 14.0);
        let level_rect = lower.take_left(86.0);
        lower.take_left(10.0);
        let bar = lower.inset_xy(2.0, 2.0);

        // The row under its controls; the controls before the row's own press, so they own
        // theirs.
        let dragged = self.layer_press.is_some_and(|p| p.slot == slot && p.dragging);
        let fill = if selected { t.control_hover } else if ui.hovers(row) { t.control } else { t.panel.mix(t.control, 0.45) };
        ui.p.rrect(row, t.radius, if dragged { fill.alpha(0.6) } else { fill });
        if selected {
            ui.p.rrect(Rect::new(row.x, row.y + 6.0, 3.0, row.h - 12.0), 1.5, color);
        }
        let mute_it = ui.interact(Ui::id_n(Ui::id("layer-mute"), slot), mute);
        if mute_it.clicked {
            self.core.edit(|d| {
                if let Some(l) = d.layer_mut(pad, slot) {
                    l.mute = !l.mute;
                }
            });
        }
        let remove_it = ui.interact(Ui::id_n(Ui::id("layer-remove"), slot), remove);
        if remove_it.clicked {
            self.core.edit(|d| d.remove_layer(pad, slot));
        }
        let level_index = layer_index("level").unwrap_or(0);
        let level_spec = &LAYER_SPECS[level_index];
        let level = layer.values[level_index];
        let slide = ui.slider(Ui::id_n(Ui::id("layer-level"), slot), level_rect, f64::from(level_spec.to_normalized(level)), f64::from(level_spec.to_normalized(level_spec.default)), color.mix(t.text_dim, 0.3));
        let change = super::controls::Change {
            value: slide.value.map(|v| level_spec.from_normalized(v as f32)).filter(|v| *v != level),
            began: slide.began,
            ended: slide.ended,
        };
        self.apply(change, |d, v| {
            if let Some(l) = d.layer_mut(pad, slot) {
                l.values[level_index] = v;
            }
        });
        self.velocity_bar(ui, pad, slot, bar, layer, color);
        let it = ui.interact(Ui::id_n(Ui::id("layer-row"), slot), row);
        if it.pressed {
            self.layer_of[pad] = slot;
            self.layer_press = Some(LayerPress { slot, dragging: false });
        }
        if it.held && is_drag(it.from_press) {
            if let Some(press) = self.layer_press.as_mut().filter(|p| p.slot == slot) {
                press.dragging = true;
            }
        }
        // A click: no drag to land (the list lands drags).
        if it.released && self.layer_press.is_some_and(|p| p.slot == slot && !p.dragging) {
            self.layer_press = None;
        }

        let number_style = Text::new(t.font_small - 1.0, if ordered { t.accent2 } else { t.text_faint }).bold();
        ui.p.text_in(number, &(n + 1).to_string(), number_style.align(Align::Center));
        let status = layer.source.path().and_then(|path| self.file(path)).map(|f| f.status.clone());
        let c = glyph.center();
        let dim = |c: Color| if layer.mute { c.alpha(0.35) } else { c };
        match &status {
            Some(None | Some(SampleStatus::Loading)) => spinner(&mut ui.p, c, 5.0, self.time, t.text_dim),
            Some(Some(SampleStatus::Failed(_))) => sample_glyph(&mut ui.p, c, 13.0, t.danger),
            _ => source_glyph(&mut ui.p, c, 15.0, &layer.source, dim(color)),
        }
        let failed = matches!(status, Some(Some(SampleStatus::Failed(_))));
        let name_style = Text::new(t.font, dim(if failed { t.danger } else if selected { t.text } else { t.text.mix(t.text_dim, 0.4) }));
        let name = fit(&ui.p, &self.layer_name(layer), name_style, name_rect.w);
        ui.p.text_in(name_rect, &name, name_style);
        // Mute and remove.
        let mute_fill = if layer.mute { t.danger } else if mute_it.hovered { t.control_hover.mix(t.text, 0.1) } else { t.control };
        ui.p.rrect(mute, 4.0, mute_fill);
        let mute_ink = if layer.mute { super::colors::INK } else { t.text_dim };
        ui.p.text_in(mute, "M", Text::new(t.font_small, mute_ink).bold().align(Align::Center));
        let remove_ink = if remove_it.hovered { t.danger } else { t.text_faint };
        let x = remove.center();
        ui.p.line(Pos::new(x.x - 3.5, x.y - 3.5), Pos::new(x.x + 3.5, x.y + 3.5), 1.5, remove_ink);
        ui.p.line(Pos::new(x.x - 3.5, x.y + 3.5), Pos::new(x.x + 3.5, x.y - 3.5), 1.5, remove_ink);
        if mute_it.hovered || remove_it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }

        self.hover(ui, row, "Click to edit this layer below; drag it up or down to reorder.");
        self.hover(ui, mute, "Mute: a muted layer never plays and is never chosen.");
        self.hover(ui, remove, "Removes this layer (Undo brings it back).");
        if self.hovering(ui, level_rect) {
            self.hint = format!("Level of this layer: {}. Double-click for 0 dB.", level_spec.text(level));
        }
        if self.hovering(ui, bar) {
            let (lo, hi) = (layer.get("vel_lo"), layer.get("vel_hi"));
            self.hint = format!("Plays at velocities {lo:.0} to {hi:.0}: drag an end, or the middle to move both. Split layers by velocity for soft and hard hits.");
        }
    }

    /// The velocity range of a layer, as a bar with two ends to drag.
    fn velocity_bar(&mut self, ui: &mut Ui, pad: usize, slot: usize, bar: Rect, layer: &LayerDoc, color: Color) {
        let t = ui.theme;
        let (lo, hi) = (layer.get("vel_lo"), layer.get("vel_hi"));
        let it = ui.interact(Ui::id_n(Ui::id("layer-velocity"), slot), bar.inset_xy(-4.0, -3.0));
        if it.pressed {
            self.layer_of[pad] = slot;
            if it.double {
                self.core.edit(|d| {
                    if let Some(l) = d.layer_mut(pad, slot) {
                        l.set("vel_lo", 1.0);
                        l.set("vel_hi", 127.0);
                    }
                });
            } else {
                self.velocity_grab = Some(VelocityGrab { slot, grab: velocity_grab(bar, lo, hi, ui.input.mouse.x), lo, hi });
                self.begin_gesture();
            }
        }
        if let (true, Some(g)) = (it.held, self.velocity_grab.filter(|g| g.slot == slot)) {
            let dv = it.from_press.x / bar.w.max(1.0) * 126.0;
            let (new_lo, new_hi) = velocity_move(g.grab, g.lo, g.hi, dv);
            if (new_lo, new_hi) != (lo, hi) {
                self.core.edit(|d| {
                    if let Some(l) = d.layer_mut(pad, slot) {
                        l.set("vel_lo", new_lo);
                        l.set("vel_hi", new_hi);
                    }
                });
            }
        }
        if it.released {
            self.velocity_grab = None;
            self.end_gesture();
        }
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::EwResize);
        }
        ui.p.rrect(bar, bar.h * 0.5, t.well);
        let (xl, xh) = (velocity_x(bar, lo), velocity_x(bar, hi));
        let range = Rect::new(xl, bar.y, (xh - xl).max(2.0), bar.h);
        let full = lo <= 1.0 && hi >= 127.0;
        ui.p.rrect(range, bar.h * 0.5, color.alpha(if full { 0.35 } else { 0.7 }));
        let end = if it.hovered || it.held { t.text } else { t.text_dim };
        ui.p.rrect(Rect::new(xl - 1.0, bar.y - 2.0, 3.0, bar.h + 4.0), 1.5, end);
        ui.p.rrect(Rect::new(xh - 2.0, bar.y - 2.0, 3.0, bar.h + 4.0), 1.5, end);
        if !full || it.hovered || it.held {
            let text = format!("{lo:.0}\u{2013}{hi:.0}");
            let style = Text::new(t.font_small - 2.0, t.text).bold();
            let w = ui.p.text_width(&text, style);
            let x = label_x(bar, xl, xh, w);
            ui.p.text(Pos::new(x, bar.center().y), &text, style);
        }
    }

    /// Where more layers come from: drop files, or the two add buttons.
    fn add_zone(&mut self, ui: &mut Ui, rect: Rect, pad: usize, hovered: bool) {
        let t = ui.theme;
        let mut area = rect;
        let mut buttons = area.take_top(28.0);
        let half = (buttons.w - 8.0) / 2.0;
        let drum = buttons.take_left(half);
        buttons.take_left(8.0);
        self.add_buttons(ui, pad, drum, buttons);
        area.take_top(10.0);
        if area.h >= 60.0 {
            ui.p.rrect(area, t.radius, if hovered { t.accent2.alpha(0.08) } else { t.well.alpha(0.5) });
            ui.p.rrect_stroke(area, t.radius, 1.0, if hovered { t.accent2 } else { t.border.alpha(0.6) });
            let c = area.center();
            sample_glyph(&mut ui.p, Pos::new(c.x, c.y - 22.0), 22.0, if hovered { t.accent2 } else { t.text_faint });
            ui.p.text(Pos::new(c.x, c.y + 6.0), "Drop samples here to layer them", Text::new(t.font, t.text_dim).align(Align::Center));
            ui.p.text(Pos::new(c.x, c.y + 24.0), "one layer per file, up to eight", Text::new(t.font_small, t.text_faint).align(Align::Center));
        }
    }

    /// "+ Drum" (a menu of the factory drums) and "+ Sample" (the browser) for pad `pad`.
    fn add_buttons(&mut self, ui: &mut Ui, pad: usize, drum: Rect, sample: Rect) {
        let id = Ui::id(ADD_DRUM);
        if ui.button(id, drum, "+ Drum") {
            ui.open_menu_tree(id, drum, drum_items(&self.sounds));
        }
        if let Some([model, row]) = ui.menu_tree_result(id).as_deref() {
            if let Some((name, sound)) = drum_at(&self.sounds, *model, *row) {
                self.add_drum(pad, name, sound);
            }
        }
        if ui.button(Ui::id("add-sample"), sample, "+ Sample\u{2026}") {
            self.open_browser(Purpose::Layers(pad));
        }
        self.hover(ui, drum, "Adds a drum as a new layer: pick one of the factory sounds, played or synthesized, then shape it.");
        self.hover(ui, sample, "Opens the browser to add a sample as a new layer (several files: one layer each).");
    }

    /// Adds `sound` as a new layer of `pad`; an empty pad without a name takes the sound's.
    fn add_drum(&mut self, pad: usize, name: &str, sound: Sound) {
        let slot = self.core.edit(|d| {
            let was_empty = d.pads[pad].is_empty() && d.pads[pad].name.trim().is_empty();
            let slot = d.add_layer(pad, LayerDoc::synth(sound));
            if slot.is_some() && was_empty {
                d.rename_pad(pad, name);
            }
            slot
        });
        match slot {
            Some(slot) => self.layer_of[pad] = slot,
            None => self.notify("All eight layers are in use", true),
        }
    }

    /// The right-hand side for an empty pad: drop something here, or start from a drum.
    pub(super) fn invitation(&mut self, ui: &mut Ui, area: Rect, pad: usize) {
        let t = ui.theme;
        let drop = ui.drop_target(area);
        if !drop.files.is_empty() && self.core.drop_files(pad, &drop.files, DropAs::Layers) == 0 {
            self.notify("Nothing added: no audio files there", true);
        }
        ui.panel(area);
        let zone = area.inset(24.0);
        ui.p.rrect(zone, 12.0, if drop.hovered { t.accent2.alpha(0.08) } else { t.well.alpha(0.45) });
        ui.p.rrect_stroke(zone, 12.0, if drop.hovered { 2.0 } else { 1.0 }, if drop.hovered { t.accent2 } else { t.border });
        let c = zone.center();
        sample_glyph(&mut ui.p, Pos::new(c.x, c.y - 130.0), 40.0, if drop.hovered { t.accent2 } else { t.text_faint });
        let title = format!("{} is empty", pad_code(pad));
        ui.p.text(Pos::new(c.x, c.y - 82.0), &title, Text::new(t.font_large + 4.0, t.text).bold().align(Align::Center));
        ui.p.text(Pos::new(c.x, c.y - 56.0), "Drop a sample here, or add a drum", Text::new(t.font + 1.0, t.text_dim).align(Align::Center));
        ui.p.text(Pos::new(c.x, c.y - 36.0), "Several files become layers of this pad; drop them on the pads to spread them out.", Text::new(t.font_small, t.text_faint).align(Align::Center));
        let buttons = Rect::new(c.x - 150.0, c.y - 8.0, 300.0, 32.0);
        let drum = Rect::new(buttons.x, buttons.y, 146.0, buttons.h);
        let sample = Rect::new(buttons.right() - 146.0, buttons.y, 146.0, buttons.h);
        self.add_buttons(ui, pad, drum, sample);

        // One click for each kind of drum.
        let mut quick = Rect::new(c.x - 245.0, c.y + 40.0, 490.0, 240.0);
        let rows = [
            (Family::Played, "or start from a played drum"),
            (Family::Synth, "or a synthesized one"),
            (Family::Club, "or a clean and dense one, for clubs"),
        ];
        for (family, words) in rows {
            let title = quick.take_top(18.0);
            ui.p.text_in(title, words, Text::new(t.font_small, t.text_faint).align(Align::Center));
            let row = quick.take_top(56.0);
            quick.take_top(5.0);
            self.quick_drums(ui, row, pad, family);
        }
        if self.hint.is_empty() {
            self.hint = "This pad plays nothing yet: drop audio files here or on the pad, or add a drum.".to_owned();
        }
    }

    /// A button for each model of a family, for pad `pad`.
    fn quick_drums(&mut self, ui: &mut Ui, area: Rect, pad: usize, family: Family) {
        let t = ui.theme;
        let count = Model::of(family).count().max(1);
        let w = (area.w - 6.0 * (count - 1) as f32) / count as f32;
        for (i, model) in Model::of(family).enumerate() {
            let cell = Rect::new(area.x + i as f32 * (w + 6.0), area.y, w, area.h);
            let it = ui.interact(Ui::id_n(Ui::id("quick-drum"), model.index()), cell);
            let color = model_color(model);
            ui.p.rrect(cell, t.radius, if it.hovered || it.held { t.control_hover.mix(color, 0.15) } else { t.control });
            drum_glyph(&mut ui.p, Pos::new(cell.center().x, cell.y + 21.0), 20.0, model, color);
            // The heading already says what kind it is.
            let name = model.name();
            let name = name.strip_prefix("Synth ").or(name.strip_prefix("Club ")).unwrap_or(name);
            let name = name[..1].to_uppercase() + &name[1..];
            let style = Text::new(t.font_small, if it.hovered { t.text } else { t.text_dim }).align(Align::Center);
            ui.p.text_in(Rect::new(cell.x, cell.y + 37.0, cell.w, 18.0), &name, style);
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked {
                if let Some((name, sound)) = self.sounds.iter().find(|(_, s)| s.model == model).copied() {
                    self.add_drum(pad, name, sound);
                }
            }
            if self.hovering(ui, cell) {
                self.hint = format!("Starts this pad from the default {} sound; shape it to taste.", model.name().to_lowercase());
            }
        }
    }

    /// The layer editor's heading: what the layer is, and duplicating it.
    pub(super) fn layer_title(&mut self, ui: &mut Ui, rect: Rect, pad: usize, slot: usize, layer: &LayerDoc) {
        let t = ui.theme;
        let mut row = rect;
        let duplicate = row.take_right(84.0);
        row.take_right(8.0);
        let color = layer_color(layer);
        source_glyph(&mut ui.p, Pos::new(row.x + 8.0, row.center().y), 16.0, &layer.source, color);
        row.take_left(22.0);
        let n = self.doc.pads[pad].layers[..=slot].iter().flatten().count();
        let kind = if layer.source.is_synth() { "DRUM" } else { "SAMPLE" };
        let head = format!("LAYER {n} \u{b7} {kind}");
        let head_style = Text::new(t.font_small, t.text_faint).bold();
        let head_w = ui.p.text_width(&head, head_style);
        ui.p.text_in(row.take_left(head_w + 12.0), &head, head_style);
        let name_style = Text::new(t.font_large, t.text).bold();
        let name = fit(&ui.p, &self.layer_name(layer), name_style, row.w);
        ui.p.text_in(row, &name, name_style);
        let full = self.doc.pads[pad].free_slot().is_none();
        if ui.button(Ui::id("layer-duplicate"), duplicate.centered(84.0, 24.0), "Duplicate") && !full {
            if let Some(copy) = self.core.edit(|d| d.duplicate_layer(pad, slot)) {
                self.layer_of[pad] = copy;
            }
        }
        self.hover(ui, duplicate, if full { "All eight layers are in use." } else { "Adds a copy of this layer, to stack it detuned or split by velocity." });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_on_the_velocity_bar_takes_the_nearer_end_or_the_whole_range() {
        let bar = Rect::new(0.0, 0.0, 126.0, 10.0);
        assert_eq!(velocity_x(bar, 1.0), 0.0);
        assert_eq!(velocity_x(bar, 127.0), 126.0);
        assert_eq!(velocity_grab(bar, 40.0, 100.0, 41.0), Grab::Low);
        assert_eq!(velocity_grab(bar, 40.0, 100.0, 97.0), Grab::High);
        assert_eq!(velocity_grab(bar, 40.0, 100.0, 70.0), Grab::Both);
        assert_eq!(velocity_grab(bar, 40.0, 100.0, 10.0), Grab::Low, "left of the range");
        assert_eq!(velocity_grab(bar, 40.0, 100.0, 120.0), Grab::High, "right of it");
        assert_eq!(velocity_grab(bar, 64.0, 64.0, 60.0), Grab::Low, "a single velocity: by side");
        assert_eq!(velocity_grab(bar, 64.0, 64.0, 66.0), Grab::High);
    }

    #[test]
    fn dragging_a_velocity_range_keeps_it_in_order_and_on_the_scale() {
        assert_eq!(velocity_move(Grab::Low, 40.0, 100.0, 20.4), (60.0, 100.0));
        assert_eq!(velocity_move(Grab::Low, 40.0, 100.0, 90.0), (100.0, 100.0), "stops at the other end");
        assert_eq!(velocity_move(Grab::Low, 40.0, 100.0, -90.0), (1.0, 100.0));
        assert_eq!(velocity_move(Grab::High, 40.0, 100.0, 50.0), (40.0, 127.0));
        assert_eq!(velocity_move(Grab::High, 40.0, 100.0, -80.0), (40.0, 40.0));
        assert_eq!(velocity_move(Grab::Both, 40.0, 100.0, 10.0), (50.0, 110.0));
        assert_eq!(velocity_move(Grab::Both, 40.0, 100.0, 60.0), (67.0, 127.0), "keeps its width at the top");
        assert_eq!(velocity_move(Grab::Both, 40.0, 100.0, -60.0), (1.0, 61.0));
    }

    #[test]
    fn the_range_is_written_inside_it_when_it_fits_else_beside_it() {
        let bar = Rect::new(0.0, 0.0, 100.0, 10.0);
        assert_eq!(label_x(bar, 20.0, 80.0, 30.0), 35.0, "centred in the range");
        assert_eq!(label_x(bar, 70.0, 90.0, 30.0), 20.0, "in the space on the left");
        assert_eq!(label_x(bar, 5.0, 20.0, 30.0), 45.0, "on the right");
        assert_eq!(label_x(bar, 0.0, 100.0, 200.0), 0.0, "never before the bar");
    }

    #[test]
    fn a_dragged_row_lands_on_the_row_under_the_pointer() {
        assert_eq!(row_at(100.0, 4, 90.0), 0, "above the list: the first");
        assert_eq!(row_at(100.0, 4, 100.0 + ROW_H * 0.5), 0);
        assert_eq!(row_at(100.0, 4, 100.0 + ROW_H + ROW_GAP + 1.0), 1);
        assert_eq!(row_at(100.0, 4, 900.0), 3, "below: the last");
        assert_eq!(row_at(100.0, 0, 150.0), 0);
    }
}
