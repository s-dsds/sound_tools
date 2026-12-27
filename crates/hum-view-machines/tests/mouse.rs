//! The mouse on the plane.

mod common;

use common::{small, Small};
use hum_screen::input::{Key, Mods, MouseButton, MouseEvent, MouseKind};
use hum_song::{CableKind, MachineId, Song};
use hum_ui::{Harness, View};
use hum_view_machines::MachinesView;

fn open(song: Song) -> Harness<MachinesView> {
    let mut h = Harness::new(MachinesView::new()).with_song(song);
    h.draw();
    h
}

/// The middle of a box, found by its name on the screen, and a point on its lower edge.
fn spots(h: &mut Harness<MachinesView>, name: &str) -> ((i32, i32), (i32, i32)) {
    let (x, y) = h.draw().runs().into_iter().find(|run| run.text == name && run.x < 1100).map(|run| (run.x, run.y)).unwrap();
    ((x + 50, y + 16), (x + 50, y + 38))
}

fn drag(h: &mut Harness<MachinesView>, from: (i32, i32), to: (i32, i32), button: MouseButton, mods: Mods) {
    let event = |kind, (x, y): (i32, i32)| MouseEvent { kind, ..MouseEvent::down(x, y) }.with(mods);
    h.mouse(event(MouseKind::Down(button), from));
    for step in 1..=4 {
        let at = (from.0 + (to.0 - from.0) * step / 4, from.1 + (to.1 - from.1) * step / 4);
        h.mouse(event(MouseKind::Move, at));
    }
    h.mouse(event(MouseKind::Up(button), to));
}

fn place(h: &Harness<MachinesView>, id: MachineId) -> (i32, i32) {
    h.song().machine(id).unwrap().place
}

#[test]
fn a_click_selects_a_box_and_a_drag_moves_it_as_one_step() {
    let Small { song, synth, .. } = small();
    let mut h = open(song);
    let (middle, _) = spots(&mut h, "Synth");
    h.mouse(MouseEvent::down(middle.0, middle.1));
    h.mouse(MouseEvent::up(middle.0, middle.1));
    assert_eq!(h.session.machine, Some(synth));
    assert_eq!(h.ws.undo_label(), None, "a click moves nothing");
    drag(&mut h, middle, (middle.0 + 80, middle.1 + 48), MouseButton::Left, Mods::NONE);
    assert_eq!(place(&h, synth), (50, 13));
    h.ws.undo();
    assert_eq!(place(&h, synth), (40, 10));
}

#[test]
fn a_cable_is_pulled_from_the_edge_with_shift_or_with_the_right_button() {
    for (from_edge, button, mods) in
        [(true, MouseButton::Left, Mods::NONE), (false, MouseButton::Left, Mods::SHIFT), (false, MouseButton::Right, Mods::NONE)]
    {
        let Small { mut song, synth, echo, .. } = small();
        song.cables.clear();
        let mut h = open(song);
        let (middle, edge) = spots(&mut h, "Synth");
        let (target, _) = spots(&mut h, "Echo");
        drag(&mut h, if from_edge { edge } else { middle }, target, button, mods);
        assert_eq!(place(&h, synth), (40, 10), "the box stays");
        assert!(h.shows("Control: a knob moves a parameter"), "it asks how");
        h.press(Key::Enter);
        let cable = h.song().cables.last().unwrap();
        assert_eq!((cable.from, cable.to), (synth, echo));
        assert!(matches!(cable.kind, CableKind::Audio { .. }));
    }
}

#[test]
fn a_cable_let_go_over_the_ground_is_not_made_and_that_is_said() {
    let Small { mut song, .. } = small();
    song.cables.clear();
    let mut h = open(song);
    let (_, edge) = spots(&mut h, "Synth");
    drag(&mut h, edge, (30, 800), MouseButton::Left, Mods::NONE);
    assert!(h.song().cables.is_empty());
    assert_eq!(h.said().len(), 1);
}

#[test]
fn a_click_on_a_cable_selects_it_and_its_arrow_pulls_the_gain() {
    let Small { song, synth_echo, synth, .. } = small();
    let mut h = open(song);
    let (a, b) = (spots(&mut h, "Synth").1, spots(&mut h, "Echo").0);
    // The cable runs straight down between the two; its arrow is in the middle.
    let x = a.0 - 50 - 11 + 71;
    let (x, y) = (x, (a.1 + b.1 - 24) / 2);
    h.mouse(MouseEvent::down(x + 3, y + 25));
    h.mouse(MouseEvent::up(x + 3, y + 25));
    assert_eq!((h.session.cable, h.session.machine), (Some(synth_echo), Some(synth)));
    drag(&mut h, (x, y), (x, y + 12), MouseButton::Left, Mods::NONE);
    let CableKind::Audio { gain, .. } = h.song().cables[0].kind else { unreachable!() };
    assert!((20.0 * gain.log10() + 2.0).abs() < 0.01, "12 pixels are 2 dB: {}", 20.0 * gain.log10());
}

#[test]
fn an_effect_that_is_dropped_on_a_cable_goes_into_it() {
    let Small { mut song, synth, echo, .. } = small();
    let two = common::ports(true, true, false, false);
    let loose = common::machine(&mut song, "Filter", common::plugin("Test Echo"), two, Vec::new(), (70, 25));
    let mut h = open(song);
    let (from, _) = spots(&mut h, "Filter");
    // Halfway between Synth and Echo.
    let (a, b) = (spots(&mut h, "Synth").0, spots(&mut h, "Echo").0);
    let sound = |h: &Harness<MachinesView>| -> Vec<(MachineId, MachineId)> {
        h.song().cables.iter().filter(|c| matches!(c.kind, CableKind::Audio { .. })).map(|c| (c.from, c.to)).collect()
    };
    let before = sound(&h);
    drag(&mut h, from, (from.0, from.1 + 32), MouseButton::Left, Mods::NONE);
    assert_eq!(sound(&h), before, "it only moved");
    let (from, _) = spots(&mut h, "Filter");
    drag(&mut h, from, (a.0, (a.1 + b.1) / 2), MouseButton::Left, Mods::NONE);
    let now = sound(&h);
    assert!(now.contains(&(synth, loose)) && now.contains(&(loose, echo)) && !now.contains(&(synth, echo)));
    assert_eq!(h.said(), ["Filter is between Synth and Echo"]);
    assert_eq!(h.ws.undo().as_deref(), Some("Put Filter into a cable"));
    // Once it has its cables it is only moved.
    h.ws.redo();
    let (from, _) = spots(&mut h, "Filter");
    let (_, edge) = spots(&mut h, "Echo");
    drag(&mut h, from, edge, MouseButton::Left, Mods::NONE);
    assert_eq!(sound(&h), now);
}

#[test]
fn a_click_on_the_name_of_a_cable_in_the_panel_leads_to_it() {
    let Small { song, knobs, knob_echo, echo, echo_master, .. } = small();
    let mut h = open(song);
    for (machine, name, cable) in [(knobs, "→ Echo Tone", knob_echo), (echo, "→ Master", echo_master)] {
        (h.session.machine, h.session.cable) = (Some(machine), None);
        h.draw();
        let (col, row) = h.screen.find(name).unwrap();
        h.click(col + 2, row);
        assert_eq!(h.session.cable, Some(cable));
    }
}

#[test]
fn a_double_click_opens_the_plugins_window() {
    let Small { song, synth, .. } = small();
    let mut h = open(song);
    let ((x, y), _) = spots(&mut h, "Synth");
    h.mouse(MouseEvent::down(x, y).clicked(2));
    h.mouse(MouseEvent::up(x, y));
    assert_eq!(h.fake().open_editors, [synth]);
}

#[test]
fn the_right_button_opens_the_menu_on_a_box_and_on_the_ground() {
    let Small { song, echo, .. } = small();
    let mut h = open(song);
    let ((x, y), _) = spots(&mut h, "Echo");
    h.right_click(x / 8, y / 16);
    assert!(h.view.captures_keys());
    assert_eq!(h.session.machine, Some(echo));
    h.press(Key::Esc);
    h.right_click(2, 50);
    assert!(h.shows("Add a machine"));
}

#[test]
fn the_wheel_and_the_ground_scroll_and_control_with_the_wheel_makes_boxes_small() {
    let Small { song, .. } = small();
    let mut h = open(song);
    let ((x, y), _) = spots(&mut h, "Synth");
    h.mouse(MouseEvent::wheel(x, y, 1.0));
    assert_eq!(spots(&mut h, "Synth").0, (x, y + 48));
    drag(&mut h, (30, 800), (62, 768), MouseButton::Left, Mods::NONE);
    assert_eq!(spots(&mut h, "Synth").0, (x + 32, y + 16));
    h.mouse(MouseEvent::wheel(x, y, -1.0).with(Mods::CTRL));
    let run = h.draw().runs().into_iter().find(|run| run.text == "Synth").unwrap();
    assert_eq!(run.font, hum_screen::Font::Dense);
}

#[test]
fn a_box_is_selected_by_a_click_in_small_size_too() {
    let Small { song, knobs, .. } = small();
    let mut h = open(song);
    h.press_with(Mods::ALT, Key::Char('z'));
    let run = h.draw().runs().into_iter().find(|run| run.text == "Macro").unwrap();
    h.mouse(MouseEvent::down(run.x + 20, run.y + 6));
    h.mouse(MouseEvent::up(run.x + 20, run.y + 6));
    assert_eq!(h.session.machine, Some(knobs));
}

#[test]
fn the_menu_opens_under_the_pointer_in_square_letters_too() {
    let mut h = Harness::new(MachinesView::new()).with_song(Song::new());
    h.screen.set_font(hum_screen::Font::Dense);
    h.draw();
    h.mouse(MouseEvent { kind: MouseKind::Down(MouseButton::Right), ..MouseEvent::down(300, 600) });
    let screen = h.draw();
    let entry = screen.runs().iter().find(|run| run.text.contains("Paste") || run.text.contains("Add a machine")).map(|run| run.y);
    let entry = entry.unwrap_or_else(|| panic!("no menu:\n{}", h.text()));
    assert!((560..700).contains(&entry), "{entry}");
}
