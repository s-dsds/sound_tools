//! The pattern the player plays: slots, name, grid and tools over the lane of steps.

pub(super) mod edit;
mod lane;
mod menu;
mod shelf;

use super::widgets::{self, ink_on};
use super::Editor;
use crate::core::Nudge;
use crate::params::SLOT;
use string_engine::params::{groove, GROOVE};
use string_engine::patch::{Grid, Groove, Step, GROOVES, NAME, STEPS};
use string_engine::Kind;
use ui_kit::{Align, Color, Key, MouseCursor, Pos, Rect, Text, Ui};

const ON: usize = GROOVE.at(groove::ON);
/// What "Listen" holds down: a low A, or A minor where hands like to be.
const BASS_KEYS: [u8; 1] = [33];
const GUITAR_KEYS: [u8; 3] = [57, 60, 64];
/// The text field for a pattern's name.
const NAME_FIELD: &str = "groove-name";

/// What the pointer is doing on the lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Drag {
    /// Pressed on a step that was on (or not), and so far not moved.
    Pressed { step: usize, was_on: bool },
    /// Drawing loudness: into every step passed, or only where there are notes.
    Level { last: usize, paint: bool },
    /// Pulling at the end of a note.
    Length(usize),
    /// Drawing the pedal's line.
    Wah { last: usize },
}

/// The lane as the editor remembers it.
#[derive(Default)]
pub(super) struct View {
    /// The pattern on show, which everything done in the panel is done to.
    slot: usize,
    /// Something begun with that pattern is not over: it stays, whichever the host picks meanwhile.
    busy: bool,
    /// The mouse was last pressed in this panel.
    here: bool,
    pub drag: Option<Drag>,
    /// The step the open menu is for.
    menu: Option<usize>,
    /// The slot the open menu is for.
    slot_menu: usize,
    /// What a new note is like: the last one touched.
    brush: Option<Step>,
    copied: Option<Box<Groove>>,
    /// The pattern's name while it is typed.
    pub name: Option<String>,
    /// The lane draws the pedal instead of loudness.
    pub wah: bool,
}

/// Where the parts of the panel are.
pub(super) struct Parts {
    pub bar: Rect,
    pub lane: Rect,
    pub knobs: Rect,
}

pub(super) fn parts(area: Rect) -> Parts {
    let mut inner = area.inset_xy(8.0, 7.0);
    let bar = inner.take_top(22.0);
    inner.take_top(6.0);
    let knobs = inner.take_right(150.0);
    inner.take_right(8.0);
    Parts { bar, lane: inner, knobs }
}

impl View {
    /// Everything in the hand was for a sound that is gone.
    pub fn drop_all(&mut self) {
        self.drag = None;
        self.name = None;
        self.busy = false;
    }
}

impl Editor {
    /// The pattern on show.
    fn slot(&self) -> usize {
        self.groove.slot
    }

    /// The pattern the host and the slots say.
    fn slot_picked(&self) -> usize {
        (self.core.params.get(SLOT) as usize).min(GROOVES - 1)
    }

    /// Changes the pattern on show.
    fn change_groove<R>(&mut self, edit: impl FnOnce(&mut Groove) -> R) -> R {
        let slot = self.slot();
        self.change(|patch| edit(&mut patch.grooves[slot]))
    }

    /// The same for a small change of `what`: several in a row are one undo step.
    fn nudge_groove(&mut self, what: Nudge, edit: impl FnOnce(&mut Groove)) {
        let slot = self.slot();
        self.core.nudge(what, |patch| edit(&mut patch.grooves[slot]));
        self.reload();
    }

    /// Shows the pattern picked, unless something is still being done to the one on show.
    fn follow_slot(&mut self, ui: &Ui, area: Rect) {
        if !self.groove.busy {
            self.groove.slot = self.slot_picked();
        }
        if (ui.input.pressed || ui.input.right_pressed) && !ui.menu_is_open() {
            self.groove.here = area.contains(ui.input.mouse);
        }
    }

    /// After everything in the panel had its turn: whether something goes on. What was picked in
    /// a menu arrives one frame after the menu has closed, and still counts.
    fn hold_slot(&mut self, ui: &mut Ui) {
        if self.groove.name.is_some() && !ui.is_editing(Ui::id(NAME_FIELD)) {
            // Something else took the keyboard.
            self.keep_name();
        }
        let held = self.groove.here && (ui.input.down || ui.menu_is_open());
        self.groove.busy = held || self.groove.name.is_some();
        if !self.groove.busy && self.slot() != self.slot_picked() {
            ui.request_redraw();
        }
    }

    /// Whether this instrument has a pedal whose way can be drawn.
    fn has_wah(&self) -> bool {
        matches!(self.kind, Kind::Wacka | Kind::Roots)
    }

    pub(super) fn groove_panel(&mut self, ui: &mut Ui, area: Rect) {
        ui.panel(area);
        self.follow_slot(ui, area);
        let at = parts(area);
        self.groove_bar(ui, at.bar);
        self.lane(ui, at.lane);
        let g = |offset| GROOVE.at(offset);
        let on = self.is_on(ON);
        let knobs = [
            (groove::SWING, "Swing"), (groove::FEEL, "Feel"), (groove::GHOSTS, "Ghosts"), (groove::VARY, "Vary"),
            (groove::SEED, "Seed"),
        ];
        for (i, (offset, name)) in knobs.into_iter().enumerate() {
            self.knob(ui, g(offset), at.knobs.row(i / 3, 2, 2.0).column(i % 3, 3, 0.0), name, on);
        }
        self.listen(ui, at.knobs.row(1, 2, 2.0).column(2, 3, 0.0));
        self.hold_slot(ui);
    }

    fn groove_bar(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let mut row = area;
        let on = self.power(ui, ON, row.take_left(18.0));
        row.take_left(5.0);
        ui.p.text_in(row.take_left(56.0), "GROOVE", Text::new(11.0, if on { t.text } else { t.text_dim }).bold());
        self.slots(ui, row.take_left(8.0 * 26.0));
        row.take_left(6.0);
        self.groove_name(ui, row.take_left(122.0));
        row.take_left(2.0);
        self.pattern_menu(ui, row.take_left(22.0));
        row.take_left(6.0);

        // The grid and the length.
        let doc = self.doc.clone();
        let g = &doc.grooves[self.slot()];
        let id = Ui::id("groove-grid");
        let grid = row.take_left(84.0);
        if widgets::select_box(ui, id, grid, "Grid", g.grid.name(), true) {
            ui.open_menu(id, grid, Grid::ALL.iter().map(|g| g.name().to_owned()).collect(), Some(g.grid as usize));
        }
        if let Some(to) = ui.menu_result(id).and_then(|i| Grid::ALL.get(i)) {
            self.change_groove(|g| g.grid = *to);
        }
        self.hover(ui, grid, "How long a step is.");
        row.take_left(6.0);
        let length = row.take_left(104.0);
        self.length_box(ui, length, g.active().len());
        row.take_left(6.0);

        for (name, hint) in [
            ("Copy", "Copies the pattern."), ("Paste", "Puts the copied pattern here."),
            ("Clear", "Takes all notes out. Undo brings them back."),
        ] {
            let rect = row.take_left(44.0);
            row.take_left(3.0);
            if widgets::small_button(ui, Ui::id(name), rect, name, None) {
                self.groove_tool(name, self.slot());
            }
            self.hover(ui, rect, hint);
        }
        let more = row.take_left(22.0);
        self.more_tools(ui, more);
        row.take_left(6.0);
        if self.has_wah() {
            let rect = row.take_left(70.0);
            if widgets::small_button(ui, Ui::id("draw-wah"), rect, "Draw wah", self.groove.wah.then_some(t.accent2)) {
                self.groove.wah = !self.groove.wah;
            }
            self.hover(ui, rect, "Draw where the foot goes, step by step. Heard while the wah's Foot is set to Groove.");
        }
        let start = row.take_right(96.0);
        row.take_right(5.0);
        self.choice(ui, GROOVE.at(groove::SYNC), start, "Start", on);
        self.choice(ui, GROOVE.at(groove::SPEED), row.take_right(92.0), "Speed", on);
    }

    fn slots(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let id = Ui::id("groove-slot");
        let current = self.slot();
        let playing = self.tel.groove.filter(|_| self.playing).map(|g| usize::from(g.0));
        for (i, name) in groove::SLOTS.iter().enumerate() {
            let rect = area.column(i, GROOVES, 3.0);
            let it = ui.interact(Ui::id_n(id, i), rect);
            let on = i == current;
            let empty = self.doc.grooves[i].is_empty();
            let ground = if on { t.accent } else if it.hovered { t.control_hover } else { t.control };
            ui.p.rrect(rect, t.radius - 1.0, ground);
            if playing == Some(i) && !on {
                ui.p.rrect_stroke(rect, t.radius - 1.0, 1.4, t.accent);
            }
            let ink = if on { ink_on(t.accent) } else if empty { t.text_faint } else { t.text };
            ui.p.text(Pos::new(rect.center().x, rect.center().y - 1.0), name, Text::new(11.5, ink).bold().align(Align::Center));
            if !empty {
                ui.p.rrect(Rect::new(rect.center().x - 4.0, rect.bottom() - 4.0, 8.0, 1.6), 0.8, ink.alpha(0.8));
            }
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked {
                self.core.param_set(SLOT, i as f64);
            }
            if it.right_pressed {
                self.groove.slot_menu = i;
                ui.open_menu(id, rect, ["Copy", "Paste", "Clear"].map(str::to_owned).to_vec(), None);
            }
            let what = if empty { "empty".to_owned() } else { self.pattern_title(i) };
            self.hover(
                ui, rect, &format!("Pattern {name}: {what}. With Right Hand Keys on Patterns the keys from C6 pick them too."),
            );
        }
        if let Some(name) = ui.menu_result(id).and_then(|i| ["Copy", "Paste", "Clear"].get(i).copied()) {
            self.groove_tool(name, self.groove.slot_menu);
        }
    }

    fn pattern_title(&self, slot: usize) -> String {
        let name = self.doc.grooves[slot].name();
        if name.is_empty() { format!("Pattern {}", groove::SLOTS[slot]) } else { name.to_owned() }
    }

    /// The name typed becomes the pattern's.
    fn keep_name(&mut self) {
        if let Some(text) = self.groove.name.take() {
            self.change_groove(|g| g.set_name(text.trim()));
        }
    }

    fn groove_name(&mut self, ui: &mut Ui, rect: Rect) {
        let id = Ui::id(NAME_FIELD);
        if let Some(mut text) = self.groove.name.take() {
            let done = ui.text_field(id, rect, &mut text, NAME);
            if !(done && ui.input.key(Key::Escape)) {
                self.groove.name = Some(text);
            }
            if done {
                self.keep_name();
            }
            return;
        }
        let t = ui.theme;
        let it = ui.interact(id, rect);
        ui.p.rrect(rect, t.radius - 1.0, if it.hovered { t.control } else { t.well });
        let empty = self.doc.grooves[self.slot()].is_empty() && self.doc.grooves[self.slot()].name().is_empty();
        let text = if empty { "empty pattern".to_owned() } else { self.pattern_title(self.slot()) };
        let color = if empty { t.text_faint } else { t.text };
        widgets::text_in(&mut ui.p, rect.inset_xy(8.0, 0.0), &text, Text::new(12.0, color));
        if it.hovered {
            ui.set_cursor(MouseCursor::Text);
        }
        if it.clicked {
            self.groove.name = Some(self.doc.grooves[self.slot()].name().to_owned());
            ui.set_focus(id);
        }
        self.hover(ui, rect, "The pattern's name. Click to change it.");
    }

    /// Steps: a click on the arrows, the wheel, or a drag to the side.
    fn length_box(&mut self, ui: &mut Ui, rect: Rect, len: usize) {
        let t = ui.theme;
        ui.p.rrect(rect, t.radius - 1.0, t.control);
        let mut middle = rect;
        let mut to = len as isize;
        for (way, side) in [(-1, middle.take_left(22.0)), (1, middle.take_right(22.0))] {
            let it = ui.interact(Ui::id_n(Ui::id("groove-length"), (way + 1) as usize), side);
            if it.hovered {
                ui.p.rrect(side, t.radius - 1.0, t.control_hover);
                ui.set_cursor(MouseCursor::Hand);
            }
            widgets::arrow(&mut ui.p, side.center(), way as f32, if it.hovered { t.text } else { t.text_dim });
            if it.pressed {
                to += way;
            }
        }
        if ui.hovers(rect) && ui.input.wheel.y != 0.0 {
            to += ui.input.wheel.y.signum() as isize;
        }
        ui.p.text_in(middle, &format!("{len} steps"), Text::new(11.0, t.text).align(Align::Center));
        let to = to.clamp(1, STEPS as isize) as u8;
        if usize::from(to) != len {
            self.nudge_groove(Nudge::Length { slot: self.slot() }, |g| g.len = to);
        }
        self.hover(ui, rect, "How many steps before it starts over, up to 32. The wheel works too.");
    }

    fn groove_tool(&mut self, tool: &str, slot: usize) {
        match tool {
            "Copy" => self.groove.copied = Some(Box::new(self.doc.grooves[slot])),
            "Paste" => match self.groove.copied.clone() {
                Some(copied) => self.change(|p| p.grooves[slot] = *copied),
                None => self.notify("Nothing copied yet", false),
            },
            _ => self.change(|p| edit::clear(&mut p.grooves[slot])),
        }
    }

    fn more_tools(&mut self, ui: &mut Ui, rect: Rect) {
        let id = Ui::id("groove-tools");
        if widgets::icon_button(ui, id, rect, true, widgets::chevron) {
            let tools = ["Double its length", "Move one step later", "Move one step earlier", "All strokes by direction"];
            let n = if self.kind.is_guitar() { 4 } else { 3 };
            ui.open_menu(id, rect, tools[..n].iter().map(|s| (*s).to_owned()).collect(), None);
        }
        match ui.menu_result(id) {
            Some(0) => self.change_groove(edit::double),
            Some(1) => self.change_groove(|g| edit::rotate(g, 1)),
            Some(2) => self.change_groove(|g| edit::rotate(g, -1)),
            Some(3) => self.change_groove(|g| g.steps.iter_mut().for_each(|s| s.stroke = string_engine::patch::Stroke::Auto)),
            _ => {}
        }
        self.hover(ui, rect, "More for this pattern: double it, move it.");
    }

    /// Holds a chord down so that the pattern can be heard and edited with both hands free.
    fn listen(&mut self, ui: &mut Ui, cell: Rect) {
        let t = ui.theme;
        let holding = self.core.is_holding();
        let button = Rect::new(cell.x + 3.0, cell.y + 5.0, cell.w - 6.0, cell.h - 20.0);
        let it = ui.interact(Ui::id("groove-listen"), button);
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        let ground = if holding { t.accent } else if it.hovered { t.control_hover } else { t.control };
        ui.p.rrect(button, t.radius, ground);
        let c = button.center();
        let ink = if holding { ink_on(t.accent) } else { t.text };
        if holding {
            ui.p.rrect(Rect::new(c.x - 5.0, c.y - 5.0, 10.0, 10.0), 1.5, ink);
        } else {
            ui.p.polygon(&[Pos::new(c.x - 4.5, c.y - 6.5), Pos::new(c.x + 7.0, c.y), Pos::new(c.x - 4.5, c.y + 6.5)], ink);
        }
        let label = Rect::new(cell.x, cell.bottom() - 13.0, cell.w, 13.0);
        ui.p.text_in(
            label, if holding { "Stop" } else { "Listen" },
            Text::new(10.5, if holding { t.text } else { t.text_dim }).align(Align::Center),
        );
        if it.clicked {
            if holding {
                self.core.let_ring();
            } else {
                self.core.hold_keys(if self.kind.is_guitar() { &GUITAR_KEYS } else { &BASS_KEYS });
            }
        }
        self.hover(ui, cell, "Holds down an A for you, so you can hear the pattern and turn knobs. Click again to stop.");
    }
}

/// The colour of the pedal's line.
fn wah_color(ui: &Ui) -> Color {
    ui.theme.accent2
}
