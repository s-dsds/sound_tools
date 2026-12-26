//! The pattern the player plays while a key or a chord is held, large enough to be drawn like a tune.
//!
//! At the top its name and measures ([`head`]), under them the modes and the brushes ([`tools`]), then the
//! stage: rows of what is played ([`rows`]), blocks as long as they ring ([`stage`]), and what the pointer
//! does with them ([`hand`]). The force of the notes and the foot's line are drawn over it ([`lines`]).
//! A right click opens all there is about one note ([`note_menu`]). At the bottom the time and the
//! character of the player ([`pocket`]) and the patterns of all other sounds ([`shelf`]).

mod draw;
pub(super) mod edit;
mod feel;
mod hand;
pub(super) mod head;
mod keys;
mod lines;
mod note_menu;
pub(super) mod pocket;
mod rows;
pub(super) mod shelf;
mod signs;
mod stage;
pub(super) mod tools;

use super::{Ctx, MARGIN};
use crate::core::Nudge;
use edit::{Chosen, Clip};
use rows::{Place, Shares};
pub(super) use stage::tone;
use stage::Cells;
use string_engine::params::{groove, GROOVE};
use string_engine::patch::{Grid, Groove, Step};
use string_engine::Kind;
use ui_kit::{Pos, Rect, Ui};

/// What the pointer does on the stage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tool {
    #[default]
    Notes,
    /// Draws how hard the notes are.
    Force,
    /// Draws where the foot goes.
    Foot,
}

/// What it does it with, among the notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Brush {
    Style(u8),
    Eraser,
}

/// What is in the hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Drag {
    /// A note just put there.
    New { step: usize, moves: bool },
    Move { step: usize, from: Pos, moves: bool },
    /// The upper edge of a note.
    Force(usize),
    /// The right end of a note.
    Length(usize),
    /// The brush, over the steps up to `last`.
    Paint { last: usize },
    Erase { last: Pos },
    /// A rectangle around notes, and what was chosen before.
    Band { from: Pos, old: Chosen },
    /// Along the ruler.
    Beats { from: usize },
    /// The foot's line, taken among the notes; a click there is for the cell under it.
    Line { step: usize, place: Place },
    /// Drawing the foot's line, or the force of the notes.
    Foot { last: usize },
    Level { last: usize },
}

pub struct Page {
    /// The pattern on show, which everything done here is done to.
    slot: usize,
    /// Something begun with that pattern is not over: it stays, whichever the host picks meanwhile.
    busy: bool,
    /// The mouse was last pressed on this page.
    here: bool,
    tool: Tool,
    brush: Option<Brush>,
    pub(super) drag: Option<Drag>,
    /// The pattern as it was when the drag began, the note that was put then, and what was chosen.
    before: Option<Box<Groove>>,
    began: Step,
    began_with: Chosen,
    chosen: Chosen,
    /// The note the last click has put: a second click at once is no double one.
    fresh: Option<usize>,
    /// The last note touched, alive and dead: the next one is like it. And its row.
    last: [Option<Step>; 2],
    home: Place,
    /// Notes that were copied.
    clip: Option<Clip>,
    /// Where the arrow keys began with the notes chosen.
    walk: Option<keys::Walk>,
    menu: Option<note_menu::Open>,
    /// The pattern's name while it is typed.
    pub(super) name: Option<String>,
    /// How high the rows are, and on the way to what.
    shares: Option<Shares>,
    goal: Option<(usize, Shares)>,
    head: draw::Head,
    shelf: shelf::Shelf,
    /// A pattern on its way to a slot.
    carry: Option<shelf::Carry>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            slot: 0,
            busy: false,
            here: false,
            tool: Tool::default(),
            brush: None,
            drag: None,
            before: None,
            began: Step::OFF,
            began_with: Chosen::default(),
            chosen: Chosen::default(),
            fresh: None,
            last: [None; 2],
            home: Place { row: usize::MAX, degree: string_engine::patch::Degree::Root },
            clip: None,
            walk: None,
            menu: None,
            name: None,
            shares: None,
            goal: None,
            head: draw::Head::default(),
            shelf: shelf::Shelf::default(),
            carry: None,
        }
    }
}

/// Where the parts of the page are.
pub(super) struct Parts {
    pub head: Rect,
    pub tools: Rect,
    /// The names of the rows, the beats, and the steps themselves.
    pub names: Rect,
    pub ruler: Rect,
    pub lane: Rect,
    pub pocket: Rect,
    pub player: Rect,
    pub shelf: Rect,
}

/// Width of the names of the rows.
const NAMES: f32 = 68.0;

pub(super) fn parts(area: Rect) -> Parts {
    let mut rest = area.inset_xy(MARGIN, 0.0);
    rest.take_top(10.0);
    let head = rest.take_top(26.0);
    rest.take_top(8.0);
    let tools = rest.take_top(24.0);
    rest.take_top(7.0);
    let mut cards = rest.take_bottom(190.0);
    rest.take_bottom(12.0);
    let mut ruler = rest.take_top(15.0);
    ruler.take_left(NAMES);
    let names = rest.take_left(NAMES);
    let pocket = cards.take_left(258.0);
    cards.take_left(10.0);
    let player = cards.take_left(270.0);
    cards.take_left(10.0);
    Parts { head, tools, names, ruler, lane: rest, pocket, player, shelf: cards }
}

impl super::Page for Page {
    fn frame(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
        self.follow_slot(ui, area, ctx);
        let at = parts(area);
        self.shortcuts(ui, ctx);
        self.note_menu(ui, area, &at, ctx);
        self.head_line(ui, at.head, ctx);
        self.tool_bar(ui, at.tools, ctx);
        self.stage(ui, &at, ctx);
        self.pocket(ui, at.pocket, ctx);
        self.player(ui, at.player, ctx);
        self.shelf(ui, at.shelf, ctx);
        self.draw_note_menu(ui, ctx);
        self.hold_slot(ui, ctx);
        if !ui.input.down {
            self.drag = None;
            self.before = None;
        }
    }

    fn on_top(&mut self, ui: &mut Ui, ctx: &mut Ctx) {
        self.carried(ui, ctx);
    }

    fn follow(&mut self, ctx: &Ctx) {
        self.head.follow(self.slot, ctx);
    }

    fn drop_all(&mut self) {
        (self.drag, self.before, self.carry) = (None, None, None);
        (self.name, self.menu, self.walk) = (None, None, None);
        (self.chosen, self.goal) = (Chosen::default(), None);
        self.busy = false;
    }
}

impl Page {
    /// Changes the pattern on show.
    fn change<R>(&mut self, ctx: &mut Ctx, edit: impl FnOnce(&mut Groove) -> R) -> R {
        ctx.change(|patch| edit(&mut patch.grooves[self.slot]))
    }

    /// The same for a small change of `what`: several in a row are one undo step.
    fn nudge(&mut self, ctx: &mut Ctx, what: Nudge, edit: impl FnOnce(&mut Groove)) {
        ctx.nudge(what, |patch| edit(&mut patch.grooves[self.slot]));
    }

    /// Shows the pattern picked, unless something is still being done to the one on show.
    fn follow_slot(&mut self, ui: &Ui, area: Rect, ctx: &Ctx) {
        let slot = ctx.slot();
        if !self.busy && self.slot != slot {
            self.slot = slot;
            (self.chosen, self.walk, self.fresh) = (Chosen::default(), None, None);
        }
        if (ui.input.pressed || ui.input.right_pressed) && !ui.menu_is_open() {
            self.here = area.contains(ui.input.mouse);
        }
    }

    /// After everything on the page had its turn: whether something goes on. What was picked in
    /// a menu arrives one frame after the menu has closed, and still counts.
    fn hold_slot(&mut self, ui: &mut Ui, ctx: &mut Ctx) {
        if self.name.is_some() && !ui.is_editing(Ui::id(head::NAME_FIELD)) {
            // Something else took the keyboard.
            self.keep_name(ctx);
        }
        let held = self.here && (ui.input.down || ui.menu_is_open());
        self.busy = held || self.name.is_some() || self.menu.is_some();
        if !self.busy && self.slot != ctx.slot() {
            ui.request_redraw();
        }
    }
}

/// Seconds a step takes, straight.
fn step_seconds(grid: Grid, ctx: &Ctx) -> f64 {
    let speed = [0.5, 1.0, 2.0][(ctx.value(GROOVE.at(groove::SPEED)) as usize).min(2)];
    let bpm = ctx.core.transport.bpm();
    let bpm = if bpm.is_finite() { bpm.clamp(10.0, 1000.0) } else { 120.0 };
    60.0 / bpm * grid.beats() / speed
}

/// Whether there is a wah in the rig for the foot to stand on.
pub(super) fn has_wah(ctx: &Ctx) -> bool {
    (0..string_engine::rig::BOXES).any(|i| ctx.doc.rig.device(i).is_some_and(|m| m.key == "wah"))
}

/// Where things are on the stage while it shows `groove`, for tests.
fn cells(area: Rect, kind: Kind, groove: &Groove) -> Cells {
    Cells::new(parts(area).lane, kind, groove.active().len(), Shares::of(kind, groove, None))
}

/// The block of the note at step `i`.
pub(super) fn note_at(area: Rect, kind: Kind, groove: &Groove, i: usize) -> Rect {
    cells(area, kind, groove).note(groove, i)
}

/// Where a note like `note` would be at step `i`.
pub(super) fn cell_at(area: Rect, kind: Kind, groove: &Groove, i: usize, note: &Step) -> Rect {
    let cells = cells(area, kind, groove);
    let row = cells.row(rows::place_of(kind, note).row);
    let block = cells.block(i, note, 1.0);
    if rows::rows(kind)[rows::place_of(kind, note).row] == rows::Row::One { block } else { Rect { x: cells.x(i as f32), w: cells.width(), ..row } }
}

/// The height of a line at a value 0..=1.
pub(super) fn level_at(area: Rect, level: f32) -> f32 {
    cells(area, Kind::Wacka, &Groove::empty()).level_y(level)
}

/// The button in the menu of the note at step `i` that takes it out, and the one of a style.
pub(super) fn menu_at(area: Rect, kind: Kind, groove: &Groove, i: usize, style: usize) -> [Rect; 2] {
    note_menu::spots(&cells(area, kind, groove), kind, groove, i, style)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_fill_the_page_and_do_not_lie_on_each_other() {
        let area = Rect::new(0.0, 52.0, 1240.0, 580.0);
        let at = parts(area);
        for pair in [at.head, at.tools, at.ruler, at.lane, at.pocket].windows(2) {
            assert!(pair[0].bottom() <= pair[1].y, "{pair:?}");
        }
        for pair in [at.pocket, at.player, at.shelf].windows(2) {
            assert!(pair[0].right() < pair[1].x, "{pair:?}");
        }
        assert_eq!((at.lane.right(), at.shelf.right(), at.shelf.bottom()), (1220.0, 1220.0, area.bottom()));
        assert!(at.lane.h > 285.0 && at.names.right() == at.lane.x);
    }

    #[test]
    fn a_new_page_knows_no_row_yet() {
        let page = Page::default();
        for kind in Kind::INSTRUMENTS {
            let place = rows::fitting(kind, 0, Place { row: rows::rows(kind).len() - 1, ..page.home }, page.home);
            assert!(place.row < rows::rows(kind).len() - 1, "{kind:?}");
        }
    }
}
