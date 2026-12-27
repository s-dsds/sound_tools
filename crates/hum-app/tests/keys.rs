//! The keys that work on every screen, and which keys the view in front gets.

mod common;

use common::{pattern, put, Rig};
use hum_link::Play;
use hum_screen::input::{Key, KeyEvent, Mods, Physical};
use hum_song::{ClipContent, PatternId, Song};
use hum_ui::Which;

#[test]
fn function_keys_show_their_screens_and_some_the_other_one_when_pressed_again() {
    let mut rig = Rig::new("screens");
    let steps = [
        (Key::F3, Which::Samples),
        (Key::F4, Which::Machines),
        (Key::F4, Which::Instruments),
        (Key::F4, Which::Machines),
        (Key::F2, Which::Pattern),
        (Key::F2, Which::Pattern),
        (Key::F11, Which::Arrange),
        (Key::F11, Which::Arrange),
        (Key::F12, Which::Song),
        (Key::F12, Which::Setup),
        (Key::F12, Which::Song),
        (Key::F9, Which::Files),
        (Key::F2, Which::Pattern),
        (Key::F10, Which::Files),
    ];
    for (step, (key, which)) in steps.into_iter().enumerate() {
        rig.press(key);
        assert_eq!(rig.app.in_front(), which, "after step {step}, {key:?}");
    }
    assert!(rig.app.session().horizontal, "the second F11 turned the arrangement on its side");
    rig.press(Key::F11);
    assert!(rig.app.session().horizontal, "coming back to it does not turn it");
    rig.press(Key::F11);
    assert!(!rig.app.session().horizontal);
}

#[test]
fn f1_is_help_then_the_messages_then_back() {
    let mut rig = Rig::new("help");
    rig.press(Key::F4);
    rig.press(Key::F1);
    assert_eq!(rig.app.in_front(), Which::Help);
    rig.press(Key::F1);
    assert_eq!(rig.app.in_front(), Which::Messages);
    rig.press(Key::F1);
    assert_eq!(rig.app.in_front(), Which::Machines);
}

#[test]
fn the_transport_keys_play_and_stop() {
    let mut rig = Rig::new("transport");
    rig.app.workspace().edit("Pattern", |song| Ok(song.patterns.push(pattern(7)))).unwrap();
    arrange(&mut rig);
    rig.engine();
    rig.press(Key::F5);
    assert_eq!(rig.engine(), ["play song 0"]);
    rig.press(Key::F6);
    assert_eq!(rig.engine(), ["play pattern 7 0 true"], "the pattern of the session, over and over");
    rig.press(Key::F8);
    assert_eq!(rig.engine(), ["stop"]);
    rig.press(Key::F8);
    assert_eq!(rig.engine(), ["hush", "seek 0"], "stopped already: silence, and back to the start");
}

/// Puts the pattern of the session on a lane.
fn arrange(rig: &mut Rig) {
    let pattern = rig.app.session().pattern.unwrap_or(PatternId(7));
    let content = ClipContent::Pattern { pattern, first_row: 0 };
    let put = |song: &mut Song| {
        let lane = song.add_lane("Lane");
        song.add_clip(lane, 0.0, 16.0, content).map(|_| ()).map_err(|why| why.to_string())
    };
    rig.app.workspace().edit("Arrange", put).unwrap();
}

#[test]
fn f5_plays_the_pattern_of_a_song_that_has_nothing_arranged_and_says_so() {
    let mut rig = Rig::new("not-arranged");
    rig.app.workspace().edit("Pattern", |song| Ok(song.patterns.push(pattern(7)))).unwrap();
    rig.turn();
    rig.engine();
    rig.press(Key::F5);
    assert_eq!(rig.engine(), ["play pattern 7 0 true"]);
    assert_eq!(rig.app.message(), Some("Nothing is arranged yet (F11): this is the pattern."));
    rig.press(Key::F8);
    arrange(&mut rig);
    rig.engine();
    rig.press(Key::F5);
    assert_eq!(rig.engine(), ["play song 0"]);
}

#[test]
fn f6_without_a_pattern_says_so() {
    let mut rig = Rig::new("no-pattern");
    rig.press(Key::F6);
    assert_eq!(rig.engine(), Vec::<String>::new());
    assert_eq!(rig.app.message(), Some("There is no pattern to play."));
}

#[test]
fn f7_plays_what_the_view_says_or_the_song_from_where_it_stands() {
    let mut rig = Rig::new("play-here");
    rig.fake().status.beat = 12.5;
    rig.press(Key::F7);
    assert_eq!(rig.engine(), ["play song 12.5"]);
    rig.probe.seen().play = Some(Play::Song { from: 3.0 });
    rig.press(Key::F7);
    assert_eq!(rig.engine(), ["play song 3"]);
}

#[test]
fn undo_and_redo_say_what_they_took_back() {
    let mut rig = Rig::new("undo");
    rig.touch("One");
    rig.press_with(Mods::CTRL, Key::Char('z'));
    assert_eq!((rig.title().as_str(), rig.app.message()), ("", Some("Taken back: Title")));
    rig.press_with(Mods::CTRL, Key::Char('z'));
    assert_eq!(rig.app.message(), Some("Nothing to take back."));
    rig.press_with(Mods::CTRL, Key::Char('y'));
    assert_eq!((rig.title().as_str(), rig.app.message()), ("One", Some("Done again: Title")));
    rig.press_with(Mods::CTRL, Key::Char('z'));
    rig.press_with(Mods::CTRL | Mods::SHIFT, Key::Char('Z'));
    assert_eq!((rig.title().as_str(), rig.app.message()), ("One", Some("Done again: Title")));
    rig.press_with(Mods::CTRL, Key::Char('y'));
    assert_eq!(rig.app.message(), Some("Nothing to bring again."));
    assert!(rig.probe.seen().keys.iter().all(|key| key.key != Key::Char('z')), "none of it reached the view");
}

#[test]
fn a_held_key_goes_on_undoing_but_does_not_start_the_song_again_and_again() {
    let mut rig = Rig::new("repeat");
    for title in ["One", "Two", "Three"] {
        rig.touch(title);
    }
    rig.engine();
    let held = |key, mods| [false, true, true].map(|repeat| KeyEvent { repeat, ..KeyEvent::press(key).with(mods) });
    held(Key::Char('z'), Mods::CTRL).iter().for_each(|event| rig.app.key(event));
    assert_eq!(rig.title(), "");
    held(Key::F5, Mods::NONE).iter().for_each(|event| rig.app.key(event));
    assert_eq!(rig.engine(), ["play song 0"]);
    assert_eq!(rig.probe.calls(), Vec::<String>::new(), "nor does the view get the repeats");
}

#[test]
fn a_view_that_takes_text_gets_the_programs_keys_too() {
    let mut rig = Rig::new("captures");
    rig.touch("One");
    rig.probe.seen().captures = true;
    rig.press(Key::F5);
    rig.press_with(Mods::CTRL, Key::Char('z'));
    assert_eq!(rig.probe.calls(), ["key F5", "up F5", "key z", "up z"]);
    assert_eq!((rig.title().as_str(), rig.engine()), ("One", Vec::new()));
}

#[test]
fn the_programs_keys_close_a_menu_and_do_what_they_always_do() {
    let mut rig = Rig::new("menus");
    (rig.probe.seen().captures, rig.probe.seen().menu) = (true, true);
    rig.press(Key::Down);
    assert_eq!(rig.probe.calls(), ["key Down", "up Down"], "the menu's own keys are the menu's");
    rig.press(Key::F5);
    assert_eq!((rig.probe.calls(), rig.engine()), (Vec::new(), vec!["play song 0".to_owned()]));
    assert!(!rig.probe.seen().captures);
}

#[test]
fn other_keys_go_to_the_view_and_so_do_function_keys_with_a_modifier() {
    let mut rig = Rig::new("others");
    rig.press(Key::Char('a'));
    rig.press_with(Mods::SHIFT, Key::F5);
    rig.press_with(Mods::ALT, Key::Char('z'));
    assert_eq!(rig.probe.calls(), ["key a", "up a", "key F5", "up F5", "key z", "up z"]);
    assert_eq!(rig.engine(), Vec::<String>::new());
}

#[test]
fn a_view_hears_a_key_come_up_only_if_it_heard_it_go_down() {
    let mut rig = Rig::new("ups");
    let samples = put(&mut rig.app, Which::Samples, "Samples");
    let note = KeyEvent::typed('q').at(Physical::KeyQ);
    rig.app.key(&note);
    rig.press(Key::F3);
    rig.app.key(&KeyEvent { down: false, ..note.clone() });
    assert_eq!(rig.probe.calls(), ["key q", "leave"], "the view ends its notes as it leaves");
    assert_eq!(samples.calls(), ["enter"], "neither F3 nor the note comes up in the new view");
    // The layout may make something else of a key by the time it comes up.
    rig.app.key(&note);
    rig.app.key(&KeyEvent { down: false, key: Key::Char('Q'), ..note });
    assert_eq!(samples.calls(), ["key q", "up Q"]);
}

#[test]
fn all_keys_come_up_when_the_keyboard_goes_elsewhere() {
    let mut rig = Rig::new("let-go");
    for (ch, place) in [('q', Physical::KeyQ), ('w', Physical::KeyW)] {
        rig.app.key(&KeyEvent::typed(ch).at(place));
        rig.app.key(&KeyEvent { repeat: true, ..KeyEvent::typed(ch).at(place) });
    }
    rig.probe.seen().keys.clear();
    rig.app.let_go();
    let mut ups: Vec<_> = rig.probe.seen().keys.iter().map(|key| (key.physical, key.down, key.repeat)).collect();
    ups.sort_by_key(|up| up.0.name());
    assert_eq!(ups, [(Physical::KeyQ, false, false), (Physical::KeyW, false, false)], "each of them once");
    rig.probe.calls();
    rig.app.let_go();
    rig.app.key(&KeyEvent { down: false, ..KeyEvent::typed('q').at(Physical::KeyQ) });
    assert_eq!(rig.probe.calls(), Vec::<String>::new(), "they are up");
}

#[test]
fn ctrl_n_and_ctrl_o_are_the_views_if_it_has_a_use_for_them() {
    let mut rig = Rig::new("offered");
    rig.touch("One");
    rig.probe.seen().takes_ctrl = true;
    for letter in ['n', 'o'] {
        rig.press_with(Mods::CTRL, Key::Char(letter));
        assert_eq!((rig.app.asks(), rig.app.in_front()), (None, Which::Pattern), "Ctrl+{letter}");
    }
    assert_eq!(rig.probe.calls(), ["key n", "up n", "key o", "up o"]);
    rig.probe.seen().takes_ctrl = false;
    rig.press_with(Mods::CTRL, Key::Char('o'));
    assert_eq!(rig.app.in_front(), Which::Files);
    rig.press(Key::F2);
    rig.press_with(Mods::CTRL, Key::Char('n'));
    assert_eq!(rig.app.asks(), Some(&hum_app::Intent::New));
    rig.press(Key::Esc);
    rig.probe.seen().takes_ctrl = true;
    rig.press_with(Mods::SHIFT, Key::F9);
    assert_eq!(rig.app.asks(), Some(&hum_app::Intent::New), "and this one always makes a new song");
}

#[test]
fn a_new_pattern_in_the_pattern_editor_is_not_a_new_song() {
    let mut app = hum_app::App::new(Box::new(hum_link::Fake::with_plugins()), common::settings("real"), common::folder("real").join("settings"));
    app.workspace().edit("Title", |song| Ok(song.title = "Precious".into())).unwrap();
    let before = app.workspace().song().patterns.len();
    app.key(&KeyEvent::press(Key::Char('n')).with(Mods::CTRL).at(Physical::KeyN));
    assert_eq!(app.asks(), None);
    assert_eq!(app.workspace().song().patterns.len(), before + 1);
    app.key(&KeyEvent::press(Key::F1));
    // The help finds what one types.
    "new ".chars().for_each(|letter| app.key(&KeyEvent::typed(letter)));
    let text = app.picture(None, 1600, 1000).dump_text();
    assert!(text.contains("New pattern") && text.contains("New song") && text.contains("Shift+F9"), "{text}");
    assert_eq!(text.matches("Ctrl+N").count(), 1, "it stands beside the new pattern only:\n{text}");
}

#[test]
fn the_help_screen_is_given_the_table_of_the_programs_keys() {
    let mut rig = Rig::new("help-table");
    rig.press(Key::F1);
    let text = rig.text();
    assert!(text.contains("Does what the test says"), "{text}");
    assert!(text.contains("Play the song from its start") && text.contains("Ctrl+Z"), "{text}");
}

#[test]
fn no_screen_promises_something_else_for_a_key_that_the_program_keeps() {
    use hum_ui::View;
    let views: [Box<dyn View>; 9] = [
        Box::new(hum_view_pattern::PatternView::new()),
        Box::new(hum_view_samples::SamplesView::new()),
        Box::new(hum_view_machines::MachinesView::new()),
        Box::new(hum_view_misc::InstrumentsView::new()),
        Box::new(hum_view_arrange::ArrangeView::new()),
        Box::new(hum_view_misc::SongView::new()),
        Box::new(hum_view_misc::SetupView::new(common::settings("clash"), "/dev/null/none".into())),
        Box::new(hum_view_misc::FilesView::new()),
        Box::new(hum_view_misc::MessagesView::new()),
    ];
    let kept = |key: &str| {
        let plain = key.strip_prefix("Shift+").unwrap_or(key);
        plain.strip_prefix('F').is_some_and(|number| number.parse::<u8>().is_ok())
            || ["Ctrl+S", "Ctrl+Z", "Ctrl+Y", "Ctrl+Q", "Ctrl+Shift+Z"].contains(&key)
    };
    let mut claims = Vec::new();
    for view in &views {
        for line in view.help() {
            let keys = line.keys.split([' ', ',']).filter(|key| kept(key));
            claims.extend(keys.map(|key| format!("{} {key}: {}", view.title(), line.what)));
        }
    }
    // These four do the same as everywhere, and the screens tell of them once more.
    let same = ["Pattern F6: Play the pattern", "Pattern F7: Play from the cursor", "Pattern F8: Stop"];
    assert_eq!(claims[..3], same);
    assert_eq!(claims[3..], ["Arrangement F11: Turn: time down, or to the right"]);
}
