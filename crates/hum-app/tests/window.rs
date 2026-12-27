//! The real window, on a hidden X server. Without one these tests do nothing and say so: they never open a window
//! on a display they were not told is theirs (HUM_TEST_DISPLAY, which has to be the same as DISPLAY).
#![cfg(target_os = "linux")]

mod common;

use common::Rig;
use hum_app::window::{run, Frame, Options};
use hum_screen::input::{Key, MouseKind, Physical};
use hum_screen::Screen;
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, InputFocus, BUTTON_PRESS_EVENT,
    BUTTON_RELEASE_EVENT, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

/// One keyboard and one pointer for all: the tests take turns.
static TURN: Mutex<()> = Mutex::new(());

fn hidden_display() -> Option<MutexGuard<'static, ()>> {
    let (ours, display) = (std::env::var("HUM_TEST_DISPLAY").ok(), std::env::var("DISPLAY").ok());
    if ours.is_none() || ours != display {
        eprintln!("skipped: HUM_TEST_DISPLAY does not name the display to use");
        return None;
    }
    Some(TURN.lock().unwrap_or_else(PoisonError::into_inner))
}

/// The other side of the screen: a user with a keyboard, a mouse and a window manager, on a thread of its own.
struct User {
    conn: RustConnection,
    root: u32,
    outer: u32,
    inner: u32,
    frames: Arc<Mutex<Vec<Frame>>>,
}

impl User {
    fn wait(&self, millis: u64) {
        std::thread::sleep(Duration::from_millis(millis));
    }

    fn fake(&self, kind: u8, detail: u8, x: i16, y: i16) {
        self.conn.xtest_fake_input(kind, detail, 0, self.root, x, y, 0).unwrap().check().unwrap();
    }

    /// By the number X11 has for the key.
    fn key(&self, code: u8, down: bool) {
        self.fake(if down { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT }, code, 0, 0);
    }

    fn tap(&self, code: u8) {
        self.key(code, true);
        self.key(code, false);
    }

    fn point(&self, x: i16, y: i16) {
        self.fake(MOTION_NOTIFY_EVENT, 0, x, y);
    }

    fn click(&self, button: u8) {
        self.fake(BUTTON_PRESS_EVENT, button, 0, 0);
        self.fake(BUTTON_RELEASE_EVENT, button, 0, 0);
    }

    fn focus(&self, window: u32) {
        self.conn.set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME).unwrap().check().unwrap();
        self.wait(150);
    }

    fn resize(&self, w: u32, h: u32) {
        let size = ConfigureWindowAux::new().width(w).height(h);
        self.conn.configure_window(self.outer, &size).unwrap().check().unwrap();
        self.wait(400);
    }

    fn close(&self) {
        let atom = |name: &str| self.conn.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
        let data = [atom("WM_DELETE_WINDOW"), x11rb::CURRENT_TIME, 0, 0, 0];
        let event = ClientMessageEvent::new(32, self.outer, atom("WM_PROTOCOLS"), data);
        self.conn.send_event(false, self.outer, EventMask::NO_EVENT, event).unwrap().check().unwrap();
        self.wait(200);
    }

    fn title(&self) -> String {
        let read = self.conn.get_property(false, self.outer, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 200).unwrap().reply().unwrap();
        String::from_utf8(read.value).unwrap()
    }

    fn frames(&self) -> usize {
        self.frames.lock().unwrap().len()
    }

    /// Size and pixels of the frame shown last.
    fn shown(&self) -> (u32, u32, Vec<u8>) {
        let frames = self.frames.lock().unwrap();
        let last = frames.last().expect("a frame was shown");
        (last.width, last.height, last.pixels.clone())
    }

    /// What the server has on the screen in the window's place, as red, green, blue, alpha.
    fn on_glass(&self) -> Vec<u8> {
        let size = self.conn.get_geometry(self.outer).unwrap().reply().unwrap();
        let format = x11rb::protocol::xproto::ImageFormat::Z_PIXMAP;
        let image = self.conn.get_image(format, self.root, size.x, size.y, size.width, size.height, !0).unwrap().reply().unwrap();
        image.data.chunks_exact(4).flat_map(|pixel| [pixel[2], pixel[1], pixel[0], 255]).collect()
    }
}

/// Forgets that the song was changed once the user is done, so that the window can be closed.
struct Done(mpsc::Receiver<()>);

impl hum_app::Pump for Done {
    fn pump(&mut self, ws: &mut hum_ops::Workspace, _: &mut hum_ui::Session) -> bool {
        if self.0.try_recv().is_ok() {
            ws.mark_saved();
        }
        false
    }
}

const ESC: u8 = 9;
const ENTER: u8 = 36;

/// Runs the app of a rig in a window while the user does something, and closes the window at the end in any case.
fn with_window<R: Send + 'static>(rig: &mut Rig, size: (u32, u32), user: impl FnOnce(&User) -> R + Send + 'static) -> R {
    let frames = Arc::new(Mutex::new(Vec::new()));
    let (tell, told) = mpsc::channel();
    let spied = Arc::clone(&frames);
    let options = Options {
        size: Some(size),
        spy: Some(Box::new(move |frame| spied.lock().unwrap().push(frame))),
        opened: Some(Box::new(move |outer, inner| tell.send((outer, inner)).unwrap_or_default())),
    };
    let (finished, finish) = mpsc::channel();
    let (ended, end) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        let (outer, inner) = told.recv_timeout(Duration::from_secs(20)).expect("the window opens");
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        let mut there = User { conn, root, outer, inner, frames };
        there.wait(500);
        there.focus(outer);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| user(&there)));
        // It may be another window by now.
        if let Some((outer, inner)) = told.try_iter().last() {
            (there.outer, there.inner) = (outer, inner);
        }
        let _ = finished.send(());
        there.wait(100);
        if end.try_recv().is_err() {
            there.focus(there.outer);
            there.tap(ESC);
            there.close();
        }
        if end.recv_timeout(Duration::from_secs(10)).is_err() {
            eprintln!("the window does not close: {:?}", result.as_ref().err().and_then(|why| why.downcast_ref::<String>()));
            std::process::exit(1);
        }
        result
    });
    rig.app.add_pump(Box::new(Done(finish)));
    let ran = run(&mut rig.app, options);
    let _ = ended.send(());
    let _ = ended.send(());
    let result = thread.join().unwrap();
    ran.unwrap();
    result.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// What the app draws at this size, each pixel shown so many times in both directions, on black.
fn expected(rig: &mut Rig, (w, h): (u32, u32), scale: u32) -> Vec<u8> {
    let mut screen = Screen::new((w / scale) as i32, (h / scale) as i32);
    rig.app.draw(&mut screen);
    let place = |x: u32, y: u32| ((x / scale) as i32, (y / scale) as i32);
    let color = |(x, y)| screen.get(x, y).map_or([0, 0, 0, 255], |color| [color.r, color.g, color.b, 255]);
    (0..h).flat_map(|y| (0..w).map(move |x| place(x, y))).flat_map(color).collect()
}

fn differing(one: &[u8], other: &[u8]) -> usize {
    assert_eq!(one.len(), other.len());
    one.chunks(4).zip(other.chunks(4)).filter(|(one, other)| one != other).count()
}

#[test]
fn the_window_shows_the_pixels_of_the_screen() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("shows");
    let ((w, h, drawn), glass) = with_window(&mut rig, (800, 480), |user| {
        user.point(1500, 900);
        user.wait(200);
        (user.shown(), user.on_glass())
    });
    assert_eq!((w, h), (800, 480));
    let expected = expected(&mut rig, (800, 480), 1);
    assert!(expected.chunks(4).any(|pixel| pixel != &expected[..4]), "there is something to see");
    assert_eq!(differing(&drawn, &expected), 0, "in OpenGL");
    assert_eq!(differing(&glass, &expected), 0, "on the X server's screen");
}

#[test]
fn a_larger_scale_shows_each_pixel_as_a_square_and_the_rest_black() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("scaled");
    let look = hum_ui::Look { scale: 3, ..rig.app.look() };
    rig.view_asks(vec![hum_ui::Action::SetLook(look)]);
    let (w, h, drawn) = with_window(&mut rig, (1000, 700), |user| user.shown());
    assert_eq!((w, h), (1000, 700));
    let expected = expected(&mut rig, (1000, 700), 3);
    assert_eq!(expected[999 * 4..1000 * 4], [0, 0, 0, 255], "a thousand is not a multiple of three");
    assert_eq!(differing(&drawn, &expected), 0);
}

#[test]
fn resizing_the_window_gives_the_view_more_cells() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("resize");
    let ((w, h, drawn), glass) = with_window(&mut rig, (800, 480), |user| {
        user.resize(1203, 787);
        (user.shown(), user.on_glass())
    });
    assert_eq!((w, h), (1203, 787));
    assert_eq!(rig.probe.seen().area, Some(hum_screen::Cells::new(0, 1, 150, 47)));
    let expected = expected(&mut rig, (1203, 787), 1);
    assert_eq!((differing(&drawn, &expected), differing(&glass, &expected)), (0, 0));
}

#[test]
fn the_scale_can_be_changed_while_the_window_is_open() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("rescale");
    let look = hum_ui::Look { scale: 2, ..rig.app.look() };
    rig.probe.then(move |ctx| ctx.act(hum_ui::Action::SetLook(look)));
    let (_, _, drawn) = with_window(&mut rig, (800, 480), |user| {
        user.tap(ENTER);
        user.wait(300);
        user.shown()
    });
    assert_eq!(rig.probe.seen().area.unwrap().cols, 50);
    let expected = expected(&mut rig, (800, 480), 2);
    assert_eq!(differing(&drawn, &expected), 0);
}

/// Has the server's keyboard speak another language, and English again at the end.
struct Speaking;

impl Speaking {
    fn new(layout: &str) -> Option<Self> {
        let done = std::process::Command::new("setxkbmap").args(["-layout", layout]).status();
        let done = done.is_ok_and(|status| status.success());
        if !done {
            eprintln!("skipped: setxkbmap does not work here");
        }
        done.then_some(Self)
    }
}

impl Drop for Speaking {
    fn drop(&mut self) {
        let _ = std::process::Command::new("setxkbmap").args(["-layout", "us"]).status();
    }
}

const SHIFT: u8 = 50;
const CTRL: u8 = 37;
const ALT_GR: u8 = 108;

#[test]
fn keys_arrive_with_their_place_and_what_an_english_layout_makes_of_them() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("english");
    with_window(&mut rig, (800, 480), |user| {
        user.tap(24);
        user.key(SHIFT, true);
        user.tap(11);
        user.key(SHIFT, false);
        user.tap(113);
        user.wait(200);
    });
    let seen = rig.probe.seen();
    let keys: Vec<_> = seen.keys.iter().map(|key| (key.physical, key.key, key.text.as_deref(), key.mods.shift, key.down)).collect();
    use Physical::{ArrowLeft, Digit2, KeyQ, ShiftLeft};
    let expected = [
        (KeyQ, Key::Char('q'), Some("q"), false, true),
        (KeyQ, Key::Char('q'), None, false, false),
        (ShiftLeft, Key::Shift, None, true, true),
        (Digit2, Key::Char('@'), Some("@"), true, true),
        (Digit2, Key::Char('@'), None, true, false),
        (ShiftLeft, Key::Shift, None, false, false),
        (ArrowLeft, Key::Left, None, false, true),
        (ArrowLeft, Key::Left, None, false, false),
    ];
    assert_eq!(keys[..expected.len()], expected);
}

#[test]
fn a_french_keyboard_types_french_and_plays_by_place() {
    let Some(_turn) = hidden_display() else { return };
    let Some(_french) = Speaking::new("fr") else { return };
    let mut rig = Rig::new("french");
    rig.touch("One");
    with_window(&mut rig, (800, 480), |user| {
        user.tap(24);
        user.tap(11);
        user.key(SHIFT, true);
        user.tap(11);
        user.key(SHIFT, false);
        user.key(ALT_GR, true);
        user.tap(12);
        user.key(ALT_GR, false);
        user.tap(34);
        user.tap(26);
        // Undo is on the key that has the Z on it, which is where an English W is.
        user.key(CTRL, true);
        user.tap(25);
        user.key(CTRL, false);
        user.wait(200);
    });
    let seen = rig.probe.seen();
    let downs = seen.keys.iter().filter(|key| key.down && !matches!(key.key, Key::Shift | Key::AltGr | Key::Control));
    let typed: Vec<_> = downs.map(|key| (key.physical, key.key, key.typed_text())).collect();
    let expected = [
        (Physical::KeyQ, Key::Char('a'), Some("a")),
        (Physical::Digit2, Key::Char('é'), Some("é")),
        (Physical::Digit2, Key::Char('2'), Some("2")),
        (Physical::Digit3, Key::Char('#'), Some("#")),
        (Physical::BracketLeft, Key::Char('^'), None),
        (Physical::KeyE, Key::Char('e'), Some("ê")),
    ];
    assert_eq!(typed[..expected.len()], expected);
    drop(seen);
    assert_eq!((rig.title().as_str(), rig.app.message()), ("", Some("Taken back: Title")));
}

#[test]
fn a_layout_chosen_while_the_window_is_open_counts_at_once() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("switch");
    with_window(&mut rig, (800, 480), |user| {
        user.tap(24);
        let french = Speaking::new("fr");
        user.wait(300);
        user.tap(24);
        user.wait(200);
        drop(french);
        user.wait(300);
    });
    let seen = rig.probe.seen();
    let typed: Vec<_> = seen.keys.iter().filter_map(|key| key.typed_text()).collect();
    assert_eq!(typed, ["q", "a"]);
}

#[test]
fn a_held_key_repeats_without_coming_up_in_between() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("held");
    with_window(&mut rig, (800, 480), |user| {
        user.key(24, true);
        user.wait(1200);
        user.key(24, false);
        user.wait(100);
    });
    let seen = rig.probe.seen();
    let keys: Vec<_> = seen.keys.iter().filter(|key| key.physical == Physical::KeyQ).map(|key| (key.down, key.repeat)).collect();
    assert_eq!((keys[0], keys[keys.len() - 1]), ((true, false), (false, false)));
    let between = &keys[1..keys.len() - 1];
    assert!(between.len() >= 3 && between.iter().all(|key| *key == (true, true)), "{keys:?}");
}

#[test]
fn the_mouse_arrives_in_screen_pixels_with_its_clicks_counted() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("mouse");
    let look = hum_ui::Look { scale: 2, ..rig.app.look() };
    rig.view_asks(vec![hum_ui::Action::SetLook(look)]);
    let size = with_window(&mut rig, (800, 480), |user| {
        let at = user.conn.get_geometry(user.outer).unwrap().reply().unwrap();
        user.point(at.x + 201, at.y + 100);
        user.click(1);
        user.click(1);
        user.click(3);
        user.click(4);
        user.wait(200);
        (at.width, at.height)
    });
    assert_eq!(size, (800, 480));
    let seen = rig.probe.seen();
    use hum_screen::input::MouseButton::{Left, Right};
    let buttons = seen.mice.iter().filter(|event| !matches!(event.kind, MouseKind::Move | MouseKind::Leave));
    let events: Vec<_> = buttons.map(|event| (event.kind, event.clicks, event.x, event.y)).collect();
    let expected = [
        (MouseKind::Down(Left), 1, 100, 50),
        (MouseKind::Up(Left), 1, 100, 50),
        (MouseKind::Down(Left), 2, 100, 50),
        (MouseKind::Up(Left), 2, 100, 50),
        (MouseKind::Down(Right), 1, 100, 50),
        (MouseKind::Up(Right), 1, 100, 50),
        (MouseKind::Wheel { x: 0.0, y: 1.0 }, 0, 100, 50),
    ];
    assert_eq!(events, expected);
}

#[test]
fn a_held_key_comes_up_when_the_keyboard_goes_elsewhere_and_keys_work_when_it_comes_back() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("focus");
    with_window(&mut rig, (800, 480), |user| {
        user.key(24, true);
        user.wait(100);
        user.focus(user.root);
        user.key(24, false);
        user.tap(38);
        user.focus(user.outer);
        user.tap(39);
        user.wait(200);
    });
    let seen = rig.probe.seen();
    let keys: Vec<_> = seen.keys.iter().filter(|key| !key.repeat).map(|key| (key.physical, key.down)).collect();
    use Physical::{KeyQ, KeyS};
    assert_eq!(keys[..4], [(KeyQ, true), (KeyQ, false), (KeyS, true), (KeyS, false)]);
}

#[test]
fn closing_the_window_asks_about_unsaved_changes() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("closing");
    rig.touch("Precious");
    let titles = with_window(&mut rig, (800, 480), |user| {
        let before = (user.title(), user.shown().2);
        user.close();
        user.wait(200);
        let asked = user.shown().2;
        assert_ne!(before.1, asked, "a box is shown");
        user.tap(54);
        user.wait(200);
        let after = user.conn.get_geometry(user.outer).unwrap().reply();
        assert!(after.is_ok(), "the window is still there after C for cancel");
        user.close();
        user.tap(40);
        user.wait(400);
        assert!(user.conn.get_geometry(user.outer).unwrap().reply().is_err(), "and gone after D for discard");
        before.0
    });
    assert_eq!(titles, "Hum - Precious *");
    assert!(rig.app.wants_quit());
}

#[test]
fn nothing_is_shown_again_while_nothing_changes() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("quiet");
    let (before, after, moved) = with_window(&mut rig, (800, 480), |user| {
        user.wait(300);
        let before = user.frames();
        user.wait(1000);
        let after = user.frames();
        // The view asks for a new drawing with each move, but it looks the same.
        user.point(300, 300);
        user.point(310, 300);
        user.wait(200);
        (before, after, user.frames())
    });
    assert_eq!((after, moved), (before, before));
    assert!(before >= 1);
}

#[test]
fn a_window_that_is_destroyed_comes_back_with_the_song() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("destroyed");
    rig.touch("Precious");
    with_window(&mut rig, (800, 480), |user| {
        user.conn.destroy_window(user.outer).unwrap().check().unwrap();
        user.wait(1500);
    });
    assert_eq!(rig.title(), "Precious");
    assert!(rig.app.wants_quit(), "by the close button of the second window");
}
