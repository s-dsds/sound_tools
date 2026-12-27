//! With an editor of ours, which draws with OpenGL on a thread of its own.

mod common;

use common::panel::GOOD;
use common::{desk, repeater, Desk};
use hum_editors::Event;
use std::collections::HashSet;
use std::time::Duration;
use x11rb::protocol::xproto::*;

fn colours(desk: &Desk, window: Window) -> usize {
    let (width, height) = desk.size(window);
    let Ok(image) = desk.x.get_image(ImageFormat::Z_PIXMAP, window, 0, 0, width, height, !0).unwrap().reply() else { return 0 };
    image.data.chunks(4).collect::<HashSet<_>>().len()
}

#[test]
fn a_real_editor_draws_in_its_window_and_comes_back_after_each_way_to_close_it() {
    let Some(mut desk) = desk(GOOD) else { return };
    desk.plugins.insert(3, repeater());
    for way in 0..8 {
        let window = desk.open(3, "Repeater");
        assert_eq!(desk.size(window), (940, 600));
        assert_eq!(desk.children(window).len(), 1);
        desk.until("a picture", |desk| colours(desk, window) > 20);
        match way % 4 {
            0 => desk.press_close_button(window),
            1 => desk.x.destroy_window(window).unwrap().check().unwrap(),
            // At once, before a single poll.
            _ => desk.editors.close(3, desk.plugins.get_mut(&3).unwrap()),
        }
        if way % 4 < 3 {
            desk.until("the window to go", |desk| !desk.exists(window) && !desk.editors.is_open(3));
        }
        let expected: &[Event] = if way % 4 < 2 { &[Event::Closed(3)] } else { &[] };
        assert_eq!(desk.events(), expected);
    }
}

#[test]
fn a_real_editor_keeps_its_size_and_takes_another_scale() {
    let Some(mut desk) = desk(GOOD) else { return };
    desk.plugins.insert(3, repeater());
    let window = desk.open(3, "Repeater");
    desk.until("a picture", |desk| colours(desk, window) > 20);
    desk.drag_to(window, 700, 500);
    desk.until("the old size", |desk| desk.size(window) == (940, 600));
    desk.editors.set_scale(1.5, &mut desk.plugins);
    desk.until("a larger window", |desk| desk.size(window) == (1410, 900));
    desk.rest_for(Duration::from_millis(400));
    assert_eq!((desk.size(window), desk.size(desk.children(window)[0])), ((1410, 900), (1410, 900)));
}

#[test]
fn a_real_plugin_can_go_while_its_window_is_open() {
    let Some(mut desk) = desk(GOOD) else { return };
    desk.plugins.insert(3, repeater());
    let window = desk.open(3, "Repeater");
    desk.until("a picture", |desk| colours(desk, window) > 20);
    desk.plugins.remove(&3);
    desk.rest();
    assert!(!desk.exists(window));
    assert_eq!(desk.events(), [Event::Closed(3)]);
}
