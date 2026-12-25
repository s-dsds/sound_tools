//! The editor windows with a real mouse, as far as X11 lets a test pretend one.
//!
//! Skipped quietly where there is no display, or one that never shows anything.

mod common;

use clack_extensions::gui::{GuiApiType, GuiConfiguration, PluginGui};
use common::{new_instance, param, save, Instance};
use std::ffi::CString;
use std::time::Duration;
use string_engine::params::{hand, play, HAND, PLAY};
use string_engine::{Kind, Patch};
use string_shell::editor::{spots, WIDTH};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ButtonPressEvent, ConnectionExt, EventMask, ImageFormat, KeyButMask, Motion, MotionNotifyEvent, Window, BUTTON_PRESS_EVENT,
    BUTTON_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
};
use x11rb::rust_connection::RustConnection;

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
        self.go(false, from);
        pump(instance, 40);
        self.button(BUTTON_PRESS_EVENT, from);
        pump(instance, 50);
        for step in 1..=8 {
            let u = step as f32 / 8.0;
            self.go(true, (from.0 + (to.0 - from.0) * u, from.1 + (to.1 - from.1) * u));
            pump(instance, 30);
        }
        self.button(BUTTON_RELEASE_EVENT, to);
        pump(instance, 80);
    }
}

/// Opens the window of an instrument; None where nothing can be seen.
fn open(kind: Kind) -> Option<(Instance, PluginGui, Mouse)> {
    if !cfg!(target_os = "linux") || std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
        return None;
    }
    let title = format!("{} window test", kind.name());
    let mut instance = new_instance(kind);
    let gui = instance.plugin_handle().get_extension::<PluginGui>().unwrap();
    let plugin = instance.plugin_handle();
    gui.create(&plugin, GuiConfiguration { api_type: GuiApiType::X11, is_floating: true }).unwrap();
    gui.set_scale(&plugin, 1.0).unwrap();
    gui.suggest_title(&plugin, &CString::new(title.clone()).unwrap());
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
        pump(&mut instance, 10);
    }
    let window = found.expect("the editor window should appear").1;
    let size = conn.get_geometry(window).unwrap().reply().unwrap();
    let drawn = (0..30).any(|_| {
        pump(&mut instance, 100);
        let image = conn.get_image(ImageFormat::Z_PIXMAP, window, 0, 0, size.width, size.height, !0).unwrap().reply();
        image.is_ok_and(|image| image.data.chunks(4).any(|pixel| pixel != &image.data[..4]))
    });
    if !drawn {
        eprintln!("skipped: the editor window never drew on this display");
        gui.destroy(&instance.plugin_handle());
        return None;
    }
    Some((instance, gui, Mouse { scale: f32::from(size.width) / WIDTH, conn, root, window }))
}

#[test]
fn the_mouse_moves_the_hand_picks_a_style_and_draws_a_step() {
    for kind in [Kind::Upright, Kind::Wacka] {
        let Some((mut instance, gui, mouse)) = open(kind) else { return };
        let middle = |r: ui_kit::Rect| (r.center().x, r.center().y);

        // The real pointer passing over the window can spoil a pretend drag: a few tries each.
        let place = HAND.at(hand::PLACE);
        let before = param(&mut instance, place).unwrap();
        let hand = middle(spots::hand(kind, before as f32));
        let moved = (0..3).any(|_| {
            mouse.drag(&mut instance, hand, (hand.0 + 40.0, hand.1));
            param(&mut instance, place).unwrap() > before
        });
        assert!(moved, "{}: dragging the hand towards the bridge moves where it strikes", kind.name());

        let knob = middle(spots::first_knob(kind));
        let before = param(&mut instance, place).unwrap();
        let turned = (0..3).any(|_| {
            mouse.drag(&mut instance, knob, (knob.0, knob.1 + 30.0));
            param(&mut instance, place).unwrap() < before
        });
        assert!(turned, "{}: and the knob does the same", kind.name());

        let pad = middle(spots::style(4));
        let picked = (0..3).any(|_| {
            mouse.drag(&mut instance, pad, pad);
            param(&mut instance, PLAY.at(play::STYLE)) == Some(4.0)
        });
        assert!(picked, "{}: a click on a pad picks the style", kind.name());

        let lane = spots::lane();
        let first = (lane.x + lane.w / 32.0, lane.y + 0.5 * lane.h);
        let drawn = (0..3).any(|_| {
            mouse.drag(&mut instance, first, first);
            Patch::from_json(kind, &save(&mut instance)).unwrap().grooves[0].steps[0].on
        });
        assert!(drawn, "{}: a click in the lane adds a step", kind.name());

        gui.hide(&instance.plugin_handle()).unwrap();
        gui.destroy(&instance.plugin_handle());
    }
}
