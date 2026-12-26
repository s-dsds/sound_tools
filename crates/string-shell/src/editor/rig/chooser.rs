//! A small window over the canvas to find a device in: type a few letters, or look through the list. It
//! opens where something is to be set up, and for exchanging a box it stays, so that one can listen.

use super::edit::Cord;
use super::pictures::{self, Scene};
use crate::editor::widgets;
use string_engine::rig::{models, Category, Model};
use string_engine::Kind;
use ui_kit::{Align, Color, Key, MouseCursor, Painter, Pos, Rect, Text, Theme, Ui};

const W: f32 = 292.0;
const H: f32 = 330.0;
/// All of it but the list.
const HEAD: f32 = 82.0;
const ROW: f32 = 31.0;
const SEARCH: &str = "rig-chooser-search";
const LIST: &str = "rig-chooser-list";

/// What the device is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Purpose {
    /// A box on its own, in this column and row.
    New { at: (f32, f32) },
    /// One in the middle of a cable.
    Between { cable: usize },
    /// One at the end of the cable that was let go of here.
    Wire { cord: Cord, at: (f32, f32) },
    /// Another one in the place of this one.
    Instead { place: u8 },
}

pub struct Chooser {
    kind: Kind,
    pub purpose: Purpose,
    near: Pos,
    search: String,
    /// The row that Enter takes.
    mark: usize,
    /// Not drawn yet.
    fresh: bool,
}

/// What the user did in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Said {
    Nothing,
    Close,
    /// The key of a device; `done`: and close.
    Take { device: &'static str, done: bool },
}

/// Whether every word of `search` is in what is written about a device.
pub fn finds(search: &str, model: &Model) -> bool {
    let text = format!("{} {} {}", model.name, model.category.name(), model.hint).to_lowercase();
    search.split_whitespace().all(|word| text.contains(&word.to_lowercase()))
}

/// Whether devices of a category are offered: echoes and rooms belong into the effect. In a rig that has one all
/// the same it stays, and works.
pub fn offers(kind: Kind, category: Category) -> bool {
    kind.is_effect() || !matches!(category, Category::Echoes | Category::Spaces)
}

/// Devices for a search, those of one category first; and of these, whose name begins with it before all
/// others.
pub fn found(kind: Kind, search: &str, first: Option<Category>) -> Vec<Model> {
    let wanted = search.trim().to_lowercase();
    let mut all: Vec<Model> = models().filter(|m| offers(kind, m.category) && finds(search, m)).collect();
    let rank = |m: &Model| {
        let begins = !wanted.is_empty() && m.name.to_lowercase().split(' ').any(|word| word.starts_with(&wanted));
        (!begins, Some(m.category) != first)
    };
    all.sort_by_key(rank);
    all
}

/// A row with the picture of a device and its name.
fn row(p: &mut Painter, t: &Theme, rect: Rect, model: &Model, hot: bool, aside: &str) {
    if hot {
        p.rrect(rect, 6.0, t.control);
    }
    let picture = Rect::new(rect.x + 8.0, rect.y + 5.0, 46.0, rect.h - 10.0);
    pictures::small(p, picture, &Scene::new(t, model));
    let mut words = Rect::new(picture.right() + 10.0, rect.y, rect.right() - picture.right() - 18.0, rect.h);
    if !aside.is_empty() {
        let style = Text::new(10.5, t.text_dim).align(Align::Right);
        let w = p.text_width(aside, style) + 2.0;
        p.text_in(words.take_right(w), aside, style);
        words.take_right(6.0);
    }
    widgets::text_in(p, words, model.name, Text::new(12.0, t.text));
}

impl Chooser {
    pub fn new(kind: Kind, purpose: Purpose, near: Pos) -> Self {
        Self { kind, purpose, near, search: String::new(), mark: 0, fresh: true }
    }

    fn title(&self) -> &'static str {
        match self.purpose {
            Purpose::New { .. } | Purpose::Wire { .. } => "New device",
            Purpose::Between { .. } => "New device in between",
            Purpose::Instead { .. } => "Exchange for",
        }
    }

    /// As high as what was found; it stays where it is while one types.
    pub fn rect(&self, page: Rect) -> Rect {
        let x = (self.near.x + 12.0).min(page.right() - W - 10.0).max(page.x + 10.0);
        let y = (self.near.y - 40.0).min(page.bottom() - H - 10.0).max(page.y + 10.0);
        let rows = found(self.kind, &self.search, None).len().max(1) as f32;
        Rect::new(x.round(), y.round(), W, (HEAD + rows * ROW + 4.0).min(H))
    }

    /// `now`: the device that stands there, for an exchange.
    pub fn frame(&mut self, ui: &mut Ui, page: Rect, now: Option<&Model>) -> Said {
        ui.own_keys(&[Key::Escape, Key::Enter, Key::Up, Key::Down]);
        let t = ui.theme;
        let rect = self.rect(page);
        // The press that opened it lies outside too.
        if !self.fresh && ui.input.pressed && ui.input.mouse_in && page.contains(ui.input.mouse) && !rect.contains(ui.input.mouse) {
            return Said::Close;
        }
        let first = now.map(|m| m.category);
        let mut all = found(self.kind, &self.search, first);
        if self.fresh {
            // The press that opened it also takes the focus from every field.
            self.fresh = ui.input.pressed;
            ui.set_focus(Ui::id(SEARCH));
            ui.set_scroll(Ui::id(LIST), 0.0);
            self.mark = now.and_then(|now| all.iter().position(|m| m.key == now.key)).unwrap_or(0);
        }
        ui.p.shadow(rect, 10.0, 22.0, Color::BLACK.alpha(0.6));
        ui.p.rrect(rect, 10.0, t.panel);
        ui.p.rrect_stroke(rect, 10.0, 1.0, t.control_hover);
        let mut inner = rect.inset(12.0);
        let mut head = inner.take_top(18.0);
        let cross = |p: &mut Painter, c, color| widgets::cross(p, c, 3.5, color);
        let close = widgets::sign_button(ui, Ui::id("rig-chooser-close"), head.take_right(20.0), true, cross);
        ui.p.text_in(head, self.title(), Text::new(12.0, t.text).bold());
        inner.take_top(6.0);
        let field = inner.take_top(26.0);
        let before = self.search.clone();
        let id = Ui::id(SEARCH);
        let (enter, escape) = (ui.input.key(Key::Enter), ui.input.key(Key::Escape));
        ui.text_field(id, field, &mut self.search, 30);
        if self.search.is_empty() {
            ui.p.text_in(field.inset_xy(10.0, 0.0), "Type to find", Text::new(11.5, t.text_faint));
        }
        inner.take_top(8.0);
        if before != self.search {
            all = found(self.kind, &self.search, first);
            self.mark = 0;
            ui.set_scroll(Ui::id(LIST), 0.0);
            // Its height follows.
            ui.request_redraw();
        }
        if close || escape {
            return Said::Close;
        }
        if ui.input.key(Key::Down) {
            self.mark += 1;
        }
        if ui.input.key(Key::Up) {
            self.mark = self.mark.saturating_sub(1);
        }
        self.mark = self.mark.min(all.len().saturating_sub(1));
        if enter {
            return all.get(self.mark).map_or(Said::Close, |m| Said::Take { device: m.key, done: true });
        }
        self.list(ui, inner, &all, now)
    }

    fn list(&mut self, ui: &mut Ui, view: Rect, all: &[Model], now: Option<&Model>) -> Said {
        let t = ui.theme;
        if all.is_empty() {
            ui.p.text_in(Rect::new(view.x, view.y, view.w, 40.0), if self.kind.is_effect() { "Nothing is called that" } else { "Nothing here is called that" }, Text::new(11.5, t.text_dim).align(Align::Center));
            return Said::Nothing;
        }
        let id = Ui::id(LIST);
        let mut said = Said::Nothing;
        let offset = ui.scroll(id, view, all.len() as f32 * ROW);
        // The keys take the list with them.
        let top = self.mark as f32 * ROW;
        if (ui.input.key(Key::Down) || ui.input.key(Key::Up)) && !(offset..=offset + view.h - ROW).contains(&top) {
            ui.set_scroll(id, if top < offset { top } else { top + ROW - view.h });
            ui.request_redraw();
        }
        for (i, model) in all.iter().enumerate() {
            let rect = Rect::new(view.x, view.y + i as f32 * ROW - offset, view.w - 8.0, ROW);
            let seen = rect.intersect(&view);
            if seen.h < 2.0 {
                continue;
            }
            let it = ui.interact(Ui::id_n(id, i), seen);
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
                if ui.input.mouse_delta != Pos::default() {
                    self.mark = i;
                }
            }
            let here = now.is_some_and(|now| now.key == model.key);
            let aside = if here { "now" } else { model.category.name() };
            ui.p.clipped(view, |p| row(p, t, rect, model, self.mark == i, aside));
            if it.clicked {
                said = Said::Take { device: model.key, done: !matches!(self.purpose, Purpose::Instead { .. }) };
            }
        }
        said
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FX: Kind = Kind::Dubwise;

    #[test]
    fn a_few_letters_find_a_device() {
        assert_eq!(found(FX, "wah", None)[0].key, "wah");
        assert_eq!(found(FX, "three", None)[0].key, "three_heads");
        assert!(found(FX, "seventies desk", None).iter().any(|m| m.key == "console"), "words from what is written about it");
        assert_eq!(found(FX, "", None).len(), models().count());
        assert!(found(FX, "no such thing", None).is_empty());
        let amps = found(FX, "", Some(Category::Amps));
        assert!(amps[0].category == Category::Amps && amps.len() == models().count());
    }

    #[test]
    fn an_instrument_is_offered_no_echo_and_no_room() {
        for kind in Kind::INSTRUMENTS {
            assert!(found(kind, "spring", None).is_empty() && !found(kind, "", None).is_empty());
            assert!(found(kind, "", None).iter().all(|m| !matches!(m.category, Category::Echoes | Category::Spaces)));
        }
    }

    #[test]
    fn it_opens_within_the_page() {
        let page = Rect::new(0.0, 52.0, 1240.0, 580.0);
        for near in [Pos::new(0.0, 0.0), Pos::new(1240.0, 700.0), Pos::new(600.0, 300.0)] {
            let r = Chooser::new(FX, Purpose::New { at: (1.0, 1.0) }, near).rect(page);
            assert!(r.x >= 0.0 && r.right() <= 1240.0 && r.y >= 52.0 && r.bottom() <= 632.0);
        }
    }
}
