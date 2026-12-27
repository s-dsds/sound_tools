//! What every screen has to stand.

use crate::common::*;
use hum_link::Status;
use hum_screen::input::{Key, KeyEvent, Mods, MouseEvent};
use hum_screen::{Cells, Font, Screen, Theme};
use hum_song::Song;
use hum_ui::{FileRequest, Harness, HelpLine, Session, View};
use hum_view_misc::*;
use std::time::Instant;

fn files(folder: &Folder) -> FilesView {
    for name in ["a.wav", "b.wav", "text"] {
        folder.file(name, &wav(3000));
    }
    let mut view = FilesView::new();
    view.ask(FileRequest::ImportSound { raw: true, replace: None, place: None }, Some(folder.path()));
    view
}

fn setup(folder: &Folder) -> SetupView {
    let plugin_folders = vec![folder.dir("plugins")];
    SetupView::new(Settings { plugin_folders, ..Settings::default() }, folder.path().join("settings"))
}

fn help() -> HelpView {
    let mut view = HelpView::new();
    view.set("Setup", (0..90).map(|i| HelpLine::new("Group", "Ctrl+X", &format!("Command {i}"))).collect(), vec![]);
    view
}

fn messages() -> MessagesView {
    let mut view = MessagesView::new();
    (0..200).for_each(|i| view.push(i as f64, &format!("Something was said, number {i}")));
    view
}

const KEYS: [Key; 26] = [
    Key::Enter, Key::Tab, Key::Space, Key::Backspace, Key::Insert, Key::Delete, Key::Home, Key::End, Key::PageUp, Key::PageDown,
    Key::Up, Key::Down, Key::Left, Key::Right, Key::F1, Key::F2, Key::F5, Key::F12, Key::Unidentified, Key::Char('+'),
    Key::Char('-'), Key::Down, Key::Down, Key::Enter, Key::Tab, Key::Enter,
];

/// Every kind of key, with menus and questions opened on the way, on a screen of any size.
fn bang<V: View>(view: V, width: i32, height: i32, song: Song, but: &[char]) {
    let mut h = Harness::sized(view, width, height).with_song(song);
    let readable = |h: &Harness<V>| {
        let text = h.screen.dump_text();
        let missing = text.chars().find(|ch| *ch != '\n' && !h.screen.font().has(*ch));
        assert_eq!(missing, None, "the font has no such character\n{text}");
    };
    for font in [Font::Tall, Font::Dense] {
        h.screen.set_font(font);
        h.draw();
        for mods in [Mods::NONE, Mods::CTRL, Mods::ALT, Mods::SHIFT] {
            for key in KEYS.into_iter().filter(|key| *key != Key::Insert || but.is_empty()) {
                h.key(KeyEvent::press(key).with(mods));
                h.draw();
                h.key(KeyEvent { down: false, ..KeyEvent::press(key).with(mods) });
            }
            for ch in "azhbn19 ".chars().filter(|ch| !but.contains(ch)) {
                h.key(KeyEvent::typed(ch).with(mods));
                h.draw();
            }
            readable(&h);
            h.press(Key::Esc);
        }
        for (x, y) in [(0, 0), (width / 3, height / 2), (width - 1, height - 1), (width * 3 / 4, height / 4)] {
            for event in [MouseEvent::down(x, y), MouseEvent::moved(x / 2, y / 2), MouseEvent::up(x, y), MouseEvent::wheel(x, y, -1.0)] {
                h.mouse(event);
                h.draw();
            }
            h.right_click(x / 8, y / 16);
            h.draw();
        }
    }
}

#[test]
fn no_screen_breaks_on_any_key_at_any_size_with_an_empty_or_a_full_song() {
    for (width, height, songs) in [(160, 80, vec![Song::new(), band()]), (8, 16, vec![band()]), (900, 500, vec![band()])] {
        for song in songs {
            let folder = Folder::new("bang");
            // Without the key that makes folders: it may be anywhere by then.
            bang(files(&folder), width, height, song.clone(), &['n']);
            bang(setup(&folder), width, height, song.clone(), &[]);
            bang(SongView::new(), width, height, song.clone(), &[]);
            bang(InstrumentsView::new(), width, height, song.clone(), &[]);
            bang(help(), width, height, song.clone(), &[]);
            bang(messages(), width, height, song, &[]);
        }
    }
}

/// Milliseconds the fastest of many rounds takes: the others were held up by something else on the machine.
fn fastest(mut round: impl FnMut()) -> f64 {
    let time = |_| {
        let start = Instant::now();
        round();
        start.elapsed().as_secs_f64() * 1000.0
    };
    (0..30).map(time).fold(f64::MAX, f64::min)
}

/// The same for filling the screen with text once, the least any screen can do. A busy machine slows both down.
fn one_screen_of_text() -> f64 {
    let mut screen = Screen::new(1600, 1000);
    let line = "Hum ".repeat(50);
    fastest(|| (0..62).for_each(|row| _ = screen.print(0, row, &line, Theme::AMBER.text, Theme::AMBER.panel)))
}

fn time<V: View>(name: &str, view: V) {
    let mut h = Harness::new(view).with_song(band());
    settle(&mut h);
    let (least, each) = (one_screen_of_text(), fastest(|| _ = h.draw()));
    println!("{name}: {each:.2} ms a frame, {:.1} times a screen of text ({least:.2} ms)", each / least);
    // Generous: on a machine full of compilers both numbers jump about. What is printed counts.
    assert!(each < least * 40.0, "{name} takes {each:.2} ms, and a screen of text only {least:.2}");
}

#[test]
fn a_frame_of_each_screen_costs_a_few_screens_of_text() {
    let folder = Folder::new("time");
    time("files", files(&folder));
    time("setup", setup(&folder));
    time("song", SongView::new());
    time("instruments", InstrumentsView::new());
    time("help", help());
    time("messages", messages());
    let mut screen = Screen::new(1600, 1000);
    let (song, status, session) = (band(), Status::default(), Session::default());
    let top = Top { view: "Song", song: &song, name: &song.title, dirty: true, status: &status, session: &session, level: (0.1, 0.1) };
    let line = fastest(|| drop(top_line(&mut screen, &Theme::AMBER, Cells::new(0, 0, 200, 1), &top)));
    println!("top line: {line:.3} ms");
}

#[test]
fn every_screen_has_a_title_and_a_help_table_without_empty_places() {
    let folder = Folder::new("help");
    let views: [Box<dyn View>; 6] = [
        Box::new(files(&folder)),
        Box::new(setup(&folder)),
        Box::new(SongView::new()),
        Box::new(InstrumentsView::new()),
        Box::new(help()),
        Box::new(messages()),
    ];
    for view in &views {
        let help = view.help();
        assert!(!view.title().is_empty() && help.len() >= 4);
        for line in &help {
            assert!(!line.group.is_empty() && !line.keys.is_empty() && !line.what.is_empty(), "{line:?}");
        }
        for (i, line) in help.iter().enumerate() {
            assert!(!help[..i].iter().any(|other| other == line), "{} twice in {}", line.what, view.title());
        }
    }
}
