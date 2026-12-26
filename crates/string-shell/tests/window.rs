//! The editor windows with a real mouse, as far as X11 lets a test pretend one.
//!
//! Skipped quietly where there is no display, or one that never shows anything.

mod common;

use clack_extensions::gui::{GuiApiType, GuiConfiguration, PluginGui};
use clack_host::events::io::EventBuffer;
use common::{new_instance, param, peak, save, Instance, Rig};
use std::ffi::CString;
use std::time::Duration;
use string_engine::params::{box_at, hand, play, rig, HAND, PLAY, RIG};
use string_engine::patch::{Groove, Step};
use string_engine::rig::{End, BOXES};
use string_engine::{Kind, Patch};
use string_shell::editor::{spots, Tab, WIDTH};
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

/// Runs the host's event loop until something is so, but for no longer than 4 s: on a busy machine without
/// a graphics card a frame can take long, and the window acts on the mouse when it draws.
fn until(instance: &mut Instance, mut so: impl FnMut(&mut Instance) -> bool) -> bool {
    let begun = std::time::Instant::now();
    loop {
        if so(instance) {
            return true;
        }
        if begun.elapsed() > Duration::from_secs(4) {
            return false;
        }
        pump(instance, 10);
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
        pump(instance, 20);
    }

    /// Drags, or clicks where it is the same place, until something is so. The real pointer passing over the
    /// window can spoil a pretend drag: a few tries.
    fn drag_until(
        &self, instance: &mut Instance, from: (f32, f32), to: (f32, f32), mut so: impl FnMut(&mut Instance) -> bool,
    ) -> bool {
        (0..3).any(|_| {
            self.drag(instance, from, to);
            let done = until(instance, &mut so);
            if !done {
                println!("nothing came of the drag from {from:?} to {to:?}");
            }
            done
        })
    }
}

fn middle(r: ui_kit::Rect) -> (f32, f32) {
    (r.center().x, r.center().y)
}

/// The tests take turns: a window under another one is not drawn, and gets the real pointer when that one goes.
fn one_window() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Opens the window of an instrument with a title of its own; None where nothing can be seen.
fn open(instance: &mut Instance, title: String) -> Option<(PluginGui, Mouse)> {
    if !cfg!(target_os = "linux") || std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
        return None;
    }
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
fn the_mouse_moves_the_hand_picks_a_style_and_draws_a_step() {
    let _alone = one_window();
    for kind in [Kind::Upright, Kind::Wacka] {
        let mut instance = new_instance(kind);
        let Some((gui, mouse)) = open(&mut instance, format!("{} window test", kind.name())) else { return };

        let place = HAND.at(hand::PLACE);
        let before = param(&mut instance, place).unwrap();
        let attack = param(&mut instance, HAND.at(hand::HARD)).unwrap();
        let grip = middle(spots::hand(kind, before as f32, attack as f32));
        let moved = mouse.drag_until(
            &mut instance, grip, (grip.0 + 60.0, grip.1), |i| param(i, place).unwrap() > before + 0.1,
        );
        assert!(moved, "{}: a drag along the strings moves where they are struck", kind.name());

        let chip = middle(spots::style(4));
        let picked = mouse.drag_until(&mut instance, chip, chip, |i| param(i, PLAY.at(play::STYLE)) == Some(4.0));
        assert!(picked, "{}: a click on a chip picks the style", kind.name());

        let (tab, lane) = (middle(spots::tab(Tab::Groove)), spots::lane());
        let first = (lane.x + lane.w / 32.0, lane.y + 0.5 * lane.h);
        let drawn = (0..3).any(|_| {
            mouse.drag(&mut instance, tab, tab);
            mouse.drag(&mut instance, first, first);
            until(&mut instance, |i| Patch::from_json(kind, &save(i)).unwrap().grooves[0].steps[0].on)
        });
        assert!(drawn, "{}: a click among the steps adds one", kind.name());

        gui.hide(&instance.plugin_handle()).unwrap();
        gui.destroy(&instance.plugin_handle());
    }
}

#[test]
fn a_box_is_switched_off_and_dragged_into_another_place() {
    let _alone = one_window();
    let kind = Kind::Offbeat;
    let mut instance = new_instance(kind);
    let Some((gui, mouse)) = open(&mut instance, format!("{} rig test", kind.name())) else { return };
    let rig = |i: &mut Instance| Patch::from_json(kind, &save(i)).unwrap().rig;
    let before = rig(&mut instance);
    let place = (0..BOXES as u8).find(|p| before.device((*p).into()).is_some()).unwrap();
    let (tab, switch) = (middle(spots::tab(Tab::Rig)), box_at(place.into(), 0));
    let laid = spots::boxes(kind, &before);

    let on = param(&mut instance, switch).unwrap();
    let lamp = middle(laid.lamp(place).unwrap());
    let switched = (0..3).any(|_| {
        mouse.drag(&mut instance, tab, tab);
        mouse.drag(&mut instance, lamp, lamp);
        until(&mut instance, |i| param(i, switch) != Some(on))
    });
    assert!(switched, "a click on the lamp is a parameter of the host");

    // To the lower left corner, where nothing stands.
    let (from, canvas) = (laid.place(place).unwrap(), spots::canvas());
    let to = (canvas.x + 130.0, canvas.bottom() - 60.0);
    let at = |r: &string_engine::Rig| { let b = r.boxes[usize::from(place)].unwrap(); (b.x, b.y) };
    let moved = mouse.drag_until(&mut instance, (from.x + 30.0, from.bottom() - 20.0), to, |i| at(&rig(i)) != at(&before));
    assert!(moved, "the box went along");
    let after = rig(&mut instance);
    assert_eq!(after.cables, before.cables, "and its cables with it");

    gui.hide(&instance.plugin_handle()).unwrap();
    gui.destroy(&instance.plugin_handle());
}

/// Plays for `milliseconds` while the host's event loop runs; the highest peak heard.
fn listen(rig: &mut Rig, milliseconds: u64) -> f32 {
    let mut top = 0.0f32;
    for _ in 0..milliseconds.div_ceil(5) {
        rig.instance.call_on_main_thread_callback();
        top = top.max(peak(&rig.block(256, 2, &EventBuffer::new())[0]));
        std::thread::sleep(Duration::from_millis(5));
    }
    top
}

/// The same until something is heard, but for no longer than 8 s: on a busy machine without a graphics
/// card a frame can take long, and the window acts on the mouse when it draws.
fn wait_for_sound(rig: &mut Rig) -> f32 {
    let begun = std::time::Instant::now();
    let mut top = 0.0;
    while top <= 0.05 && begun.elapsed() < Duration::from_secs(8) {
        top = listen(rig, 20);
    }
    println!("heard {top:.2} after {:.2} s", begun.elapsed().as_secs_f32());
    top
}

/// Until a parameter is there, but for no longer than 8 s.
fn wait_for(rig: &mut Rig, index: usize, value: f64) {
    let begun = std::time::Instant::now();
    while param(&mut rig.instance, index) != Some(value) && begun.elapsed() < Duration::from_secs(8) {
        listen(rig, 20);
    }
}

#[test]
fn what_the_mouse_holds_is_let_go_when_the_window_is_hidden() {
    let _alone = one_window();
    let kind = Kind::Roots;
    // A pattern goes on for as long as a key is held.
    let mut four = Groove::empty();
    for i in [0, 4, 8, 12] {
        four.steps[i] = Step { on: true, velocity: 0.9, length: 0.5, ..Step::OFF };
    }
    let mut patch = Patch::init(kind).with("groove_on", 1.0).groove(0, four);
    // An echo that only hears what is thrown into it.
    let mut board = patch.board();
    let echo = End::Box(board.put("tape_echo", (3.0, 1.5), &[]).unwrap());
    board.rig.connect(End::Input(0), echo, 0.0).unwrap();
    board.rig.connect(echo, End::Output, 1.0).unwrap();
    patch.set_board(&board);
    let mut rig = Rig::with(&patch);
    let Some((gui, mouse)) = open(&mut rig.instance, "Roots hiding test".to_owned()) else { return };

    let (key, along) = (middle(spots::key(kind, 40)), middle(spots::key(kind, 45)));
    mouse.go(false, key);
    listen(&mut rig, 60);
    mouse.button(BUTTON_PRESS_EVENT, key);
    let held = wait_for_sound(&mut rig);
    assert!(held > 0.05, "a key held with the mouse plays: {held}");
    gui.hide(&rig.instance.plugin_handle()).unwrap();
    listen(&mut rig, 4000);
    let hidden = listen(&mut rig, 700);
    assert!(hidden < 0.01, "it plays on in a hidden window: {hidden}");
    gui.show(&rig.instance.plugin_handle()).unwrap();
    listen(&mut rig, 500);
    mouse.go(false, along);
    let shown = listen(&mut rig, 700);
    assert!(shown < 0.01, "shown again, the mouse without a button plays: {shown}");
    // The release arrives late, or never; the next press is a new one.
    mouse.button(BUTTON_RELEASE_EVENT, along);
    listen(&mut rig, 60);
    mouse.button(BUTTON_PRESS_EVENT, along);
    let again = wait_for_sound(&mut rig);
    assert!(again > 0.05, "a new press plays again: {again}");
    mouse.button(BUTTON_RELEASE_EVENT, along);

    // The throw of the rig, on its page.
    let throw = RIG.at(rig::THROW);
    let (tab, button) = (middle(spots::tab(Tab::Rig)), middle(spots::throw()));
    mouse.button(BUTTON_PRESS_EVENT, tab);
    mouse.button(BUTTON_RELEASE_EVENT, tab);
    mouse.button(BUTTON_PRESS_EVENT, button);
    wait_for(&mut rig, throw, 1.0);
    assert_eq!(param(&mut rig.instance, throw), Some(1.0), "held down");
    gui.hide(&rig.instance.plugin_handle()).unwrap();
    wait_for(&mut rig, throw, 0.0);
    assert_eq!(param(&mut rig.instance, throw), Some(0.0), "in a hidden window");
    gui.show(&rig.instance.plugin_handle()).unwrap();
    listen(&mut rig, 500);
    mouse.go(false, (500.0, 300.0));
    listen(&mut rig, 100);
    assert_eq!(param(&mut rig.instance, throw), Some(0.0), "shown again");
    gui.hide(&rig.instance.plugin_handle()).unwrap();
    gui.destroy(&rig.instance.plugin_handle());
}
