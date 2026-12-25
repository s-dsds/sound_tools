//! Wavetables: the drawing on an oscillator's card, and the panel to pick one from.

use super::look::{self, INK};
use super::{Editor, Overlay};
use bass_engine::params::{osc, OSC};
use bass_engine::patch::{TableRef, OSCS};
use std::sync::Arc;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};
use wavetable::{factory_tables, FactoryTable, Wavetable};

/// Frames drawn behind the current one, and points across each.
const BEHIND: usize = 15;
const POINTS: usize = 72;
/// Points across the current wave.
const FINE: usize = 180;

/// A table's outline, drawn anew only when the table changes.
#[derive(Default)]
struct Outline {
    /// Which table it is of. Only ever compared.
    of: Option<Arc<Wavetable>>,
    frames: Vec<[f32; POINTS]>,
}

impl Outline {
    fn update(&mut self, table: &Arc<Wavetable>) {
        if self.of.as_ref().is_some_and(|of| Arc::ptr_eq(of, table)) {
            return;
        }
        let count = table.frames().clamp(1, BEHIND);
        self.frames = (0..count)
            .map(|i| {
                let mut wave = [0.0; POINTS];
                table.draw(i as f32 / (count - 1).max(1) as f32, &mut wave);
                wave
            })
            .collect();
        self.of = Some(Arc::clone(table));
    }
}

/// What was drawn before: one outline for each oscillator, and one for the panel.
#[derive(Default)]
pub(super) struct Drawings([Outline; OSCS + 1]);

/// The panel of tables.
pub(super) struct Picker {
    osc: usize,
    /// The table the pointer rests on, drawn large.
    shown: Option<&'static str>,
}

impl Picker {
    pub fn new(osc: usize) -> Self {
        Self { osc: osc.min(OSCS - 1), shown: None }
    }
}

/// The categories in the order of the list, each with its tables.
fn by_category() -> Vec<(&'static str, Vec<&'static FactoryTable>)> {
    let mut all: Vec<(&str, Vec<&FactoryTable>)> = Vec::new();
    for table in factory_tables() {
        match all.iter_mut().find(|(name, _)| *name == table.category) {
            Some((_, list)) => list.push(table),
            None => all.push((table.category, vec![table])),
        }
    }
    all
}

/// The factory table `by` places after `key` (around the ends); from a table of the user's the
/// first or last.
fn neighbour(key: Option<&str>, by: isize) -> Option<&'static str> {
    let all = factory_tables();
    let here = key.and_then(|key| all.iter().position(|t| t.key == key));
    let to = here.map_or(if by > 0 { 0 } else { all.len() as isize - 1 }, |i| i as isize + by);
    all.get(to.rem_euclid(all.len().max(1) as isize) as usize).map(|t| t.key)
}

fn table_name(table: &TableRef) -> String {
    match table {
        TableRef::Factory(key) => factory_tables().iter().find(|t| t.key == key).map_or(key.clone(), |t| t.name.to_owned()),
        TableRef::User(user) => user.name.clone(),
    }
}

/// The wave of one depth of the drawing: `z` 0 in front, 1 at the back.
fn slant(area: Rect, wave: &[f32], z: f32) -> Vec<Pos> {
    let (dx, dy) = (area.w * 0.14, area.h * 0.42);
    let tall = area.h * 0.27;
    let width = area.w - dx;
    let last = (wave.len().max(2) - 1) as f32;
    let y = area.bottom() - tall - z * dy;
    let sane = |v: f32| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
    wave.iter().enumerate().map(|(i, v)| Pos::new(area.x + z * dx + width * i as f32 / last, y - sane(*v) * tall)).collect()
}

/// Draws a table as a stack of its waves, only each `every`th of them, and the one at `pos` bright.
fn draw_table(ui: &mut Ui, outline: &mut Outline, table: &Arc<Wavetable>, area: Rect, pos: f32, every: usize) {
    outline.update(table);
    let t = ui.theme;
    let last = (outline.frames.len() - 1).max(1) as f32;
    let mut now = [0.0; FINE];
    table.draw(pos, &mut now);
    let mut drawn = false;
    for (i, wave) in outline.frames.iter().enumerate().rev() {
        let z = i as f32 / last;
        if !drawn && z < pos {
            current(ui, area, &now, pos);
            drawn = true;
        }
        if i % every != 0 {
            continue;
        }
        let near = (1.0 - (z - pos).abs() * 2.5).clamp(0.0, 1.0);
        let color = t.accent.mix(Color::hex(0x5b3a8f), z).alpha(0.22 + 0.35 * near);
        ui.p.polyline(&slant(area, wave, z), 1.0, color);
    }
    if !drawn {
        current(ui, area, &now, pos);
    }
}

fn current(ui: &mut Ui, area: Rect, wave: &[f32], pos: f32) {
    let line = slant(area, wave, pos);
    let accent = ui.theme.accent;
    let y = area.bottom() - area.h * 0.27 - pos * area.h * 0.42;
    look::fill_to(&mut ui.p, &line, y, (y - area.h * 0.27, y + area.h * 0.27), accent.alpha(0.3));
    look::glow_line(&mut ui.p, &line, 1.7, accent.mix(Color::WHITE, 0.45));
}

impl Editor {
    /// The name of an oscillator's table between two arrows.
    pub(super) fn table_row(&mut self, ui: &mut Ui, area: Rect, osc: usize) {
        let mut row = area;
        let id = Ui::id_n(Ui::id("table"), osc);
        let mut to = None;
        let left = row.take_left(20.0);
        if look::icon_button(ui, Ui::id_n(id, 1), left, true, |p, c, color| look::arrow(p, c, -1.0, color)) {
            to = Some(-1);
        }
        let right = row.take_right(20.0);
        if look::icon_button(ui, Ui::id_n(id, 2), right, true, |p, c, color| look::arrow(p, c, 1.0, color)) {
            to = Some(1);
        }
        let name = row.inset_xy(3.0, 0.0);
        let current = &self.doc.tables[osc];
        if let Some(by) = to {
            let key = match current {
                TableRef::Factory(key) => Some(key.as_str()),
                TableRef::User(_) => None,
            };
            if let Some(key) = neighbour(key, by) {
                self.pick_table(osc, key);
            }
        }
        if look::select_box(ui, id, name, &table_name(&self.doc.tables[osc])) {
            self.overlay = Overlay::Tables(Picker::new(osc));
        }
        self.hover(ui, left, "The wavetable before this one.");
        self.hover(ui, right, "The wavetable after this one.");
        self.hover(ui, name, "Click for all wavetables. Drop an audio file on the oscillator to make one of your own.");
    }

    fn pick_table(&mut self, osc: usize, key: &str) {
        self.change(|patch| patch.tables[osc] = TableRef::Factory(key.to_owned()));
    }

    /// The live picture of an oscillator's table. Dragging up and down moves the position.
    pub(super) fn wave_view(&mut self, ui: &mut Ui, area: Rect, osc: usize) {
        ui.well(area);
        let index = OSC.at(osc, osc::POS);
        let it = ui.interact(Ui::id_n(Ui::id("wave"), osc), area);
        self.turn_knob(ui, index, None, None, it);
        let inner = area.inset_xy(8.0, 7.0);
        let t = ui.theme;
        let Some(table) = self.core.wavetable(osc) else {
            ui.p.text_in(area, "Building the table...", Text::new(11.0, t.text_dim).align(Align::Center));
            return;
        };
        let pos = self.live(index);
        // Every line costs time, and nobody looks closely at one that is off.
        let every = if self.is_on(OSC.at(osc, osc::ON)) { 1 } else { 3 };
        draw_table(ui, &mut self.tables.0[osc], &table, inner, pos, every);
        let frames = table.frames();
        let text = format!("{} / {frames}", (pos * (frames - 1) as f32).round() as usize + 1);
        ui.p.text_in(Rect::new(area.x + 7.0, area.y + 3.0, 80.0, 12.0), &text, Text::new(9.5, t.text_faint));
        self.hint_param(ui, area, index);
    }

    /// Every table, by category; the one under the pointer is drawn large.
    pub(super) fn table_picker(&mut self, ui: &mut Ui, area: Rect) {
        let Overlay::Tables(picker) = &self.overlay else { return };
        let (osc, shown) = (picker.osc, picker.shown);
        let t = ui.theme;
        ui.panel(area);
        let mut inner = area.inset(12.0);
        let mut side = inner.take_right(280.0);
        inner.take_right(14.0);

        let mut hovered = None;
        let mut picked = None;
        let categories = by_category();
        let current = match &self.doc.tables[osc] {
            TableRef::Factory(key) => Some(key.clone()),
            TableRef::User(_) => None,
        };
        for (i, (category, tables)) in categories.iter().enumerate() {
            let mut column = inner.column(i, categories.len(), 6.0);
            look::heading(ui, column.take_top(18.0), &category.to_uppercase());
            column.take_top(2.0);
            for (k, table) in tables.iter().enumerate() {
                let rect = Rect::new(column.x, column.y + k as f32 * 25.0, column.w, 23.0);
                if rect.bottom() > area.bottom() - 4.0 {
                    break;
                }
                let on = current.as_deref() == Some(table.key);
                let it = ui.interact(Ui::id_n(Ui::id(table.key), 77), rect);
                if on || it.hovered {
                    ui.p.rrect(rect, t.radius - 1.0, if on { t.accent } else { t.control });
                }
                let style = Text { bold: on, ..Text::new(11.5, if on { INK } else { t.text }) };
                look::text_in(&mut ui.p, rect.inset_xy(7.0, 0.0), table.name, style);
                if it.hovered {
                    ui.set_cursor(MouseCursor::Hand);
                    hovered = Some(table.key);
                }
                if it.pressed {
                    picked = Some((table.key, it.double));
                }
            }
        }
        let mut head = side.take_top(24.0);
        let close = head.take_right(56.0);
        ui.p.text_in(head, &format!("Table of Osc {}", osc + 1), Text::new(13.0, t.text).bold());
        let mut done = look::small_button(ui, Ui::id("tables-close"), close, "Close", None);
        side.take_top(8.0);
        let mut foot = side.take_bottom(26.0);
        side.take_bottom(8.0);
        ui.well(side);
        let show = hovered.or(shown);
        let table = show.map_or_else(|| self.doc.tables[osc].clone(), |key| TableRef::Factory(key.to_owned()));
        let mut plot = side.inset_xy(12.0, 8.0);
        let caption = plot.take_top(18.0);
        look::text_in(&mut ui.p, caption, &table_name(&table), Text::new(12.0, t.text_dim).align(Align::Center));
        match self.core.table(&table) {
            Some(built) => {
                // Sweeps through the table, as a wobble would.
                let sweep = if self.hold { 0.4 } else { 0.5 - 0.5 * (self.time * 1.6).cos() as f32 };
                draw_table(ui, &mut self.tables.0[OSCS], &built, plot.inset_xy(0.0, plot.h * 0.12), sweep, 1);
                if !self.hold {
                    ui.request_redraw();
                }
            }
            None => ui.p.text_in(plot, "Building...", Text::new(11.0, t.text_faint).align(Align::Center)),
        }
        if look::small_button(ui, Ui::id("tables-import"), foot.take_left(130.0), "Import a file...", None) {
            self.show_import(osc);
            return;
        }
        ui.p.text_in(foot.inset_xy(10.0, 0.0), "or drop one here", Text::new(11.0, t.text_faint));
        let drop = ui.drop_target(area);
        if drop.hovered {
            ui.p.rrect_stroke(area, t.radius + 2.0, 2.0, t.accent);
        }
        if let Some(file) = drop.files.first() {
            self.core.import_table(osc, file);
            done = true;
        }
        if let Some((key, double)) = picked {
            self.pick_table(osc, key);
            done |= double;
        }
        self.hover(ui, inner, "Click a table to hear it in place; double click takes it and closes the list.");
        if done {
            self.overlay = Overlay::None;
        } else if let Overlay::Tables(picker) = &mut self.overlay {
            picker.shown = show;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrows_go_through_every_table_and_around() {
        let all = factory_tables();
        assert_eq!(neighbour(Some(all[0].key), 1), Some(all[1].key));
        assert_eq!(neighbour(Some(all[0].key), -1), Some(all[all.len() - 1].key));
        assert_eq!(neighbour(Some(all[all.len() - 1].key), 1), Some(all[0].key));
        assert_eq!(neighbour(None, 1), Some(all[0].key), "from a table of the user's");
        assert_eq!(neighbour(Some("gone"), -1), Some(all[all.len() - 1].key));
    }

    #[test]
    fn every_table_is_in_one_category_that_fits_the_panel() {
        let categories = by_category();
        assert_eq!(categories.iter().map(|(_, t)| t.len()).sum::<usize>(), factory_tables().len());
        assert!(categories.len() <= 8 && categories.iter().all(|(_, t)| t.len() <= 13), "a longer list needs another layout");
    }

    #[test]
    fn the_slanted_wave_stays_in_its_area() {
        let area = Rect::new(5.0, 5.0, 200.0, 100.0);
        for z in [0.0, 0.5, 1.0] {
            for p in slant(area, &[-1.0, f32::NAN, 7.0, 1.0], z) {
                assert!(p.x >= area.x && p.x <= area.right() + 0.01 && p.y >= area.y && p.y <= area.bottom() + 0.01, "{p:?}");
            }
        }
    }
}
