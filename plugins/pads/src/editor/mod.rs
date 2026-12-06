//! The editor window: a placeholder until the full editor is built on [`Core`] and
//! [`doc`](crate::doc).
//!
//! The sixteen pads of the bank on screen in a 4×4 grid (pad 1 bottom left, as on an MPC), bank
//! buttons, undo and redo, and the master knobs. Pressing a pad plays it, harder toward its top;
//! audio files dropped on a pad are put on it (one per pad from there, or with Shift all as layers
//! of that pad). Pads flash with their level and follow the keyboard to its bank.

use crate::core::Core;
use crate::doc::{bank_of, DropAs, Document, SourceDoc};
use crate::params::{self, DEFS};
use crate::pool::SampleStatus;
use dsp_kit::spec::note_name;
use pads_engine::{BANKS, BANK_PADS, PADS};
use plugin_kit::Edit;
use std::sync::Arc;
use ui_kit::{Align, App, Color, KnobStyle, MouseCursor, Pos, Rect, Text, Ui};

pub const WIDTH: f32 = 820.0;
pub const HEIGHT: f32 = 600.0;

const MARGIN: f32 = 12.0;
const GAP: f32 = 10.0;
const HEADER_H: f32 = 36.0;
const HINT_H: f32 = 16.0;
const PAD_GAP: f32 = 8.0;
const MASTER_W: f32 = 230.0;
const KNOB_H: f32 = 84.0;
/// Text on a lit surface.
const INK: Color = Color::hex(0x14161b);
/// How fast a pad's flash dies away, per second.
const GLOW_FALL: f32 = 6.0;

const BANK_NAMES: [&str; BANKS] = ["A", "B", "C", "D"];

/// The window's regions.
struct Areas {
    header: Rect,
    pads: Rect,
    master: Rect,
    hint: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let header = area.take_top(HEADER_H);
    area.take_top(GAP);
    let hint = area.take_bottom(HINT_H);
    area.take_bottom(6.0);
    let master = area.take_right(MASTER_W);
    area.take_right(GAP);
    Areas { header, pads: area, master, hint }
}

/// Where pad `k` (0..16) of the bank on screen sits in `area`: four rows of four, pad 1 at the
/// bottom left and pad 16 at the top right.
pub fn pad_rect(area: Rect, k: usize) -> Rect {
    let w = (area.w - 3.0 * PAD_GAP) / 4.0;
    let h = (area.h - 3.0 * PAD_GAP) / 4.0;
    let (row, col) = (k / 4, k % 4);
    Rect::new(area.x + col as f32 * (w + PAD_GAP), area.bottom() - (row + 1) as f32 * h - row as f32 * PAD_GAP, w, h)
}

/// Where pad `k` (0..16) of the bank on screen sits in a window of the default size. For tests
/// that drive the window with a pointer.
pub fn default_pad_rect(k: usize) -> Rect {
    pad_rect(areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).pads, k)
}

/// One plain sentence about each master parameter, for the hint line.
fn param_hint(index: usize) -> &'static str {
    match index {
        params::VOLUME => "Loudness of the main output.",
        params::ROOM => "How much of the drum room is heard; each pad sets how much it sends to it.",
        params::ROOM_SIZE => "From a booth to a large hall.",
        params::ROOM_DECAY => "How long the room rings.",
        params::ROOM_DAMP => "How much faster the top of the room's tail dies away.",
        params::GLUE => "Bus compression on the main output: the kit holds together and gets denser.",
        params::CLIP => "Soft clipping on the main output: louder and rounder, never over full scale.",
        params::HUMANIZE => "How much each hit varies in level, pitch and timing.",
        _ => "",
    }
}

const IDLE_HINT: &str = "Click a pad to play it (harder toward the top). Drop audio files on a pad; with Shift, as layers.";

/// What is wrong with the samples of a pad, if anything: one is missing, or still loading.
#[derive(Clone, Copy, PartialEq)]
enum PadIssue {
    Fine,
    Loading,
    Failed,
}

pub struct Editor {
    core: Arc<Core>,
    doc: Arc<Document>,
    revision: Option<u64>,
    /// Each pad's flash, 0..=1, falling after a hit.
    glow: [f32; PADS],
    /// The master parameter values drawn last.
    drawn: [u64; params::MASTER],
    /// The last host note followed to its bank.
    followed: u64,
    hint: String,
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        let followed = core.last_note().map_or(0, |n| n.serial);
        Self { doc: core.doc(), core, revision: None, glow: [0.0; PADS], drawn: [0; params::MASTER], followed, hint: String::new() }
    }

    fn master_values(&self) -> [u64; params::MASTER] {
        std::array::from_fn(|i| self.core.params.get(i).to_bits())
    }

    fn hover(&mut self, ui: &Ui, rect: Rect, hint: &str) {
        if ui.input.mouse_in && rect.contains(ui.input.mouse) {
            hint.clone_into(&mut self.hint);
        }
    }

    fn selected(&self) -> usize {
        self.doc.view.selected_pad.min(PADS - 1)
    }

    fn select(&self, pad: usize) {
        self.core.set_view(|view| view.selected_pad = pad.min(PADS - 1));
    }

    fn issue(&self, pad: usize) -> PadIssue {
        let mut issue = PadIssue::Fine;
        for layer in self.doc.pads[pad].layers.iter().flatten() {
            if let SourceDoc::Sample { path, .. } = &layer.source {
                match self.core.sample_status(path) {
                    Some(SampleStatus::Failed(_)) => return PadIssue::Failed,
                    Some(SampleStatus::Loading) | None => issue = PadIssue::Loading,
                    Some(SampleStatus::Ready { .. }) => {}
                }
            }
        }
        issue
    }

    fn header(&mut self, ui: &mut Ui, mut rect: Rect) {
        let t = ui.theme;
        let title = rect.take_left(70.0);
        ui.p.text_in(title, "PADS", Text::new(t.font_large, t.text).bold());
        let name = if self.doc.kit_name.trim().is_empty() { "Untitled kit" } else { self.doc.kit_name.trim() };
        let kit = rect.take_left(220.0);
        ui.p.text_in(kit, name, Text::new(t.font, t.text_dim));

        let redo = rect.take_right(64.0).centered(64.0, 28.0);
        rect.take_right(6.0);
        let undo = rect.take_right(64.0).centered(64.0, 28.0);
        if ui.button(Ui::id("redo"), redo, "Redo") {
            self.core.redo();
        }
        if ui.button(Ui::id("undo"), undo, "Undo") {
            self.core.undo();
        }
        self.hover(ui, undo, "Takes back the last change to the kit.");
        self.hover(ui, redo, "Puts back the change just taken back.");
        rect.take_right(18.0);

        let current = bank_of(self.selected());
        for bank in (0..BANKS).rev() {
            let button = rect.take_right(36.0).centered(36.0, 28.0);
            rect.take_right(4.0);
            if ui.button_ex(Ui::id_n(Ui::id("bank"), bank), button, BANK_NAMES[bank], bank == current, t.accent) {
                self.select(bank * BANK_PADS + self.selected() % BANK_PADS);
            }
            self.hover(ui, button, "Shows another bank of sixteen pads.");
        }
    }

    fn pads(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let bank = bank_of(self.selected());
        for k in 0..BANK_PADS {
            let pad = bank * BANK_PADS + k;
            let rect = pad_rect(area, k);
            let empty = self.doc.pads[pad].is_empty();

            let drop = ui.drop_target(rect);
            if !drop.files.is_empty() {
                let how = if ui.input.shift { DropAs::Layers } else { DropAs::Pads };
                self.core.drop_files(pad, &drop.files, how);
                self.select(pad);
            }
            let it = ui.interact(Ui::id_n(Ui::id("pad"), pad), rect);
            if it.pressed {
                let height = ((ui.input.mouse.y - rect.y) / rect.h).clamp(0.0, 1.0);
                self.core.press_pointer(pad, 0.15 + 0.85 * (1.0 - height));
                if pad != self.selected() {
                    self.select(pad);
                }
            }
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }

            let glow = self.glow[pad].max(if self.core.pointer_pad() == Some(pad) { 0.6 } else { 0.0 });
            let top = if it.hovered || it.held { t.control_hover } else { t.control };
            let body = if empty { t.panel } else { top };
            ui.p.rrect_gradient(rect, t.radius, body, body.mix(t.panel, 0.5));
            if glow > 0.01 {
                ui.p.shadow(rect, t.radius, 12.0, t.accent.alpha(0.5 * glow));
                ui.p.rrect(rect, t.radius, t.accent.alpha(0.85 * glow));
            }
            if drop.hovered {
                ui.p.rrect_stroke(rect, t.radius, 2.0, t.accent2);
            } else if pad == self.selected() {
                ui.p.rrect_stroke(rect, t.radius, 1.5, t.text.alpha(0.8));
            }

            let lit = glow > 0.5;
            let ink = if lit { INK } else if empty { t.text_faint } else { t.text };
            let small = if lit { INK.alpha(0.7) } else { t.text_faint };
            let label = self.doc.label(pad);
            ui.p.text_in(rect.inset_xy(8.0, 0.0), &label, Text::new(t.font, ink).bold().align(Align::Center));
            let number = format!("{}{}", BANK_NAMES[bank], k + 1);
            ui.p.text(Pos::new(rect.x + 8.0, rect.y + 12.0), &number, Text::new(t.font_small, small));
            if let Some(key) = self.doc.key_of(pad) {
                ui.p.text(Pos::new(rect.right() - 8.0, rect.y + 12.0), &note_name(key), Text::new(t.font_small, small).align(Align::Right));
            }
            let issue = self.issue(pad);
            let note = match issue {
                PadIssue::Failed => Some(("file missing", t.danger)),
                PadIssue::Loading => Some(("loading\u{2026}", t.text_dim)),
                PadIssue::Fine => None,
            };
            if let Some((text, color)) = note {
                ui.p.text(Pos::new(rect.center().x, rect.bottom() - 12.0), text, Text::new(t.font_small, color).align(Align::Center));
            }
            let hint = match issue {
                PadIssue::Failed => format!("{label}: a sample file of this pad cannot be read; that layer is silent."),
                _ if empty => format!("{label} is empty: drop audio files on it."),
                _ => format!("{label}: click to play, harder toward the top. Drop files to add them."),
            };
            self.hover(ui, rect, &hint);
        }
    }

    fn master(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.panel(area);
        let mut inner = area.inset(10.0);
        ui.caption(inner.take_top(16.0), "MASTER");
        inner.take_top(4.0);
        for index in 0..params::MASTER {
            let (row, col) = (index / 2, index % 2);
            let cell = Rect::new(inner.x + col as f32 * inner.w * 0.5, inner.y + row as f32 * (KNOB_H + 8.0), inner.w * 0.5, KNOB_H);
            let def = &DEFS[index];
            let value = self.core.params.get(index);
            let text = def.text(value);
            let style = KnobStyle { label: def.name, value_text: &text, bipolar: false, color: t.accent };
            let slide = ui.knob(Ui::id_n(Ui::id("param"), index), cell, def.to_normalized(value), def.to_normalized(def.default), style);
            if slide.began {
                self.core.param_edit(index, Edit::Begin);
            }
            if let Some(v) = slide.value {
                self.core.param_edit(index, Edit::Value(def.from_normalized(v)));
            }
            if slide.ended {
                self.core.param_edit(index, Edit::End);
            }
            self.hover(ui, cell, param_hint(index));
        }
    }

    fn hint_line(&self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let text = if self.hint.is_empty() { IDLE_HINT } else { &self.hint };
        ui.p.text_in(rect, text, Text::new(t.font_small, t.text_faint));
    }

    /// Lets the pad held with the mouse go once the button is up, wherever it was let go.
    fn release_pad(&self, ui: &Ui) {
        if ui.input.released || !ui.input.down {
            self.core.release_pointer();
        }
    }

    /// Takes in what happened since the last frame: the document, the meters, the keyboard.
    fn refresh(&mut self, dt: f32) {
        let revision = self.core.revision();
        if self.revision != Some(revision) {
            self.revision = Some(revision);
            self.doc = self.core.doc();
        }
        let meters = self.core.meters();
        let fall = (-GLOW_FALL * dt.clamp(0.0, 0.5)).exp();
        for (glow, level) in self.glow.iter_mut().zip(meters.pads) {
            let lit = if level > 1e-4 { (1.0 + 20.0 * level.log10() / 48.0).clamp(0.2, 1.0) } else { 0.0 };
            *glow = (*glow * fall).max(lit);
            if *glow < 0.01 {
                *glow = 0.0;
            }
        }
        if let Some(note) = self.core.last_note() {
            if note.serial != self.followed {
                self.followed = note.serial;
                if bank_of(note.pad) != bank_of(self.selected()) {
                    self.select(note.pad);
                    self.doc = self.core.doc();
                }
            }
        }
        self.core.collect_garbage();
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // The window is closing with a pad held: its release will never come.
        self.core.release_pointer();
    }
}

impl App for Editor {
    fn poll(&mut self) -> bool {
        let followed = self.core.last_note().map_or(0, |n| n.serial);
        self.revision != Some(self.core.revision())
            || self.glow.iter().any(|g| *g > 0.0)
            || self.core.telemetry.load().pads.iter().any(|p| *p > 0.0)
            || self.master_values() != self.drawn
            || followed != self.followed
    }

    fn frame(&mut self, ui: &mut Ui) {
        self.refresh(ui.input.dt);
        self.drawn = self.master_values();
        self.hint.clear();
        let a = areas(ui.bounds);
        self.header(ui, a.header);
        self.pads(ui, a.pads);
        self.master(ui, a.master);
        self.release_pad(ui);
        self.hint_line(ui, a.hint);
        if self.glow.iter().any(|g| *g > 0.0) {
            ui.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_one_is_bottom_left_and_sixteen_top_right() {
        let area = areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).pads;
        let first = pad_rect(area, 0);
        let last = pad_rect(area, 15);
        assert_eq!(first.x, area.x);
        assert!((first.bottom() - area.bottom()).abs() < 0.01);
        assert!((last.right() - area.right()).abs() < 0.01);
        assert!((last.y - area.y).abs() < 0.01);
        assert!(pad_rect(area, 4).y < first.y, "pad 5 sits above pad 1");
        for a in 0..16 {
            for b in a + 1..16 {
                let overlap = pad_rect(area, a).intersect(&pad_rect(area, b));
                assert!(overlap.w * overlap.h == 0.0, "{a} and {b}");
            }
        }
    }

    #[test]
    fn every_master_parameter_has_a_short_hint() {
        for (i, def) in DEFS[..params::MASTER].iter().enumerate() {
            let hint = param_hint(i);
            assert!(!hint.is_empty() && hint.chars().count() <= 110, "{}", def.name);
        }
        assert!(IDLE_HINT.chars().count() <= 110);
    }
}
