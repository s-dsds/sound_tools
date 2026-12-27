//! What every screen has to stand.

use crate::common::*;
use hum_link::Status;
use hum_screen::input::{Key, KeyEvent, Mods, MouseEvent};
use hum_screen::{Cells, Font, Theme};
use hum_song::Song;
use hum_ui::{FileRequest, Harness, HelpLine, View};
use hum_view_misc::*;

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

/// Seconds this thread has had a processor: on a busy machine the clock on the wall says nothing.
fn worked() -> f64 {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    text.split(' ').next().and_then(|time| time.parse::<f64>().ok()).unwrap_or(0.0) / 1e9
}

fn time<V: View>(name: &str, view: V) {
    let mut h = Harness::new(view).with_song(band());
    settle(&mut h);
    let start = worked();
    for _ in 0..50 {
        h.draw();
    }
    let each = (worked() - start) * 1000.0 / 50.0;
    println!("{name}: {each:.2} ms a frame");
    if !cfg!(debug_assertions) {
        assert!(each < 3.0, "{name} takes {each:.2} ms");
    }
}

#[test]
fn a_frame_of_each_screen_takes_little_time() {
    let folder = Folder::new("time");
    time("files", files(&folder));
    time("setup", setup(&folder));
    time("song", SongView::new());
    time("instruments", InstrumentsView::new());
    time("help", help());
    time("messages", messages());
    let mut h = Harness::new(messages());
    let (song, status, session) = (band(), Status::default(), h.session.clone());
    let start = worked();
    for _ in 0..100 {
        let top = Top { view: "Song", song: &song, dirty: true, status: &status, session: &session, level: (0.1, 0.1) };
        top_line(&mut h.screen, &Theme::AMBER, Cells::new(0, 0, 200, 1), &top);
    }
    println!("top line: {:.3} ms", (worked() - start) * 10.0);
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
