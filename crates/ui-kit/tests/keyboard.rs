//! Presses real keys at a window that sits in a host's window, and checks who gets them.
//!
//! The keys and the pointer are moved for the whole display, so this only runs where nobody works: on
//! an X11 display without a window manager, such as `xvfb-run cargo test -p ui-kit --test keyboard`.
//! Anywhere else the tests say so and are skipped.
#![cfg(target_os = "linux")]

use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, WindowHandle, XcbWindowHandle};
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use ui_kit::baseview::ParentWindowHandle;
use ui_kit::{open, App, Key, KnobStyle, Pos, Rect, Shortcut, Ui, WindowOptions};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, InputFocus, Window, WindowClass, BUTTON_PRESS_EVENT,
    BUTTON_RELEASE_EVENT, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE};

const KNOB: Rect = Rect::new(40.0, 40.0, 80.0, 110.0);
const FIELD: Rect = Rect::new(160.0, 60.0, 200.0, 30.0);
const MENU: Rect = Rect::new(160.0, 120.0, 100.0, 30.0);
/// Where our window lies in the host's.
const PLACE: i16 = 50;

const SPACE: u32 = 0x20;
const ENTER: u32 = 0xff0d;
const KEYPAD_ENTER: u32 = 0xff8d;
const DOWN: u32 = 0xff54;
const ESCAPE: u32 = 0xff1b;
const SHIFT: u32 = 0xffe1;
const CTRL: u32 = 0xffe3;
const CAPS_LOCK: u32 = 0xffe5;
const NUM_LOCK: u32 = 0xff7f;

#[derive(Default)]
struct Seen {
    frames: u64,
    text: String,
    editing: bool,
    menu: bool,
    /// Keys with Ctrl down.
    ctrl: String,
    spaces: u32,
    turned: u32,
    /// A page is open on top; Escape closes it.
    page: bool,
    /// The keys it used.
    page_keys: Vec<Key>,
}

struct Probe(Arc<Mutex<Seen>>, &'static [Shortcut]);

impl App for Probe {
    fn own_keys(&self) -> &'static [Shortcut] {
        self.1
    }

    fn frame(&mut self, ui: &mut Ui) {
        let mut seen = self.0.lock().unwrap();
        for key in &ui.input.keys {
            match key {
                Key::Char(c) if ui.input.ctrl => seen.ctrl.push(if ui.input.shift { c.to_ascii_uppercase() } else { *c }),
                Key::Space => seen.spaces += 1,
                _ => {}
            }
        }
        if seen.page {
            ui.own_keys(&[Key::Escape]);
            ui.own_keys(&[Key::Enter, Key::Down]);
            // One of its own, and one the app may have all the time.
            ui.own_shortcuts(&[Shortcut { letter: 'a', shift: false }, Shortcut { letter: 'z', shift: false }]);
            if !ui.editing_text() {
                let used = |key: &&Key| matches!(key, Key::Escape | Key::Enter | Key::Down);
                seen.page_keys.extend(ui.input.keys.iter().filter(used));
                seen.page = !ui.input.key(Key::Escape);
            }
        }
        let style = KnobStyle { label: "Knob", value_text: "", bipolar: false, color: ui.theme.accent };
        seen.turned += u32::from(ui.knob(Ui::id("knob"), KNOB, 0.5, 0.5, style).ended);
        let mut text = std::mem::take(&mut seen.text);
        ui.text_field(Ui::id("field"), FIELD, &mut text, 40);
        ui.dropdown(Ui::id("menu"), MENU, &["one", "two"], 0);
        (seen.text, seen.editing, seen.menu) = (text, ui.editing_text(), ui.menu_is_open());
        seen.frames += 1;
    }
}

struct Host(NonZeroU32);

impl HasWindowHandle for Host {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: only the number of the window is read.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Xcb(XcbWindowHandle::new(self.0))) })
    }
}

/// The one display has one keyboard. The connection stays open: Xvfb starts over when the last one is
/// closed, and drops whoever connects just then.
static DISPLAY: Mutex<Option<RustConnection>> = Mutex::new(None);

/// A window of ours, and the host's window around it, if it has one.
struct Rig {
    window: Option<ui_kit::baseview::Window>,
    conn: RustConnection,
    root: Window,
    host: Window,
    seen: Arc<Mutex<Seen>>,
    /// The keys the host's window got: their symbols.
    heard: Vec<u32>,
    corner: Pos,
    _alone: MutexGuard<'static, Option<RustConnection>>,
}

impl Rig {
    fn new(own_keys: &'static [Shortcut]) -> Option<Self> {
        Self::with(own_keys, true, |_| {})
    }

    fn with(own_keys: &'static [Shortcut], embedded: bool, prepare: impl FnOnce(&RustConnection)) -> Option<Self> {
        let mut alone = DISPLAY.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
            eprintln!("skipped: no display");
            return None;
        }
        if alone.is_none() {
            *alone = Some(x11rb::connect(None).unwrap().0);
        }
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        let manager = conn.intern_atom(false, b"_NET_SUPPORTING_WM_CHECK").unwrap().reply().unwrap().atom;
        let managed = conn.get_property(false, root, manager, AtomEnum::ANY, 0, 1).unwrap().reply().unwrap();
        if managed.type_ != NONE {
            eprintln!("skipped: somebody works on this display");
            return None;
        }
        prepare(&conn);
        let host = new_window(&conn, root, 0);
        conn.set_input_focus(InputFocus::PARENT, host, CURRENT_TIME).unwrap().check().unwrap();

        let seen = Arc::new(Mutex::new(Seen::default()));
        let title = if embedded { "ui-kit keyboard test: embedded" } else { "ui-kit keyboard test: floating" };
        let options = WindowOptions {
            title: title.to_owned(),
            width: 400.0,
            height: 200.0,
            parent: embedded.then(|| ParentWindowHandle::from_window(&Host(NonZeroU32::new(host).unwrap()))),
            fallback_scale: Some(1.0),
            ..WindowOptions::default()
        };
        let window = open(options, None, {
            let seen = Arc::clone(&seen);
            move |_| Probe(seen, own_keys)
        })
        .unwrap();
        window.show().unwrap();
        let corner = Pos::new(0.0, 0.0);
        let mut rig = Self { window: Some(window), conn, root, host, seen, heard: Vec::new(), corner, _alone: alone };
        rig.until("the first frame", |seen| seen.frames > 0);
        if embedded {
            // A host shows our window somewhere in its own.
            let child = rig.conn.query_tree(host).unwrap().reply().unwrap().children[0];
            let place = x11rb::protocol::xproto::ConfigureWindowAux::new().x(i32::from(PLACE)).y(i32::from(PLACE));
            rig.conn.configure_window(child, &place).unwrap().check().unwrap();
            rig.corner = Pos::new(f32::from(PLACE), f32::from(PLACE));
        }
        rig.fake(MOTION_NOTIFY_EVENT, 0, Pos::new(5.0, 5.0));
        rig.rest();
        rig.heard.clear();
        Some(rig)
    }

    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap()
    }

    fn until(&self, what: &str, done: impl Fn(&Seen) -> bool) {
        let start = Instant::now();
        while !done(&self.seen()) {
            assert!(start.elapsed() < Duration::from_secs(10), "waited in vain for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Long enough for our window to draw a few frames and for the host to hear its keys.
    fn rest(&mut self) {
        let frames = self.seen().frames;
        std::thread::sleep(Duration::from_millis(150));
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(500) && self.seen().frames == frames {
            std::thread::sleep(Duration::from_millis(5));
        }
        while let Some(event) = self.conn.poll_for_event().unwrap() {
            if let Event::KeyPress(key) = event {
                self.heard.push(self.symbols(key.detail)[0]);
            }
        }
    }

    fn fake(&self, what: u8, detail: u8, at: Pos) {
        self.conn.xtest_fake_input(what, detail, CURRENT_TIME, self.root, at.x as i16, at.y as i16, 0).unwrap().check().unwrap();
    }

    fn point_at(&mut self, rect: Rect) {
        self.fake(MOTION_NOTIFY_EVENT, 0, self.corner + rect.center());
        self.rest();
    }

    /// Opens the page, with the pointer over it.
    fn open_page(&mut self) {
        self.seen().page = true;
        self.point_beside();
        self.point_at(KNOB);
    }

    fn page_keys(&self) -> Vec<Key> {
        std::mem::take(&mut self.seen().page_keys)
    }

    fn click(&mut self, rect: Rect) {
        self.point_at(rect);
        self.fake(BUTTON_PRESS_EVENT, 1, Pos::new(0.0, 0.0));
        self.rest();
        self.fake(BUTTON_RELEASE_EVENT, 1, Pos::new(0.0, 0.0));
        self.rest();
    }

    /// Out of our window, but still in the host's.
    fn point_beside(&mut self) {
        self.fake(MOTION_NOTIFY_EVENT, 0, Pos::new(5.0, 5.0));
        self.rest();
    }

    fn symbols(&self, key: u8) -> Vec<u32> {
        self.conn.get_keyboard_mapping(key, 1).unwrap().reply().unwrap().keysyms
    }

    fn key(&self, symbol: u32) -> u8 {
        (8..=255).find(|key| self.symbols(*key).first() == Some(&symbol)).expect("a key with this symbol")
    }

    fn down(&self, symbol: u32) {
        self.fake(KEY_PRESS_EVENT, self.key(symbol), Pos::new(0.0, 0.0));
    }

    fn up(&self, symbol: u32) {
        self.fake(KEY_RELEASE_EVENT, self.key(symbol), Pos::new(0.0, 0.0));
    }

    fn strike(&mut self, symbols: &[u32]) {
        symbols.iter().for_each(|symbol| self.down(*symbol));
        symbols.iter().rev().for_each(|symbol| self.up(*symbol));
        self.rest();
    }

    /// The keys the host heard since the last time.
    fn heard(&mut self) -> Vec<u32> {
        self.rest();
        std::mem::take(&mut self.heard)
    }

    fn focus(&self) -> Window {
        self.conn.get_input_focus().unwrap().reply().unwrap().focus
    }

    fn give_focus(&self, window: Window) {
        self.conn.set_input_focus(InputFocus::PARENT, window, CURRENT_TIME).unwrap().check().unwrap();
    }
}

fn new_window(conn: &RustConnection, root: Window, x: i16) -> Window {
    let id = conn.generate_id().unwrap();
    let aux = CreateWindowAux::new().event_mask(EventMask::KEY_PRESS);
    let class = WindowClass::INPUT_OUTPUT;
    conn.create_window(COPY_DEPTH_FROM_PARENT, id, root, x, 0, 500, 300, 0, class, COPY_FROM_PARENT, &aux).unwrap();
    conn.map_window(id).unwrap().check().unwrap();
    id
}

const LETTER_Y: u32 = b'y' as u32;
const LETTER_Z: u32 = b'z' as u32;
const LETTER_A: u32 = b'a' as u32;
const DIGIT_1: u32 = b'1' as u32;

#[test]
fn the_space_bar_belongs_to_the_host_even_over_our_window_and_after_a_click() {
    let Some(mut rig) = Rig::new(&[]) else { return };
    rig.point_at(KNOB);
    rig.strike(&[SPACE]);
    assert_eq!(rig.heard(), [SPACE], "with the pointer over our window");
    rig.click(KNOB);
    assert_eq!(rig.seen().turned, 1, "the click arrived");
    assert_eq!(rig.focus(), rig.host, "and left the focus where it was");
    rig.strike(&[SPACE]);
    assert_eq!(rig.heard(), [SPACE], "after a click");
    rig.point_beside();
    rig.strike(&[SPACE]);
    assert_eq!(rig.heard(), [SPACE], "with the pointer elsewhere");
    assert_eq!(rig.seen().spaces, 0);
}

#[test]
fn a_text_field_has_the_keyboard_while_it_is_open() {
    let Some(mut rig) = Rig::new(&[]) else { return };
    for (round, end) in [ENTER, ESCAPE].into_iter().enumerate() {
        rig.click(FIELD);
        rig.point_beside();
        rig.seen().text.clear();
        rig.strike(&[LETTER_A]);
        rig.strike(&[SPACE]);
        assert_eq!(rig.seen().text, "a ", "round {round}");
        assert_eq!(rig.heard(), [], "the host is not told what is typed, round {round}");
        rig.strike(&[end]);
        rig.until("the field to close", |seen| !seen.editing);
        assert_eq!(rig.heard(), [], "nor of the key that ends it, round {round}");
        assert_eq!(rig.focus(), rig.host, "round {round}");
        rig.point_at(FIELD);
        rig.strike(&[SPACE]);
        assert_eq!(rig.heard(), [SPACE], "round {round}");
        assert_eq!(rig.seen().text, "a ", "round {round}");
    }
    // A click beside the field closes it as well.
    rig.click(FIELD);
    rig.click(KNOB);
    assert!(!rig.seen().editing);
    assert_eq!(rig.focus(), rig.host);
}

#[test]
fn a_menu_has_the_keyboard_while_it_is_open() {
    let Some(mut rig) = Rig::new(&[]) else { return };
    rig.click(MENU);
    assert!(rig.seen().menu);
    rig.point_beside();
    rig.strike(&[SPACE]);
    assert_eq!(rig.heard(), []);
    rig.strike(&[ESCAPE]);
    rig.until("the menu to close", |seen| !seen.menu);
    rig.strike(&[SPACE]);
    assert_eq!((rig.heard(), rig.focus()), (vec![SPACE], rig.host));
}

#[test]
fn undo_and_redo_reach_an_app_that_asks_for_them() {
    let Some(mut rig) = Rig::new(Shortcut::UNDO_AND_REDO) else { return };
    let strike_all = |rig: &mut Rig| {
        rig.strike(&[CTRL, LETTER_Z]);
        rig.strike(&[CTRL, SHIFT, LETTER_Z]);
        rig.strike(&[CTRL, LETTER_Y]);
        std::mem::take(&mut rig.seen().ctrl)
    };
    rig.point_at(KNOB);
    assert_eq!(strike_all(&mut rig), "zZy");
    for lock in [CAPS_LOCK, NUM_LOCK] {
        rig.strike(&[lock]);
        let got = strike_all(&mut rig);
        rig.strike(&[lock]);
        assert_eq!(got, "zZy", "with lock key {lock:x} on");
    }
    let heard = rig.heard();
    assert!(!heard.contains(&LETTER_Z) && !heard.contains(&LETTER_Y), "the host does not undo as well: {heard:x?}");
    rig.strike(&[LETTER_Z]);
    rig.strike(&[CTRL, LETTER_A]);
    let heard = rig.heard();
    assert!(heard.contains(&LETTER_Z) && heard.contains(&LETTER_A), "other keys are the host's: {heard:x?}");
    rig.point_beside();
    assert_eq!(strike_all(&mut rig), "", "with the pointer elsewhere they are the host's");
    assert!(rig.heard().contains(&LETTER_Z));
}

#[test]
fn a_page_on_top_gets_its_keys_and_the_host_all_others() {
    let Some(mut rig) = Rig::new(&[]) else { return };
    for lock in [None, Some(CAPS_LOCK), Some(NUM_LOCK)] {
        lock.iter().for_each(|lock| rig.strike(&[*lock]));
        rig.open_page();
        rig.heard();
        for key in [DOWN, ENTER, KEYPAD_ENTER] {
            rig.strike(&[key]);
        }
        rig.strike(&[SHIFT, ENTER]);
        assert_eq!(rig.page_keys(), [Key::Down, Key::Enter, Key::Enter, Key::Enter], "with lock key {lock:x?} on");
        rig.strike(&[SPACE]);
        assert_eq!((rig.heard(), rig.focus()), (vec![SHIFT, SPACE], rig.host), "with lock key {lock:x?} on");
        rig.point_beside();
        rig.strike(&[ESCAPE]);
        assert_eq!(rig.heard(), [ESCAPE], "with the pointer elsewhere, lock key {lock:x?} on");
        rig.point_at(KNOB);
        rig.strike(&[ESCAPE]);
        assert_eq!((rig.page_keys(), rig.seen().page), (vec![Key::Escape], false));
        rig.strike(&[ESCAPE]);
        rig.strike(&[DOWN]);
        assert_eq!(rig.heard(), [ESCAPE, DOWN], "the page is closed, lock key {lock:x?} on");
        assert!(rig.page_keys().is_empty());
        lock.iter().for_each(|lock| rig.strike(&[*lock]));
    }
}

#[test]
fn a_page_on_top_has_its_shortcuts_while_it_is_open() {
    let Some(mut rig) = Rig::new(Shortcut::UNDO_AND_REDO) else { return };
    let strike_all = |rig: &mut Rig| {
        rig.strike(&[CTRL, LETTER_A]);
        rig.strike(&[CTRL, LETTER_Z]);
        let heard: Vec<u32> = rig.heard().into_iter().filter(|key| *key != CTRL).collect();
        (std::mem::take(&mut rig.seen().ctrl), heard)
    };
    rig.point_at(KNOB);
    assert_eq!(strike_all(&mut rig), ("z".into(), vec![LETTER_A]));
    rig.open_page();
    rig.heard();
    assert_eq!(strike_all(&mut rig), ("az".into(), vec![]));
    rig.strike(&[LETTER_A]);
    assert_eq!(rig.heard(), [LETTER_A], "without Ctrl it is the host's");
    rig.strike(&[ESCAPE]);
    rig.until("the page to close", |seen| !seen.page);
    assert_eq!(strike_all(&mut rig), ("z".into(), vec![LETTER_A]), "undo was not the page's to give back");
}

#[test]
fn a_text_field_in_a_page_has_the_keyboard_and_then_the_page_its_keys() {
    let Some(mut rig) = Rig::new(&[]) else { return };
    rig.open_page();
    rig.click(FIELD);
    rig.strike(&[LETTER_A]);
    rig.strike(&[ENTER]);
    rig.until("the field to close", |seen| !seen.editing);
    assert_eq!((rig.focus(), rig.heard()), (rig.host, vec![]));
    rig.page_keys();
    rig.strike(&[SPACE]);
    rig.strike(&[ESCAPE]);
    assert_eq!((rig.heard(), rig.page_keys()), (vec![SPACE], vec![Key::Escape]));
    assert_eq!(rig.seen().text, "a");
}

#[test]
fn a_key_that_closes_a_page_and_is_held_does_not_repeat_into_the_host() {
    let Some(mut rig) = Rig::new(&[]) else { return };
    let hold = |rig: &mut Rig, key| {
        rig.down(key);
        std::thread::sleep(Duration::from_millis(1500));
        rig.up(key);
        rig.heard().len()
    };
    rig.point_at(KNOB);
    assert!(hold(&mut rig, ESCAPE) > 2, "held keys repeat here");
    rig.open_page();
    assert_eq!(hold(&mut rig, ESCAPE), 0);
    assert!(!rig.seen().page);
    rig.strike(&[ESCAPE]);
    assert_eq!(rig.heard(), [ESCAPE], "the next one is the host's");
}

#[test]
fn undo_stays_with_the_host_if_the_app_has_none() {
    let Some(mut rig) = Rig::new(&[]) else { return };
    rig.point_at(KNOB);
    rig.strike(&[CTRL, LETTER_Z]);
    assert_eq!(rig.heard(), [CTRL, LETTER_Z]);
    assert_eq!(rig.seen().ctrl, "");
}

#[test]
fn undo_is_the_key_with_the_z_on_it() {
    // As on a French keyboard, where Z and W have changed places.
    let swap = |conn: &RustConnection| {
        let printed = |key| conn.get_keyboard_mapping(key, 1).unwrap().reply().unwrap().keysyms;
        let find = |letter: u8| (8..=255).find(|key| printed(*key).first() == Some(&u32::from(letter))).unwrap();
        let (z, w) = (find(b'z'), find(b'w'));
        let (on_z, on_w) = (printed(z), printed(w));
        conn.change_keyboard_mapping(1, z, on_w.len() as u8, &on_w).unwrap().check().unwrap();
        conn.change_keyboard_mapping(1, w, on_z.len() as u8, &on_z).unwrap().check().unwrap();
    };
    let Some(mut rig) = Rig::with(Shortcut::UNDO_AND_REDO, true, swap) else { return };
    rig.point_at(KNOB);
    rig.strike(&[CTRL, LETTER_Z]);
    let heard = rig.heard();
    swap(&rig.conn);
    let got = std::mem::take(&mut rig.seen().ctrl);
    assert_eq!((got.as_str(), heard), ("z", vec![CTRL]));
}

#[test]
fn the_keyboard_goes_to_the_host_if_the_window_that_had_it_is_gone() {
    let Some(mut rig) = Rig::new(&[]) else { return };
    let gone = new_window(&rig.conn, rig.root, 600);
    rig.rest();
    rig.give_focus(gone);
    rig.click(FIELD);
    assert!(rig.seen().editing && rig.focus() != gone);
    rig.conn.destroy_window(gone).unwrap().check().unwrap();
    rig.strike(&[ENTER]);
    rig.until("the field to close", |seen| !seen.editing);
    rig.rest();
    assert_eq!(rig.focus(), rig.host);
    rig.strike(&[SPACE]);
    assert_eq!(rig.heard(), [SPACE]);
    let frames = rig.seen().frames;
    rig.click(KNOB);
    assert!(rig.seen().frames > frames, "our window lives on");
}

#[test]
fn a_user_who_has_gone_elsewhere_is_left_there() {
    let Some(mut rig) = Rig::new(&[]) else { return };
    let other = new_window(&rig.conn, rig.root, 600);
    rig.rest();
    rig.click(FIELD);
    rig.give_focus(other);
    // The field is still open; a press beside it closes it.
    rig.click(KNOB);
    assert!(!rig.seen().editing);
    assert_eq!(rig.focus(), other);
    // Back to a field that has stayed open: a press in it brings the keyboard along again.
    rig.click(FIELD);
    rig.give_focus(other);
    rig.click(FIELD);
    rig.point_beside();
    rig.strike(&[LETTER_A]);
    assert_eq!(rig.seen().text, "a");
}

#[test]
fn a_key_that_is_held_when_a_field_closes_is_not_left_hanging() {
    let Some(mut rig) = Rig::new(&[]) else { return };
    rig.click(FIELD);
    rig.point_beside();
    rig.down(SHIFT);
    rig.strike(&[LETTER_A]);
    rig.strike(&[ENTER]);
    rig.up(SHIFT);
    rig.rest();
    assert_eq!((rig.focus(), rig.heard()), (rig.host, vec![]));
    // Caps Lock goes on and off again where we do not hear of it.
    rig.strike(&[CAPS_LOCK]);
    rig.click(FIELD);
    rig.strike(&[LETTER_A]);
    rig.strike(&[ENTER]);
    rig.strike(&[CAPS_LOCK]);
    rig.click(FIELD);
    rig.strike(&[LETTER_A]);
    rig.strike(&[DIGIT_1]);
    assert_eq!(rig.seen().text, "AAa1");
}

#[test]
fn a_window_that_closes_with_a_field_open_leaves_the_keyboard_to_the_host() {
    let Some(mut rig) = Rig::new(&[]) else { return };
    rig.click(FIELD);
    assert_ne!(rig.focus(), rig.host);
    rig.window = None;
    rig.rest();
    assert_eq!(rig.focus(), rig.host);
}

#[test]
fn a_window_of_our_own_keeps_all_its_keys() {
    let Some(mut rig) = Rig::with(&[], false, |_| {}) else { return };
    rig.click(KNOB);
    assert_ne!(rig.focus(), rig.host, "it takes the focus with a click");
    rig.strike(&[SPACE]);
    rig.strike(&[CTRL, LETTER_Z]);
    let seen = rig.seen();
    assert_eq!((seen.spaces, seen.ctrl.as_str()), (1, "z"));
}
