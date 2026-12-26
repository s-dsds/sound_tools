//! Editors. With the fixture, which only talks about windows, and with the window of a real plugin if there is a
//! display.

mod common;

use common::fixture::{command, COMMAND};
use common::{host, load, logs};
use plugin_host::*;
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::wrapper::ConnectionExt as _;

fn size(width: u32, height: u32) -> EditorSize {
    EditorSize { width, height }
}

#[test]
fn an_editor_goes_into_the_given_window_in_the_order_the_standard_wants() {
    let mut plugin = load();
    assert!(plugin.has_embedded_editor() && plugin.has_floating_editor());
    assert_eq!(plugin.open_editor(77, 2.0), Ok(size(800, 600)));
    assert!(plugin.is_editor_open());
    assert!(matches!(plugin.open_editor(77, 1.0), Err(Error::Refused(_))), "only one");
    plugin.hide_editor().unwrap();
    plugin.show_editor().unwrap();
    plugin.close_editor();
    plugin.close_editor();
    assert_eq!(logs(&plugin.poll()), ["gui embedded", "gui in 77", "gui shown", "gui hidden", "gui shown", "gui destroyed"]);
    assert!(matches!(plugin.show_editor(), Err(Error::Refused(_))));
    assert_eq!(plugin.editor_size(), None);
}

#[test]
fn an_editor_that_does_not_open_leaves_nothing_behind() {
    let mut plugin = load();
    assert!(matches!(plugin.open_editor(0, 1.0), Err(Error::Refused(_))));
    assert!(!plugin.is_editor_open());
    assert_eq!(logs(&plugin.poll()), ["gui embedded", "no window", "gui destroyed"]);
    assert!(plugin.open_editor(77, 1.0).is_ok());
}

#[test]
fn a_floating_editor_gets_a_title() {
    let mut plugin = load();
    plugin.open_floating_editor("Track 1", Some(5), 1.0).unwrap();
    assert_eq!(logs(&plugin.poll()), ["gui floating", "gui title Track 1", "gui shown"]);
}

#[test]
fn the_size_is_agreed_on_from_both_sides() {
    let mut plugin = load();
    plugin.open_editor(77, 1.0).unwrap();
    assert!(plugin.editor_can_resize());
    assert_eq!(plugin.resize_editor(size(555, 444)), Ok(size(500, 400)), "it only does steps of 100");
    assert_eq!(plugin.editor_size(), Some(size(500, 400)));
    plugin.poll();
    plugin.set_param(COMMAND, command::RESIZE_EDITOR.into()).unwrap();
    assert_eq!(plugin.poll(), [Notice::EditorResize(size(640, 480))]);
}

#[test]
fn a_window_the_user_closed_is_gone() {
    let mut plugin = load();
    plugin.open_floating_editor("Track 1", None, 1.0).unwrap();
    plugin.poll();
    plugin.set_param(COMMAND, command::EDITOR_CLOSED.into()).unwrap();
    let notices = plugin.poll();
    assert!(notices.contains(&Notice::EditorClosed), "{notices:?}");
    assert!(!plugin.is_editor_open());
    assert_eq!(logs(&plugin.poll()), ["gui destroyed"]);
}

/// Needs a display, and is quietly left out without one.
#[test]
fn a_real_editor_opens_draws_and_closes_twice_inside_a_window_of_ours() {
    if std::env::var_os("DISPLAY").is_none_or(|display| display.is_empty()) {
        return;
    }
    let (x, screen) = x11rb::connect(None).unwrap();
    let screen = &x.setup().roots[screen];
    let window = x.generate_id().unwrap();
    let look = CreateWindowAux::new().background_pixel(screen.black_pixel);
    let (depth, visual) = (x11rb::COPY_DEPTH_FROM_PARENT, x11rb::COPY_FROM_PARENT);
    x.create_window(depth, window, screen.root, 0, 0, 940, 600, 0, WindowClass::INPUT_OUTPUT, visual, &look).unwrap();
    x.map_window(window).unwrap();
    x.sync().unwrap();

    // SAFETY: made by clack.
    let file = unsafe { PluginFile::linked(&repeater::clap_entry, Path::new("/tests/repeater.clap")) }.unwrap();
    let mut plugin = file.load("com.dsds.repeater", &host()).unwrap();
    for _ in 0..2 {
        let got = plugin.open_editor(window, 1.0).unwrap();
        assert_eq!(got, size(940, 600));
        let children = x.query_tree(window).unwrap().reply().unwrap().children;
        let [child] = children[..] else { panic!("one window inside ours, not {children:?}") };
        let place = x.get_geometry(child).unwrap().reply().unwrap();
        assert_eq!((place.x, place.y, place.width, place.height), (0, 0, 940, 600));
        let colours = || {
            let image = x.get_image(ImageFormat::Z_PIXMAP, window, 0, 0, 940, 600, !0).unwrap().reply().unwrap();
            image.data.chunks(4).map(<[u8]>::to_vec).collect::<HashSet<_>>().len()
        };
        let begun = Instant::now();
        while colours() < 20 {
            assert!(begun.elapsed() < Duration::from_secs(20), "it draws nothing");
            plugin.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        plugin.close_editor();
        x.sync().unwrap();
        while !x.query_tree(window).unwrap().reply().unwrap().children.is_empty() {
            assert!(begun.elapsed() < Duration::from_secs(20), "it stays after closing");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
