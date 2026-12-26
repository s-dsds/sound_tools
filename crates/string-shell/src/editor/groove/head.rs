//! The line over the pattern: which one it is and what it is called, how long it is, and what can be done
//! to all of it.

use super::{edit, shelf, Page};
use crate::core::Nudge;
use crate::editor::{widgets, Ctx};
use string_engine::params::{groove, GROOVE};
use string_engine::patch::{Grid, Groove, GROOVES, NAME, STEPS};
use ui_kit::{Align, Key, MenuItem, MouseCursor, Rect, Text, Ui};

/// The text field for a pattern's name.
pub const NAME_FIELD: &str = "groove-name";
const ON: usize = GROOVE.at(groove::ON);
const SPEED: usize = GROOVE.at(groove::SPEED);
const SYNC: usize = GROOVE.at(groove::SYNC);

/// Where everything in the line is.
pub struct Bar {
    pub letter: Rect,
    pub name: Rect,
    /// Says that the player does not use the patterns, and lets it.
    off: Rect,
    pub length: Rect,
    pub grid: Rect,
    speed: Rect,
    sync: Rect,
    pub more: Rect,
}

pub fn bar(area: Rect) -> Bar {
    let mut row = area;
    let letter = row.take_left(26.0);
    row.take_left(6.0);
    let name = row.take_left(320.0);
    let mut next = |width: f32| {
        let rect = row.take_right(width);
        row.take_right(6.0);
        rect
    };
    let (more, sync, speed, grid, length) = (next(64.0), next(142.0), next(92.0), next(92.0), next(116.0));
    row.take_left(12.0);
    let w = row.w.min(320.0);
    Bar { letter, name, off: row.take_right(w), length, grid, speed, sync, more }
}

/// What can be done to a pattern, in the order of the menu.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    Copy,
    Paste,
    CopyTo,
    Double,
    Halve,
    Stretch,
    Squeeze,
    Turn,
    Transpose,
    Free,
    Clear,
}

/// Steps later, and semitones.
const TURNS: [&str; 4] = ["One step later", "One step earlier", "One beat later", "One beat earlier"];
const SHIFTS: [i8; 6] = [12, 2, 1, -1, -2, -12];

fn list(guitar: bool) -> Vec<Do> {
    use Do::*;
    let mut all = vec![Copy, Paste, CopyTo, Double, Halve, Stretch, Squeeze, Turn, Transpose, Free, Clear];
    all.retain(|d| guitar || *d != Free);
    all
}

/// The place of "Clear" in the menu, for tests.
pub fn clear_row(guitar: bool) -> usize {
    list(guitar).len() - 1
}

impl Page {
    pub(super) fn head_line(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
        let at = bar(area);
        self.letter(ui, at.letter, ctx);
        self.name(ui, at.name, ctx);
        if !ctx.grooves_on() {
            self.off(ui, at.off, ctx);
        }
        self.length(ui, at.length, ctx);
        self.grid(ui, at.grid, ctx);
        ctx.choice(ui, SPEED, at.speed, "Speed");
        let id = Ui::id("groove-sync");
        let now = (ctx.value(SYNC) as usize).min(1);
        let words = ["Start with the song", "Start with the key"];
        if widgets::select_box(ui, id, at.sync, "", words[now], true) {
            ui.open_menu(id, at.sync, words.map(str::to_owned).to_vec(), Some(now));
        }
        if let Some(i) = ui.menu_result(id) {
            ctx.set(SYNC, i as f64);
        }
        ctx.hint_param(ui, at.sync, SYNC);
        self.more(ui, at.more, ctx);
    }

    /// The letter of the slot. It can be taken to another one.
    fn letter(&mut self, ui: &mut Ui, rect: Rect, ctx: &mut Ctx) {
        let t = ui.theme;
        let it = ui.interact(Ui::id("groove-letter"), rect);
        let on = ctx.grooves_on();
        if on {
            ui.p.rrect(rect, 7.0, if it.hovered { t.accent.mix(t.text, 0.25) } else { t.accent });
        } else {
            ui.p.rrect(rect, 7.0, if it.hovered { t.control_hover } else { t.control });
        }
        let ink = if on { ctx.look.ink } else { t.accent };
        ui.p.text_in(rect, groove::SLOTS[self.slot], Text::new(15.0, ink).bold().align(Align::Center));
        if it.hovered || it.held {
            ui.set_cursor(if it.held { MouseCursor::HandGrabbing } else { MouseCursor::Hand });
        }
        if it.pressed {
            let name = ctx.pattern_title(self.slot);
            self.carry = Some(shelf::Carry::new(name, ctx.doc.grooves[self.slot], Some(self.slot)));
        }
        ctx.hover(ui, rect, "Drag this letter onto another one below: a copy goes there.");
    }

    /// The name typed becomes the pattern's.
    pub(super) fn keep_name(&mut self, ctx: &mut Ctx) {
        if let Some(text) = self.name.take() {
            self.change(ctx, |g| g.set_name(text.trim()));
        }
    }

    fn name(&mut self, ui: &mut Ui, rect: Rect, ctx: &mut Ctx) {
        let id = Ui::id(NAME_FIELD);
        if let Some(mut text) = self.name.take() {
            let done = ui.text_field(id, rect, &mut text, NAME);
            if !(done && ui.input.key(Key::Escape)) {
                self.name = Some(text);
            }
            if done {
                self.keep_name(ctx);
            }
            return;
        }
        let t = ui.theme;
        let groove = &ctx.doc.grooves[self.slot];
        let empty = groove.is_empty() && groove.name().is_empty();
        let text = if empty { "Empty pattern".to_owned() } else { ctx.pattern_title(self.slot) };
        let style = Text::new(18.0, if empty { t.text_dim } else { t.text }).bold();
        let shown = widgets::fit(&ui.p, &text, style, rect.w - 16.0);
        let around = Rect { w: (ui.p.text_width(&shown, style) + 16.0).max(80.0), ..rect };
        let it = ui.interact(id, around);
        if it.hovered {
            ui.p.rrect(around, t.radius - 2.0, t.control);
            ui.set_cursor(MouseCursor::Text);
        }
        ui.p.text_in(around.inset_xy(8.0, 0.0), &shown, style);
        if it.clicked {
            self.name = Some(groove.name().to_owned());
            ui.set_focus(id);
        }
        ctx.hover(ui, around, "The pattern's name. Click to change it.");
    }

    fn off(&mut self, ui: &mut Ui, rect: Rect, ctx: &mut Ctx) {
        let t = ui.theme;
        let id = Ui::id("groove-on");
        let it = ui.interact(id, rect);
        let text = "You play by hand  \u{b7}  Let the player use this pattern";
        ui.p.rrect(rect, 0.5 * rect.h, if it.hovered { t.control } else { t.panel });
        ui.p.rrect_stroke(rect, 0.5 * rect.h, 1.0, t.accent.alpha(if it.hovered { 1.0 } else { 0.55 }));
        widgets::text_in(&mut ui.p, rect.inset_xy(12.0, 0.0), text, Text::new(11.0, t.text).align(Align::Center));
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.clicked {
            ctx.set(ON, 1.0);
        }
        ctx.hover(ui, rect, "Then hold a key or a chord, and the pattern plays on it. The letters below do the same.");
    }

    fn grid(&mut self, ui: &mut Ui, rect: Rect, ctx: &mut Ctx) {
        let id = Ui::id("groove-grid");
        let now = ctx.doc.grooves[self.slot].grid;
        if widgets::select_box(ui, id, rect, "Grid", now.name(), true) {
            let names = ["1/8", "1/8 triplets", "1/16", "1/16 triplets"];
            ui.open_menu(id, rect, names.map(str::to_owned).to_vec(), Some(now as usize));
        }
        if let Some(to) = ui.menu_result(id).and_then(|i| Grid::ALL.get(i)) {
            self.change(ctx, |g| g.grid = *to);
        }
        ctx.hover(ui, rect, "How long a step is.");
    }

    /// Steps: a click on the arrows, the wheel, or a list of the usual ones.
    fn length(&mut self, ui: &mut Ui, rect: Rect, ctx: &mut Ctx) {
        let t = ui.theme;
        let groove = ctx.doc.grooves[self.slot];
        let len = groove.active().len();
        ui.p.rrect(rect, t.radius - 2.0, t.control);
        let mut middle = rect;
        let mut to = len as isize;
        for (way, side) in [(-1, middle.take_left(22.0)), (1, middle.take_right(22.0))] {
            let it = ui.interact(Ui::id_n(Ui::id("groove-length"), (way + 1) as usize), side);
            if it.hovered {
                ui.p.rrect(side, t.radius - 2.0, t.control_hover);
                ui.set_cursor(MouseCursor::Hand);
            }
            widgets::arrow(&mut ui.p, side.center(), way as f32, if it.hovered { t.text } else { t.text_dim });
            if it.pressed {
                to += way;
            }
        }
        let id = Ui::id("groove-length-list");
        let it = ui.interact(id, middle);
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        // Whole beats: a half bar, one, one and a half, two.
        let beat = edit::beat(groove.grid);
        let usual: Vec<usize> = [2, 4, 6, 8, 12, 16].into_iter().map(|beats| beats * beat).filter(|n| *n <= STEPS).collect();
        if it.clicked {
            let names = usual.iter().map(|n| format!("{n} steps, {}", beats(n / beat))).collect();
            ui.open_menu(id, rect, names, usual.iter().position(|n| *n == len));
        }
        if let Some(n) = ui.menu_result(id).and_then(|i| usual.get(i)) {
            to = *n as isize;
        }
        if ui.hovers(rect) && ui.input.wheel.y != 0.0 {
            to += ui.input.wheel.y.signum() as isize;
        }
        let words = format!("{len} step{}", if len == 1 { "" } else { "s" });
        ui.p.text_in(middle, &words, Text::new(11.5, t.text).align(Align::Center));
        let to = to.clamp(1, STEPS as isize) as u8;
        if usize::from(to) != len {
            self.nudge(ctx, Nudge::Length { slot: self.slot }, |g| g.len = to);
        }
        ctx.hover(ui, rect, "How many steps before it starts over, up to 32. The wheel works too, a click lists whole beats.");
    }

    fn more(&mut self, ui: &mut Ui, rect: Rect, ctx: &mut Ctx) {
        let id = Ui::id("groove-tools");
        let all = list(ctx.kind.is_guitar());
        if widgets::select_box(ui, id, rect, "", "More", true) {
            let groove = &ctx.doc.grooves[self.slot];
            let items = all.iter().map(|what| self.entry(*what, groove, ctx)).collect();
            ui.open_menu_tree(id, rect, items);
        }
        if let Some(path) = ui.menu_tree_result(id) {
            if let Some(what) = path.first().and_then(|i| all.get(*i)) {
                self.whole(*what, path.get(1).copied().unwrap_or(0), ctx);
            }
        }
        ctx.hover(ui, rect, "Copy it, double it, move it, transpose it, clear it.");
    }

    fn entry(&self, what: Do, groove: &Groove, ctx: &Ctx) -> MenuItem {
        let len = groove.active().len();
        match what {
            Do::Copy => MenuItem::new("Copy the pattern"),
            Do::Paste => MenuItem::new("Paste").with_disabled(ctx.copied.is_none()),
            Do::CopyTo => MenuItem::submenu("Copy it to", (0..GROOVES).map(|i| {
                let what = if ctx.doc.grooves[i].is_empty() { "empty".to_owned() } else { ctx.pattern_title(i) };
                MenuItem::new(format!("{}  \u{b7}  {what}", groove::SLOTS[i])).with_disabled(i == self.slot)
            }).collect()),
            Do::Double => MenuItem::new("Double it, to change the end").with_disabled(2 * len > STEPS),
            Do::Halve => MenuItem::new("Only the first half").with_disabled(len < 2),
            Do::Stretch => MenuItem::new("Twice as slow").with_disabled(2 * len > STEPS),
            Do::Squeeze => MenuItem::new("Twice as fast").with_disabled(len < 2),
            Do::Turn => MenuItem::submenu("Move all notes", TURNS.iter().map(|s| MenuItem::new(*s)).collect()),
            Do::Transpose => MenuItem::submenu("Transpose", SHIFTS.iter().map(|n| MenuItem::new(match n.unsigned_abs() {
                12 => if *n > 0 { "An octave up" } else { "An octave down" }.to_owned(),
                1 => format!("{n:+} semitone"),
                _ => format!("{n:+} semitones"),
            })).collect()),
            Do::Free => MenuItem::new("All strokes as the hand likes"),
            Do::Clear => MenuItem::new("Clear").with_disabled(groove.is_empty()),
        }
    }

    /// Does something to the whole pattern; `n` says which of several.
    fn whole(&mut self, what: Do, n: usize, ctx: &mut Ctx) {
        self.forget_notes();
        match what {
            Do::Copy => ctx.pattern_tool(0, self.slot),
            Do::Paste => ctx.pattern_tool(1, self.slot),
            Do::Clear => ctx.pattern_tool(2, self.slot),
            Do::CopyTo => {
                let from = ctx.doc.grooves[self.slot];
                shelf::put(ctx, n.min(GROOVES - 1), from, &ctx.pattern_title(self.slot));
            }
            Do::Double => self.change(ctx, edit::double),
            Do::Halve => self.change(ctx, edit::halve),
            Do::Stretch => self.change(ctx, edit::stretch),
            Do::Squeeze => self.change(ctx, edit::squeeze),
            Do::Turn => self.change(ctx, |g| {
                let beat = edit::beat(g.grid) as isize;
                edit::rotate(g, [1, -1, beat, -beat][n.min(3)]);
            }),
            Do::Transpose => self.change(ctx, |g| edit::transpose(g, SHIFTS[n.min(SHIFTS.len() - 1)])),
            Do::Free => self.change(ctx, edit::free_strokes),
        }
    }
}

fn beats(n: usize) -> String {
    match (n / 4, n % 4) {
        (0, n) => format!("{n} beats"),
        (1, 0) => "one bar".to_owned(),
        (bars, 0) => format!("{bars} bars"),
        _ => format!("{n} beats"),
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Core;
    use crate::looks;
    use string_engine::patch::Step;
    use string_engine::Kind;

    #[test]
    fn the_line_has_room_for_all_in_it() {
        let area = Rect::new(20.0, 62.0, 1200.0, 26.0);
        let b = bar(area);
        for pair in [b.letter, b.name, b.off, b.length, b.grid, b.speed, b.sync, b.more].windows(2) {
            assert!(pair[0].right() < pair[1].x, "{pair:?}");
        }
        assert!(b.more.right() == area.right() && b.off.w > 280.0);
    }

    #[test]
    fn everything_in_the_menu_changes_the_pattern_on_show_and_can_be_undone() {
        let core = Core::with_folder(Kind::Wacka, None);
        core.edit(|p| {
            p.grooves[1] = Groove::empty();
            p.grooves[1].steps[3] = Step { on: true, stroke: string_engine::patch::Stroke::Up, ..Step::OFF };
        });
        let mut ctx = Ctx::new(core.clone(), looks::of(Kind::Wacka));
        let mut page = Page { slot: 1, ..Page::default() };
        let before = core.doc();
        for what in list(true) {
            page.whole(what, 2, &mut ctx);
            let now = core.doc();
            match what {
                Do::Copy => assert!(ctx.copied.is_some()),
                Do::Paste => assert_eq!(now.grooves, before.grooves),
                _ => assert!(now.grooves != before.grooves, "{what:?}"),
            }
            if now.grooves != before.grooves {
                assert_eq!(now.grooves[1] == before.grooves[1], what == Do::CopyTo, "{what:?}");
                core.undo();
                ctx.reload();
            }
            assert!(core.doc().grooves == before.grooves, "{what:?}");
        }
        assert_eq!((list(false).len(), clear_row(true)), (10, 10));
        core.shutdown();
    }
}
