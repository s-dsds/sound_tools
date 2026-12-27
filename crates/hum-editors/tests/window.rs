//! Windows around an editor that can be resized: how they come, change and go.

mod common;

use common::panel::{self, command, heard, Fails, Manners, COMMAND, GOOD};
use common::{desk, panel_plugin};
use hum_editors::{Editors, Error, Event};
use plugin_host::Notice;
use std::time::{Duration, Instant};
use x11rb::properties::{WmHints, WmSizeHints};
use x11rb::protocol::xproto::*;

const FIXED: Manners = Manners { resizable: false, ..GOOD };
/// Longer than a window waits before it fits itself to its editor.
const SETTLED: Duration = Duration::from_millis(400);

#[test]
fn without_a_display_there_is_an_error_and_no_panic() {
    assert!(matches!(Editors::connect(Some(":4242")), Err(Error::NoDisplay(_))));
    assert!(matches!(Editors::connect(Some("no display at all")), Err(Error::NoDisplay(_))));
}

#[test]
fn a_window_opens_with_the_editor_inside_and_in_its_size() {
    let Some(mut desk) = desk(GOOD) else { return };
    desk.plugins.insert(7, panel_plugin());
    assert!(!desk.editors.is_open(7));
    let window = desk.open(7, "Bass");
    assert!(desk.editors.is_open(7) && !desk.editors.is_open(8));
    let looks = desk.x.get_window_attributes(window).unwrap().reply().unwrap();
    assert_eq!(looks.map_state, MapState::VIEWABLE);
    assert!(!looks.override_redirect, "the window manager must see it");
    assert_eq!(desk.size(window), (400, 300));
    let [child] = desk.children(window)[..] else { panic!("one window inside ours") };
    assert_eq!(desk.size(child), (400, 300));
}

#[test]
fn a_window_tells_the_window_manager_all_about_itself() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(7, "Bässe 二");
    assert_eq!(desk.text(window, "_NET_WM_NAME"), "Bässe 二 - Hum");
    let old_name = desk.x.get_property(false, window, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 100).unwrap().reply().unwrap();
    assert_eq!(old_name.value, b"B\xe4sse ? - Hum", "in Latin-1, for those who know no better");
    assert_eq!(desk.text(window, "WM_CLASS"), "hum-editor\0Hum\0");
    assert_eq!(desk.numbers(window, "WM_PROTOCOLS"), [desk.atom("WM_DELETE_WINDOW")]);
    assert_eq!(desk.numbers(window, "_NET_WM_PID"), [std::process::id()]);
    assert!(!desk.text(window, "WM_CLIENT_MACHINE").is_empty());
    assert_eq!(desk.numbers(window, "_NET_WM_WINDOW_TYPE"), [desk.atom("_NET_WM_WINDOW_TYPE_NORMAL")]);
    assert_eq!(WmHints::get(&desk.x, window).unwrap().reply().unwrap().unwrap().input, Some(true), "it wants the keyboard");
    assert!(desk.numbers(window, "WM_TRANSIENT_FOR").is_empty(), "nobody owns it");
}

#[test]
fn windows_stay_above_the_one_that_owns_them() {
    let Some(mut desk) = desk(GOOD) else { return };
    let first = desk.open_panel(1, "One");
    let main_window = desk.root;
    desk.editors.set_owner(Some(main_window));
    let second = desk.open_panel(2, "Two");
    desk.rest();
    for window in [first, second] {
        assert_eq!(desk.numbers(window, "WM_TRANSIENT_FOR"), [main_window]);
        assert_eq!(desk.numbers(window, "_NET_WM_WINDOW_TYPE"), [desk.atom("_NET_WM_WINDOW_TYPE_DIALOG")]);
    }
    desk.editors.set_owner(None);
    desk.rest();
    assert!(desk.numbers(first, "WM_TRANSIENT_FOR").is_empty());
}

#[test]
fn a_fixed_editor_has_a_window_that_cannot_be_dragged_larger() {
    let Some(mut desk) = desk(FIXED) else { return };
    let window = desk.open_panel(7, "Fixed");
    let hints = WmSizeHints::get_normal_hints(&desk.x, window).unwrap().reply().unwrap().unwrap();
    assert_eq!((hints.min_size, hints.max_size), (Some((400, 300)), Some((400, 300))));
}

#[test]
fn an_editor_of_any_size_has_a_window_with_only_a_least_size() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(7, "Free");
    let hints = WmSizeHints::get_normal_hints(&desk.x, window).unwrap().reply().unwrap().unwrap();
    assert_eq!(hints.max_size, None);
    let (width, height) = hints.min_size.unwrap();
    assert!((1..400).contains(&width) && (1..300).contains(&height), "{width} {height}");

    panel::behave(FIXED);
    desk.plugins.get_mut(&7).unwrap().set_param(COMMAND, command::HINTS.into()).unwrap();
    desk.rest();
    let hints = WmSizeHints::get_normal_hints(&desk.x, window).unwrap().reply().unwrap().unwrap();
    assert_eq!(hints.max_size, Some((400, 300)), "it has thought better of it");
}

#[test]
fn opening_a_second_time_raises_the_window() {
    let Some(mut desk) = desk(GOOD) else { return };
    let (first, second) = (desk.open_panel(1, "One"), desk.open_panel(2, "Two"));
    assert_eq!(desk.windows(), [first, second]);
    desk.editors.open(1, "Uno", desk.plugins.get_mut(&1).unwrap()).unwrap();
    desk.rest();
    assert_eq!(desk.windows(), [second, first]);
    assert_eq!(desk.text(first, "_NET_WM_NAME"), "Uno - Hum", "it may have another name by now");
    assert_eq!(desk.children(first).len(), 1);
    assert!(desk.events().is_empty());
}

#[test]
fn a_window_that_was_minimised_comes_back_when_it_is_opened_again() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(1, "One");
    desk.x.unmap_window(window).unwrap().check().unwrap();
    desk.editors.open(1, "One", desk.plugins.get_mut(&1).unwrap()).unwrap();
    desk.rest();
    assert_eq!(desk.x.get_window_attributes(window).unwrap().reply().unwrap().map_state, MapState::VIEWABLE);
}

#[test]
fn the_close_button_closes_the_editor_and_reports_it_once() {
    let Some(mut desk) = desk(GOOD) else { return };
    let (window, other) = (desk.open_panel(1, "One"), desk.open_panel(2, "Two"));
    heard();
    desk.press_close_button(window);
    desk.press_close_button(window);
    desk.until("the window to go", |desk| !desk.exists(window));
    desk.rest();
    assert_eq!(desk.events(), [Event::Closed(1)]);
    assert!(!desk.editors.is_open(1) && !desk.plugins[&1].is_editor_open());
    assert_eq!(heard(), ["closed"], "while its window was still there");
    assert!(desk.exists(other) && desk.plugins[&2].is_editor_open());
    let again = desk.open(1, "One");
    assert_eq!(desk.children(again).len(), 1);
}

#[test]
fn closing_is_silent_and_closing_twice_is_harmless() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(1, "One");
    heard();
    for _ in 0..2 {
        desk.editors.close(1, desk.plugins.get_mut(&1).unwrap());
        assert!(!desk.editors.is_open(1) && !desk.exists(window));
    }
    desk.editors.close(99, desk.plugins.get_mut(&1).unwrap());
    desk.rest();
    assert!(desk.events().is_empty(), "the program knows, it did so itself");
    assert_eq!(heard(), ["closed"]);
}

#[test]
fn the_editor_follows_when_the_user_drags_the_border() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(1, "One");
    heard();
    desk.drag_to(window, 510, 350);
    desk.drag_to(window, 555, 444);
    desk.rest();
    assert_eq!(desk.size(desk.children(window)[0]), (555, 444));
    assert_eq!(heard().last().unwrap(), "size 555 444");
    desk.rest_for(SETTLED);
    assert_eq!(desk.size(window), (555, 444));
    assert!(heard().is_empty(), "and that was that");
}

#[test]
fn the_window_fits_itself_to_an_editor_that_only_does_certain_sizes_once_the_hand_rests() {
    let Some(mut desk) = desk(Manners { step: 100, ..GOOD }) else { return };
    let window = desk.open_panel(1, "One");
    desk.drag_to(window, 555, 444);
    desk.turn();
    assert_eq!(desk.size(window), (555, 444), "no tug of war while the border is in the hand");
    assert_eq!(desk.size(desk.children(window)[0]), (500, 400));
    desk.until("the window to fit", |desk| desk.size(window) == (500, 400));
    desk.drag_to(window, 20, 30);
    desk.until("the smallest size", |desk| desk.size(window) == (100, 100));
}

#[test]
fn a_fixed_editor_gets_its_window_back_in_its_size() {
    let Some(mut desk) = desk(FIXED) else { return };
    let window = desk.open_panel(1, "One");
    heard();
    desk.drag_to(window, 700, 200);
    desk.until("the old size", |desk| desk.size(window) == (400, 300));
    assert!(heard().is_empty(), "it is not even asked");
}

#[test]
fn the_window_follows_when_the_editor_asks_for_a_size() {
    for manners in [GOOD, FIXED] {
        let Some(mut desk) = desk(manners) else { return };
        let window = desk.open_panel(1, "One");
        desk.plugins.get_mut(&1).unwrap().set_param(COMMAND, command::RESIZE.into()).unwrap();
        desk.until("the new size", |desk| desk.size(window) == (640, 480));
        desk.rest_for(SETTLED);
        assert_eq!((desk.size(window), desk.size(desk.children(window)[0])), ((640, 480), (640, 480)));
        let hints = WmSizeHints::get_normal_hints(&desk.x, window).unwrap().reply().unwrap().unwrap();
        assert_eq!(hints.max_size, (!manners.resizable).then_some((640, 480)));
    }
}

#[test]
fn one_scale_is_for_all_windows_open_or_not() {
    let Some(mut desk) = desk(FIXED) else { return };
    let window = desk.open_panel(1, "One");
    desk.editors.set_scale(1.5, &mut desk.plugins);
    desk.rest();
    assert_eq!(desk.size(window), (600, 450));
    let other = desk.open_panel(2, "Two");
    assert_eq!(desk.size(other), (600, 450));
    for nonsense in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        desk.editors.set_scale(nonsense, &mut desk.plugins);
        desk.rest();
        assert_eq!(desk.size(window), (600, 450));
    }
}

#[test]
fn an_editor_that_wants_to_be_hidden_is_closed_and_one_that_wants_to_be_seen_is_raised() {
    let Some(mut desk) = desk(GOOD) else { return };
    let (first, second) = (desk.open_panel(1, "One"), desk.open_panel(2, "Two"));
    desk.plugins.get_mut(&1).unwrap().set_param(COMMAND, command::SHOW.into()).unwrap();
    desk.rest();
    assert_eq!(desk.windows(), [second, first]);
    desk.plugins.get_mut(&1).unwrap().set_param(COMMAND, command::HIDE.into()).unwrap();
    desk.rest();
    assert_eq!(desk.windows(), [second]);
    assert_eq!(desk.events(), [Event::Closed(1)]);
    assert!(!desk.plugins[&1].is_editor_open());
}

#[test]
fn a_window_that_is_opened_again_before_the_news_of_its_end_is_not_reported_as_closed() {
    let Some(mut desk) = desk(GOOD) else { return };
    desk.open_panel(1, "One");
    let plugin = desk.plugins.get_mut(&1).unwrap();
    desk.editors.hear(1, plugin, &Notice::EditorShow(false));
    assert!(!desk.editors.is_open(1));
    let window = desk.open(1, "One");
    desk.rest();
    assert!(desk.exists(window) && desk.editors.is_open(1));
    assert!(desk.events().is_empty());
}

#[test]
fn an_editor_that_says_it_is_gone_takes_its_window_along() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(1, "One");
    desk.plugins.get_mut(&1).unwrap().set_param(COMMAND, command::CLOSED.into()).unwrap();
    desk.rest();
    assert!(!desk.exists(window) && !desk.editors.is_open(1));
    assert_eq!(desk.events(), [Event::Closed(1)]);
}

#[test]
fn an_editor_that_fails_to_open_leaves_no_window_behind() {
    for fails in [Fails::AtCreate, Fails::AtParent, Fails::AtShow] {
        let Some(mut desk) = desk(Manners { fails, ..GOOD }) else { return };
        desk.plugins.insert(1, panel_plugin());
        let opened = desk.editors.open(1, "One", desk.plugins.get_mut(&1).unwrap());
        assert!(matches!(opened, Err(Error::Plugin(_))), "{opened:?}");
        desk.rest();
        assert!(desk.windows().is_empty() && !desk.editors.is_open(1), "{fails:?}");
        assert!(desk.events().is_empty());
        panel::behave(GOOD);
        desk.open(1, "One");
    }
}

#[test]
fn a_window_destroyed_behind_our_back_is_reported_and_can_be_opened_again() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(1, "One");
    desk.x.destroy_window(window).unwrap().check().unwrap();
    desk.rest();
    assert_eq!(desk.events(), [Event::Closed(1)]);
    assert!(!desk.editors.is_open(1) && !desk.plugins[&1].is_editor_open());
    // And if the user is quicker than the news of it.
    let window = desk.open(1, "One");
    desk.x.destroy_window(window).unwrap().check().unwrap();
    let window = desk.open(1, "One");
    desk.rest();
    assert!(desk.exists(window) && desk.editors.is_open(1));
    assert!(desk.events().is_empty());
}

#[test]
fn what_was_asked_of_a_window_that_was_already_gone_is_no_error() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(1, "One");
    desk.x.destroy_window(window).unwrap().check().unwrap();
    desk.editors.hear(1, desk.plugins.get_mut(&1).unwrap(), &Notice::EditorShow(true));
    desk.editors.set_owner(Some(desk.root));
    // Looks for errors.
    desk.rest();
    assert_eq!(desk.events(), [Event::Closed(1)]);
}

#[test]
fn a_plugin_that_is_gone_or_replaced_leaves_no_window_behind() {
    let Some(mut desk) = desk(GOOD) else { return };
    let (first, second) = (desk.open_panel(1, "One"), desk.open_panel(2, "Two"));
    desk.plugins.remove(&1);
    // Another one under the same number, whose editor never was open.
    desk.plugins.insert(2, panel_plugin());
    desk.rest();
    assert!(!desk.exists(first) && !desk.exists(second) && desk.windows().is_empty());
    let mut events = desk.events();
    events.sort_by_key(|event| matches!(event, Event::Closed(2)));
    assert_eq!(events, [Event::Closed(1), Event::Closed(2)]);
    // Replaced, and opened before anybody has looked.
    let old = desk.open(2, "Two");
    desk.plugins.insert(2, panel_plugin());
    let new = desk.open(2, "Two");
    desk.rest();
    assert!(!desk.exists(old) && desk.children(new).len() == 1);
}

#[test]
fn a_lost_connection_closes_the_editors_and_is_an_error_from_then_on() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(1, "One");
    desk.x.kill_client(window).unwrap().check().unwrap();
    desk.rest();
    assert_eq!(desk.events(), [Event::Closed(1)]);
    assert!(!desk.editors.is_open(1) && !desk.plugins[&1].is_editor_open());
    assert!(!desk.editors.is_connected());
    let opened = desk.editors.open(1, "One", desk.plugins.get_mut(&1).unwrap());
    assert!(matches!(opened, Err(Error::NoDisplay(_))), "{opened:?}");
    desk.editors.close(1, desk.plugins.get_mut(&1).unwrap());
    desk.rest();
}

#[test]
fn everything_closes_with_the_program() {
    let Some(mut desk) = desk(GOOD) else { return };
    desk.open_panel(1, "One");
    desk.open_panel(2, "Two");
    heard();
    desk.editors.close_all(&mut desk.plugins);
    assert!(desk.windows().is_empty());
    assert_eq!(heard(), ["closed", "closed"]);
    desk.rest();
    assert!(desk.events().is_empty());
    // And if it forgets that: the windows do not outlive the struct.
    desk.open(1, "One");
    desk.editors = Editors::connect(None).unwrap();
    desk.turn();
    assert!(desk.windows().is_empty());
}

#[test]
fn pump_with_nothing_to_do_takes_microseconds_and_says_nothing() {
    let Some(mut desk) = desk(GOOD) else { return };
    desk.open_panel(1, "One");
    desk.open_panel(2, "Two");
    desk.rest_for(SETTLED);
    heard();
    let mut times: Vec<_> = (0..2000)
        .map(|_| {
            let begun = Instant::now();
            assert!(desk.editors.pump(&mut desk.plugins).is_empty());
            begun.elapsed()
        })
        .collect();
    times.sort();
    eprintln!("an idle pump takes {:?}, one in a hundred more than {:?}", times[1000], times[1980]);
    // Generous, for a machine that is busy with other things.
    assert!(times[1000] < Duration::from_micros(100), "{:?}", times[1000]);
    assert!(heard().is_empty());
}
