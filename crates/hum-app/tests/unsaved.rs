//! Nothing that was changed is lost without a question.

mod common;

use common::{put, Rig};
use hum_app::{view_area, Intent};
use hum_link::{Fake, Point};
use hum_ops::Deed;
use hum_screen::input::{Key, Mods, MouseEvent};
use hum_screen::Screen;
use hum_ui::{Action, FileRequest, Which};
use std::path::Path;

/// A song with changes, which has a file or not.
fn changed(name: &str, file: Option<&str>) -> Rig {
    let mut rig = Rig::new(name);
    rig.touch("Precious");
    rig.app.workspace().path = file.map(Into::into);
    rig
}

fn open(path: &str) -> Vec<Action> {
    vec![Action::Chosen { request: FileRequest::OpenSong, path: path.into(), raw: None }]
}

fn new_song(rig: &mut Rig) {
    rig.press_with(Mods::CTRL, Key::Char('n'));
}

fn quit(rig: &mut Rig) {
    rig.press_with(Mods::CTRL, Key::Char('q'));
}

#[test]
fn without_changes_nobody_is_asked() {
    let mut rig = Rig::new("clean");
    new_song(&mut rig);
    assert_eq!(rig.deeds(), ["new"]);
    rig.view_asks(open("/a.hum"));
    rig.rest();
    assert_eq!((rig.deeds(), rig.title()), (vec!["open /a.hum".to_owned()], "a".to_owned()));
    quit(&mut rig);
    assert!(rig.app.wants_quit());
}

#[test]
fn the_song_named_on_the_command_line_is_opened_before_the_first_frame_is_long_gone() {
    let mut rig = Rig::new("command-line");
    rig.app.act(Action::Do(Deed::OpenSong("/a.hum".into())));
    rig.rest();
    assert_eq!((rig.deeds(), rig.title()), (vec!["open /a.hum".to_owned()], "a".to_owned()));
    rig.touch("Precious");
    rig.app.act(Action::Do(Deed::OpenSong("/b.hum".into())));
    assert_eq!(rig.app.asks(), Some(&Intent::Open("/b.hum".into())), "later it asks like everybody else");
}

#[test]
fn a_new_song_after_save_discard_and_cancel() {
    let mut rig = changed("new", Some("/song.hum"));
    new_song(&mut rig);
    assert_eq!(rig.app.asks(), Some(&Intent::New));
    assert_eq!(rig.deeds(), Vec::<String>::new());
    rig.press(Key::Char('c'));
    assert_eq!((rig.title().as_str(), rig.app.asks()), ("Precious", None));

    new_song(&mut rig);
    rig.press(Key::Esc);
    assert_eq!((rig.title().as_str(), rig.app.asks()), ("Precious", None), "Esc is cancel");

    new_song(&mut rig);
    rig.press(Key::Char('s'));
    rig.rest();
    assert_eq!((rig.deeds(), rig.title().as_str()), (vec!["save".to_owned(), "new".into()], ""));

    rig.touch("Not precious");
    new_song(&mut rig);
    rig.press(Key::Char('d'));
    assert_eq!((rig.deeds(), rig.title().as_str()), (vec!["new".to_owned()], ""));
}

#[test]
fn opening_a_song_after_save_discard_and_cancel() {
    let mut rig = changed("open", Some("/song.hum"));
    rig.view_asks(open("/a.hum"));
    assert_eq!(rig.app.asks(), Some(&Intent::Open("/a.hum".into())));
    rig.press(Key::Char('C'));
    rig.rest();
    assert_eq!((rig.deeds(), rig.title().as_str()), (vec![], "Precious"));

    rig.view_asks(open("/a.hum"));
    rig.press(Key::Char('S'));
    rig.rest();
    assert_eq!((rig.deeds(), rig.title().as_str()), (vec!["save".to_owned(), "open /a.hum".into()], "a"));

    rig.touch("Not precious");
    rig.view_asks(open("/b.hum"));
    rig.press(Key::Char('d'));
    rig.rest();
    assert_eq!((rig.deeds(), rig.title().as_str()), (vec!["open /b.hum".to_owned()], "b"));
}

#[test]
fn leaving_after_save_discard_and_cancel() {
    let mut rig = changed("quit", Some("/song.hum"));
    quit(&mut rig);
    assert_eq!((rig.app.asks(), rig.app.wants_quit()), (Some(&Intent::Quit), false));
    rig.press(Key::Char('c'));
    assert!(!rig.app.wants_quit());

    // By the button of the window it is the same.
    rig.app.leave();
    rig.app.leave();
    assert_eq!((rig.app.asks(), rig.app.wants_quit()), (Some(&Intent::Quit), false));
    rig.press(Key::Char('s'));
    assert!(!rig.app.wants_quit(), "not before it is saved");
    rig.rest();
    assert!(rig.app.wants_quit());
    assert_eq!(rig.deeds(), ["save"]);

    let mut rig = changed("quit-discard", None);
    rig.app.leave();
    rig.press(Key::Char('d'));
    assert!(rig.app.wants_quit());
    assert_eq!(rig.deeds(), Vec::<String>::new());
}

#[test]
fn saving_a_song_without_a_file_asks_where_and_then_goes_on() {
    let mut rig = changed("where", None);
    let files = put(&mut rig.app, Which::Files, "Files");
    quit(&mut rig);
    rig.press(Key::Char('s'));
    assert_eq!(rig.app.in_front(), Which::Files);
    files.then(|ctx| ctx.act(Action::Chosen { request: FileRequest::SaveSong, path: "/here.hum".into(), raw: None }));
    rig.press(Key::Enter);
    rig.rest();
    assert_eq!(rig.deeds(), ["save /here.hum"]);
    assert!(rig.app.wants_quit());
}

#[test]
fn who_leaves_the_files_without_a_choice_does_not_lose_the_song_later() {
    let mut rig = changed("where-back", None);
    let files = put(&mut rig.app, Which::Files, "Files");
    new_song(&mut rig);
    rig.press(Key::Char('s'));
    files.then(|ctx| ctx.act(Action::Back));
    rig.press(Key::Enter);
    assert_eq!((rig.app.in_front(), rig.title().as_str()), (Which::Pattern, "Precious"));
    // Saved another time, for no other reason than to save it.
    rig.view_asks(vec![Action::Chosen { request: FileRequest::SaveSong, path: "/here.hum".into(), raw: None }]);
    rig.rest();
    assert_eq!((rig.deeds(), rig.title().as_str()), (vec!["save /here.hum".to_owned()], "Precious"));
}

#[test]
fn a_song_that_could_not_be_saved_stays_open() {
    let mut rig = changed("full", Some("/full disk"));
    rig.app.set_perform(Box::new(|_, _, _| Err("The disk is full.".into())));
    quit(&mut rig);
    rig.press(Key::Char('s'));
    rig.rest();
    assert!(!rig.app.wants_quit());
    assert_eq!((rig.app.message(), rig.app.asks()), (Some("The disk is full."), None));
    assert_eq!(rig.title(), "Precious");
}

#[test]
fn a_save_that_did_not_save_everything_does_not_lead_on() {
    let mut rig = changed("half", Some("/song.hum"));
    rig.app.set_perform(Box::new(|_, _, _| Ok("Saved, more or less.".into())));
    quit(&mut rig);
    rig.press(Key::Char('s'));
    rig.rest();
    assert!(!rig.app.wants_quit(), "the song says it still has changes");
}

#[test]
fn a_view_that_asks_for_a_new_song_or_another_one_is_held_up_as_well() {
    let mut rig = changed("by-view", Some("/song.hum"));
    rig.view_asks(vec![Action::Do(Deed::NewSong), Action::Show(Which::Samples)]);
    assert_eq!(rig.app.asks(), Some(&Intent::New));
    assert_eq!(rig.app.in_front(), Which::Pattern, "what comes after waits for the answer");
    rig.press(Key::Esc);
    assert_eq!(rig.app.in_front(), Which::Pattern, "and is dropped with a cancel");
    rig.view_asks(vec![Action::Do(Deed::OpenSong("/a.hum".into())), Action::Show(Which::Samples)]);
    rig.press(Key::Char('d'));
    rig.rest();
    assert_eq!((rig.title().as_str(), rig.app.in_front()), ("a", Which::Samples));
}

#[test]
fn the_box_gets_all_keys_and_clicks_and_no_note_hangs_behind_it() {
    let mut rig = changed("box", None);
    let note = hum_screen::input::KeyEvent::typed('q');
    rig.app.key(&note);
    rig.probe.calls();
    rig.app.leave();
    assert_eq!(rig.probe.calls(), ["up q"], "a held note ends as the box opens");
    rig.text();
    rig.probe.calls();
    rig.press(Key::F5);
    rig.press(Key::Char('x'));
    rig.app.mouse(&MouseEvent::down(5, 100));
    rig.app.mouse(&MouseEvent::up(5, 100));
    rig.app.mouse(&MouseEvent::wheel(5, 100, 1.0));
    assert_eq!(rig.probe.calls(), Vec::<String>::new());
    assert_eq!(rig.engine(), Vec::<String>::new());
    assert!(rig.app.asks().is_some());
}

/// Records on a song without changes. Stopping gives a sample, or the words of why it did not.
fn recording(name: &str, frames: u64, stopped: Result<(), &'static str>) -> Rig {
    let mut rig = Rig::new(name);
    rig.fake().status.recording = Some((Point::Master, frames));
    let deeds = rig.deeds.clone();
    rig.app.set_perform(Box::new(move |ws, deed, _| {
        deeds.borrow_mut().push(common::name_of(&deed));
        match deed {
            Deed::RecordStop => {
                ws.link().as_any().downcast_mut::<Fake>().unwrap().status.recording = None;
                stopped?;
                ws.edit("Record", |song| Ok(song.title = "With the take".into()))?;
            }
            Deed::NewSong => ws.replace(hum_song::Song::new(), None),
            Deed::OpenSong(path) => ws.replace(hum_song::Song::new(), Some(path)),
            _ => {}
        }
        Ok("Done.".into())
    }));
    rig
}

#[test]
fn a_take_that_is_being_recorded_is_part_of_the_song_before_anybody_leaves_it() {
    for (intent, action) in [
        (Intent::Quit, Action::Quit),
        (Intent::New, Action::Do(Deed::NewSong)),
        (Intent::Open("/a.hum".into()), open("/a.hum").remove(0)),
    ] {
        let mut rig = recording("take", 1000, Ok(()));
        rig.view_asks(vec![action]);
        rig.rest();
        assert_eq!(rig.deeds(), ["stop recording"], "{intent:?}");
        assert_eq!((rig.app.asks(), rig.app.wants_quit()), (Some(&intent), false));
        assert_eq!(rig.title(), "With the take");
    }
}

#[test]
fn a_take_that_fails_is_told_of_and_nobody_is_held_for_ever() {
    let mut rig = recording("take-lost", 1000, Err("The recording failed: the disk is full."));
    quit(&mut rig);
    assert_eq!((rig.app.message(), rig.app.asks()), (Some("The recording failed: the disk is full."), None));
    assert!(!rig.app.wants_quit(), "that has to be read first");
    quit(&mut rig);
    assert!(rig.app.wants_quit());

    let mut rig = recording("take-empty", 0, Err("The recording is empty."));
    quit(&mut rig);
    assert!(rig.app.wants_quit(), "nothing is lost with it");
    assert_eq!(rig.deeds(), ["stop recording"]);
}

#[test]
fn the_answers_can_be_clicked_at_any_size() {
    for (width, height) in [(1600, 1000), (320, 200), (160, 80)] {
        for (word, left) in [("S  Save", false), ("D  Discard", true), ("C  Cancel", false)] {
            let mut rig = changed("clicks", None);
            rig.app.leave();
            let mut screen = Screen::new(width, height);
            rig.app.draw(&mut screen);
            let at = screen.find(word).unwrap_or_else(|| panic!("{word} is shown at {width} by {height}:\n{}", screen.dump_text()));
            let (x, y) = screen.rect_of(hum_screen::Cells::new(at.0, at.1, 1, 1)).center();
            rig.app.mouse(&MouseEvent::down(x, y));
            assert_eq!(rig.app.asks(), None, "{word} at {width} by {height}");
            assert_eq!(rig.app.wants_quit(), left, "{word}");
            assert_eq!(rig.app.in_front(), if word == "S  Save" { Which::Files } else { Which::Pattern });
        }
    }
}

#[test]
fn the_box_says_which_song_and_shows_its_keys() {
    let mut rig = changed("words", None);
    rig.app.leave();
    let text = rig.text();
    for words in ["Precious was changed since it was saved.", "Save it before leaving?", "S  Save", "D  Discard", "C  Cancel"] {
        assert!(text.contains(words), "{words} in\n{text}");
    }
}

#[test]
fn ctrl_s_saves_where_the_song_is_or_asks_where() {
    let mut rig = changed("save", None);
    rig.press_with(Mods::CTRL, Key::Char('s'));
    assert_eq!((rig.app.in_front(), rig.deeds()), (Which::Files, vec![]));
    rig.press(Key::F2);
    rig.app.workspace().path = Some("/song.hum".into());
    rig.press_with(Mods::CTRL, Key::Char('s'));
    rig.rest();
    assert_eq!((rig.app.in_front(), rig.deeds()), (Which::Pattern, vec!["save".to_owned()]));
}

#[test]
fn songs_opened_and_saved_go_to_the_top_of_the_recent_ones() {
    let mut rig = Rig::new("recent");
    for path in ["/a.hum", "/b.hum", "/missing.hum", "/a.hum"] {
        rig.view_asks(open(path));
        rig.rest();
    }
    rig.view_asks(vec![Action::Chosen { request: FileRequest::SaveSong, path: "/c.hum".into(), raw: None }]);
    rig.rest();
    let recent: Vec<_> = rig.app.settings().recent.iter().map(|path| path.as_path()).collect();
    assert_eq!(recent, ["/c.hum", "/a.hum", "/b.hum"].map(Path::new), "the latest first, none twice, none that failed");
}

#[test]
fn another_song_starts_at_its_beginning_and_quiet() {
    let mut rig = Rig::new("another");
    rig.app.session().octave = 6;
    rig.app.session().beat = 32.0;
    rig.app.session().record = true;
    rig.press(Key::F5);
    rig.engine();
    rig.view_asks(open("/a.hum"));
    rig.rest();
    assert_eq!(rig.engine(), ["stop", "seek 0"]);
    let session = rig.app.session();
    assert_eq!((session.octave, session.beat, session.record), (6, 0.0, false));
}

#[test]
fn the_title_bar_shows_the_song_and_a_mark_for_changes() {
    let mut rig = Rig::new("title");
    assert_eq!(rig.app.title(), "Hum - Untitled");
    rig.touch("Dub One");
    assert_eq!(rig.app.title(), "Hum - Dub One *");
    rig.app.workspace().replace(hum_song::Song::new(), Some("/songs/steppers.hum".into()));
    assert_eq!(rig.app.title(), "Hum - steppers");
}

#[test]
fn the_area_of_a_view_is_all_but_the_first_and_last_row() {
    let area = |rows| view_area(hum_screen::Cells::new(0, 0, 80, rows));
    assert_eq!((area(25).row, area(25).rows), (1, 23));
    assert_eq!((area(2).rows, area(1).rows, area(0).rows), (0, 0, 0));
}

#[test]
fn the_folder_of_a_file_that_was_chosen_is_where_the_next_run_looks_first() {
    let home = common::folder("folders");
    let [first, second] = ["first", "second"].map(|name| home.join(name));
    for folder in [&first, &second] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(second.join("steppers.hum"), "a song").unwrap();
    let file = home.join("settings");
    let settings = hum_view_misc::Settings { folders: vec![second.clone(), first.clone()], ..Default::default() };
    let start = |settings| {
        let mut app = hum_app::App::new(Box::new(hum_link::Fake::with_plugins()), settings, file.clone());
        app.set_perform(Box::new(|ws, deed, _| match deed {
            Deed::OpenSong(path) => Ok(ws.replace(hum_song::Song::new(), Some(path))).map(|()| "Opened.".into()),
            _ => Err("not this".into()),
        }));
        app
    };
    let mut app = start(settings);
    app.key(&hum_screen::input::KeyEvent::press(Key::F9));
    let shown = |app: &mut hum_app::App| {
        // It reads the folder over the first frames.
        for now in 1..20 {
            app.tick(f64::from(now) / 10.0);
            app.picture(None, 1600, 1000);
        }
        app.picture(None, 1600, 1000).dump_text()
    };
    assert!(shown(&mut app).contains("steppers.hum"), "{}", shown(&mut app));
    app.act(Action::Chosen { request: FileRequest::OpenSong, path: second.join("steppers.hum"), raw: None });
    for now in 30..40 {
        app.tick(f64::from(now));
    }
    let kept = hum_view_misc::Settings::load(&file);
    assert_eq!(kept.recent, [second.join("steppers.hum")]);
    assert_eq!(kept.folders, [second, first]);
}
