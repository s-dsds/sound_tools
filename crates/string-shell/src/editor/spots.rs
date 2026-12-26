//! Where things are in a window of the default size, for tests that drive it with a pointer.

use super::{areas, bottom, control, groove, keys, play, rig, top, Areas, Tab, HEIGHT, WIDTH};
use string_engine::patch::{Groove, Step};
use string_engine::Kind;
use ui_kit::Rect;

fn at() -> Areas {
    areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT))
}

/// The button of a page.
pub fn tab(tab: Tab) -> Rect {
    top::tab(at().top, tab)
}

/// Undo, or redo.
pub fn undo(back: bool) -> Rect {
    top::undo(at().top, back)
}

/// The volume.
pub fn volume() -> Rect {
    top::volume(at().top)
}

/// The round button that holds a chord.
pub fn listen() -> Rect {
    bottom::listen(at().bottom)
}

/// The button of a pattern.
pub fn slot(i: usize) -> Rect {
    bottom::slot(at().bottom, i)
}

/// A key of the keyboard.
pub fn key(kind: Kind, key: u8) -> Rect {
    keys::Keys::new(keys::keys_in(bottom::keys(at().bottom)), kind).key(key)
}

/// A chip with a style, on the Play page.
pub fn style(i: usize) -> Rect {
    play::styles::chip(play::parts(at().page).styles, i)
}

/// Slider `i` of the touch, on the Play page: they are the parameters of the hand, in their order.
pub fn touch(i: usize) -> Rect {
    control::cell(play::parts(at().page).sheet, play::COLUMNS, i, 0)
}

/// The button that throws everything into the echoes, on the Rig page.
pub fn throw() -> Rect {
    rig::parts(at().page).throw
}

// ---- the Groove page ----------------------------------------------------------------------------

fn on_groove() -> groove::Parts {
    groove::parts(at().page)
}

fn bar() -> groove::head::Bar {
    groove::head::bar(on_groove().head)
}

/// The steps of the pattern, on the Groove page.
pub fn lane() -> Rect {
    on_groove().lane
}

/// The note at step `i` of a pattern that is on show.
pub fn note(kind: Kind, groove: &Groove, i: usize) -> Rect {
    groove::note_at(at().page, kind, groove, i)
}

/// The cell at step `i` in the row that a note like `note` is in.
pub fn cell(kind: Kind, groove: &Groove, i: usize, note: &Step) -> Rect {
    groove::cell_at(at().page, kind, groove, i, note)
}

/// The height of the foot's line, or of a note's force, at 0..=1.
pub fn groove_level(level: f32) -> f32 {
    groove::level_at(at().page, level)
}

/// In the menu of the note at step `i`: what takes it out, and the tile of a style.
pub fn note_menu(kind: Kind, groove: &Groove, i: usize, style: usize) -> [Rect; 2] {
    groove::menu_at(at().page, kind, groove, i, style)
}

/// The beats over them.
pub fn ruler() -> Rect {
    on_groove().ruler
}

/// The name of the pattern, on the Groove page.
pub fn pattern_name() -> Rect {
    Rect { w: 80.0, ..bar().name }
}

/// The letter of the pattern on show. It can be dragged onto another.
pub fn letter() -> Rect {
    bar().letter
}

/// How long a step is, on the Groove page.
pub fn grid() -> Rect {
    bar().grid
}

/// How many steps there are, on the Groove page.
pub fn length() -> Rect {
    bar().length
}

/// The menu for the whole pattern, and which row of it takes all notes out.
pub fn pattern_tools(kind: Kind) -> (Rect, usize) {
    (bar().more, groove::head::clear_row(kind.is_guitar()))
}

/// Notes, force or foot; `foot` says whether there is a wah in the rig.
pub fn groove_mode(foot: bool, i: usize) -> Rect {
    groove::tools::modes(on_groove().tools, foot).column(i, if foot { 3 } else { 2 }, 0.0)
}

/// The brush for a style; the one after the last takes notes out.
pub fn brush(foot: bool, i: usize) -> Rect {
    groove::tools::brush(on_groove().tools, foot, i)
}

/// The slider for ghost notes, on the Groove page.
pub fn ghosts() -> Rect {
    groove::pocket::slider(on_groove().player, 0)
}

/// Another take of the player.
pub fn take() -> Rect {
    groove::pocket::take(on_groove().player)
}

/// Card `i` of the patterns of other sounds, as the page opens.
pub fn shelf_card(i: usize) -> Rect {
    groove::shelf::first_cards(on_groove().shelf, i)
}

/// The search field of the shelf.
pub fn shelf_search() -> Rect {
    groove::shelf::room(on_groove().shelf).search
}
