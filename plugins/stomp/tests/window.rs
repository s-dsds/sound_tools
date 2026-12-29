//! The editor window with a real mouse, as far as X11 lets a test pretend one.
//!
//! Skipped quietly where there is no display, or one that never shows anything.

use clack_extensions::gui::{GuiApiType, GuiConfiguration, PluginGui};
use clack_extensions::params::PluginParams;
use clack_host::prelude::*;
use stomp::editor::{spots, WIDTH};
use stomp::PLUGIN_ID;
use stomp_engine::params::{stage, TABLE};
use std::ffi::CString;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ButtonPressEvent, ConnectionExt, EventMask, ImageFormat, KeyButMask, Motion, MotionNotifyEvent, Window, BUTTON_PRESS_EVENT,
    BUTTON_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
};
use x11rb::rust_connection::RustConnection;

/// Of the second stage.
const FREQ: usize = stage(1) + stage::BELL_FREQ;
const GAIN: usize = stage(1) + stage::BELL_GAIN;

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
    std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("stomp-window-tests-no-sounds"));
    // SAFETY: the descriptor is the plugin's own static entry point.
    let entry = unsafe { PluginEntry::load_from_raw(&stomp::clap_entry, c"/test/stomp.clap") }.unwrap();
    let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
    Instance::new(|_| Quiet, |_| (), &entry, &CString::new(PLUGIN_ID).unwrap(), &info).unwrap()
}

fn param(instance: &mut Instance, index: usize) -> f64 {
    let plugin = instance.plugin_handle();
    let params = plugin.get_extension::<PluginParams>().unwrap();
    params.get_value(&plugin, ClapId::new(TABLE[index].id)).unwrap()
}

/// The value once it has stopped moving: on a busy machine the window still works through the last
/// moves of the mouse when they have long been sent.
fn settled(instance: &mut Instance, index: usize) -> f64 {
    let (mut last, mut calm) = (param(instance, index), 0);
    for _ in 0..100 {
        pump(instance, 50);
        let now = param(instance, index);
        calm = if now == last { calm + 1 } else { 0 };
        last = now;
        if calm == 8 {
            break;
        }
    }
    last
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
fn dragging_in_the_equaliser_of_a_stage_moves_its_bell_both_ways() {
    let mut instance = new_instance();
    let Some((gui, mouse)) = open(&mut instance, "Stomp window test") else { return };
    let picture = spots::bell();
    let from = (picture.center().x, picture.center().y);
    let before = (param(&mut instance, FREQ), param(&mut instance, GAIN));
    // The real pointer passing over the window can spoil a pretend drag: a few tries, each with more time.
    let moved = [1, 3, 8].iter().any(|slowly| {
        mouse.drag_slowly(&mut instance, from, (from.0 - 60.0, from.1 - 25.0), *slowly);
        param(&mut instance, FREQ) < 0.8 * before.0 && param(&mut instance, GAIN) > before.1 + 1.0
    });
    assert!(moved, "from {before:?} to {:?}", (param(&mut instance, FREQ), param(&mut instance, GAIN)));
    let after = settled(&mut instance, FREQ);
    mouse.go(false, (from.0 + 80.0, from.1));
    assert_eq!(settled(&mut instance, FREQ), after, "without a button the mouse moves nothing");

    // It can be closed and opened again.
    gui.hide(&instance.plugin_handle()).unwrap();
    pump(&mut instance, 100);
    gui.show(&instance.plugin_handle()).unwrap();
    pump(&mut instance, 100);
    gui.hide(&instance.plugin_handle()).unwrap();
    gui.destroy(&instance.plugin_handle());
}
