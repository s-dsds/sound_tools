//! The matrix page: every connection, one a line, in two columns.

use super::links::{self, amount_text};
use super::look::{self, source_color};
use super::wiring::FAMILIES;
use super::Editor;
use bass_engine::curve::bend;
use bass_engine::params::{self, Param};
use bass_engine::patch::SLOTS;
use bass_engine::Source;
use ui_kit::{Align, Color, MenuItem, MouseCursor, Pos, Rect, Text, Ui};

const ROWS: usize = SLOTS / 2;
const HEAD_H: f32 = 20.0;
const TARGETS: &str = "targets";
const SOURCES: &str = "sources";

/// The parameters that can be modulated, as the menu shows them: groups of units, units,
/// parameters.
struct Unit {
    name: String,
    params: Vec<usize>,
}

fn unit_name(p: &Param) -> String {
    match p.block.key {
        "macros" => "Macros".into(),
        _ if p.block.copies > 1 => format!("{} {}", p.block.name, p.copy + 1),
        _ => p.block.name.into(),
    }
}

fn group_name(p: &Param) -> &'static str {
    match p.block.key {
        "osc" | "sub" | "noise" => "Sources",
        "filter" => "Filters",
        "env" => "Envelopes",
        "lfo" => "LFOs",
        "wobble" | "seq" | "chaos" | "macros" => "Other modulators",
        "voice" | "master" => "Voice and output",
        _ => "Effects",
    }
}

fn target_tree() -> Vec<(&'static str, Vec<Unit>)> {
    let mut groups: Vec<(&'static str, Vec<Unit>)> = Vec::new();
    for (i, p) in params::table().iter().enumerate().filter(|(_, p)| p.modulatable()) {
        let (group, unit) = (group_name(p), unit_name(p));
        let at = groups.iter().position(|(name, _)| *name == group).unwrap_or_else(|| {
            groups.push((group, Vec::new()));
            groups.len() - 1
        });
        let units = &mut groups[at].1;
        match units.iter_mut().find(|u| u.name == unit) {
            Some(u) => u.params.push(i),
            None => units.push(Unit { name: unit, params: vec![i] }),
        }
    }
    groups
}

/// The parameter picked at `path` of the menu of targets.
fn target_at(path: &[usize]) -> Option<usize> {
    let [group, unit, param] = path else { return None };
    target_tree().get(*group)?.1.get(*unit)?.params.get(*param).copied()
}

fn target_menu() -> Vec<MenuItem> {
    let label = |i: usize| {
        let p = &params::table()[i];
        MenuItem::new(if p.block.key == "macros" { p.name.as_str() } else { p.spec.name })
    };
    let unit = |u: &Unit| MenuItem::submenu(u.name.clone(), u.params.iter().map(|&i| label(i)).collect());
    target_tree().iter().map(|(group, units)| MenuItem::submenu(*group, units.iter().map(unit).collect())).collect()
}

/// What a menu of sources or targets is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Picking {
    Source(usize),
    Via(usize),
    Target(usize),
    /// The target of a new connection.
    New,
}

/// The rows of the page, left column first.
struct Cells {
    on: Rect,
    source: Rect,
    target: Rect,
    amount: Rect,
    bend: Rect,
    via: Rect,
    center: Rect,
    delete: Rect,
}

fn cells(row: Rect) -> Cells {
    let mut r = row;
    let on = r.take_left(22.0);
    let delete = r.take_right(20.0);
    let center = r.take_right(26.0);
    r.take_right(4.0);
    let via = r.take_right(84.0);
    r.take_right(6.0);
    let bend = r.take_right(36.0);
    r.take_right(8.0);
    let source = r.take_left(96.0);
    r.take_left(4.0);
    let target = r.take_left(154.0);
    r.take_left(8.0);
    Cells { on, source, target, amount: r, bend, via, center, delete }
}

impl Editor {
    pub(super) fn matrix_page(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.panel(area);
        let inner = area.inset_xy(10.0, 6.0);
        let count = self.doc.slots.len().min(SLOTS);
        let columns = if count + 1 > ROWS { 2 } else { 2.min(1 + usize::from(count >= ROWS)) };
        // Few connections get the whole width of one column and the explanation beside it.
        let mut picking = None;
        for c in 0..2 {
            let mut column = inner.column(c, 2, 20.0);
            let head = cells(column.take_top(HEAD_H));
            if c < columns {
                for (rect, text) in [(head.source, "SOURCE"), (head.target, "GOES TO"), (head.amount, "AMOUNT"), (head.bend, "BEND"), (head.via, "SCALED BY"), (head.center, "+/-")] {
                    let shift = if text == "GOES TO" { 5.0 } else { 0.0 };
                    look::heading(ui, Rect::new(rect.x + shift, rect.y, rect.w, rect.h), text);
                }
            }
            for k in 0..ROWS {
                let i = c * ROWS + k;
                let row = column.row(k, ROWS, 2.0);
                if i < count {
                    if let Some(p) = self.slot_row(ui, row, i) {
                        picking = Some((p, row));
                    }
                } else if i == count {
                    if self.new_row(ui, row) {
                        picking = Some((Picking::New, row));
                    }
                } else if c < columns {
                    ui.p.rrect(row, 3.0, t.well.alpha(0.45));
                }
            }
            if c >= columns {
                self.matrix_help(ui, column);
            }
        }
        if let Some((what, row)) = picking {
            self.open_picker(ui, what, row);
        }
        self.picker_result(ui);
    }

    fn matrix_help(&self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let mut text = area.inset_xy(24.0, 34.0);
        ui.p.text_in(text.take_top(26.0), "Anything can move anything", Text::new(15.0, t.text).bold());
        for line in [
            "Drag a coloured tab from the dock, or a macro, onto any knob: that adds a line here.",
            "The coloured dot beside a knob changes the amount without coming to this page.",
            "Bend makes a source linger low or high; drag it up or down.",
            "Scaled by: a second source, such as the wheel or a macro, that turns the first up.",
            "+/-: the source moves the knob both ways around where it stands.",
            "Synced rates can be modulated too: LFO 2 onto the rate of LFO 1 is a wobble that speeds up.",
        ] {
            let row = text.take_top(24.0);
            ui.p.circle(Pos::new(row.x + 3.0, row.center().y), 2.0, t.accent);
            look::text_in(&mut ui.p, Rect::new(row.x + 14.0, row.y, row.w - 14.0, row.h), line, Text::new(12.0, t.text_dim));
        }
    }

    /// One connection. Returns what a menu is wanted for.
    fn slot_row(&mut self, ui: &mut Ui, row: Rect, i: usize) -> Option<Picking> {
        let slot = self.doc.slots.get(i)?.clone();
        let t = ui.theme;
        let color = source_color(slot.source);
        let id = Ui::id_n(Ui::id("matrix-row"), i);
        let part = |n: usize| Ui::id_n(id, n);
        let c = cells(row);
        let lit = self.touched == Some(i);
        ui.p.rrect(row, 3.0, if lit { color.alpha(0.13) } else { t.well.mix(t.panel, 0.25) });
        let mut picking = None;

        let it = ui.interact(part(0), c.on);
        let middle = c.on.center();
        if slot.off {
            ui.p.circle_stroke(middle, 4.0, 1.4, t.text_faint);
        } else {
            ui.p.circle(middle, 4.6, color);
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.clicked {
            self.change(|p| {
                if let Some(s) = p.slots.get_mut(i) {
                    s.off = !s.off;
                }
            });
        }
        self.hover(ui, c.on, "Switches this connection on or off.");

        let faded = if slot.off { 0.45 } else { 1.0 };
        let it = ui.interact(part(1), c.source);
        if it.hovered {
            ui.p.rrect(c.source, 3.0, t.control);
            ui.set_cursor(MouseCursor::Hand);
        }
        let name = links::source_name(&self.doc, slot.source);
        look::text_in(&mut ui.p, c.source.inset_xy(5.0, 0.0), &name, Text::new(11.5, color.alpha(faded)).bold());
        if it.clicked {
            picking = Some(Picking::Source(i));
        }
        self.hover(ui, c.source, "What moves it. Click for another source.");

        let it = ui.interact(part(2), c.target);
        if it.hovered {
            ui.p.rrect(c.target, 3.0, t.control);
            ui.set_cursor(MouseCursor::Hand);
        }
        let index = params::index_of(&slot.target);
        let target = index.map_or(slot.target.as_str(), |index| links::target_name(&params::table()[index]));
        look::text_in(&mut ui.p, c.target.inset_xy(5.0, 0.0), target, Text::new(11.5, t.text.alpha(faded)));
        if it.clicked {
            picking = Some(Picking::Target(i));
        }
        self.hover(ui, c.target, "What it moves. Click for another target.");

        self.amount_bar(ui, part(3), c.amount.inset_xy(0.0, 3.0), i, true);
        self.bend_box(ui, part(4), c.bend.inset_xy(0.0, 1.0), i, color);

        let it = ui.interact(part(5), c.via);
        ui.p.rrect(c.via.inset_xy(0.0, 1.5), 3.0, if it.hovered { t.control_hover } else { t.control });
        let (text, tint) = match slot.via {
            Some(via) => (links::source_name(&self.doc, via), source_color(via)),
            None => ("\u{2013}".to_owned(), t.text_faint),
        };
        look::text_in(&mut ui.p, c.via.inset_xy(6.0, 0.0), &text, Text::new(11.0, tint));
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.clicked {
            picking = Some(Picking::Via(i));
        }
        self.hover(ui, c.via, "A second source that turns the amount up and down.");

        // Sources that already go both ways have no use for it.
        let live = !slot.source.bipolar();
        let on = slot.centered || !live;
        if look::small_button(ui, part(6), c.center.inset_xy(2.0, 2.0), "\u{00b1}", on.then_some(if live { color } else { t.control_hover })) && live {
            self.change(|p| {
                if let Some(s) = p.slots.get_mut(i) {
                    s.centered = !s.centered;
                }
            });
        }
        self.hover(ui, c.center, "Both ways: moves the knob up and down around where it stands, by half as much.");

        let it = ui.interact(part(7), c.delete);
        look::cross(&mut ui.p, c.delete.center(), if it.hovered { t.danger } else { t.text_faint });
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.clicked {
            self.touched = None;
            self.change(|p| {
                if i < p.slots.len() {
                    p.slots.remove(i);
                }
            });
        }
        self.hover(ui, c.delete, "Removes this connection.");
        picking
    }

    fn new_row(&mut self, ui: &mut Ui, row: Rect) -> bool {
        let t = ui.theme;
        let source = self.tab.source();
        let it = ui.interact(Ui::id("matrix-new"), row);
        ui.p.rrect(row, 3.0, if it.hovered { t.control } else { t.well.alpha(0.45) });
        let style = Text::new(11.5, if it.hovered { t.text } else { t.text_dim });
        ui.p.text_in(row.inset_xy(7.0, 0.0), &format!("+  Connect {} to...", source.name()), style);
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        self.hover(ui, row, "Adds a connection from the source shown in the dock.");
        it.clicked
    }

    fn open_picker(&mut self, ui: &mut Ui, what: Picking, row: Rect) {
        let c = cells(row);
        let family = |(name, sources): &(&str, &[Source])| {
            let rows = sources.iter().map(|s| MenuItem::new(links::source_name(&self.doc, *s)).with_swatch(source_color(*s))).collect();
            MenuItem::submenu(*name, rows)
        };
        let sources = FAMILIES.iter().map(family);
        match what {
            Picking::Source(_) => ui.open_menu_tree(Ui::id(SOURCES), c.source, sources.collect()),
            Picking::Via(_) => ui.open_menu_tree(Ui::id(SOURCES), c.via, sources.chain([MenuItem::new("Nothing")]).collect()),
            Picking::Target(_) | Picking::New => ui.open_menu_tree(Ui::id(TARGETS), c.target, target_menu()),
        }
        self.picking = Some(what);
    }

    fn picker_result(&mut self, ui: &mut Ui) {
        if let Some(path) = ui.menu_tree_result(Ui::id(SOURCES)) {
            let source = match path[..] {
                [family, i] => FAMILIES.get(family).and_then(|(_, s)| s.get(i)).copied(),
                _ => None,
            };
            let what = self.picking.take();
            self.change(|p| match (what, source) {
                (Some(Picking::Source(i)), Some(source)) if i < p.slots.len() => p.slots[i].source = source,
                (Some(Picking::Via(i)), via) if i < p.slots.len() => p.slots[i].via = via,
                _ => {}
            });
        }
        if let Some(path) = ui.menu_tree_result(Ui::id(TARGETS)) {
            let Some(index) = target_at(&path) else { return };
            match self.picking.take() {
                Some(Picking::New) => self.connect(self.tab.source(), index),
                Some(Picking::Target(i)) => {
                    let key = params::table()[index].key.clone();
                    self.change(|p| {
                        if let Some(slot) = p.slots.get_mut(i) {
                            slot.target = key;
                        }
                    });
                }
                _ => {}
            }
        }
    }

    /// The amount of a connection as a bar from the middle: drag sideways, double click for a
    /// quarter, wheel for small steps.
    pub(super) fn amount_bar(&mut self, ui: &mut Ui, id: u64, rect: Rect, i: usize, written: bool) {
        let Some(slot) = self.doc.slots.get(i) else { return };
        let (amount, off, color) = (slot.amount, slot.off, source_color(slot.source));
        let t = ui.theme;
        let it = ui.interact(id, rect);
        let mut bar = rect;
        let label = if written { bar.take_right(46.0) } else { Rect::default() };
        if it.pressed {
            self.begin_gesture();
            self.touched = Some(i);
        }
        let mut to = amount;
        if it.pressed && it.double {
            to = links::FIRST_AMOUNT;
        } else if it.held {
            to += it.delta.x * if ui.input.shift { 0.1 } else { 1.0 } * 2.0 / bar.w.max(1.0);
        } else if it.hovered && ui.input.wheel.y != 0.0 {
            to += ui.input.wheel.y * if ui.input.shift { 0.002 } else { 0.02 };
        }
        let to = to.clamp(-1.0, 1.0);
        if to != amount {
            self.change(|p| {
                if let Some(slot) = p.slots.get_mut(i) {
                    slot.amount = to;
                }
            });
        }
        if it.released {
            self.end_gesture();
        }
        let track = Rect::new(bar.x, bar.center().y - 4.0, bar.w, 8.0);
        ui.p.rrect(track, 3.0, if it.hovered || it.held { t.control_hover } else { t.control });
        let middle = track.center().x;
        let x = middle + 0.5 * track.w * to;
        let lit = Rect::new(middle.min(x), track.y, (x - middle).abs().max(1.0), track.h);
        ui.p.rrect(lit, 3.0, color.alpha(if off { 0.35 } else { 1.0 }));
        ui.p.vline(middle, track.y - 1.5, track.bottom() + 1.5, t.text_faint);
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::EwResize);
        }
        if written {
            ui.p.text_in(label, &amount_text(to), Text::new(11.0, if it.held { color } else { t.text_dim }).align(Align::Right));
        }
        if it.held {
            self.hint = format!("Amount {}", amount_text(to));
        } else {
            self.hover(ui, rect, &format!("Amount {}. Drag sideways, Shift: fine, double click: +25 %.", amount_text(to)));
        }
    }

    /// The bend of a connection as its curve: drag up or down.
    fn bend_box(&mut self, ui: &mut Ui, id: u64, rect: Rect, i: usize, color: Color) {
        let Some(slot) = self.doc.slots.get(i) else { return };
        let now = slot.bend;
        let t = ui.theme;
        let it = ui.interact(id, rect);
        ui.p.rrect(rect, 3.0, if it.hovered || it.held { t.control_hover } else { t.control });
        if it.pressed {
            self.begin_gesture();
        }
        let mut to = now;
        if it.pressed && it.double {
            to = 0.0;
        } else if it.held {
            to = (now - it.delta.y / if ui.input.shift { 600.0 } else { 80.0 }).clamp(-1.0, 1.0);
        }
        if to != now {
            self.change(|p| {
                if let Some(slot) = p.slots.get_mut(i) {
                    slot.bend = to;
                }
            });
        }
        if it.released {
            self.end_gesture();
        }
        let line: Vec<f32> = (0..=14).map(|k| bend(k as f32 / 14.0, to)).collect();
        ui.p.polyline(&look::trace(rect.inset_xy(5.0, 3.5), &line), 1.5, if to == 0.0 { t.text_faint } else { color });
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::NsResize);
        }
        if it.held {
            self.hint = format!("Bend {}", amount_text(to));
        } else {
            self.hover(ui, rect, "Bend: up, it opens early; down, it opens late. Drag up or down, double click for a straight line.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_of_targets_holds_every_parameter_that_can_be_moved_once() {
        let tree = target_tree();
        let mut all: Vec<usize> = tree.iter().flat_map(|(_, units)| units.iter().flat_map(|u| u.params.clone())).collect();
        all.sort_unstable();
        let expected: Vec<usize> = (0..params::PARAMS).filter(|&i| params::table()[i].modulatable()).collect();
        assert_eq!(all, expected);
        // No level is too long for the window.
        assert!(tree.iter().all(|(_, units)| units.len() < 28 && units.iter().all(|u| u.params.len() < 28)));
    }

    #[test]
    fn a_path_through_the_menu_leads_to_its_parameter() {
        let first = target_at(&[0, 0, 0]).unwrap();
        assert_eq!(params::table()[first].key, "osc1_octave".replace("octave", params::table()[first].spec.key));
        assert_eq!(target_at(&[0, 0]), None);
        assert_eq!(target_at(&[99, 0, 0]), None);
        let menu = target_menu();
        for (g, group) in menu.iter().enumerate() {
            for (u, unit) in group.children.iter().enumerate() {
                for (k, item) in unit.children.iter().enumerate() {
                    let p = &params::table()[target_at(&[g, u, k]).unwrap()];
                    assert!(p.name.ends_with(&item.label), "{} is not {}", item.label, p.name);
                }
            }
        }
    }

    #[test]
    fn the_cells_of_a_row_do_not_overlap() {
        let c = cells(Rect::new(0.0, 0.0, 610.0, 20.0));
        let all = [c.on, c.source, c.target, c.amount, c.bend, c.via, c.center, c.delete];
        assert!(all.windows(2).all(|w| w[0].right() <= w[1].x + 0.01));
        assert!(c.amount.w > 100.0);
    }
}
