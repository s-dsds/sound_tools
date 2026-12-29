//! The bank buttons and the sixteen pads of the bank on screen, four rows of four with pad 1 at
//! the bottom left as on an MPC.
//!
//! Pressing a pad plays it (harder toward its top) and selects it; dragging it onto another
//! swaps the two (with Ctrl, copies it there). Files dropped on a pad go onto it. The right
//! button opens the pad's menu.

use super::browser_panel::Purpose;
use super::colors::{layer_color, model_color, pad_color, wants_ink, INK, PALETTE};
use super::controls::{fit, spinner, wrap_with};
use super::glyphs::{sample_glyph, source_glyph};
use super::{pad_code, Editor, BANK_NAMES};
use crate::doc::{bank_of, DropAs, PadDoc};
use drum_synth::{Family, Model, Sound};
use pads_engine::{BANKS, BANK_PADS};
use std::sync::Arc;
use ui_kit::{Align, Color, MenuItem, MouseCursor, Pos, Rect, Text, Ui};

pub const PAD_GAP: f32 = 8.0;
/// How far the pointer must move, in pixels, before pressing a pad becomes dragging it.
pub const DRAG_START: f32 = 6.0;
/// How long a press shows how hard it hit.
pub const FLASH_SECONDS: f64 = 0.7;
const NAME_LINE_H: f32 = 15.0;
const PAD_MENU: &str = "pad-menu";
/// The pad name field, which the pad menu's Rename gives the keyboard to.
pub const PAD_NAME: &str = "pad-name";

/// The mouse holding a pad down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    pub pad: usize,
    /// It moved far enough to be a drag rather than a hit.
    pub dragging: bool,
}

/// Where pad `k` (0..16) of the bank on screen sits in `area`: four rows of four, pad 1 at the
/// bottom left and pad 16 at the top right.
pub fn pad_rect(area: Rect, k: usize) -> Rect {
    let w = (area.w - 3.0 * PAD_GAP) / 4.0;
    let h = (area.h - 3.0 * PAD_GAP) / 4.0;
    let (row, col) = (k / 4, k % 4);
    Rect::new(area.x + col as f32 * (w + PAD_GAP), area.bottom() - (row + 1) as f32 * h - row as f32 * PAD_GAP, w, h)
}

/// The pad (0..16 of the bank on screen) under `pos`, if any.
pub fn pad_under(area: Rect, pos: Pos) -> Option<usize> {
    (0..BANK_PADS).find(|&k| pad_rect(area, k).contains(pos))
}

/// How hard a press at height `y` hits a pad drawn in `rect`: full force in its top quarter,
/// softer toward the bottom edge, never below 20 %.
pub fn velocity_at(rect: Rect, y: f32) -> f32 {
    let from_bottom = ((rect.bottom() - y) / rect.h.max(1.0)).clamp(0.0, 1.0);
    0.2 + 0.8 * (from_bottom / 0.75).min(1.0)
}

/// Whether a press that moved by `from_press` has become a drag.
pub fn is_drag(from_press: Pos) -> bool {
    from_press.x.hypot(from_press.y) >= DRAG_START
}

/// The rows of a menu of drum models: the played ones, the synthesized, the club ones, each under a
/// heading (None).
pub fn model_rows() -> impl Iterator<Item = (Family, Option<Model>)> {
    Family::ALL.into_iter().flat_map(|f| std::iter::once((f, None)).chain(Model::of(f).map(move |m| (f, Some(m)))))
}

/// A row of such a menu, without what it opens.
pub fn model_item(family: Family, model: Option<Model>) -> MenuItem {
    match model {
        None => MenuItem::new(family.name().to_uppercase()).with_disabled(true),
        Some(m) => MenuItem::new(m.name()).with_swatch(model_color(m)),
    }
}

/// The factory drums as a menu: one submenu per model, its sounds in it.
pub fn drum_items(sounds: &[(&'static str, Sound)]) -> Vec<MenuItem> {
    model_rows()
        .map(|(family, model)| {
            let children = sounds.iter().filter(|(_, s)| Some(s.model) == model).map(|(name, _)| MenuItem::new(*name)).collect();
            MenuItem { children, ..model_item(family, model) }
        })
        .collect()
}

/// The sound at row `row` of the submenu at row `model` of [`drum_items`].
pub fn drum_at(sounds: &[(&'static str, Sound)], model: usize, row: usize) -> Option<(&'static str, Sound)> {
    let model = model_rows().nth(model)?.1?;
    sounds.iter().filter(|(_, s)| s.model == model).nth(row).copied()
}

/// The little labels a pad wears: its choke group, its output if not the main one, the pad it
/// also hits.
pub fn badges(pad: &PadDoc) -> Vec<String> {
    let mut out = Vec::new();
    let (cut, by) = (pad.get("cut") as usize, pad.get("cut_by") as usize);
    match (cut, by) {
        (0, 0) => {}
        (c, b) if c == b => out.push(format!("choke {c}")),
        (c, 0) => out.push(format!("cuts {c}")),
        (0, b) => out.push(format!("cut by {b}")),
        (c, b) => out.push(format!("cut {c}/{b}")),
    }
    let output = pad.get("output") as usize;
    if output > 1 {
        out.push(format!("out {output}"));
    }
    let link = pad.get("link") as usize;
    if link > 0 {
        out.push(format!("\u{2192} {}", pad_code(link - 1)));
    }
    out
}

impl Editor {
    pub(super) fn banks(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let selected = self.selected();
        let current = bank_of(selected);
        let mut row = rect;
        for bank in 0..BANKS {
            let button = row.take_left(40.0);
            row.take_left(6.0);
            if ui.button_ex(Ui::id_n(Ui::id("bank"), bank), button, BANK_NAMES[bank], bank == current, t.accent) {
                self.select(bank * BANK_PADS + selected % BANK_PADS);
            }
            let used = self.doc.pads[bank * BANK_PADS..(bank + 1) * BANK_PADS].iter().any(|p| !p.is_empty());
            if used {
                let rest = if bank == current { INK.alpha(0.55) } else { t.text_faint };
                let color = rest.mix(t.accent2, self.bank_glow[bank]);
                ui.p.circle(Pos::new(button.right() - 7.0, button.y + 7.0), 2.5, color);
            }
            self.hover(ui, button, "Shows another bank of sixteen pads. A dot: the bank plays something; it lights while one of its pads sounds.");
        }
        let first = current * BANK_PADS;
        let keys = match (self.doc.key_of(first), self.doc.key_of(first + BANK_PADS - 1)) {
            (Some(a), Some(b)) => format!("keys {} to {}", dsp_kit::spec::note_name(a), dsp_kit::spec::note_name(b)),
            _ => String::new(),
        };
        let text = format!("Bank {}  \u{b7}  {keys}", BANK_NAMES[current]);
        ui.p.text_in(row, &text, Text::new(t.font_small, t.text_faint).align(Align::Right));
    }

    pub(super) fn pads(&mut self, ui: &mut Ui, grid: Rect) {
        let doc = Arc::clone(&self.doc);
        let selected = self.selected();
        let bank = bank_of(selected);
        let mouse = ui.input.mouse;
        // A pad held from a bank no longer on screen still needs to hear its release.
        if let Some(press) = self.press.filter(|p| bank_of(p.pad) != bank) {
            let it = ui.interact(pad_id(press.pad), Rect::default());
            if it.released || !it.held {
                self.press = None;
            }
        }
        for k in 0..BANK_PADS {
            let pad = bank * BANK_PADS + k;
            let rect = pad_rect(grid, k);
            let drop = ui.drop_target(rect);
            if !drop.files.is_empty() {
                let placed = self.core.drop_files(pad, &drop.files, DropAs::Pads);
                self.select(pad);
                if placed == 0 {
                    self.notify("Nothing placed: no audio files there, or no free layer slots", true);
                }
            }
            let it = ui.interact(pad_id(pad), rect);
            if it.pressed {
                let velocity = velocity_at(rect, mouse.y);
                self.core.press_pointer(pad, velocity);
                self.velocity_flash = Some((pad, velocity, self.time));
                self.press = Some(Press { pad, dragging: false });
                self.select(pad);
            }
            if it.held {
                if let Some(press) = self.press.as_mut().filter(|p| p.pad == pad && !p.dragging) {
                    if is_drag(it.from_press) {
                        press.dragging = true;
                        self.core.release_pointer();
                    }
                }
            }
            if it.released {
                if let Some(press) = self.press.take().filter(|p| p.dragging && !ui.input.let_go) {
                    if let Some(to) = pad_under(grid, mouse).map(|k| bank * BANK_PADS + k).filter(|&to| to != press.pad) {
                        if ui.input.ctrl {
                            self.core.edit(|d| d.copy_pad(press.pad, to));
                            self.layer_of[to] = self.layer_of[press.pad];
                        } else {
                            self.core.edit(|d| d.swap_pads(press.pad, to));
                            self.layer_of.swap(press.pad, to);
                        }
                        self.select(to);
                    }
                }
            }
            if it.right_pressed {
                self.select(pad);
                self.open_menu_on(ui, pad, mouse);
            }
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            let dragging = self.press.is_some_and(|p| p.dragging);
            let target = dragging && self.press.is_some_and(|p| p.pad != pad) && rect.contains(mouse);
            let look = Look { hot: it.hovered || it.held, ring: drop.hovered || target, selected: pad == selected, files_coming: ui.input.drag.is_some() };
            self.draw_pad(ui, pad, rect, &doc.pads[pad], look);
            if self.hovering(ui, rect) && !dragging {
                self.hint = self.pad_hint(pad);
            }
        }
        if let Some(path) = ui.menu_tree_result(Ui::id(PAD_MENU)) {
            self.pad_menu_choice(ui, &path);
        }
    }

    fn pad_hint(&self, pad: usize) -> String {
        let label = self.doc.label(pad);
        let key = self.doc.key_of(pad).map(dsp_kit::spec::note_name).unwrap_or_default();
        let broken = self.doc.pads[pad].layers.iter().flatten().filter_map(|l| l.source.path()).find_map(|path| match self.file(path)?.status.as_ref()? {
            crate::pool::SampleStatus::Failed(why) => Some(format!("{}: {why}", path.display())),
            _ => None,
        });
        match broken {
            Some(why) => format!("{label} ({key}): a sample cannot be read and that layer is silent. {why}"),
            None if self.doc.pads[pad].is_empty() => format!("{} ({key}) is empty: drop samples on it, or right-click for a drum.", pad_code(pad)),
            None => format!("{label} ({key}): click to play, harder toward the top · drag onto another pad to swap, Ctrl to copy · right-click: menu"),
        }
    }

    fn draw_pad(&self, ui: &mut Ui, pad: usize, rect: Rect, p: &PadDoc, look: Look) {
        let t = ui.theme;
        let r = t.radius;
        let empty = p.is_empty();
        let color = pad_color(p);
        let hue = color.unwrap_or(t.text_faint);
        let held = self.core.pointer_pad() == Some(pad);
        let glow = self.glow[pad].max(if held { 0.55 } else { 0.0 });

        if empty && color.is_none() {
            ui.p.rrect(rect, r, if look.hot { t.panel.mix(t.control, 0.6) } else { t.panel });
            ui.p.rrect_stroke(rect, r, 1.0, t.border.alpha(if look.hot { 1.0 } else { 0.7 }));
        } else {
            let top = if look.hot { t.control_hover } else { t.control };
            ui.p.rrect_gradient(rect, r, top.mix(hue, 0.16), t.panel.mix(hue, 0.06));
            ui.p.clipped(Rect::new(rect.x, rect.y, rect.w, 3.0), |painter| painter.rrect(rect, r, hue));
        }
        if glow > 0.01 {
            ui.p.shadow(rect, r, 12.0, hue.alpha(0.45 * glow));
            ui.p.rrect(rect, r, hue.alpha(0.8 * glow));
        }
        if look.ring {
            ui.p.rrect_stroke(rect, r, 2.0, t.accent2);
        } else if look.files_coming {
            ui.p.rrect_stroke(rect, r, 1.0, t.accent2.alpha(0.4));
        }
        if look.selected {
            let ring = Rect::new(rect.x - 3.0, rect.y - 3.0, rect.w + 6.0, rect.h + 6.0);
            ui.p.rrect_stroke(ring, r + 3.0, 1.5, t.text.alpha(0.9));
        }

        let ground = if empty && color.is_none() { t.panel } else { t.control.mix(hue, 0.16) };
        let lit = glow > 0.01 && wants_ink(ground.mix(hue, 0.8 * glow));
        let ink = if lit { INK } else if empty { t.text_faint } else { t.text };
        let small = if lit { INK.alpha(0.65) } else { t.text_faint.mix(t.text, glow) };
        let corner = Text::new(t.font_small - 1.0, small);
        ui.p.text(Pos::new(rect.x + 8.0, rect.y + 13.0), &pad_code(pad), corner.bold());
        if let Some(key) = self.doc.key_of(pad) {
            ui.p.text(Pos::new(rect.right() - 8.0, rect.y + 13.0), &dsp_kit::spec::note_name(key), corner.align(Align::Right));
        }

        let style = Text::new(t.font - 1.0, ink).bold().align(Align::Center);
        let label = self.doc.label(pad);
        let lines = wrap_with(&label, rect.w - 14.0, 2, |s| ui.p.text_width(s, style));
        let mid = rect.y + rect.h * 0.44;
        for (n, line) in lines.iter().enumerate() {
            let y = mid + (n as f32 - (lines.len() - 1) as f32 * 0.5) * NAME_LINE_H;
            ui.p.text(Pos::new(rect.center().x, y), line, style);
        }

        // Badges, right-aligned, as many as fit.
        let badge_style = Text::new(t.font_small - 2.0, if lit { INK } else { t.text_dim });
        let mut x = rect.right() - 6.0;
        let y = rect.bottom() - 30.0;
        for text in badges(p) {
            let w = ui.p.text_width(&text, badge_style) + 8.0;
            if x - w < rect.x + 6.0 {
                break;
            }
            let pill = Rect::new(x - w, y, w, 13.0);
            ui.p.rrect(pill, 6.5, if lit { INK.alpha(0.12) } else { t.well.alpha(0.8) });
            ui.p.text_in(pill, &text, badge_style.align(Align::Center));
            x -= w + 3.0;
        }

        // One glyph per layer, in slot order.
        let mut gx = rect.x + 11.0;
        let gy = rect.bottom() - 11.0;
        for layer in p.layers.iter().flatten() {
            let status = layer.source.path().and_then(|path| self.file(path)).map(|f| f.status.as_ref());
            let c = Pos::new(gx, gy);
            match status {
                Some(None | Some(crate::pool::SampleStatus::Loading)) => spinner(&mut ui.p, c, 3.5, self.time, if lit { INK } else { t.text_dim }),
                Some(Some(crate::pool::SampleStatus::Failed(_))) => sample_glyph(&mut ui.p, c, 9.0, t.danger),
                _ => {
                    let color = if lit { INK } else { layer_color(layer) };
                    let color = if layer.mute { color.alpha(0.3) } else { color };
                    source_glyph(&mut ui.p, c, 10.0, &layer.source, color);
                }
            }
            gx += 12.0;
        }

        // How hard the last press hit.
        if let Some((_, velocity, at)) = self.velocity_flash.filter(|(p, _, _)| *p == pad) {
            let age = (self.time - at) as f32;
            if f64::from(age) < FLASH_SECONDS {
                let fade = 1.0 - age / FLASH_SECONDS as f32;
                let bar_h = (rect.h - 12.0) * velocity;
                let bar = Rect::new(rect.right() - 5.0, rect.bottom() - 6.0 - bar_h, 2.5, bar_h);
                ui.p.rrect(bar, 1.25, (if lit { INK } else { t.text }).alpha(0.8 * fade));
                let text = format!("{}", (velocity * 127.0).round() as u32);
                ui.p.text(Pos::new(rect.right() - 10.0, bar.y.max(rect.y + 24.0)), &text, Text::new(t.font_small - 1.0, (if lit { INK } else { t.text }).alpha(fade)).align(Align::Right));
            }
        }
    }

    /// Lets go of the pad held with the mouse once the button is up, wherever it was let go.
    pub(super) fn release_pad(&mut self, ui: &Ui) {
        if ui.input.released || !ui.input.down {
            self.core.release_pointer();
            if !ui.is_dragging() {
                self.press = None;
            }
        }
    }

    /// What follows the pointer while a pad is dragged: its name, and what dropping does.
    pub(super) fn drag_ghosts(&mut self, ui: &mut Ui) {
        let Some(press) = self.press.filter(|p| p.dragging) else { return };
        let t = ui.theme;
        let copy = ui.input.ctrl;
        let text = format!("{} {}", if copy { "Copy" } else { "Swap" }, self.doc.label(press.pad));
        let style = Text::new(t.font_small, INK).bold();
        let shown = fit(&ui.p, &text, style, 180.0);
        let w = ui.p.text_width(&shown, style) + 16.0;
        let at = ui.input.mouse;
        let tag = Rect::new(at.x + 12.0, at.y + 8.0, w, 20.0);
        let hue = pad_color(&self.doc.pads[press.pad]).unwrap_or(t.text_dim);
        ui.p.shadow(tag, 10.0, 8.0, Color::BLACK.alpha(0.5));
        ui.p.rrect(tag, 10.0, hue);
        ui.p.text_in(tag, &shown, style.align(Align::Center));
        ui.set_cursor(MouseCursor::Move);
        self.hint = "Drop on another pad of this bank to swap the two; hold Ctrl to copy instead.".to_owned();
    }

    /// Opens pad `pad`'s menu at `at`.
    pub(super) fn open_menu_on(&mut self, ui: &mut Ui, pad: usize, at: Pos) {
        self.menu_pad = pad;
        let p = &self.doc.pads[pad];
        let colours = std::iter::once(MenuItem::new("Automatic"))
            .chain(PALETTE.iter().map(|(name, rgb)| MenuItem::new(*name).with_swatch(Color::hex(*rgb))))
            .collect();
        let items = vec![
            MenuItem::new("Rename"),
            MenuItem::new("Copy").with_disabled(p.is_blank()),
            MenuItem::new("Paste").with_disabled(self.clipboard.is_none()),
            MenuItem::new("Clear").with_disabled(p.is_blank()),
            MenuItem::submenu("New drum", drum_items(&self.sounds)),
            MenuItem::new("Add sample\u{2026}"),
            MenuItem::submenu("Colour", colours),
        ];
        ui.open_menu_tree(Ui::id(PAD_MENU), Rect::new(at.x, at.y, 0.0, 0.0), items);
    }

    fn pad_menu_choice(&mut self, ui: &mut Ui, path: &[usize]) {
        let pad = self.menu_pad;
        match path {
            [0] => {
                self.select(pad);
                ui.set_focus(Ui::id(PAD_NAME));
            }
            [1] => self.clipboard = Some(self.doc.pads[pad].clone()),
            [2] => {
                if let Some(copy) = self.clipboard.clone() {
                    self.core.edit(move |d| d.pads[pad] = copy);
                }
            }
            [3] => {
                self.core.edit(|d| d.clear_pad(pad));
            }
            [4, model, row] => {
                if let Some((name, sound)) = drum_at(&self.sounds, *model, *row) {
                    self.core.edit(|d| d.init_pad_with_sound(pad, name, sound));
                    self.layer_of[pad] = 0;
                }
            }
            [5] => self.open_browser(Purpose::Layers(pad)),
            [6, colour] => {
                self.core.edit(|d| d.set_pad_color(pad, *colour as u8));
            }
            _ => {}
        }
    }
}

/// How a pad is drawn this frame.
#[derive(Clone, Copy)]
struct Look {
    hot: bool,
    /// Files, or a dragged pad, would land here.
    ring: bool,
    selected: bool,
    /// Files are being dragged over the window.
    files_coming: bool,
}

fn pad_id(pad: usize) -> u64 {
    Ui::id_n(Ui::id("pad"), pad)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_one_is_bottom_left_and_sixteen_top_right_and_pads_are_found_under_the_pointer() {
        let area = Rect::new(10.0, 20.0, 424.0, 424.0);
        let first = pad_rect(area, 0);
        let last = pad_rect(area, 15);
        assert_eq!((first.x, first.w), (area.x, 100.0));
        assert!((first.bottom() - area.bottom()).abs() < 0.01);
        assert!((last.right() - area.right()).abs() < 0.01 && (last.y - area.y).abs() < 0.01);
        assert!(pad_rect(area, 4).y < first.y, "pad 5 sits above pad 1");
        assert_eq!(pad_rect(area, 1).x, first.right() + PAD_GAP, "pad 2 to the right of pad 1");
        for a in 0..16 {
            assert_eq!(pad_under(area, pad_rect(area, a).center()), Some(a));
            for b in a + 1..16 {
                let overlap = pad_rect(area, a).intersect(&pad_rect(area, b));
                assert!(overlap.w * overlap.h == 0.0, "{a} and {b}");
            }
        }
        assert_eq!(pad_under(area, Pos::new(first.right() + PAD_GAP * 0.5, first.center().y)), None, "the gap");
    }

    #[test]
    fn pressing_higher_on_a_pad_hits_harder() {
        let pad = Rect::new(0.0, 100.0, 100.0, 100.0);
        assert_eq!(velocity_at(pad, 200.0), 0.2, "the bottom edge");
        assert_eq!(velocity_at(pad, 100.0), 1.0, "the top edge");
        assert_eq!(velocity_at(pad, 120.0), 1.0, "the whole top quarter");
        assert!((velocity_at(pad, 162.5) - (0.2 + 0.8 * 0.5)).abs() < 1e-6, "halfway up the slope");
        assert!(velocity_at(pad, 150.0) > velocity_at(pad, 170.0));
        assert_eq!(velocity_at(pad, 900.0), 0.2, "outside: clamped");
    }

    #[test]
    fn a_few_pixels_of_movement_turn_a_press_into_a_drag() {
        assert!(!is_drag(Pos::new(0.0, 0.0)));
        assert!(!is_drag(Pos::new(3.0, 4.0)), "5 px: still playing");
        assert!(is_drag(Pos::new(6.0, 0.0)));
        assert!(is_drag(Pos::new(-4.0, -5.0)));
    }

    #[test]
    fn the_drum_menu_groups_the_factory_sounds_by_model() {
        let sounds = drum_synth::factory_sounds();
        let items = drum_items(&sounds);
        assert_eq!(items.len(), Model::ALL.len() + Family::ALL.len());
        assert_eq!(items.iter().map(|i| i.children.len()).sum::<usize>(), sounds.len());
        for (m, (item, (family, model))) in items.iter().zip(model_rows()).enumerate() {
            let Some(model) = model else {
                assert!(item.disabled && item.children.is_empty() && item.label == family.name().to_uppercase());
                assert_eq!(drum_at(&sounds, m, 0), None);
                continue;
            };
            assert_eq!((item.label.as_str(), model.family()), (model.name(), family));
            for (row, child) in item.children.iter().enumerate() {
                let (name, sound) = drum_at(&sounds, m, row).unwrap();
                assert_eq!((child.label.as_str(), sound.model), (name, model));
            }
        }
        assert_eq!(drum_at(&sounds, 1, 0).unwrap().1.model, Model::PlayedKick, "the played ones come first");
        assert_eq!(drum_at(&sounds, 1, 99), None);
        assert_eq!(drum_at(&sounds, 99, 0), None);
    }

    #[test]
    fn badges_name_the_choke_group_the_output_and_the_link() {
        let mut pad = PadDoc::new();
        assert!(badges(&pad).is_empty());
        pad.set("cut", 2.0);
        pad.set("cut_by", 2.0);
        assert_eq!(badges(&pad), ["choke 2"]);
        pad.set("cut_by", 0.0);
        assert_eq!(badges(&pad), ["cuts 2"]);
        pad.set("cut", 0.0);
        pad.set("cut_by", 3.0);
        pad.set("output", 4.0);
        pad.set("link", 17.0);
        assert_eq!(badges(&pad), ["cut by 3", "out 4", "\u{2192} B1"]);
    }
}
