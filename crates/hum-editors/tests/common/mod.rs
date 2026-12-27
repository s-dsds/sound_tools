//! A desk to work at: the display, the keyboard and the pointer, and plugins whose editors open there.
//!
//! Keys and pointer are moved for the whole display, so the tests only run where nobody works: on an X11 display
//! without a window manager, such as `Xvfb`. Anywhere else they say so and are skipped.
#![allow(dead_code)]

pub mod manager;
pub mod panel;

use clack_plugin::entry::SinglePluginEntry;
use hum_editors::{Editors, Event, Id};
use panel::Manners;
use plugin_host::{Host, Plugin, PluginFile};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

static PANEL: clap_sys::entry::clap_plugin_entry = clack_plugin::clack_entry!(SinglePluginEntry<panel::Panel>);

/// The one display has one keyboard. The connection stays open: the server starts over when the last one is closed.
static DISPLAY: Mutex<Option<RustConnection>> = Mutex::new(None);

pub struct Desk {
    pub x: RustConnection,
    pub root: Window,
    pub editors: Editors,
    pub plugins: HashMap<Id, Plugin>,
    /// What `pump` has said so far.
    pub events: Vec<Event>,
    _alone: MutexGuard<'static, Option<RustConnection>>,
}

pub fn panel_plugin() -> Plugin {
    // SAFETY: made by clack.
    let file = unsafe { PluginFile::linked(&PANEL, Path::new("/tests/panel.clap")) }.unwrap();
    file.load(panel::ID, &host()).unwrap()
}

pub fn repeater() -> Plugin {
    // SAFETY: made by clack.
    let file = unsafe { PluginFile::linked(&repeater::clap_entry, Path::new("/tests/repeater.clap")) }.unwrap();
    file.load("com.dsds.repeater", &host()).unwrap()
}

/// Plugins look for the user's presets, and OpenGL keeps a cache. Neither is to touch the folders of whoever runs this.
fn stay_out_of_the_users_folders() {
    for name in ["XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME"] {
        std::env::set_var(name, Path::new(env!("CARGO_TARGET_TMPDIR")).join("home"));
    }
}

fn host() -> Host {
    Host { name: "tests".into(), vendor: "dsds".into(), url: String::new(), version: "0".into() }
}

/// With panels that behave like this. None if there is no display to work on.
pub fn desk(manners: Manners) -> Option<Desk> {
    let mut alone = DISPLAY.lock().unwrap_or_else(PoisonError::into_inner);
    if std::env::var_os("DISPLAY").is_none_or(|display| display.is_empty()) {
        eprintln!("skipped: no display");
        return None;
    }
    if alone.is_none() {
        // Before the first plugin, so nobody else is looking at the environment.
        stay_out_of_the_users_folders();
        *alone = Some(x11rb::connect(None).unwrap().0);
    }
    let (x, screen) = x11rb::connect(None).unwrap();
    let root = x.setup().roots[screen].root;
    let manager = x.intern_atom(false, b"_NET_SUPPORTING_WM_CHECK").unwrap().reply().unwrap().atom;
    if x.get_property(false, root, manager, AtomEnum::ANY, 0, 1).unwrap().reply().unwrap().type_ != NONE {
        eprintln!("skipped: somebody works on this display");
        return None;
    }
    panel::behave(manners);
    let editors = Editors::connect(None).unwrap();
    let desk = Desk { x, root, editors, plugins: HashMap::new(), events: Vec::new(), _alone: alone };
    desk.point(1500, 900);
    Some(desk)
}

impl Desk {
    /// A panel in the rack, with its window open.
    pub fn open_panel(&mut self, id: Id, name: &str) -> Window {
        self.plugins.insert(id, panel_plugin());
        self.open(id, name)
    }

    pub fn open(&mut self, id: Id, name: &str) -> Window {
        let before = self.windows();
        self.editors.open(id, name, self.plugins.get_mut(&id).unwrap()).unwrap();
        let after = self.windows();
        *after.iter().find(|window| !before.contains(window)).expect("a new window")
    }

    /// Our top-level windows, the lowest first.
    pub fn windows(&self) -> Vec<Window> {
        let all = self.x.query_tree(self.root).unwrap().reply().unwrap().children;
        all.into_iter().filter(|window| self.text(*window, "WM_CLASS").contains("Hum")).collect()
    }

    /// As the program does it once per frame.
    pub fn turn(&mut self) {
        for (id, plugin) in &mut self.plugins {
            for notice in plugin.poll() {
                self.editors.hear(*id, plugin, &notice);
            }
        }
        self.events.extend(self.editors.pump(&mut self.plugins));
        let errors = self.editors.take_errors();
        assert!(errors.is_empty(), "{errors:?}");
    }

    pub fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let begun = Instant::now();
        while !done(self) {
            assert!(begun.elapsed() < Duration::from_secs(40), "waited in vain for {what}");
            self.turn();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Long enough for whatever is under way.
    pub fn rest(&mut self) {
        self.rest_for(Duration::from_millis(60));
    }

    pub fn rest_for(&mut self, time: Duration) {
        let begun = Instant::now();
        while begun.elapsed() < time {
            self.turn();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    pub fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn size(&self, window: Window) -> (u16, u16) {
        let place = self.x.get_geometry(window).unwrap().reply().unwrap();
        (place.width, place.height)
    }

    pub fn exists(&self, window: Window) -> bool {
        self.x.get_window_attributes(window).unwrap().reply().is_ok()
    }

    pub fn children(&self, window: Window) -> Vec<Window> {
        self.x.query_tree(window).unwrap().reply().unwrap().children
    }

    pub fn atom(&self, name: &str) -> Atom {
        self.x.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom
    }

    fn property(&self, window: Window, name: &str) -> Option<GetPropertyReply> {
        self.x.get_property(false, window, self.atom(name), AtomEnum::ANY, 0, 1000).unwrap().reply().ok()
    }

    /// Empty if there is none.
    pub fn text(&self, window: Window, name: &str) -> String {
        self.property(window, name).map(|reply| String::from_utf8_lossy(&reply.value).into_owned()).unwrap_or_default()
    }

    pub fn numbers(&self, window: Window, name: &str) -> Vec<u32> {
        let reply = self.property(window, name).unwrap();
        reply.value32().map(Iterator::collect).unwrap_or_default()
    }

    /// As if by the user, at the border of the window.
    pub fn drag_to(&self, window: Window, width: u32, height: u32) {
        let size = ConfigureWindowAux::new().width(width).height(height);
        self.x.configure_window(window, &size).unwrap().check().unwrap();
    }

    /// As the window manager does when the user presses the button that closes a window.
    pub fn press_close_button(&self, window: Window) {
        let data = [self.atom("WM_DELETE_WINDOW"), CURRENT_TIME, 0, 0, 0];
        let message = ClientMessageEvent::new(32, window, self.atom("WM_PROTOCOLS"), data);
        self.x.send_event(false, window, EventMask::NO_EVENT, message).unwrap().check().unwrap();
    }

    pub fn focus(&self, window: Window) {
        self.x.set_input_focus(InputFocus::PARENT, window, CURRENT_TIME).unwrap().check().unwrap();
        self.x.sync().unwrap();
    }

    fn fake(&self, what: u8, detail: u8, x: i16, y: i16) {
        self.x.xtest_fake_input(what, detail, CURRENT_TIME, self.root, x, y, 0).unwrap().check().unwrap();
    }

    pub fn point(&self, x: i16, y: i16) {
        self.fake(MOTION_NOTIFY_EVENT, 0, x, y);
    }

    /// The key that has this symbol without Shift.
    pub fn key(&self, symbol: u32) -> u8 {
        let symbols = |key| self.x.get_keyboard_mapping(key, 1).unwrap().reply().unwrap().keysyms;
        (8..=255).find(|key| symbols(*key).first() == Some(&symbol)).expect("a key with this symbol")
    }

    pub fn down(&self, symbol: u32) {
        self.fake(KEY_PRESS_EVENT, self.key(symbol), 0, 0);
    }

    pub fn up(&self, symbol: u32) {
        self.fake(KEY_RELEASE_EVENT, self.key(symbol), 0, 0);
    }

    pub fn strike(&mut self, symbol: u32) {
        self.down(symbol);
        self.up(symbol);
        self.rest();
    }

    /// The keys that `pump` has told since the last time: symbol, and whether it went down.
    pub fn keys(&mut self) -> Vec<(u32, bool)> {
        let key = |event| if let Event::Key(_, key) = event { Some((key.symbol, key.down)) } else { None };
        self.events().into_iter().filter_map(key).collect()
    }
}
