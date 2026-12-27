//! When a frame is asked for, what is on it, and what happens when a view fails.

mod common;

use common::{put, Rig};
use hum_app::{App, Pump};
use hum_link::Point;
use hum_ops::Workspace;
use hum_screen::input::{Key, KeyEvent, MouseButton, MouseEvent, MouseKind};
use hum_screen::{Cells, Screen};
use hum_ui::{Action, Session, Which};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc;

/// Lets one frame go by, so that nothing waits to be drawn.
fn at_rest(name: &str) -> Rig {
    let mut rig = Rig::new(name);
    rig.rest();
    rig
}

#[test]
fn nothing_is_drawn_while_nothing_happens() {
    let mut rig = Rig::new("idle");
    assert!(rig.turn(), "the first frame");
    let drawn = (0..100).filter(|_| rig.turn()).count();
    assert_eq!(drawn, 0);
}

#[test]
fn input_and_changes_of_the_song_and_the_session_ask_for_one_frame() {
    let mut rig = at_rest("changes");
    let steps: [(&str, fn(&mut Rig)); 7] = [
        ("a key", |rig| rig.app.key(&KeyEvent::typed('a'))),
        ("a key that comes up", |rig| rig.app.key(&KeyEvent { down: false, ..KeyEvent::typed('a') })),
        ("the mouse", |rig| rig.app.mouse(&MouseEvent::moved(40, 40))),
        ("an edit from outside", |rig| rig.touch("One")),
        ("the session", |rig| rig.app.session().octave = 7),
        ("a jump while stopped", |rig| rig.fake().status.beat = 16.0),
        ("a level", |rig| rig.fake().levels = [(Point::Master, (0.5, 0.5))].into()),
    ];
    for (what, step) in steps {
        step(&mut rig);
        assert!(rig.turn(), "{what}");
        if what == "a level" {
            assert!(!rig.turn(), "it stays the same");
        } else {
            assert!(!rig.turn(), "one frame is enough for {what}");
        }
    }
}

#[test]
fn a_playing_song_and_a_lively_view_ask_for_every_frame() {
    let mut rig = at_rest("lively");
    rig.probe.seen().lively = true;
    assert!((0..5).all(|_| rig.turn()));
    rig.probe.seen().lively = false;
    rig.rest();
    rig.press(Key::F5);
    assert!((0..5).all(|_| rig.turn()));
    rig.press(Key::F8);
    rig.rest();
    assert!(!rig.turn());
}

#[test]
fn the_load_of_the_sound_thread_is_worth_a_frame_a_second_at_most() {
    let mut rig = at_rest("load");
    let frames = |rig: &mut Rig, seconds: f64| {
        let until = rig.now + seconds;
        let mut frames = 0;
        while rig.now < until {
            rig.fake().status.load = if rig.fake().status.load > 0.05 { 0.02 } else { 0.08 };
            frames += u32::from(rig.turn());
        }
        frames
    };
    let drawn = frames(&mut rig, 5.0);
    assert!((3..=5).contains(&drawn), "{drawn} frames in five seconds");
}

#[test]
fn a_message_asks_for_frames_while_it_dims_and_not_before_or_after() {
    let mut rig = at_rest("dims");
    rig.press(Key::F6);
    rig.rest();
    let said = rig.now;
    let mut frames = Vec::new();
    while rig.now < said + 10.0 {
        if rig.turn() {
            frames.push(rig.now - said);
        }
    }
    assert!((3.9..4.1).contains(&frames[0]), "it starts at {}", frames[0]);
    let last = frames[frames.len() - 1];
    assert!((5.45..5.6).contains(&last), "it ends at {last}");
    assert!(frames.len() > 80, "{} frames", frames.len());
}

#[test]
fn an_old_message_leaves_the_last_line_and_one_frame_takes_it_away() {
    let mut rig = at_rest("old");
    rig.press(Key::F6);
    rig.rest();
    assert!(rig.text().contains("There is no pattern to play."));
    let said = rig.now;
    while rig.now < said + 14.0 {
        rig.turn();
    }
    assert!(rig.text().contains("There is no pattern to play."), "long enough to read it");
    rig.rest();
    let frames = (0..200).filter(|_| rig.turn()).count();
    assert_eq!(frames, 1);
    assert!(!rig.text().contains("There is no pattern to play."));
    assert!(rig.text().contains("F12 Song"), "the hint has its room again");
}

#[test]
fn the_top_line_names_a_song_without_a_title_by_its_file() {
    let mut rig = Rig::new("named-by-file");
    assert!(rig.text().contains("HUM  Untitled"), "{}", rig.text());
    rig.app.workspace().path = Some("/songs/first.hum".into());
    assert!(rig.text().contains("HUM  first"), "{}", rig.text());
}

#[test]
fn a_view_that_says_the_same_in_every_frame_does_not_keep_the_program_busy() {
    let mut rig = at_rest("chatty");
    rig.probe.seen().at_draw = Some(|ctx| ctx.say("I have no pattern."));
    rig.press(Key::Enter);
    rig.rest();
    assert_eq!(rig.app.message(), Some("I have no pattern."));
}

#[test]
fn the_view_gets_its_area_at_any_size_and_the_same_with_the_mouse() {
    let mut rig = Rig::new("sizes");
    for (width, height, area) in [
        (1600, 1000, Cells::new(0, 1, 200, 60)),
        (1920, 1080, Cells::new(0, 1, 240, 65)),
        (645, 407, Cells::new(0, 1, 80, 23)),
        (160, 80, Cells::new(0, 1, 20, 3)),
    ] {
        let mut screen = Screen::new(width, height);
        rig.app.draw(&mut screen);
        assert_eq!(rig.probe.seen().area, Some(area), "at {width} by {height}");
        assert_eq!(screen.find("Probe shows"), Some((0, 1)));
        rig.app.mouse(&MouseEvent::moved(3, 20));
        assert_eq!(rig.probe.seen().mouse_area, Some(area), "at {width} by {height}");
    }
}

#[test]
fn the_marks_in_the_top_line_are_switched_and_turned_with_the_mouse() {
    let mut rig = Rig::new("top-line");
    let mut screen = Screen::new(1600, 1000);
    rig.app.draw(&mut screen);
    let on = |word: &str| screen.find(word).map(|(col, row)| (col * 8 + 4, row * 16 + 8)).unwrap();
    let (follow, record) = (rig.app.session().follow, rig.app.session().record);
    let click = |rig: &mut Rig, (x, y)| {
        rig.app.mouse(&MouseEvent::down(x, y));
        rig.app.mouse(&MouseEvent { kind: MouseKind::Up(MouseButton::Left), ..MouseEvent::moved(x, y) });
    };
    click(&mut rig, on("Follow"));
    click(&mut rig, on("● Rec"));
    assert_eq!((rig.app.session().follow, rig.app.session().record), (!follow, !record));
    let turn = |rig: &mut Rig, (x, y), by| {
        rig.app.mouse(&MouseEvent { kind: MouseKind::Wheel { x: 0.0, y: by }, ..MouseEvent::moved(x, y) });
    };
    let (octave, step) = (rig.app.session().octave, rig.app.session().step);
    turn(&mut rig, on("Octave"), 1.0);
    turn(&mut rig, on("Step"), 1.0);
    assert_eq!((rig.app.session().octave, rig.app.session().step), (octave + 1, step + 1));
    turn(&mut rig, on("Octave"), -1.0);
    (0..200).for_each(|_| turn(&mut rig, on("Step"), -1.0));
    assert_eq!((rig.app.session().octave, rig.app.session().step), (octave, 0));
    click(&mut rig, on("Instrument"));
    assert_eq!(rig.app.in_front(), Which::Instruments);
}

#[test]
fn no_size_is_too_small_for_any_screen_or_the_box() {
    let mut rig = Rig::new("tiny");
    rig.touch("One");
    let screens = [Key::F2, Key::F3, Key::F4, Key::F4, Key::F9, Key::F11, Key::F11, Key::F12, Key::F12, Key::F1, Key::F1];
    for (width, height) in [(160, 80), (0, 0), (1, 1), (8, 16), (16, 32), (30, 48), (2000, 10), (10, 2000)] {
        for key in screens {
            rig.press(key);
            rig.app.draw(&mut Screen::new(width, height));
            rig.app.mouse(&MouseEvent::down(5, 5));
            rig.app.mouse(&MouseEvent::up(5, 5));
        }
        rig.press(Key::F2);
        rig.app.leave();
        rig.app.draw(&mut Screen::new(width, height));
        rig.press(Key::Esc);
        assert_eq!(rig.app.asks(), None);
    }
    assert_eq!(rig.app.message(), None, "no view failed");
}

#[test]
fn a_view_cannot_draw_over_the_lines_around_it() {
    let mut rig = Rig::new("clip");
    rig.probe.seen().at_draw = None;
    let mut screen = Screen::new(320, 160);
    rig.app.draw(&mut screen);
    assert!(!screen.text_at(0, 0, 40).contains('.'), "{}", screen.dump_text());
    assert!(screen.text_at(0, 1, 40).contains("Probe shows"));
    assert!(screen.text_at(0, 8, 40).starts_with("...."));
}

#[test]
fn a_view_that_panics_is_started_anew_and_the_song_is_whole() {
    let mut rig = Rig::new("panic");
    rig.touch("Precious");
    rig.app.key(&KeyEvent::typed('q'));
    rig.engine();
    rig.probe.then(|ctx| {
        ctx.say("This was asked for before it broke");
        let _ = ctx.edit::<()>("Half done", |song| {
            song.title = "Broken".into();
            panic!("index out of bounds");
        });
    });
    let made = rig.probe.seen().made;
    rig.app.key(&KeyEvent::press(Key::Enter));
    assert_eq!(rig.probe.seen().made, made + 1);
    assert_eq!(rig.title(), "Precious");
    assert_eq!(rig.app.workspace().undo_label(), Some("Title"));
    assert_eq!(rig.app.message(), Some("The Pattern screen failed and was started anew: index out of bounds"));
    assert_eq!(rig.engine(), ["hush"], "the note it was holding does not hang");
    rig.probe.calls();
    rig.press(Key::Char('a'));
    assert_eq!(rig.probe.calls(), ["key a", "up a"], "and it goes on");
}

#[test]
fn a_view_that_always_fails_to_draw_is_left_alone_until_a_key_is_pressed() {
    let mut rig = at_rest("broken");
    rig.probe.seen().at_draw = Some(|_| panic!("division by zero"));
    rig.press(Key::Char('a'));
    rig.rest();
    rig.probe.calls();
    let text = rig.text();
    assert!(text.contains("division by zero") && text.contains("Press a key to try again"), "{text}");
    assert_eq!(rig.probe.calls(), Vec::<String>::new(), "it is not even tried");
    rig.probe.seen().at_draw = None;
    rig.press(Key::Char('a'));
    assert!(rig.text().contains("Probe shows"));
}

#[test]
fn every_call_into_a_view_may_fail() {
    let mut rig = Rig::new("all-calls");
    let samples = put(&mut rig.app, Which::Samples, "Samples");
    samples.seen().at_enter = Some(|_| panic!("in enter"));
    rig.press(Key::F3);
    assert_eq!(rig.app.in_front(), Which::Samples);
    assert_eq!(rig.app.message(), Some("The Samples screen failed and was started anew: in enter"));
    rig.rest();
    assert!(rig.text().contains("Samples shows"));
}

/// Counts its turns and changes the song in the third.
struct Counter(Rc<Cell<u32>>);

impl Pump for Counter {
    fn pump(&mut self, ws: &mut Workspace, session: &mut Session) -> bool {
        self.0.set(self.0.get() + 1);
        match self.0.get() {
            3 => ws.edit("From outside", |song| Ok(song.title = "Pumped".into())).unwrap(),
            5 => session.octave = 2,
            7 => return true,
            9 => panic!("the connection is gone"),
            _ => {}
        }
        false
    }
}

#[test]
fn a_pump_gets_a_turn_in_every_tick_and_what_it_changes_is_drawn() {
    let mut rig = at_rest("pump");
    let turns = Rc::new(Cell::new(0));
    rig.app.add_pump(Box::new(Counter(turns.clone())));
    let drawn: Vec<bool> = (0..8).map(|_| rig.turn()).collect();
    assert_eq!(drawn, [false, false, true, false, true, false, true, false]);
    assert_eq!(rig.title(), "Pumped");
    rig.turn();
    assert!(rig.app.message().unwrap().contains("the connection is gone"));
    rig.rest();
    assert_eq!(turns.get(), 9, "one that fails gets no more turns");
}

/// What comes in on another thread, as a socket would bring it, with a channel for the answer.
type Call = (&'static str, mpsc::Sender<String>);

struct Desk(mpsc::Receiver<Call>);

impl Pump for Desk {
    fn turn(&mut self, app: &mut App) -> bool {
        for (call, answer) in self.0.try_iter() {
            let _ = answer.send(match call {
                "look" => app.picture(None, 640, 400).dump_text(),
                "machines" => app.picture(Some(Which::Machines), 640, 400).dump_text(),
                title => {
                    app.workspace().edit("Title", |song| Ok(song.title = title.into())).unwrap();
                    app.act(Action::Say("An assistant named the song.".into()));
                    app.title()
                }
            });
        }
        false
    }
}

#[test]
fn a_call_from_another_thread_is_answered_between_two_frames() {
    let mut rig = at_rest("desk");
    let (calls, desk) = mpsc::channel();
    rig.app.add_pump(Box::new(Desk(desk)));
    let caller = std::thread::spawn(move || {
        ["Dub One", "look", "machines"].map(|call| {
            let (answer, answered) = mpsc::channel();
            calls.send((call, answer)).unwrap();
            answered.recv().unwrap()
        })
    });
    while !caller.is_finished() {
        rig.turn();
    }
    let [title, look, machines] = caller.join().unwrap();
    assert_eq!((title.as_str(), rig.app.message()), ("Hum - Dub One *", Some("An assistant named the song.")));
    assert!(look.contains("Probe shows Dub One"), "{look}");
    assert!(!machines.contains("Probe") && machines.contains("Machines"), "{machines}");
}

#[test]
fn a_picture_changes_nothing_in_the_window() {
    let mut rig = at_rest("picture");
    let samples = put(&mut rig.app, Which::Samples, "Samples");
    samples.seen().at_draw = Some(|ctx| ctx.show(Which::Messages));
    let window = rig.probe.seen().area;
    rig.app.key(&KeyEvent::typed('q'));
    rig.rest();
    rig.probe.calls();
    let picture = rig.app.picture(Some(Which::Samples), 400, 160);
    assert_eq!((picture.width(), picture.height()), (400, 160));
    assert!(picture.find("Samples shows").is_some(), "{}", picture.dump_text());
    assert!(!picture.to_png().is_empty());
    assert_eq!(samples.calls(), ["draw"], "it is not entered, and not left");
    assert_eq!((rig.app.in_front(), rig.probe.calls()), (Which::Pattern, vec![]), "nor does what it wants happen");
    rig.app.mouse(&MouseEvent::moved(1590, 500));
    assert_eq!(rig.probe.seen().mouse_area, window, "the mouse still means the window");
    rig.probe.calls();
    rig.app.key(&KeyEvent { down: false, ..KeyEvent::typed('q') });
    assert_eq!(rig.probe.calls(), ["up q"], "the key that is held is still held");
}

#[test]
fn a_picture_of_what_is_in_front_shows_the_box_and_of_another_screen_does_not() {
    let mut rig = at_rest("picture-box");
    rig.touch("One");
    rig.app.leave();
    assert!(rig.app.picture(None, 800, 480).find("Unsaved changes").is_some());
    assert!(rig.app.picture(Some(Which::Machines), 800, 480).find("Unsaved changes").is_none());
    assert!(rig.app.asks().is_some());
}

#[test]
fn a_picture_of_a_screen_that_fails_leaves_the_one_in_front_alone() {
    let mut rig = at_rest("picture-fails");
    let samples = put(&mut rig.app, Which::Samples, "Samples");
    samples.seen().at_draw = Some(|_| panic!("no wave"));
    rig.app.picture(Some(Which::Samples), 800, 480);
    rig.app.picture(Some(Which::Samples), 800, 480);
    assert_eq!(rig.app.message(), Some("The Samples screen failed and was started anew: no wave"));
    rig.rest();
    assert!(rig.text().contains("Probe shows"));
}

#[test]
fn the_app_works_with_the_screens_as_they_are() {
    let mut app = App::new(Box::new(hum_link::Fake::with_plugins()), common::settings("plain"), common::folder("plain").join("settings"));
    let mut screen = Screen::new(1600, 1000);
    for (key, title) in [(Key::F2, "Pattern"), (Key::F4, "Machines"), (Key::F11, "Arrangement"), (Key::F12, "Song")] {
        app.key(&KeyEvent::press(key));
        assert!(app.tick(1.0));
        app.draw(&mut screen);
        assert!(screen.text_at(0, 0, 200).contains(title), "{}", screen.text_at(0, 0, 200));
    }
}
