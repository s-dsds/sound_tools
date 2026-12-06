//! Cutting the part a sample layer plays onto pads: at its transients (found in the
//! background, with a sensitivity) or on an even grid. The markers show in the waveform; the
//! slices go one per pad from a target pad, and "Exclusive" makes them cut each other off like a
//! chopped break.

use super::controls::select_box;
use super::{pad_code, Editor, BANK_NAMES};
use crate::doc::Document;
use pads_engine::{BANKS, BANK_PADS, PADS};
use std::path::{Path, PathBuf};
use ui_kit::{Align, MenuItem, Rect, Text, Ui};

const ROW_H: f32 = 26.0;
/// Height the slicing tools need.
pub const HEIGHT: f32 = 2.0 * ROW_H + 6.0;
/// The grids offered, in parts.
pub const GRIDS: [usize; 5] = [4, 8, 16, 32, 64];

/// How the played part is cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliceMode {
    /// At the hits found in it.
    Transients,
    /// Into this many equal parts.
    Grid(usize),
}

/// The slicing tools' state across frames.
pub struct Slicing {
    pub mode: SliceMode,
    /// The sensitivity slider, 0..=1.
    sensitivity: f32,
    /// The sensitivity the markers are for: the slider's, once it is let go.
    asked: f32,
    /// The pad the slices go to from, when picked by hand, and the pad it was picked for.
    target: Option<(usize, usize)>,
    exclusive: bool,
    /// The markers last worked out and what for; None while the transients are being found.
    cache: Option<(Key, Option<Vec<usize>>)>,
}

type Key = (PathBuf, u32, u32, SliceMode, u32);

impl Default for Slicing {
    fn default() -> Self {
        Self { mode: SliceMode::Transients, sensitivity: 0.5, asked: 0.5, target: None, exclusive: true, cache: None }
    }
}

/// The pad slices of `pad` go to unless picked by hand: the first pad of the next bank that is
/// entirely empty (after the pad's own bank, wrapping round), else the pad after it.
pub fn default_target(doc: &Document, pad: usize) -> usize {
    let own = pad / BANK_PADS;
    let empty = |bank: usize| doc.pads[bank * BANK_PADS..(bank + 1) * BANK_PADS].iter().all(|p| p.is_blank());
    (1..BANKS).map(|k| (own + k) % BANKS).find(|&b| empty(b)).map_or((pad + 1).min(PADS - 1), |b| b * BANK_PADS)
}

/// `cuts` (frames of the whole file) inside `start..end`, beginning with `start`.
pub fn cuts_in(cuts: &[usize], start: usize, end: usize) -> Vec<usize> {
    let mut inside = vec![start];
    inside.extend(cuts.iter().copied().filter(|&c| c > start && c < end));
    inside
}

impl Editor {
    /// Where the current slicing would cut the part `start..end` of `path` (a file of `frames`
    /// frames): the frames where slices start, the first being `start`. Just `start` while the
    /// transients are being found.
    pub(super) fn slice_markers(&mut self, path: &Path, start: u32, end: u32, frames: usize) -> Vec<usize> {
        let s = &self.slicing;
        let key: Key = (path.to_owned(), start, end, s.mode, (s.asked * 100.0).round() as u32);
        let stale = self.slicing.cache.as_ref().is_none_or(|(k, cuts)| *k != key || cuts.is_none());
        if stale {
            let cuts = match self.slicing.mode {
                SliceMode::Grid(parts) => self.core.grid(path, start, end, parts),
                SliceMode::Transients => {
                    let end = if end == u32::MAX { frames } else { (end as usize).min(frames) };
                    self.core.transients(path, self.slicing.asked).map(|cuts| cuts_in(&cuts, start as usize, end))
                }
            };
            self.slicing.cache = Some((key, cuts));
        }
        match &self.slicing.cache {
            Some((_, Some(cuts))) => cuts.clone(),
            _ => vec![start as usize],
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn slicing(&mut self, ui: &mut Ui, area: Rect, pad: usize, slot: usize, path: &Path, start: u32, end: u32, frames: usize, count: usize) {
        let t = ui.theme;
        let mut row = Rect::new(area.x, area.y, area.w, ROW_H);
        let working = matches!(self.slicing.cache, Some((_, None)));

        // How: transients or a grid.
        let transients = row.take_left(84.0);
        row.take_left(4.0);
        let grid = row.take_left(56.0);
        row.take_left(14.0);
        let is_grid = matches!(self.slicing.mode, SliceMode::Grid(_));
        if ui.button_ex(Ui::id("slice-transients"), transients, "Transients", !is_grid, t.accent2) {
            self.slicing.mode = SliceMode::Transients;
        }
        if ui.button_ex(Ui::id("slice-grid"), grid, "Grid", is_grid, t.accent2) && !is_grid {
            self.slicing.mode = SliceMode::Grid(16);
        }
        self.hover(ui, transients, "Cut at the hits found in the sample (the markers in the waveform).");
        self.hover(ui, grid, "Cut into equal parts: for loops of whole bars.");
        let status = row.take_right(110.0);
        match self.slicing.mode {
            SliceMode::Transients => {
                let label = row.take_left(70.0);
                ui.p.text_in(label, "Sensitivity", Text::new(t.font_small, t.text_dim));
                let value = row.take_right(40.0);
                let slider = row.inset_xy(4.0, 0.0);
                let slide = ui.slider(Ui::id("slice-sensitivity"), slider, f64::from(self.slicing.sensitivity), 0.5, t.accent2);
                if let Some(v) = slide.value {
                    self.slicing.sensitivity = v as f32;
                }
                if slide.ended || (slide.value.is_some() && !ui.input.down) {
                    self.slicing.asked = self.slicing.sensitivity;
                }
                ui.p.text_in(value, &format!("{:.0} %", self.slicing.sensitivity * 100.0), Text::new(t.font_small, t.text_dim).align(Align::Right));
                self.hover(ui, Rect::new(label.x, label.y, value.right() - label.x, label.h), "Higher finds quieter and less distinct hits. The markers follow once you let go.");
            }
            SliceMode::Grid(parts) => {
                let label = row.take_left(40.0);
                ui.p.text_in(label, "Parts", Text::new(t.font_small, t.text_dim));
                let box_rect = row.take_left(70.0).centered(70.0, 22.0);
                let id = Ui::id("slice-parts");
                if select_box(ui, id, box_rect, &parts.to_string(), t.accent2, false) {
                    let current = GRIDS.iter().position(|&g| g == parts);
                    ui.open_menu(id, box_rect, GRIDS.iter().map(|g| format!("{g} parts")).collect(), current);
                }
                if let Some(i) = ui.menu_result(id) {
                    self.slicing.mode = SliceMode::Grid(GRIDS[i.min(GRIDS.len() - 1)]);
                }
                self.hover(ui, box_rect, "How many equal parts the played part is cut into.");
            }
        }
        let status_text = if working { "finding hits\u{2026}".to_owned() } else { format!("{count} slice{}", if count == 1 { "" } else { "s" }) };
        ui.p.text_in(status, &status_text, Text::new(t.font_small, if working { t.text_dim } else { t.accent2 }).align(Align::Right));

        // Where to: the first pad, exclusive, go.
        let mut row = Rect::new(area.x, area.y + ROW_H + 6.0, area.w, ROW_H);
        let label = row.take_left(84.0);
        ui.p.text_in(label, "To pads from", Text::new(t.font_small, t.text_dim));
        let target = match self.slicing.target {
            Some((source, to)) if source == pad => to,
            _ => default_target(&self.doc, pad),
        };
        let target_rect = row.take_left(124.0).centered(124.0, 22.0);
        let id = Ui::id("slice-target");
        let target_text = format!("{} {}", pad_code(target), self.doc.label(target));
        if select_box(ui, id, target_rect, &target_text, t.accent2, false) {
            ui.open_menu_tree(id, target_rect, target_items(&self.doc));
        }
        if let Some([bank, k]) = ui.menu_tree_result(id).as_deref() {
            self.slicing.target = Some((pad, (bank * BANK_PADS + k).min(PADS - 1)));
        }
        self.hover(ui, target_rect, "The first pad the slices go to, one per pad from there. What those pads held is replaced (Undo brings it back).");
        row.take_left(12.0);
        let exclusive = row.take_left(96.0);
        if ui.toggle(Ui::id("slice-exclusive"), exclusive, "Exclusive", self.slicing.exclusive, t.accent2) {
            self.slicing.exclusive = !self.slicing.exclusive;
        }
        self.hover(ui, exclusive, "Slices cut each other off, like a chopped break: they share a choke group.");
        let go = row.take_right(132.0).centered(132.0, 26.0);
        let fits = count.min(PADS - target);
        let label = if fits < count { format!("Slice to {fits} pads") } else { format!("Slice to {count} pad{}", if count == 1 { "" } else { "s" }) };
        let ready = !working && count > 0;
        if ui.button_ex(Ui::id("slice-go"), go, &label, ready, t.accent) && ready {
            let cuts = self.slice_markers(path, start, end, frames);
            let exclusive = self.slicing.exclusive;
            let written = self.core.edit(|d| d.slice_to_pads(pad, slot, &cuts, target, exclusive));
            if let Some(first) = written.clone().next() {
                for p in written.clone() {
                    self.layer_of[p] = 0;
                }
                self.select(first);
                self.notify(format!("{} slices on {} to {}", written.len(), pad_code(first), pad_code(written.end - 1)), false);
            }
        }
        if self.hovering(ui, go) {
            self.hint = if fits < count {
                format!("Puts each slice on its own pad from {}; only {fits} of the {count} fit before the last pad.", pad_code(target))
            } else {
                format!("Puts each slice on its own pad, {} onwards, as one undo step, then shows the first.", pad_code(target))
            };
        }
    }
}

/// The pads slices can go to, bank by bank.
fn target_items(doc: &Document) -> Vec<MenuItem> {
    BANK_NAMES
        .iter()
        .enumerate()
        .map(|(bank, name)| {
            let pads = (0..BANK_PADS)
                .map(|k| {
                    let pad = bank * BANK_PADS + k;
                    let used = if doc.pads[pad].is_empty() { "" } else { "  \u{b7}" };
                    MenuItem::new(format!("{} {}{used}", pad_code(pad), doc.label(pad)))
                })
                .collect();
            MenuItem::submenu(format!("Bank {name}"), pads)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::LayerDoc;

    #[test]
    fn slices_go_to_the_next_empty_bank_or_else_the_next_pad() {
        let mut doc = Document::factory();
        assert_eq!(default_target(&doc, 0), 16, "bank B is empty");
        doc.add_layer(20, LayerDoc::file("/x.wav"));
        assert_eq!(default_target(&doc, 0), 32, "bank B is not");
        assert_eq!(default_target(&doc, 20), 32);
        doc.rename_pad(40, "named");
        assert_eq!(default_target(&doc, 20), 48, "a named pad is not empty");
        assert_eq!(default_target(&doc, 50), 51, "D's own bank does not count, and A to C are taken");
        assert_eq!(default_target(&doc, 63), 63, "the last pad has no pad after it");
    }

    #[test]
    fn markers_are_the_cuts_inside_the_played_part_from_its_start() {
        assert_eq!(cuts_in(&[0, 500, 1200, 3000, 9000], 1000, 5000), [1000, 1200, 3000]);
        assert_eq!(cuts_in(&[0, 1000, 1200], 1000, 5000), [1000, 1200], "a cut at the start is the start");
        assert_eq!(cuts_in(&[], 0, 100), [0]);
    }
}
