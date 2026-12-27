//! When a frame is asked for, what is on it, and what happens when a view fails.

mod common;

use common::{put, Rig};
use hum_app::{App, Pump};
use hum_link::Point;
use hum_ops::Workspace;
use hum_screen::input::{Key, KeyEvent, MouseEvent};
use hum_screen::{Cells, Screen};
use hum_ui::{Session, Which};
use std::cell::Cell;
use std::rc::Rc;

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
        ("a level", |rig| drop(rig.fake().levels.insert(Point::Master, (0.5, 0.5)))),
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
fn a_message_asks_for_a_frame_when_it_dims() {
    let mut rig = at_rest("dims");
    rig.app.workspace().link();
    rig.press(Key::F6);
    rig.rest();
    let said = rig.now;
    let mut frames = Vec::new();
    while rig.now < said + 10.0 {
        if rig.turn() {
            frames.push(rig.now - said);
        }
    }
    assert_eq!(frames.len(), 1, "{frames:?}");
    assert!((3.9..4.1).contains(&frames[0]), "{frames:?}");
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

#[test]
fn the_app_works_with_the_screens_as_they_are() {
    let mut app = App::new(Box::new(hum_link::Fake::with_plugins()), Default::default(), common::folder("plain").join("settings"));
    let mut screen = Screen::new(1600, 1000);
    for (key, title) in [(Key::F2, "Pattern"), (Key::F4, "Machines"), (Key::F11, "Arrangement"), (Key::F12, "Song")] {
        app.key(&KeyEvent::press(key));
        assert!(app.tick(1.0));
        app.draw(&mut screen);
        assert!(screen.text_at(0, 0, 200).contains(title), "{}", screen.text_at(0, 0, 200));
    }
}
