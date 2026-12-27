//! The real window, on a hidden X server. Without one these tests do nothing and say so: they never open a window
//! on a display they were not told is theirs (HUM_TEST_DISPLAY, which has to be the same as DISPLAY).
#![cfg(target_os = "linux")]

mod common;

use common::Rig;
use hum_app::window::{run, Frame, Options};
use hum_screen::input::{Key, KeyEvent, MouseKind, Physical};
use hum_screen::Screen;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, InputFocus, MapState, BUTTON_PRESS_EVENT,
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

/// How long anything may take. The tests wait for what they need to see, not for a time: the machine may be busy.
const PATIENCE: Duration = Duration::from_secs(20);

/// What the user's thread can see of the app, which stays on its own.
#[derive(Default)]
struct Watched {
    frames: Mutex<Vec<Frame>>,
    keys: Mutex<Vec<KeyEvent>>,
    clicks: AtomicUsize,
    done: AtomicBool,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The other side of the screen: a user with a keyboard, a mouse and a window manager, on a thread of its own.
struct User {
    conn: RustConnection,
    root: u32,
    outer: u32,
    inner: u32,
    opened: mpsc::Receiver<(u32, u32)>,
    app: Arc<Watched>,
}

impl User {
    fn wait(&self, millis: u64) {
        std::thread::sleep(Duration::from_millis(millis));
    }

    /// Looks again and again until it is so.
    fn until(&self, what: &str, mut is_so: impl FnMut() -> bool) {
        let start = Instant::now();
        while !is_so() {
            assert!(start.elapsed() < PATIENCE, "waited in vain: {what}");
            self.wait(10);
        }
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

    /// Without what the server repeats.
    fn keys(&self) -> usize {
        lock(&self.app.keys).iter().filter(|key| !key.repeat).count()
    }

    fn until_keys(&self, count: usize) {
        self.until("the keys arrive", || self.keys() >= count);
    }

    fn focused(&self) -> u32 {
        self.conn.get_input_focus().unwrap().reply().unwrap().focus
    }

    /// As a window manager does it: the frame gets the keyboard, and what lies in it is given it by the program.
    fn come(&self) {
        self.until("the window is on the screen", || {
            let window = self.conn.get_window_attributes(self.outer).ok().and_then(|asked| asked.reply().ok());
            window.is_some_and(|window| window.map_state == MapState::VIEWABLE)
        });
        self.conn.set_input_focus(InputFocus::PARENT, self.outer, x11rb::CURRENT_TIME).unwrap().check().unwrap();
        self.until("the keyboard is with the window inside", || self.focused() == self.inner);
    }

    fn go_elsewhere(&self) {
        self.conn.set_input_focus(InputFocus::PARENT, self.root, x11rb::CURRENT_TIME).unwrap().check().unwrap();
    }

    fn resize(&self, w: u32, h: u32) {
        let size = ConfigureWindowAux::new().width(w).height(h);
        self.conn.configure_window(self.outer, &size).unwrap().check().unwrap();
    }

    /// Presses the button in the title bar. An error if the window is gone.
    fn close(&self) -> Result<(), x11rb::errors::ReplyError> {
        let atom = |name: &str| self.conn.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
        let data = [atom("WM_DELETE_WINDOW"), x11rb::CURRENT_TIME, 0, 0, 0];
        let event = ClientMessageEvent::new(32, self.outer, atom("WM_PROTOCOLS"), data);
        self.conn.send_event(false, self.outer, EventMask::NO_EVENT, event)?.check()
    }

    fn is_open(&self) -> bool {
        self.conn.get_geometry(self.outer).unwrap().reply().is_ok()
    }

    fn title(&self) -> String {
        let read = self.conn.get_property(false, self.outer, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 200).unwrap().reply().unwrap();
        String::from_utf8(read.value).unwrap()
    }

    fn frames(&self) -> usize {
        lock(&self.app.frames).len()
    }

    /// Waits until OpenGL has drawn exactly this. Gives up with the number of pixels that differ.
    fn until_drawn(&self, wanted: &Wanted) {
        let start = Instant::now();
        loop {
            let last = lock(&self.app.frames).last().map(|last| ((last.width, last.height), wanted.differing(&last.pixels)));
            if last == Some((wanted.size, 0)) {
                return;
            }
            assert!(start.elapsed() < PATIENCE, "size and wrong pixels of the last frame: {last:?}, of {:?}", wanted.size);
            self.wait(20);
        }
    }

    /// Waits until the server has exactly this on the screen in the window's place.
    fn until_on_glass(&self, wanted: &Wanted) {
        let size = self.conn.get_geometry(self.outer).unwrap().reply().unwrap();
        self.until("the server shows the frame", || {
            let format = x11rb::protocol::xproto::ImageFormat::Z_PIXMAP;
            let image = self.conn.get_image(format, self.root, size.x, size.y, size.width, size.height, !0).unwrap().reply().unwrap();
            let pixels: Vec<u8> = image.data.chunks_exact(4).flat_map(|pixel| [pixel[2], pixel[1], pixel[0], 255]).collect();
            wanted.differing(&pixels) == 0
        });
    }
}

/// On the app's thread: shows the user's thread what a probe saw, and forgets in the end that the song was changed,
/// so that the window can be closed.
struct Watcher(Arc<Watched>, common::Probe);

impl hum_app::Pump for Watcher {
    fn pump(&mut self, ws: &mut hum_ops::Workspace, _: &mut hum_ui::Session) -> bool {
        let seen = self.1.seen();
        let mut keys = lock(&self.0.keys);
        let known = keys.len();
        keys.extend_from_slice(&seen.keys[known..]);
        let clicks = seen.mice.iter().filter(|event| !matches!(event.kind, MouseKind::Move | MouseKind::Leave)).count();
        self.0.clicks.store(clicks, Ordering::SeqCst);
        if self.0.done.load(Ordering::SeqCst) && ws.is_dirty() {
            ws.mark_saved();
        }
        false
    }
}

const ESC: u8 = 9;
const ENTER: u8 = 36;

/// Runs the app of a rig in a window while the user does something, and closes the window at the end in any case.
fn with_window<R: Send + 'static>(rig: &mut Rig, size: (u32, u32), user: impl FnOnce(&mut User) -> R + Send + 'static) -> R {
    let app = Arc::new(Watched::default());
    let (tell, opened) = mpsc::channel();
    let spied = Arc::clone(&app);
    let options = Options {
        size: Some(size),
        spy: Some(Box::new(move |frame| lock(&spied.frames).push(frame))),
        opened: Some(Box::new(move |outer, inner| tell.send((outer, inner)).unwrap_or_default())),
    };
    rig.app.add_pump(Box::new(Watcher(Arc::clone(&app), rig.probe.clone())));
    let (ended, end) = mpsc::channel::<()>();
    let thread = std::thread::spawn(move || {
        let Ok((outer, inner)) = opened.recv_timeout(PATIENCE) else { give_up("the window does not open") };
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        let mut there = User { conn, root, outer, inner, opened, app };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            there.come();
            user(&mut there)
        }));
        there.app.done.store(true, Ordering::SeqCst);
        let start = Instant::now();
        while end.recv_timeout(Duration::from_millis(200)) == Err(mpsc::RecvTimeoutError::Timeout) {
            if start.elapsed() > PATIENCE {
                give_up("the window does not close");
            }
            // It may be another window by now, or none. Esc answers the box if it is still open.
            if let Some((outer, inner)) = there.opened.try_iter().last() {
                (there.outer, there.inner) = (outer, inner);
            }
            if there.focused() == there.inner {
                there.tap(ESC);
            }
            let _ = there.close();
        }
        result
    });
    let ran = run(&mut rig.app, options);
    drop(ended);
    let result = thread.join().unwrap();
    let result = result.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
    ran.unwrap();
    result
}

/// Without its user the window would stay open for ever, and the test with it.
fn give_up(why: &str) -> ! {
    // Past the test's own collecting of what is printed, which would be lost.
    let _ = std::io::Write::write_all(&mut std::io::stderr(), format!("\n{why}\n").as_bytes());
    std::process::exit(1);
}

/// What a window of this size is to show.
struct Wanted {
    size: (u32, u32),
    pixels: Vec<u8>,
}

impl Wanted {
    fn differing(&self, pixels: &[u8]) -> usize {
        if pixels.len() != self.pixels.len() {
            return usize::MAX;
        }
        pixels.chunks(4).zip(self.pixels.chunks(4)).filter(|(one, other)| one != other).count()
    }
}

/// What the app draws at this size, each pixel shown so many times in both directions, on black.
fn wanted(rig: &mut Rig, (w, h): (u32, u32), scale: u32) -> Wanted {
    let mut screen = Screen::new((w / scale) as i32, (h / scale) as i32);
    rig.app.draw(&mut screen);
    let place = |x: u32, y: u32| ((x / scale) as i32, (y / scale) as i32);
    let color = |(x, y)| screen.get(x, y).map_or([0, 0, 0, 255], |color| [color.r, color.g, color.b, 255]);
    let pixels: Vec<u8> = (0..h).flat_map(|y| (0..w).map(move |x| place(x, y))).flat_map(color).collect();
    assert!(pixels.chunks(4).any(|pixel| pixel != &pixels[..4]), "there is something to see");
    Wanted { size: (w, h), pixels }
}

fn look_at(rig: &mut Rig, scale: u8) {
    let look = hum_ui::Look { scale, ..rig.app.look() };
    rig.view_asks(vec![hum_ui::Action::SetLook(look)]);
}

#[test]
fn the_window_shows_the_pixels_of_the_screen() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("shows");
    let wanted = wanted(&mut rig, (800, 480), 1);
    with_window(&mut rig, (800, 480), move |user| {
        user.point(1500, 900);
        user.until_drawn(&wanted);
        user.until_on_glass(&wanted);
    });
}

#[test]
fn a_larger_scale_shows_each_pixel_as_a_square_and_the_rest_black() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("scaled");
    look_at(&mut rig, 3);
    let wanted = wanted(&mut rig, (1000, 700), 3);
    assert_eq!(wanted.pixels[999 * 4..1000 * 4], [0, 0, 0, 255], "a thousand is not a multiple of three");
    with_window(&mut rig, (1000, 700), move |user| user.until_drawn(&wanted));
}

#[test]
fn resizing_the_window_gives_the_view_more_cells() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("resize");
    let wanted = wanted(&mut rig, (1203, 787), 1);
    with_window(&mut rig, (800, 480), move |user| {
        user.point(1500, 900);
        user.resize(1203, 787);
        user.until_drawn(&wanted);
        user.until_on_glass(&wanted);
    });
    assert_eq!(rig.probe.seen().area, Some(hum_screen::Cells::new(0, 1, 150, 47)));
}

#[test]
fn the_scale_can_be_changed_while_the_window_is_open() {
    let Some(_turn) = hidden_display() else { return };
    let mut twice = Rig::new("twice");
    look_at(&mut twice, 2);
    let wanted = wanted(&mut twice, (800, 480), 2);
    let mut rig = Rig::new("rescale");
    let look = hum_ui::Look { scale: 2, ..rig.app.look() };
    rig.probe.then(move |ctx| ctx.act(hum_ui::Action::SetLook(look)));
    with_window(&mut rig, (800, 480), move |user| {
        user.tap(ENTER);
        user.until_drawn(&wanted);
    });
    assert_eq!(rig.probe.seen().area.unwrap().cols, 50);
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
        user.until_keys(8);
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
        // Shift, AltGr and Ctrl and six keys; the program keeps the seventh.
        user.until_keys(18);
        user.until("the song is as it was", || user.title() == "Hum - Untitled");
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
        user.until_keys(2);
        let _french = Speaking::new("fr");
        // The word about the new layout comes by another way than the keys.
        user.until("the key types what is on it now", || {
            let count = user.keys();
            user.tap(24);
            user.until_keys(count + 2);
            lock(&user.app.keys).iter().filter_map(|key| key.typed_text()).last() == Some("a")
        });
    });
    let seen = rig.probe.seen();
    let typed: Vec<_> = seen.keys.iter().filter_map(|key| key.typed_text()).collect();
    assert_eq!(typed[0], "q");
}

#[test]
fn a_held_key_repeats_without_coming_up_in_between() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("held");
    with_window(&mut rig, (800, 480), |user| {
        user.key(24, true);
        user.until("the server repeats the key", || lock(&user.app.keys).len() >= 5);
        user.key(24, false);
        user.until_keys(2);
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
    look_at(&mut rig, 2);
    let size = with_window(&mut rig, (800, 480), |user| {
        let at = user.conn.get_geometry(user.outer).unwrap().reply().unwrap();
        user.point(at.x + 201, at.y + 100);
        user.click(1);
        user.click(1);
        user.click(3);
        user.click(4);
        user.until("the clicks arrive", || user.app.clicks.load(Ordering::SeqCst) >= 7);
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
        // Keys that go nowhere else go to the window under the pointer.
        user.point(1500, 900);
        user.key(24, true);
        user.until_keys(1);
        user.go_elsewhere();
        user.until_keys(2);
        user.key(24, false);
        user.tap(38);
        user.come();
        user.tap(39);
        user.until_keys(4);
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
    let plain = wanted(&mut rig, (800, 480), 1);
    rig.app.leave();
    let asking = wanted(&mut rig, (800, 480), 1);
    rig.press(Key::Esc);
    with_window(&mut rig, (800, 480), move |user| {
        assert_eq!(user.title(), "Hum - Precious *");
        user.until_drawn(&plain);
        user.close().unwrap();
        user.until_drawn(&asking);
        user.tap(54);
        user.until_drawn(&plain);
        assert!(user.is_open(), "the window is still there after C for cancel");
        user.close().unwrap();
        user.until_drawn(&asking);
        user.tap(40);
        user.until("the window is gone after D for discard", || !user.is_open());
    });
    assert!(rig.app.wants_quit());
}

#[test]
fn nothing_is_shown_again_while_nothing_changes() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("quiet");
    let wanted = wanted(&mut rig, (800, 480), 1);
    let (before, after, moved) = with_window(&mut rig, (800, 480), move |user| {
        user.until_drawn(&wanted);
        user.wait(700);
        let before = user.frames();
        user.wait(1000);
        let after = user.frames();
        // The app draws again with each move, but it looks the same.
        user.point(300, 300);
        user.point(310, 300);
        user.wait(700);
        (before, after, user.frames())
    });
    assert_eq!((after, moved), (before, before));
    assert!(!rig.probe.seen().mice.is_empty(), "it heard of the moves");
}

#[test]
fn a_window_that_is_destroyed_comes_back_with_the_song() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("destroyed");
    rig.touch("Precious");
    let wanted = wanted(&mut rig, (800, 480), 1);
    with_window(&mut rig, (800, 480), move |user| {
        user.until_drawn(&wanted);
        user.conn.destroy_window(user.outer).unwrap().check().unwrap();
        (user.outer, user.inner) = user.opened.recv_timeout(PATIENCE).expect("another window opens");
        user.come();
        assert_eq!(user.title(), "Hum - Precious *");
    });
    assert_eq!(rig.title(), "Precious");
    assert!(rig.app.wants_quit(), "by the close button of the second window");
}

/// Work that takes as long as one lets it, done for an assistant once `begun` is set.
#[derive(Clone, Default)]
struct Endless {
    begun: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
}

impl hum_app::Pump for Endless {
    fn turn(&mut self, app: &mut hum_app::App) -> bool {
        if !self.begun.swap(false, Ordering::SeqCst) {
            return false;
        }
        let start = Instant::now();
        let watch = app.workspace().watch.as_mut().unwrap();
        while watch(0.42) && start.elapsed() < PATIENCE {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.ended.store(start.elapsed() < PATIENCE, Ordering::SeqCst);
        true
    }
}

#[test]
fn work_for_an_assistant_is_shown_and_given_up_with_esc_and_other_keys_are_kept_for_later() {
    let Some(_turn) = hidden_display() else { return };
    let mut rig = Rig::new("endless");
    let work = Endless::default();
    rig.app.add_pump(Box::new(work.clone()));
    let after = wanted(&mut rig, (1000, 640), 1);
    with_window(&mut rig, (800, 480), move |user| {
        user.point(1500, 900);
        user.wait(200);
        let before = user.frames();
        work.begun.store(true, Ordering::SeqCst);
        user.until("it is said", || user.frames() > before);
        user.tap(52);
        user.resize(1000, 640);
        user.until("the frame grows with the window", || {
            lock(&user.app.frames).last().is_some_and(|last| (last.width, last.height) == (1000, 640))
        });
        assert_eq!((user.keys(), work.ended.load(Ordering::SeqCst)), (0, false), "the app is busy");
        user.tap(ESC);
        user.until("it ends", || work.ended.load(Ordering::SeqCst));
        user.until_keys(1);
        assert_eq!(lock(&user.app.keys)[0].physical, Physical::KeyZ, "and not Esc");
        user.until_drawn(&after);
    });
}
