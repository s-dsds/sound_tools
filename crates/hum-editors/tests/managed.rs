//! With a window manager, as everybody has one: windows end up in frames, and sizes are asked for and not taken.

mod common;

use common::manager::Manager;
use common::panel::{command, Manners, COMMAND, GOOD};
use common::{desk, panel_plugin, Desk};
use hum_editors::Event;
use std::time::Duration;
use x11rb::protocol::xproto::*;

const FIXED: Manners = Manners { resizable: false, ..GOOD };
const A: u32 = 0x61;

/// The window appears when the manager gets to it.
fn open(desk: &mut Desk, manager: &Manager, id: u64) -> Window {
    let before: Vec<Window> = manager.seen().frames.keys().copied().collect();
    let plugin = desk.plugins.entry(id).or_insert_with(panel_plugin);
    desk.editors.open(id, "One", plugin).unwrap();
    let new = || manager.seen().frames.keys().copied().find(|window| !before.contains(window));
    desk.until("a frame", |_| new().is_some());
    let window = new().unwrap();
    desk.until("the keyboard", |desk| desk.x.get_input_focus().unwrap().reply().unwrap().focus == window);
    window
}

#[test]
fn a_framed_window_has_its_size_and_the_keyboard_and_goes_with_its_frame() {
    let Some(mut desk) = desk(GOOD) else { return };
    let manager = Manager::start(None);
    let window = open(&mut desk, &manager, 1);
    let frame = manager.seen().frames[&window];
    assert_eq!((desk.size(window), desk.size(frame)), ((400, 300), (400, 324)));
    assert_eq!(desk.children(window).len(), 1);
    desk.strike(A);
    assert_eq!(desk.keys(), [(A, true), (A, false)]);
    desk.press_close_button(window);
    desk.until("the frame to go", |desk| !desk.exists(window) && !desk.exists(frame));
    assert_eq!(desk.events(), [Event::Closed(1)]);
}

#[test]
fn a_fixed_editor_may_still_change_its_size_by_itself() {
    let Some(mut desk) = desk(FIXED) else { return };
    let manager = Manager::start(None);
    let window = open(&mut desk, &manager, 1);
    desk.plugins.get_mut(&1).unwrap().set_param(COMMAND, command::RESIZE.into()).unwrap();
    desk.until("the new size", |desk| desk.size(window) == (640, 480));
    desk.editors.set_scale(0.5, &mut desk.plugins);
    desk.until("half of it", |desk| desk.size(window) == (200, 150));
}

#[test]
fn a_second_open_asks_the_manager_to_bring_the_window_to_the_front() {
    let Some(mut desk) = desk(GOOD) else { return };
    let manager = Manager::start(None);
    let (first, second) = (open(&mut desk, &manager, 1), open(&mut desk, &manager, 2));
    let frames = [first, second].map(|window| manager.seen().frames[&window]);
    let order = |desk: &Desk| -> Vec<Window> { desk.children(desk.root).into_iter().filter(|window| frames.contains(window)).collect() };
    assert_eq!(order(&desk), frames);
    desk.editors.open(1, "One", desk.plugins.get_mut(&1).unwrap()).unwrap();
    desk.until("the other order", |desk| order(desk) == [frames[1], frames[0]]);
    assert_eq!(manager.seen().activated, [(first, 1)]);
    desk.strike(A);
    assert!(matches!(desk.events()[..], [Event::Key(1, _), Event::Key(1, _)]));
}

#[test]
fn a_manager_that_lays_out_all_windows_itself_is_not_argued_with() {
    for manners in [GOOD, FIXED, Manners { step: 100, ..GOOD }] {
        let Some(mut desk) = desk(manners) else { return };
        let manager = Manager::start(Some((777, 555)));
        let window = open(&mut desk, &manager, 1);
        desk.rest_for(Duration::from_millis(900));
        assert_eq!(desk.size(window), (777, 555));
        let editor = if !manners.resizable { (400, 300) } else if manners.step == 100 { (700, 500) } else { (777, 555) };
        assert_eq!(desk.size(desk.children(window)[0]), editor);
        assert!(manager.seen().asked.len() <= 1, "{:?}", manager.seen().asked);
        assert!(desk.editors.is_open(1) && desk.events().is_empty());
    }
}
