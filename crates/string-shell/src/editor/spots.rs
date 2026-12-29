//! Where things are in a window of the default size, for tests that drive it with a pointer.

use super::play::cards;
use super::play::stage::{self, Board};
use super::{areas, bottom, desk, groove, keys, play, presets, rig, top, Areas, Tab, HEIGHT, WIDTH};
use string_engine::patch::{Groove, Step};
use string_engine::Kind;
use ui_kit::{Pos, Rect};

/// In the window of an instrument: they are all the same.
fn at() -> Areas {
    areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT), Kind::Roots)
}

/// The button of a page.
pub fn tab(tab: Tab) -> Rect {
    top::tab(at().top, Kind::Roots, tab)
}

/// Undo, or redo.
pub fn undo(back: bool) -> Rect {
    top::undo(at().top, back)
}

/// The button that saves the sound as a preset, while the presets are shown.
pub fn save_preset() -> Rect {
    presets::save_button(at().page)
}

/// The volume.
pub fn volume() -> Rect {
    top::volume(at().top, Kind::Roots).unwrap_or_default()
}

/// The button of take `i`.
pub fn take_of(kind: Kind, i: usize) -> Rect {
    top::take(at().top, kind, i)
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

/// The button that throws everything into the echoes, on the Rig page of a rig that has one.
pub fn throw() -> Rect {
    rig::grips::parts(rig::large::parts(rig::parts(at().page).large).side, true).throw.unwrap_or_default()
}

// ---- the Desk page of the effect ------------------------------------------------------------------------

/// Where a rig is there.
pub fn desk(of: &string_engine::Rig) -> desk::Laid {
    desk::Laid::new(of, areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT), Kind::Dubwise).page)
}

// ---- the Rig page --------------------------------------------------------------------------------------

/// The canvas with the boxes and cables.
pub fn canvas() -> Rect {
    rig::parts(at().page).canvas
}

/// Where a rig is drawn there while it is not moved.
pub fn boxes(kind: Kind, of: &string_engine::Rig) -> rig::Laid {
    rig::Laid::new(kind, of, canvas())
}

/// Field for searching the shelf.
pub fn search() -> Rect {
    rig::shelf::parts(rig::parts(at().page).shelf, Kind::Roots).search
}

/// Row `i` of the whole rigs, as long as the list has not been scrolled.
pub fn whole_rig(i: usize) -> Rect {
    rig::shelf::line(rig::shelf::parts(rig::parts(at().page).shelf, Kind::Roots).rigs, i)
}

/// The button to save the rig.
pub fn save_rig() -> Rect {
    rig::shelf::parts(rig::parts(at().page).shelf, Kind::Roots).save
}

/// Category `i` of the devices of an instrument, and device `i` of the one that is shown.
pub fn category(i: usize) -> Rect {
    rig::shelf::category_cell(rig::shelf::parts(rig::parts(at().page).shelf, Kind::Roots).categories, Kind::Roots, i)
}

pub fn device(i: usize) -> Rect {
    rig::shelf::tile(rig::shelf::parts(rig::parts(at().page).shelf, Kind::Roots).devices, i)
}

/// The large picture of the chosen box, and its knob `i`.
pub fn picture() -> Rect {
    rig::large::parts(rig::parts(at().page).large).picture
}

pub fn box_knob(i: usize) -> Rect {
    rig::large::knob_cell(rig::large::parts(rig::parts(at().page).large).knobs, i)
}

/// The button to exchange the chosen box.
pub fn exchange() -> Rect {
    rig::large::exchange(rig::large::parts(rig::parts(at().page).large).head)
}

/// The handle of the wheel (0) or the pressure (1), in a rig with an echo to throw something into or without.
pub fn grip(hand: usize, throws: bool) -> Rect {
    rig::grips::parts(rig::large::parts(rig::parts(at().page).large).side, throws).chips[hand]
}

/// The button that tidies the rig.
pub fn tidy() -> Rect {
    rig::tidy_button(canvas())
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

// ---- the Play page -------------------------------------------------------------------------------------

// What is dragged on the stage and in the pictures, by the positions (0..=1) of its parameters.

fn dot(at: Pos) -> Rect {
    play::grip::around(at, 8.0)
}

fn board(kind: Kind) -> Board {
    Board::new(kind, play::parts(at().page).stage)
}

fn card(i: usize) -> Rect {
    play::parts(at().page).cards[i]
}

/// The thing that strikes the strings.
pub fn hand(kind: Kind, place: f32, attack: f32) -> Rect {
    dot(stage::rests(&board(kind), place, attack))
}

/// The knob on the palm.
pub fn palm(kind: Kind, mute: f32) -> Rect {
    dot(stage::knob(&board(kind), mute))
}

/// The tab of the frame on the neck.
pub fn neck(kind: Kind, fret: u8) -> Rect {
    stage::tab_at(&board(kind), fret)
}

/// Where a finger stops a string, the lowest string first; the neck has its frets, if it can have any.
pub fn fret(kind: Kind, string: usize, fret: u8) -> Rect {
    let b = board(kind);
    dot(b.string(string, b.finger(fret.into(), kind != Kind::Upright)))
}

/// A string over the body, between what else is there.
pub fn over_body(kind: Kind, string: usize) -> Rect {
    let b = board(kind);
    dot(b.string(string, b.end() + 14.0))
}

/// The name under the pickup that is entry `entry` of the list, if that is one by itself.
pub fn pickup(kind: Kind, entry: usize) -> Option<Rect> {
    stage::name_of(&board(kind), entry)
}

/// One of the two right hands of the electric bass, 0 or 1.
pub fn right_hand(i: usize) -> Rect {
    cards::hand_switch(card(0)).column(i, 2, 0.0)
}

/// Release, for a style that rings as long as the key is down.
pub fn release(release: f32) -> Rect {
    dot(cards::release_at(card(0), release))
}

/// Brightness and Sustain.
pub fn strings(bright: f32, sustain: f32) -> Rect {
    dot(cards::fresh_at(card(1), bright, sustain))
}

/// Growl.
pub fn growl(growl: f32) -> Rect {
    dot(cards::growl_at(card(1), growl))
}

/// The border of ghosts or accents, at a velocity.
pub fn border(velocity: f32) -> Rect {
    let graph = cards::touch_graph(card(2));
    dot(Pos::new(graph.x + graph.w * velocity, graph.bottom() - 20.0))
}

/// Strum Time, on a guitar.
pub fn strum(time: f32) -> Rect {
    dot(cards::strum_end_at(card(3), time))
}

/// Weight, on a solid bass.
pub fn weight(weight: f32) -> Rect {
    dot(cards::weight_at(card(3), weight))
}
