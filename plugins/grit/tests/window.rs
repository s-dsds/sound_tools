//! The editor inside a host's window, with a pretended mouse. Skipped quietly where there is no display.

mod common;

use common::load;
use grit::editor::{areas, HEIGHT, WIDTH};
use grit::params::{self, DEFS};
use plugin_host::Plugin;
use std::collections::HashSet;
use std::time::{Duration, Instant};
use ui_kit::{Pos, Rect};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

struct Desk {
    x: RustConnection,
    root: Window,
    ours: Window,
}

impl Desk {
    fn new() -> Option<Self> {
        std::env::var_os("DISPLAY").filter(|display| !display.is_empty())?;
        let (x, screen) = x11rb::connect(None).ok()?;
        let screen = &x.setup().roots[screen];
        let (root, black, ours) = (screen.root, screen.black_pixel, x.generate_id().unwrap());
        let look = CreateWindowAux::new().background_pixel(black);
        let (depth, visual) = (x11rb::COPY_DEPTH_FROM_PARENT, x11rb::COPY_FROM_PARENT);
        x.create_window(depth, ours, root, 0, 0, WIDTH as u16, HEIGHT as u16, 0, WindowClass::INPUT_OUTPUT, visual, &look).unwrap();
        x.map_window(ours).unwrap();
        x.sync().unwrap();
        Some(Self { x, root, ours })
    }

    fn child(&self) -> Option<Window> {
        self.x.query_tree(self.ours).unwrap().reply().unwrap().children.first().copied()
    }

    fn colours(&self) -> usize {
        let image = self.x.get_image(ImageFormat::Z_PIXMAP, self.ours, 0, 0, WIDTH as u16, HEIGHT as u16, !0).unwrap().reply().unwrap();
        image.data.chunks(4).map(<[u8]>::to_vec).collect::<HashSet<_>>().len()
    }

    fn send(&self, kind: u8, at: Pos, held: bool) {
        let window = self.child().unwrap();
        let state = if held { KeyButMask::BUTTON1 } else { KeyButMask::default() };
        let (event_x, event_y) = (at.x as i16, at.y as i16);
        if kind == MOTION_NOTIFY_EVENT {
            let event = MotionNotifyEvent {
                response_type: kind,
                detail: Motion::NORMAL,
                sequence: 0,
                time: x11rb::CURRENT_TIME,
                root: self.root,
                event: window,
                child: x11rb::NONE,
                root_x: event_x,
                root_y: event_y,
                event_x,
                event_y,
                state,
                same_screen: true,
            };
            self.x.send_event(false, window, EventMask::NO_EVENT, event).unwrap();
        } else {
            let event = ButtonPressEvent {
                response_type: kind,
                detail: 1,
                sequence: 0,
                time: x11rb::CURRENT_TIME,
                root: self.root,
                event: window,
                child: x11rb::NONE,
                root_x: event_x,
                root_y: event_y,
                event_x,
                event_y,
                state,
                same_screen: true,
            };
            self.x.send_event(false, window, EventMask::NO_EVENT, event).unwrap();
        }
        self.x.flush().unwrap();
    }

    /// Presses at `from`, goes to `to` and lets go, `slowly` times as slow as a quick hand.
    fn drag(&self, plugin: &mut Plugin, from: Pos, to: Pos, slowly: u64) {
        self.send(MOTION_NOTIFY_EVENT, from, false);
        pump(plugin, 40 * slowly);
        self.send(BUTTON_PRESS_EVENT, from, false);
        pump(plugin, 60 * slowly);
        for step in 1..=6 {
            let u = step as f32 / 6.0;
            self.send(MOTION_NOTIFY_EVENT, Pos::new(from.x + (to.x - from.x) * u, from.y + (to.y - from.y) * u), true);
            pump(plugin, 30 * slowly);
        }
        self.send(BUTTON_RELEASE_EVENT, to, true);
        pump(plugin, 80 * slowly);
    }
}

fn pump(plugin: &mut Plugin, milliseconds: u64) {
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_millis(milliseconds) {
        plugin.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn value(plugin: &Plugin, index: usize) -> f64 {
    plugin.param_value(DEFS[index].id).unwrap()
}

#[test]
fn the_window_draws_and_its_pictures_can_be_dragged() {
    let Some(desk) = Desk::new() else { return };
    let mut plugin = load();
    let size = plugin.open_editor(desk.ours, 1.0).unwrap();
    assert_eq!((size.width, size.height), (WIDTH as u32, HEIGHT as u32));
    let begun = Instant::now();
    while desk.colours() < 20 {
        assert!(begun.elapsed() < Duration::from_secs(60), "it draws nothing");
        pump(&mut plugin, 50);
    }

    let places = areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT));
    let third = places.cards.column(2, 4, 8.0).center();
    // A busy machine draws late: a few tries, each with more time.
    let until = |plugin: &mut Plugin, from: Pos, to: Pos, done: &dyn Fn(&Plugin) -> bool| {
        [1, 4, 12].iter().any(|slowly| {
            desk.drag(plugin, from, to, *slowly);
            done(plugin)
        })
    };
    assert!(until(&mut plugin, third, third, &|p| value(p, params::MODEL) == 2.0), "a click chooses a machine");

    let wave = Pos::new(places.wave.x + 150.0, places.wave.center().y);
    assert!(until(&mut plugin, wave, Pos::new(wave.x, wave.y - 60.0), &|p| value(p, params::DRIVE) > 3.0), "up is louder");
    let rate = |p: &Plugin| value(p, params::OWN_RATE) == 1.0 && value(p, params::RATE) < 15_000.0;
    assert!(until(&mut plugin, wave, Pos::new(wave.x + 80.0, wave.y), &rate), "sideways is a lower rate, from the machine's own on");

    let cycles = Pos::new(places.cycles.x + 60.0, places.cycles.center().y);
    let up = |p: &Plugin| value(p, params::PITCH) >= 1.0 && value(p, params::PITCH).fract() == 0.0;
    assert!(until(&mut plugin, cycles, Pos::new(cycles.x, cycles.y - 50.0), &up), "whole semitones");

    plugin.close_editor();
    desk.x.sync().unwrap();
    let begun = Instant::now();
    while desk.child().is_some() {
        assert!(begun.elapsed() < Duration::from_secs(60), "it stays after closing");
        std::thread::sleep(Duration::from_millis(5));
    }
    plugin.open_editor(desk.ours, 1.0).unwrap();
    plugin.close_editor();
}
