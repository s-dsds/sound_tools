//! The ready-made kits, over the right-hand side, so that the pads stay playable: a click takes one,
//! and the next click another. Under them, what the room of the kit is made of.

use super::colors::model_color;
use super::controls::{caption, wrap_with};
use super::glyphs::drum_glyph;
use super::{Editor, Overlay};
use crate::doc::Document;
use crate::params;
use pads_engine::{ReadyKit, RoomKind, BANK_PADS};
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

const GAP: f32 = 10.0;
/// Most rows of cards: with more kits they become narrower, not lower.
const ROWS: usize = 5;

/// A ready-made kit and the document it makes.
pub struct Offer {
    ready: ReadyKit,
    doc: Document,
}

pub fn offers() -> Vec<Offer> {
    pads_engine::kits::kits().into_iter().map(|ready| Offer { doc: Document::from_ready(&ready), ready }).collect()
}

/// Where card `n` of `count` is in `area`.
fn card(area: Rect, n: usize, count: usize) -> Rect {
    let columns = count.div_ceil(ROWS).max(2);
    let rows = count.div_ceil(columns).max(1);
    let (w, h) = ((area.w - GAP * (columns - 1) as f32) / columns as f32, (area.h - GAP * (rows - 1) as f32) / rows as f32);
    Rect::new(area.x + (n % columns) as f32 * (w + GAP), area.y + (n / columns) as f32 * (h + GAP), w, h)
}

/// What the kit does to the main bus, in a few words.
fn bus_words(k: &ReadyKit) -> String {
    let share = |name: &str, v: f32| if v > 0.0 { format!("{name} {:.0} %", v * 100.0) } else { format!("no {}", name.to_lowercase()) };
    let seconds = if k.bus.room > 0.0 { format!("Room {:.0} %, {:.1} s", k.bus.room * 100.0, k.bus.room_decay) } else { "no room".to_owned() };
    [seconds, share("Glue", k.bus.glue), share("Grit", k.bus.grit)].join("  \u{b7}  ")
}

impl Editor {
    pub(super) fn kits_panel(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.panel(area);
        let mut inner = area.inset(18.0);
        let mut head = inner.take_top(28.0);
        let close = head.take_right(70.0);
        head.take_right(8.0);
        let empty = head.take_right(110.0);
        ui.own_keys(&[ui_kit::Key::Escape]);
        if ui.button(Ui::id("kits-close"), close, "Close") || (ui.input.key(ui_kit::Key::Escape) && !ui.editing_text()) {
            self.overlay = Overlay::None;
        }
        if ui.button(Ui::id("kits-empty"), empty, "An empty kit") {
            self.core.take_ready_kit(None);
            self.notify("An empty kit (Undo brings back the one before)", false);
        }
        self.hover(ui, empty, "Clears all 64 pads. The room and the bus stay as they are; Undo brings everything back.");
        ui.p.text_in(head, "New kit", Text::new(t.font_large + 2.0, t.text).bold());
        inner.take_top(12.0);

        let room = inner.take_bottom(58.0);
        inner.take_bottom(14.0);
        let count = self.offers.len();
        // Two kits may have the same drums and differ only in their bus: then the name says which.
        let same = |named: bool| self.offers.iter().position(|o| o.doc.pads == self.doc.pads && (!named || o.doc.kit_name == self.doc.kit_name));
        let loaded = same(true).or_else(|| same(false));
        for n in 0..count {
            self.kit_card(ui, card(inner, n, count), n, loaded == Some(n));
        }
        self.room_kind(ui, room);
    }

    fn kit_card(&mut self, ui: &mut Ui, rect: Rect, n: usize, current: bool) {
        let t = ui.theme;
        let id = Ui::id_n(Ui::id("ready-kit"), n);
        let it = ui.interact(id, rect);
        let offer = &self.offers[n];
        ui.p.rrect(rect, t.radius + 2.0, if it.hovered || it.held { t.control_hover } else { t.control });
        if current {
            ui.p.rrect_stroke(rect, t.radius + 2.0, 1.5, t.accent);
        }
        let mut inner = rect.inset_xy(11.0, 7.0);
        let mut title = inner.take_top(18.0);
        if current {
            ui.p.text_in(title.take_right(54.0), "loaded", Text::new(t.font_small, t.accent).align(Align::Right));
        }
        ui.p.text_in(title, offer.ready.name, Text::new(t.font_large, t.text).bold());
        inner.take_top(2.0);

        // Its drums, in the order of the pads.
        let row = inner.take_bottom(18.0);
        let step = row.w / BANK_PADS as f32;
        for (i, pad) in offer.ready.kit.pads[..BANK_PADS].iter().enumerate() {
            let Some(pads_engine::Source::Synth(sound)) = pad.layers[0].as_ref().map(|l| &l.source) else { continue };
            let c = Pos::new(row.x + (i as f32 + 0.5) * step, row.center().y);
            drum_glyph(&mut ui.p, c, 12.0, sound.model, model_color(sound.model));
        }
        let style = Text::new(t.font_small, t.text_dim);
        let lines = wrap_with(offer.ready.about, inner.w, 2, |s| ui.p.text_width(s, style));
        for line in lines {
            let row = inner.take_top(14.0);
            ui.p.text(Pos::new(row.x, row.center().y), &line, style);
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.clicked && !current {
            self.core.take_ready_kit(Some(&offer.ready));
            let text = format!("{} (Undo brings back the kit before)", offer.ready.name);
            self.notify(text, false);
        }
        if self.hovering(ui, rect) {
            let ready = &self.offers[n].ready;
            self.hint = format!("{}  {}. One Undo brings back all of what was there.", ready.about, bus_words(ready));
        }
    }

    /// The two rooms, one of which the kit stands in.
    fn room_kind(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let mut rect = rect;
        caption(ui, rect.take_top(18.0), "ROOM OF THIS KIT");
        rect.take_top(6.0);
        let mut row = rect.take_top(28.0);
        for kind in RoomKind::ALL.into_iter().rev() {
            let button = row.take_left(84.0);
            row.take_left(6.0);
            if ui.button_ex(Ui::id_n(Ui::id("room-kind"), kind as usize), button, kind.name(), self.doc.room == kind, t.accent2) {
                self.core.edit(|d| d.room = kind);
            }
            self.hover(ui, button, kind.hint());
        }
        row.take_left(8.0);
        let said = if self.core.params.get(params::ROOM) > 0.0 { self.doc.room.hint() } else { "Not heard now: turn up Room in the bar above." };
        ui.p.text_in(row, said, Text::new(t.font_small, t.text_faint));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cards_lie_side_by_side_within_their_area() {
        let area = Rect::new(10.0, 20.0, 700.0, 500.0);
        let count = offers().len();
        let cards: Vec<Rect> = (0..count).map(|n| card(area, n, count)).collect();
        for (n, c) in cards.iter().enumerate() {
            assert!(c.x >= area.x && c.right() <= area.right() + 0.01 && c.y >= area.y && c.bottom() <= area.bottom() + 0.01);
            assert!(cards[n + 1..].iter().all(|o| { let i = c.intersect(o); i.w * i.h == 0.0 }));
        }
    }

    #[test]
    fn a_card_says_what_the_kit_does_to_the_bus() {
        let of = |name: &str| bus_words(&pads_engine::kit_named(name).unwrap());
        assert_eq!(of("Synthetic"), "Room 20 %, 0.8 s  \u{b7}  no glue  \u{b7}  no grit");
        assert!(of("Break Room").contains("Grit"));
    }
}
