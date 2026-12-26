//! The shelf at the left: whole rigs to try with one click, and the devices to drag from it. The effect has no
//! list of rigs, its rigs are its presets; the instruments have no echoes and rooms, those are in the effect.

use super::chooser::{finds, offers};
use super::hand::Hand;
use super::pictures::{self, Scene};
use super::{edit, Page};
use crate::core::OwnRig;
use crate::editor::{widgets, Ctx};
use string_engine::rig::{model, models, row, Board, Category, End, Model};
use string_engine::rigs::desks::{self, Desk};
use string_engine::rigs::{rigs, Group, RigPreset};
use string_engine::Kind;
use ui_kit::{Align, Key, MouseCursor, Pos, Rect, Text, Ui};

pub const W: f32 = 200.0;
const ROW: f32 = 22.0;
const TILE_H: f32 = 50.0;
const SEARCH: &str = "rig-search";
const NAME: &str = "rig-name";

pub struct Shelf {
    pub search: String,
    category: Category,
    /// The name the rig is being saved under.
    pub saving: Option<String>,
    /// Asked once whether to replace the rig of that name, or to throw this one away.
    replace: Option<String>,
    delete: Option<OwnRig>,
}

impl Default for Shelf {
    fn default() -> Self {
        Self { search: String::new(), category: Category::Pedals, saving: None, replace: None, delete: None }
    }
}

/// A line of the list of rigs.
enum Line<'a> {
    Group(&'static str),
    Shop(Whole),
    Own(&'a OwnRig),
}

/// A rig of the factory.
#[derive(Clone, Copy)]
struct Whole {
    name: &'static str,
    about: &'static str,
    board: &'static Board,
}

impl Whole {
    fn rig(r: &'static RigPreset) -> Self {
        Self { name: r.name(), about: r.about, board: &r.board }
    }

    fn desk(d: &'static Desk) -> Self {
        Self { name: d.name(), about: d.about, board: &d.board }
    }

    /// The one of that name: those of the effect first if it is one.
    fn named(kind: Kind, name: &str) -> Option<Self> {
        let desk = desks::named(name).filter(|_| kind.is_effect()).map(Self::desk);
        desk.or_else(|| string_engine::rigs::named(name).map(Self::rig))
    }
}

pub struct Parts {
    pub search: Rect,
    pub save: Rect,
    pub rigs: Rect,
    pub categories: Rect,
    pub devices: Rect,
    /// A quiet line under them.
    pub elsewhere: Rect,
}

pub fn parts(area: Rect, kind: Kind) -> Parts {
    let mut room = area.inset_xy(10.0, 0.0);
    room.take_top(12.0);
    let search = room.take_top(28.0);
    let (mut save, mut rigs) = (Rect::default(), Rect::default());
    if !kind.is_effect() {
        room.take_top(8.0);
        save = room.take_top(20.0).take_right(52.0);
        room.take_top(4.0);
        rigs = room.take_top(164.0);
    }
    room.take_top(10.0 + 20.0);
    let categories = room.take_top(84.0);
    room.take_top(8.0);
    room.take_bottom(6.0);
    let elsewhere = if kind.is_effect() { Rect::default() } else { room.take_bottom(36.0) };
    Parts { search, save, rigs, categories, devices: room, elsewhere }
}

/// Where what is not on the shelf of an instrument is.
const ELSEWHERE: &str = "Echo, springs and rooms are in Dubwise";

/// The categories on the shelf.
fn categories(kind: Kind) -> Vec<Category> {
    Category::ALL.into_iter().filter(|c| offers(kind, *c)).collect()
}

/// Row `i` of the rigs, if nothing is scrolled.
pub fn line(rigs: Rect, i: usize) -> Rect {
    Rect::new(rigs.x, rigs.y + i as f32 * ROW, rigs.w - 6.0, ROW)
}

fn line_at(rigs: Rect, i: usize, offset: f32) -> Rect {
    let r = line(rigs, i);
    Rect::new(r.x, r.y - offset, r.w, r.h)
}

/// The button of category `i` of those on the shelf: in two rows.
pub fn category_cell(rect: Rect, kind: Kind, i: usize) -> Rect {
    let columns = categories(kind).len().div_ceil(2);
    rect.row(i / columns, 2, 4.0).column(i % columns, columns, 4.0)
}

/// Tile `i` of the devices, if nothing is scrolled.
pub fn tile(rect: Rect, i: usize) -> Rect {
    let w = 0.5 * (rect.w - 6.0 - 4.0);
    Rect::new(rect.x + (i % 2) as f32 * (w + 4.0), rect.y + (i / 2) as f32 * (TILE_H + 4.0), w, TILE_H)
}

/// Rigs for an instrument: what fits comes first, by group; the user's own before all.
fn lines<'a>(own: &'a [OwnRig], kind: Kind, search: &str) -> Vec<Line<'a>> {
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    let has = |text: String| words.iter().all(|w| text.to_lowercase().contains(w.as_str()));
    let mut lines = Vec::new();
    let mine: Vec<&OwnRig> = own.iter().filter(|rig| has(rig.name.clone())).collect();
    if !mine.is_empty() {
        lines.push(Line::Group("Your own"));
        lines.extend(mine.into_iter().map(Line::Own));
    }
    for fits in [true, false] {
        for group in Group::ALL {
            let here = |r: &&RigPreset| {
                r.group == group && r.fits.kind(kind) == fits && has(format!("{} {} {}", r.name(), group.name(), r.about))
            };
            let mut these = rigs().iter().filter(here).peekable();
            // What is made for other instruments is only shown when it is looked for.
            if these.peek().is_none() || (!fits && words.is_empty()) {
                continue;
            }
            if fits {
                lines.push(Line::Group(group.name()));
            } else if !lines.iter().any(|line| matches!(line, Line::Group("Made for others"))) {
                lines.push(Line::Group("Made for others"));
            }
            lines.extend(these.map(|r| Line::Shop(Whole::rig(r))));
        }
    }
    lines
}

impl Page {
    pub(super) fn shelf(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
        let t = ui.theme;
        ui.p.rect(area, t.panel);
        ui.p.vline(area.right() - 1.0, area.y, area.bottom(), t.border.alpha(0.6));
        let at = parts(area, ctx.kind);
        ui.text_field(Ui::id(SEARCH), at.search, &mut self.shelf.search, 30);
        if self.shelf.search.is_empty() && !ui.is_editing(Ui::id(SEARCH)) {
            ui.p.text_in(at.search.inset_xy(10.0, 0.0), if ctx.kind.is_effect() { "Find a device" } else { "Find a rig or a device" }, Text::new(11.5, t.text_faint));
        }
        if ctx.kind.is_effect() {
            self.shelf.saving = None;
        } else if self.shelf.saving.is_some() {
            self.save_as(ui, &at, ctx);
        } else {
            self.rigs(ui, &at, ctx);
        }
        self.devices(ui, &at, ctx);
    }

    // ---- whole rigs ---------------------------------------------------------------------------

    fn rigs(&mut self, ui: &mut Ui, at: &Parts, ctx: &mut Ctx) {
        let t = ui.theme;
        let head = Rect::new(at.rigs.x, at.save.y, at.save.x - at.rigs.x - 6.0, at.save.h);
        ui.p.text_in(head, "Whole rigs", Text::new(12.0, t.text).bold());
        if widgets::small_button(ui, Ui::id("rig-save"), at.save, "Save", false) {
            self.shelf.saving = Some(ctx.doc.rig.name.as_str().to_owned());
            self.shelf.replace = None;
            ui.set_focus(Ui::id(NAME));
        }
        ctx.hover(ui, at.save, "Saves this rig with all its knobs as one of your own, for all the instruments.");
        let own = ctx.core.own_rigs();
        let lines = lines(&own, ctx.kind, &self.shelf.search);
        let id = Ui::id("rig-list");
        let offset = ui.scroll(id, at.rigs, lines.len() as f32 * ROW);
        let mut wanted: Option<Board> = None;
        for (i, entry) in lines.iter().enumerate() {
            let rect = line_at(at.rigs, i, offset);
            let seen = rect.intersect(&at.rigs);
            if seen.h < 2.0 {
                continue;
            }
            let name = match entry {
                Line::Group(name) => {
                    ui.p.clipped(at.rigs, |p| p.text_in(rect.inset_xy(4.0, 0.0), name, Text::new(10.5, t.text_faint)));
                    continue;
                }
                Line::Shop(rig) => rig.name,
                Line::Own(rig) => &rig.name,
            };
            // The cross of one's own rigs lies in the row: it is asked first.
            let cross = Rect::new(rect.right() - 20.0, rect.y + 2.0, 18.0, 18.0).intersect(&at.rigs);
            let own = if let Line::Own(rig) = entry { Some(*rig) } else { None };
            let out = own.map(|_| ui.interact(Ui::id_n(Ui::id("rig-delete"), i), cross)).unwrap_or_default();
            let it = ui.interact(Ui::id_n(id, i), seen);
            let (here, near) = (ctx.doc.rig.name.as_str() == name, it.hovered || out.hovered);
            let asked = own.is_some() && self.shelf.delete.as_ref() == own;
            ui.p.clipped(at.rigs, |p| {
                if here || near {
                    p.rrect(rect.inset_xy(0.0, 1.0), 5.0, if here { t.accent.mix(t.panel, 0.78) } else { t.control });
                }
                let mut words = rect.inset_xy(8.0, 0.0);
                if own.is_some() {
                    words.take_right(16.0);
                }
                widgets::text_in(p, words, name, Text::new(11.5, if here || near { t.text } else { t.text_dim }));
                if own.is_some() && (near || asked) {
                    widgets::cross(p, Pos::new(rect.right() - 11.0, rect.center().y), 3.5, if asked || out.hovered { t.danger } else { t.text_dim });
                }
            });
            if near {
                ui.set_cursor(MouseCursor::Hand);
                let about = if let Line::Shop(rig) = entry { rig.about } else { "one of your own." };
                ctx.hover(ui, seen, &format!("{name}: {about}  \u{b7}  One click tries it; undo brings yours back"));
            }
            if let Some(rig) = own.filter(|_| out.hovered || out.clicked) {
                ctx.say(if asked { format!("Click again to delete {name}") } else { format!("Deletes {name}") });
                if out.clicked && !asked {
                    self.shelf.delete = Some(rig.clone());
                } else if out.clicked {
                    self.shelf.delete = None;
                    if let Err(e) = ctx.core.delete_rig(&rig.path) {
                        ctx.notify(format!("Cannot delete {name}: {e}"), true);
                    }
                }
            }
            if it.clicked {
                self.shelf.delete = None;
                wanted = match own.map(|rig| ctx.core.read_rig(&rig.path)) {
                    None => if let Line::Shop(rig) = entry { Some(*rig.board) } else { None },
                    Some(Ok(board)) => Some(board),
                    Some(Err(e)) => {
                        ctx.notify(format!("Cannot read {name}: {e}"), true);
                        None
                    }
                };
            }
        }
        if let Some(board) = wanted {
            (self.chosen, self.main) = (0, None);
            ctx.edit_rig("Try rig", |b| *b = board);
        }
    }

    /// A name, and two buttons.
    fn save_as(&mut self, ui: &mut Ui, at: &Parts, ctx: &mut Ctx) {
        let t = ui.theme;
        let Some(mut name) = self.shelf.saving.take() else { return };
        ui.p.text_in(Rect::new(at.rigs.x, at.save.y, at.rigs.w, at.save.h), "Save this rig as", Text::new(12.0, t.text).bold());
        let mut room = at.rigs;
        room.take_top(2.0);
        let field = room.take_top(28.0);
        let (enter, escape) = (ui.input.key(Key::Enter) && ui.is_editing(Ui::id(NAME)), ui.input.key(Key::Escape));
        ui.own_keys(&[Key::Escape]);
        ui.text_field(Ui::id(NAME), field, &mut name, string_engine::rig::graph::NAME);
        room.take_top(8.0);
        let buttons = room.take_top(26.0);
        let asked = self.shelf.replace.as_deref() == Some(name.trim());
        let save = widgets::small_button(ui, Ui::id("rig-save-now"), buttons.column(0, 2, 8.0), if asked { "Replace" } else { "Save" }, true);
        let leave = widgets::small_button(ui, Ui::id("rig-save-not"), buttons.column(1, 2, 8.0), "Leave it", false);
        room.take_top(8.0);
        let words = if asked { "There is one of that name already." } else { "Boxes, cables and knobs, for all the instruments." };
        for (i, line) in wrapped(ui, words, room.w).into_iter().enumerate() {
            let style = Text::new(11.0, if asked { t.danger } else { t.text_dim });
            ui.p.text_in(Rect::new(room.x, room.y + 15.0 * i as f32, room.w, 15.0), &line, style);
        }
        if leave || escape {
            return;
        }
        if save || enter {
            if !asked && ctx.core.own_rig_exists(&name) {
                self.shelf.replace = Some(name.trim().to_owned());
                if enter {
                    ui.set_focus(Ui::id(NAME));
                }
            } else {
                match ctx.core.save_rig(&name) {
                    Ok(rig) => ctx.notify(format!("Saved {}", rig.name), false),
                    Err(e) => ctx.notify(format!("Cannot save it: {e}"), true),
                }
                ctx.reload();
                return;
            }
        }
        self.shelf.saving = Some(name);
    }

    // ---- devices ------------------------------------------------------------------------------

    fn devices(&mut self, ui: &mut Ui, at: &Parts, ctx: &mut Ctx) {
        let t = ui.theme;
        let searching = !self.shelf.search.trim().is_empty();
        ui.p.text_in(Rect::new(at.categories.x, at.categories.y - 22.0, at.categories.w, 18.0), "Devices", Text::new(12.0, t.text).bold());
        for (i, category) in categories(ctx.kind).into_iter().enumerate() {
            let cell = category_cell(at.categories, ctx.kind, i);
            let it = ui.interact(Ui::id_n(Ui::id("rig-category"), i), cell);
            let on = self.shelf.category == category && !searching;
            ui.p.rrect(cell, 7.0, if on { t.accent.mix(t.panel, 0.78) } else if it.hovered { t.control } else { t.bg });
            if on {
                ui.p.rrect_stroke(cell, 7.0, 1.2, t.accent);
            }
            if let Some(model) = typical(category) {
                pictures::small(&mut ui.p, Rect::new(cell.center().x - 19.0, cell.y + 5.0, 38.0, 17.0), &Scene::new(t, &model));
            }
            let words = Rect::new(cell.x, cell.bottom() - 15.0, cell.w, 12.0);
            ui.p.text_in(words, category.name(), Text::new(10.0, if on || it.hovered { t.text } else { t.text_dim }).align(Align::Center));
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked {
                self.shelf.category = category;
                self.shelf.search.clear();
                ui.set_scroll(Ui::id("rig-devices"), 0.0);
            }
        }
        let is_here = |m: &Model| if searching { finds(&self.shelf.search, m) } else { m.category == self.shelf.category };
        let shown: Vec<Model> = models().filter(|m| offers(ctx.kind, m.category) && is_here(m)).collect();
        for (i, line) in wrapped(ui, ELSEWHERE, at.elsewhere.w).iter().enumerate().filter(|_| at.elsewhere.h > 0.0) {
            let row = Rect::new(at.elsewhere.x, at.elsewhere.y + 6.0 + 15.0 * i as f32, at.elsewhere.w, 15.0);
            ui.p.text_in(row, line, Text::new(11.0, t.text_faint));
        }
        if shown.is_empty() {
            let (line, style) = (Rect::new(at.devices.x, at.devices.y, at.devices.w, 30.0), Text::new(11.0, t.text_dim));
            ui.p.text_in(line, "No device is called that", style.align(Align::Center));
        }
        let id = Ui::id("rig-devices");
        let offset = ui.scroll(id, at.devices, shown.len().div_ceil(2) as f32 * (TILE_H + 4.0));
        for (i, model) in shown.iter().enumerate() {
            let rect = tile(at.devices, i);
            let rect = Rect::new(rect.x, rect.y - offset, rect.w, rect.h);
            let seen = rect.intersect(&at.devices);
            if seen.h < 8.0 {
                continue;
            }
            let it = ui.interact(Ui::id_n(id, i), seen);
            ui.p.clipped(at.devices, |p| {
                p.rrect(rect, 7.0, if it.hovered { t.control } else { t.bg });
                pictures::small(p, Rect::new(rect.x + 14.0, rect.y + 6.0, rect.w - 28.0, 24.0), &Scene::new(t, model));
                let (line, ink) = (Rect::new(rect.x + 3.0, rect.bottom() - 17.0, rect.w - 6.0, 13.0), if it.hovered { t.text } else { t.text_dim });
                widgets::text_in(p, line, model.name, Text::new(10.5, ink).align(Align::Center));
            });
            if it.hovered && self.hand == Hand::Empty {
                ui.set_cursor(MouseCursor::Hand);
                ctx.hover(ui, seen, &format!("{}: {}  \u{b7}  Drag it onto the canvas, or double-click", model.name, model.hint));
            }
            if it.held && it.from_press.x.hypot(it.from_press.y) > 5.0 && self.hand == Hand::Empty {
                if let Some(device) = row(model.key) {
                    self.hand = Hand::New { device };
                }
            }
            if it.pressed && it.double {
                self.behind(ctx, model.key);
            }
        }
    }

    /// Sets up a device where it is most likely wanted: behind the chosen box, or in front of the output.
    fn behind(&mut self, ctx: &mut Ctx, device: &str) {
        let main = self.main;
        let new = ctx.edit_rig("New box", |b| {
            let cable = edit::next_cable(&b.rig, main.map(usize::from));
            let at = cable.and_then(|i| edit::middle(&b.rig, i)).unwrap_or((3.5, 1.0));
            edit::add(b, device, at, cable)
        });
        match new {
            Some(place) => (self.chosen, self.main) = (edit::one(place.into()), Some(place)),
            None => ctx.notify(super::hand::FULL, true),
        }
    }
}

/// The device whose picture stands for its category.
fn typical(category: Category) -> Option<Model> {
    let key = match category {
        Category::Pedals => "phaser",
        Category::Amps => "amp_british",
        Category::Speakers => "cab_open212",
        Category::Echoes => "tape_echo",
        Category::Spaces => "spring",
        Category::Desk => "tape",
    };
    row(key).and_then(model)
}

/// Text in lines that fit.
fn wrapped(ui: &Ui, text: &str, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = &lines[lines.len() - 1];
        let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if ui.p.text_width(&longer, Text::new(11.0, ui.theme.text)) <= width || line.is_empty() {
            let last = lines.len() - 1;
            lines[last] = longer;
        } else {
            lines.push(word.to_owned());
        }
    }
    lines
}

/// What the rig in the sound is, in a line: the shop's words about it, or what is in it.
pub fn about(ctx: &Ctx) -> String {
    let rig = &ctx.doc.rig;
    if let Some(known) = Whole::named(ctx.kind, rig.name.as_str()) {
        return known.about.to_owned();
    }
    let (boxes, cables) = (rig.boxes.iter().flatten().count(), rig.cables.iter().flatten().count());
    let word = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let ends = rig.cables.iter().flatten().filter(|c| c.to == End::Output).count();
    if ends == 0 {
        return "No cable leads to the output: it is silent.".to_owned();
    }
    format!("{} and {}.", word(boxes, "box", "boxes"), word(cables, "cable", "cables"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(lines: &[Line]) -> Vec<String> {
        lines.iter().map(|line| match line {
            Line::Group(name) => format!("# {name}"),
            Line::Shop(rig) => rig.name.to_owned(),
            Line::Own(rig) => rig.name.clone(),
        }).collect()
    }

    #[test]
    fn rigs_that_fit_are_listed_by_group_and_others_when_looked_for() {
        let own = [OwnRig { path: "a.rig".into(), name: "Mine".into() }];
        for kind in Kind::INSTRUMENTS {
            let all = names(&lines(&own, kind, ""));
            assert_eq!(all[..2], ["# Your own".to_owned(), "Mine".to_owned()]);
            let shown = rigs().iter().filter(|r| r.fits.kind(kind));
            assert!(shown.clone().count() > 3 && shown.clone().all(|r| all.contains(&r.name().to_owned())), "{all:?}");
            for other in rigs().iter().filter(|r| !r.fits.kind(kind)) {
                assert!(!all.contains(&other.name().to_owned()));
                assert!(names(&lines(&[], kind, other.name())).contains(&other.name().to_owned()));
            }
        }
        assert!(lines(&own, Kind::Roots, "zzz").is_empty());
    }

    #[test]
    fn echoes_and_rooms_are_on_the_shelf_of_the_effect_alone() {
        for kind in Kind::INSTRUMENTS {
            assert_eq!(categories(kind), [Category::Pedals, Category::Amps, Category::Speakers, Category::Desk]);
        }
        assert_eq!(categories(Kind::Dubwise), Category::ALL);
    }

    #[test]
    fn the_shelf_has_room_for_all_its_parts() {
        for kind in Kind::ALL {
            let area = Rect::new(0.0, 52.0, W, 580.0);
            let at = parts(area, kind);
            assert!(at.devices.h > 3.0 * TILE_H && at.devices.bottom() < area.bottom());
            assert!(kind.is_effect() || at.rigs.h >= 7.0 * ROW && at.elsewhere.y >= at.devices.bottom());
            assert!(tile(at.devices, 1).right() <= at.devices.right() - 5.0, "beside the scroll bar");
            let cells: Vec<Rect> = (0..categories(kind).len()).map(|i| category_cell(at.categories, kind, i)).collect();
            assert!(cells.iter().all(|c| c.right() <= at.categories.right() + 0.1 && c.bottom() <= at.categories.bottom() + 0.1));
        }
        assert!(Category::ALL.into_iter().all(|c| typical(c).is_some_and(|m| m.category == c)));
    }
}
