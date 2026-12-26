//! The editor window with a real mouse, as far as X11 lets a test pretend one.
//!
//! Skipped quietly where there is no display, or one that never shows anything.

use bass_engine::params::{filter, table, FILTER};
use bass_engine::{Patch, Source};
use clack_extensions::gui::{GuiApiType, GuiConfiguration, PluginGui};
use clack_extensions::params::PluginParams;
use clack_extensions::state::PluginState;
use clack_host::prelude::*;
use growl::editor::{spots, Tab, WIDTH};
use growl::PLUGIN_ID;
use std::ffi::CString;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ButtonPressEvent, ConnectionExt, EventMask, ImageFormat, KeyButMask, Motion, MotionNotifyEvent, Window, BUTTON_PRESS_EVENT,
    BUTTON_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
};
use x11rb::rust_connection::RustConnection;

struct Quiet;
impl SharedHandler<'_> for Quiet {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

struct TestHost;
impl HostHandlers for TestHost {
    type Shared<'a> = Quiet;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

type Instance = PluginInstance<TestHost>;

fn new_instance() -> Instance {
    // The user's own presets stay out of it.
    std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("growl-window-tests-no-presets"));
    // SAFETY: the descriptor is the plugin's own static entry point.
    let entry = unsafe { PluginEntry::load_from_raw(&growl::clap_entry, c"/test/growl.clap") }.unwrap();
    let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
    Instance::new(|_| Quiet, |_| (), &entry, &CString::new(PLUGIN_ID).unwrap(), &info).unwrap()
}

fn param(instance: &mut Instance, index: usize) -> f64 {
    let plugin = instance.plugin_handle();
    let params = plugin.get_extension::<PluginParams>().unwrap();
    params.get_value(&plugin, ClapId::new(table()[index].id)).unwrap()
}

fn patch(instance: &mut Instance) -> Patch {
    let mut plugin = instance.plugin_handle();
    let state = plugin.get_extension::<PluginState>().unwrap();
    let mut bytes = Vec::new();
    state.save(&mut plugin, &mut bytes).unwrap();
    Patch::from_json(&bytes).expect("the saved state loads")
}

/// Runs the main-thread callbacks the plugin asks for, like a host's event loop.
fn pump(instance: &mut Instance, milliseconds: u64) {
    for _ in 0..milliseconds.div_ceil(5) {
        instance.call_on_main_thread_callback();
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Finds the deepest window titled `title`: the window manager's frame carries the title too.
fn find_window(conn: &RustConnection, parent: Window, title: &[u8], depth: u32) -> Option<(u32, Window)> {
    let children = conn.query_tree(parent).ok()?.reply().ok()?.children;
    let deeper = children.into_iter().filter_map(|c| find_window(conn, c, title, depth + 1)).max_by_key(|m| m.0);
    deeper.or_else(|| {
        let name = conn.get_property(false, parent, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 256).ok()?.reply().ok()?;
        (name.value == title).then_some((depth, parent))
    })
}

/// A pretend mouse over one window.
struct Mouse {
    conn: RustConnection,
    root: Window,
    window: Window,
    scale: f32,
}

impl Mouse {
    fn place(&self, (x, y): (f32, f32)) -> (i16, i16) {
        ((x * self.scale) as i16, (y * self.scale) as i16)
    }

    fn button(&self, response_type: u8, at: (f32, f32)) {
        // With the place right before it: when another window opens or closes over this one, the real
        // pointer comes in between, and the press would count where that is.
        self.go(response_type == BUTTON_RELEASE_EVENT, at);
        let (event_x, event_y) = self.place(at);
        let event = ButtonPressEvent {
            response_type,
            detail: 1,
            sequence: 0,
            time: x11rb::CURRENT_TIME,
            root: self.root,
            event: self.window,
            child: x11rb::NONE,
            root_x: 0,
            root_y: 0,
            event_x,
            event_y,
            state: if response_type == BUTTON_RELEASE_EVENT { KeyButMask::BUTTON1 } else { KeyButMask::default() },
            same_screen: true,
        };
        self.conn.send_event(false, self.window, EventMask::NO_EVENT, event).unwrap();
        self.conn.flush().unwrap();
    }

    fn go(&self, held: bool, at: (f32, f32)) {
        let (event_x, event_y) = self.place(at);
        let event = MotionNotifyEvent {
            response_type: MOTION_NOTIFY_EVENT,
            detail: Motion::NORMAL,
            sequence: 0,
            time: x11rb::CURRENT_TIME,
            root: self.root,
            event: self.window,
            child: x11rb::NONE,
            root_x: 0,
            root_y: 0,
            event_x,
            event_y,
            state: if held { KeyButMask::BUTTON1 } else { KeyButMask::default() },
            same_screen: true,
        };
        self.conn.send_event(false, self.window, EventMask::NO_EVENT, event).unwrap();
        self.conn.flush().unwrap();
    }

    fn drag(&self, instance: &mut Instance, from: (f32, f32), to: (f32, f32)) {
        self.drag_slowly(instance, from, to, 1);
    }

    /// `slowly` times as slow: a press and a move that fall into one frame are not a drag, and on a busy
    /// machine without a graphics card a frame can take long.
    fn drag_slowly(&self, instance: &mut Instance, from: (f32, f32), to: (f32, f32), slowly: u64) {
        self.go(false, from);
        pump(instance, 40 * slowly);
        self.button(BUTTON_PRESS_EVENT, from);
        pump(instance, 50 * slowly);
        for step in 1..=8 {
            let u = step as f32 / 8.0;
            self.go(true, (from.0 + (to.0 - from.0) * u, from.1 + (to.1 - from.1) * u));
            pump(instance, 30 * slowly);
        }
        self.button(BUTTON_RELEASE_EVENT, to);
        pump(instance, 80 * slowly);
    }
}

/// The tests take turns: a window under another one is not drawn, and gets the real pointer when that one goes.
fn one_window() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Opens the window of `instance`; None where nothing can be seen.
fn open(instance: &mut Instance, title: &str) -> Option<(PluginGui, Mouse)> {
    if !cfg!(target_os = "linux") || std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
        return None;
    }
    let floating = GuiConfiguration { api_type: GuiApiType::X11, is_floating: true };
    let gui = instance.plugin_handle().get_extension::<PluginGui>().unwrap();
    let plugin = instance.plugin_handle();
    gui.create(&plugin, floating).unwrap();
    gui.set_scale(&plugin, 1.0).unwrap();
    gui.suggest_title(&plugin, &CString::new(title).unwrap());
    gui.show(&plugin).unwrap();

    let (conn, screen) = x11rb::connect(None).unwrap();
    let root = conn.setup().roots[screen].root;
    let (mut found, mut stable) = (None, 0);
    for _ in 0..300 {
        let now = find_window(&conn, root, title.as_bytes(), 0);
        stable = if now.is_some() && now == found { stable + 1 } else { 0 };
        found = now;
        if stable >= 10 {
            break;
        }
        pump(instance, 10);
    }
    let window = found.expect("the editor window should appear").1;
    let size = conn.get_geometry(window).unwrap().reply().unwrap();
    let drawn = (0..30).any(|_| {
        pump(instance, 100);
        let image = conn.get_image(ImageFormat::Z_PIXMAP, window, 0, 0, size.width, size.height, !0).unwrap().reply();
        image.is_ok_and(|image| image.data.chunks(4).any(|pixel| pixel != &image.data[..4]))
    });
    if !drawn {
        eprintln!("skipped: the editor window never drew on this display");
        gui.destroy(&instance.plugin_handle());
        return None;
    }
    Some((gui, Mouse { scale: f32::from(size.width) / WIDTH, conn, root, window }))
}

#[test]
fn the_mouse_turns_a_knob_and_drags_the_wobble_onto_it() {
    let _alone = one_window();
    let mut instance = new_instance();
    let Some((gui, mouse)) = open(&mut instance, "Growl window test") else { return };
    let middle = |r: ui_kit::Rect| (r.center().x, r.center().y);
    let cutoff = FILTER.at(0, filter::CUTOFF);
    let knob = middle(spots::cutoff());

    // The real pointer passing over the window can spoil a pretend drag: a few tries, each with more time.
    let before = param(&mut instance, cutoff);
    let turned = [1, 3, 8].iter().any(|slowly| {
        mouse.drag_slowly(&mut instance, knob, (knob.0, knob.1 - 40.0), *slowly);
        param(&mut instance, cutoff) > before
    });
    assert!(turned, "dragging the knob up opens the filter");

    let moves = |instance: &mut Instance| patch(instance).slots.iter().filter(|s| s.source == Source::Wobble && s.target == "filter1_cutoff").count();
    let had = moves(&mut instance);
    assert_eq!(had, 0, "nothing wobbles in the first sound's cutoff yet");
    let connected = [1, 3, 8].iter().any(|slowly| {
        mouse.drag_slowly(&mut instance, middle(spots::tab(Tab::Wobble)), knob, *slowly);
        moves(&mut instance) == 1
    });
    assert!(connected, "dropping the Wobble tab on the knob connects them");

    gui.hide(&instance.plugin_handle()).unwrap();
    gui.destroy(&instance.plugin_handle());
}

#[test]
fn what_the_mouse_holds_is_let_go_when_the_window_is_hidden() {
    let _alone = one_window();
    let mut instance = new_instance();
    let Some((gui, mouse)) = open(&mut instance, "Growl hiding test") else { return };
    let cutoff = FILTER.at(0, filter::CUTOFF);
    let knob = (spots::cutoff().center().x, spots::cutoff().center().y);
    let before = param(&mut instance, cutoff);
    // A busy machine draws late, and the real pointer can pass over the window: some patience, a few tries.
    let held = (0..3).any(|_| {
        mouse.button(BUTTON_RELEASE_EVENT, knob);
        mouse.go(false, knob);
        pump(&mut instance, 60);
        mouse.button(BUTTON_PRESS_EVENT, knob);
        pump(&mut instance, 60);
        mouse.go(true, (knob.0, knob.1 - 30.0));
        (0..20).any(|_| {
            pump(&mut instance, 50);
            param(&mut instance, cutoff) > before
        })
    });
    assert!(held, "the knob is held");
    pump(&mut instance, 100);
    let turned = param(&mut instance, cutoff);
    gui.hide(&instance.plugin_handle()).unwrap();
    pump(&mut instance, 300);
    gui.show(&instance.plugin_handle()).unwrap();
    pump(&mut instance, 500);
    // No release ever came: the window was not there to get it.
    mouse.go(false, (knob.0, knob.1 + 30.0));
    pump(&mut instance, 200);
    assert_eq!(param(&mut instance, cutoff), turned, "the mouse without a button leaves the knob alone");
    mouse.button(BUTTON_RELEASE_EVENT, knob);
    pump(&mut instance, 60);
    mouse.drag(&mut instance, knob, (knob.0, knob.1 + 30.0));
    assert!(param(&mut instance, cutoff) < turned, "a new press takes hold of it again");
    gui.hide(&instance.plugin_handle()).unwrap();
    gui.destroy(&instance.plugin_handle());
}
