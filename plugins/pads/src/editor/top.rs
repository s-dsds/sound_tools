//! The top bar: the name, the kit and its menu, undo, the master controls, the output meter and
//! the buttons for the browser and the settings.

use super::browser_panel::{KitAction, Purpose};
use super::colors::{model_color, SAMPLE};
use super::controls::{chevron, fit, undo_icon};
use super::{Editor, Overlay};
use crate::doc::{Document, MAX_NAME};
use crate::params::{self, DEFS};
use drum_synth::Model;
use ui_kit::{Align, KnobStyle, MenuItem, MouseCursor, Rect, Text, Ui};

const KIT_W: f32 = 210.0;
const ICON_W: f32 = 30.0;
const METER_W: f32 = 124.0;
const BUTTON_W: f32 = 80.0;
const KIT_FIELD: &str = "kit-name";
const KIT_MENU: &str = "kit-menu";

/// Short names of the master controls, for the narrow knobs of the top bar.
const MASTER_LABELS: [&str; params::MASTER] = ["Volume", "Room", "Size", "Decay", "Damp", "Glue", "Clip", "Humanize"];

/// One plain sentence about each master parameter, for the hint line.
fn param_hint(index: usize) -> &'static str {
    match index {
        params::VOLUME => "Volume: loudness of the main output.",
        params::ROOM => "Room: how much of the drum room is heard; each pad sets how much it sends to it (its Room knob).",
        params::ROOM_SIZE => "Room size: from a booth to a large hall.",
        params::ROOM_DECAY => "Room decay: how long the room rings.",
        params::ROOM_DAMP => "Room damping: how much faster the top of the room's tail dies away.",
        params::GLUE => "Glue: bus compression on the main output; the kit holds together and gets denser.",
        params::CLIP => "Clip: soft clipping on the main output; louder and rounder, never over full scale.",
        params::HUMANIZE => "Humanize: how much each hit varies in level, pitch and timing.",
        _ => "",
    }
}

/// A peak level as the meter shows it: 0 at −60 dB or below, 1 at full scale.
pub fn meter_fill(peak: f32) -> f32 {
    if peak <= 1e-6 {
        0.0
    } else {
        ((20.0 * peak.log10() + 60.0) / 60.0).clamp(0.0, 1.0)
    }
}

impl Editor {
    pub(super) fn header(&mut self, ui: &mut Ui, mut rect: Rect) {
        let t = ui.theme;
        // The name: four pads, lit in the colours of what they play.
        let mut title = rect.take_left(96.0);
        let logo = title.take_left(22.0).centered(20.0, 20.0);
        let colors = [model_color(Model::Snare), model_color(Model::Hat), model_color(Model::Kick), SAMPLE];
        for (i, color) in colors.into_iter().enumerate() {
            let (col, row) = ((i % 2) as f32, (i / 2) as f32);
            ui.p.rrect(Rect::new(logo.x + col * 11.0, logo.y + row * 11.0, 9.0, 9.0), 2.5, color);
        }
        title.take_left(8.0);
        ui.p.text_in(title, "PADS", Text::new(t.font_large, t.text).bold());
        rect.take_left(8.0);

        let kit = rect.take_left(KIT_W);
        self.kit(ui, kit);
        rect.take_left(8.0);
        let undo = rect.take_left(ICON_W).centered(ICON_W, 28.0);
        rect.take_left(4.0);
        let redo = rect.take_left(ICON_W).centered(ICON_W, 28.0);
        if icon_button(ui, Ui::id("undo"), undo, true, self.core.can_undo()) {
            self.end_gesture();
            self.core.undo();
        }
        if icon_button(ui, Ui::id("redo"), redo, false, self.core.can_redo()) {
            self.end_gesture();
            self.core.redo();
        }
        self.hover(ui, undo, "Undo (Ctrl+Z): takes back the last change to the kit.");
        self.hover(ui, redo, "Redo (Ctrl+Shift+Z or Ctrl+Y): puts back the change just taken back.");
        rect.take_left(14.0);

        // Right side: settings, browser, meter.
        let settings = rect.take_right(BUTTON_W).centered(BUTTON_W, 28.0);
        rect.take_right(6.0);
        let browser = rect.take_right(BUTTON_W).centered(BUTTON_W, 28.0);
        let settings_open = matches!(self.overlay, Overlay::Settings);
        let browser_open = matches!(self.overlay, Overlay::Browser(_));
        if ui.button_ex(Ui::id("settings"), settings, "Settings", settings_open, t.accent) {
            self.close_browser();
            self.overlay = if settings_open { Overlay::None } else { Overlay::Settings };
        }
        if ui.button_ex(Ui::id("browser"), browser, "Browser", browser_open, t.accent) {
            if browser_open {
                self.close_browser();
            } else {
                self.open_browser(Purpose::Layers(self.selected()));
            }
        }
        self.hover(ui, settings, "Where the pads sit on the keyboard, following the keys, the sample folder, and help.");
        self.hover(ui, browser, "Browse your samples: highlight a file to hear it, double-click (or Enter) to add it to the selected pad.");
        rect.take_right(14.0);
        let meter = rect.take_right(METER_W);
        self.meter(ui, meter);
        rect.take_right(12.0);

        // The master controls fill the middle.
        let cell_w = rect.w / params::MASTER as f32;
        for index in 0..params::MASTER {
            let cell = Rect::new(rect.x + index as f32 * cell_w, rect.y, cell_w, rect.h);
            let def = &DEFS[index];
            let value = self.core.params.get(index);
            let text = def.text(value);
            let color = if (params::ROOM..=params::ROOM_DAMP).contains(&index) { t.accent2 } else { t.accent };
            let style = KnobStyle { label: MASTER_LABELS[index], value_text: &text, bipolar: false, color };
            let slide = ui.knob(Ui::id_n(Ui::id("param"), index), cell, def.to_normalized(value), def.to_normalized(def.default), style);
            self.param_slide(index, slide);
            self.hover(ui, cell, param_hint(index));
        }
    }

    /// The kit's name (click to rename it) and the kit menu.
    fn kit(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let mut rect = rect;
        let caption = rect.take_top(18.0);
        ui.p.text_in(caption.inset_xy(2.0, 0.0), "KIT", Text::new(t.font_small - 1.0, t.text_faint).bold());
        let row = rect.take_top(30.0);
        let mut name_rect = row;
        let menu = name_rect.take_right(30.0);
        name_rect.take_right(2.0);
        let field = Ui::id(KIT_FIELD);
        if let Some(mut name) = self.kit_name.take() {
            let committed = ui.text_field(field, name_rect, &mut name, MAX_NAME);
            if committed {
                let typed = name.clone();
                self.core.edit(move |doc| doc.kit_name = crate::doc::clean_name(typed.trim()));
            } else {
                self.kit_name = Some(name);
            }
        } else {
            let it = ui.interact(field, name_rect);
            ui.p.rrect(name_rect, t.radius, if it.hovered { t.control } else { t.control.alpha(0.45) });
            if it.hovered {
                ui.set_cursor(MouseCursor::Text);
            }
            let named = !self.doc.kit_name.trim().is_empty();
            let name = if named { self.doc.kit_name.trim() } else { "Untitled kit" };
            let style = Text::new(t.font + 1.0, if named { t.text } else { t.text_dim }).bold();
            let shown = fit(&ui.p, name, style, name_rect.w - 12.0);
            ui.p.text_in(name_rect.inset_xy(6.0, 0.0), &shown, style);
            if it.clicked {
                self.start_kit_rename(ui);
            }
        }
        let it = ui.interact(Ui::id("kit-menu-button"), menu);
        ui.p.rrect(menu, t.radius, if it.hovered || it.held { t.control_hover } else { t.control });
        chevron(&mut ui.p, menu.center(), if it.hovered { t.text } else { t.text_dim });
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.clicked {
            let items = vec![
                MenuItem::new("Rename"),
                MenuItem::submenu("New kit", vec![MenuItem::new("The factory kit"), MenuItem::new("An empty kit")]),
                MenuItem::new("Load kit\u{2026}"),
                MenuItem::new("Save kit\u{2026}"),
            ];
            ui.open_menu_tree(Ui::id(KIT_MENU), Rect::new(name_rect.x, menu.y, menu.right() - name_rect.x, menu.h), items);
        }
        match ui.menu_tree_result(Ui::id(KIT_MENU)).as_deref() {
            Some([0]) => self.start_kit_rename(ui),
            Some([1, which]) => {
                let fresh = if *which == 0 { Document::factory() } else { Document::empty() };
                self.core.edit(move |doc| {
                    doc.kit_name = fresh.kit_name;
                    doc.pads = fresh.pads;
                });
                self.notify(if *which == 0 { "The factory kit (Undo brings back the one before)" } else { "An empty kit (Undo brings back the one before)" }, false);
            }
            Some([2]) => self.open_browser(Purpose::Kit(KitAction::Load)),
            Some([3]) => self.open_browser(Purpose::Kit(KitAction::Save)),
            _ => {}
        }
        self.hover(ui, name_rect, "The kit's name: click to rename it. It names the kit file when you save the kit.");
        self.hover(ui, menu, "The kit menu: rename, start a new kit, load or save a kit file.");
    }

    fn start_kit_rename(&mut self, ui: &mut Ui) {
        self.kit_name = Some(self.doc.kit_name.clone());
        ui.set_focus(Ui::id(KIT_FIELD));
    }

    /// The main output's level (left and right), how much the glue holds it down, and how many
    /// voices sound.
    fn meter(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let mut area = rect.inset_xy(0.0, 6.0);
        let head = area.take_top(14.0);
        let peak = self.level[0].max(self.level[1]);
        let db = if peak > 1e-6 { format!("{:.0} dB", 20.0 * peak.log10()) } else { "\u{2212}\u{221e}".to_owned() };
        ui.p.text_in(head, "OUT", Text::new(t.font_small - 1.0, t.text_faint).bold());
        ui.p.text_in(head, &db, Text::new(t.font_small, t.text_dim).align(Align::Right));
        area.take_top(4.0);
        for channel in 0..2 {
            let bar = area.take_top(5.0);
            area.take_top(3.0);
            ui.p.rrect(bar, 2.5, t.well);
            let fill = meter_fill(self.level[channel]);
            if fill > 0.0 {
                let hot = self.level[channel] > 0.98;
                let color = if hot { t.danger } else { t.accent2.mix(t.text, 0.2) };
                ui.p.rrect(Rect::new(bar.x, bar.y, (bar.w * fill).max(3.0), bar.h), 2.5, color);
            }
        }
        // The glue's reduction, as a bar growing from the right: 12 dB fills it.
        let gr = area.take_top(3.0);
        let reduction = (self.reduction / 12.0).clamp(0.0, 1.0);
        if reduction > 0.0 {
            ui.p.rrect(Rect::new(gr.right() - gr.w * reduction, gr.y, gr.w * reduction, gr.h), 1.5, t.accent);
        }
        area.take_top(2.0);
        let voices = self.telemetry.voices;
        let foot = if self.reduction > 0.05 { format!("glue \u{2212}{:.1} dB", self.reduction) } else { String::new() };
        ui.p.text_in(area, &foot, Text::new(t.font_small - 1.0, t.text_faint));
        let count = match voices {
            0 => String::new(),
            1 => "1 voice".to_owned(),
            n => format!("{n} voices"),
        };
        ui.p.text_in(area, &count, Text::new(t.font_small - 1.0, t.text_faint).align(Align::Right));
        self.hover(ui, rect, "The main output: peak level left and right, the glue's gain reduction (orange), and the voices sounding.");
    }
}

/// A square button with an undo or redo arrow; dim and inert when there is nothing to do.
fn icon_button(ui: &mut Ui, id: u64, rect: Rect, back: bool, enabled: bool) -> bool {
    let it = ui.interact(id, rect);
    let t = ui.theme;
    let hot = enabled && (it.hovered || it.held);
    ui.p.rrect(rect, t.radius, if hot { t.control_hover } else { t.control });
    let color = if !enabled { t.text_faint } else if hot { t.text } else { t.text_dim };
    undo_icon(&mut ui.p, rect.center(), back, color);
    if hot {
        ui.set_cursor(MouseCursor::Hand);
    }
    enabled && it.clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_meter_spans_sixty_decibels_and_every_master_control_explains_itself() {
        assert_eq!(meter_fill(0.0), 0.0);
        assert_eq!(meter_fill(1.0), 1.0);
        assert!((meter_fill(0.1) - 2.0 / 3.0).abs() < 1e-4, "-20 dB");
        assert_eq!(meter_fill(1e-4), 0.0, "-80 dB");
        assert_eq!(meter_fill(2.0), 1.0);
        for index in 0..params::MASTER {
            let hint = param_hint(index);
            assert!(!hint.is_empty() && hint.chars().count() <= 120, "{}", DEFS[index].name);
            assert!(DEFS[index].name.ends_with(MASTER_LABELS[index]), "{} is {}", DEFS[index].name, MASTER_LABELS[index]);
        }
    }
}
