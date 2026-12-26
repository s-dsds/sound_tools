//! Replays real X11 pointer sequences against a live window and checks what the widgets saw.
//!
//! Needs an X11 display; skipped where there is none (CI).
#![cfg(target_os = "linux")]

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use ui_kit::{open, App, KnobStyle, Pos, Rect, Ui, Waker, WindowOptions};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ButtonPressEvent, ConnectionExt, EventMask, FocusOutEvent, KeyButMask, MapState, MotionNotifyEvent,
    NotifyDetail, NotifyMode, Window, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, FOCUS_OUT_EVENT, MOTION_NOTIFY_EVENT,
};
use x11rb::rust_connection::RustConnection;

const KNOB: Rect = Rect::new(40.0, 40.0, 80.0, 110.0);
const SLIDER: Rect = Rect::new(160.0, 60.0, 200.0, 30.0);
const BUTTON: Rect = Rect::new(160.0, 120.0, 100.0, 30.0);

#[derive(Default)]
struct Seen {
    knob: f64,
    slider: f64,
    /// Gestures completed on the knob (began .. ended).
    knob_gestures: u32,
    clicks: u32,
    waker: Option<Waker>,
    frames: u64,
    /// What the frames knew of the pointer: where it is, whether the button is down, and how often it went
    /// down, came up and was taken out of the hand.
    mouse: Pos,
    down: bool,
    presses: u32,
    releases: u32,
    let_gos: u32,
    /// One line per frame that carried pointer activity, for failure messages.
    trace: Vec<String>,
}

struct Probe(Arc<Mutex<Seen>>);

impl App for Probe {
    fn frame(&mut self, ui: &mut Ui) {
        let mut seen = self.0.lock().unwrap();
        seen.frames += 1;
        let i = ui.input;
        if i.pressed || i.released || i.down || i.mouse_delta != Pos::default() {
            let line = format!(
                "frame {} t={:.3} at ({:.0},{:.0}) in={} down={} pressed={} released={}",
                seen.frames, i.time, i.mouse.x, i.mouse.y, i.mouse_in, i.down, i.pressed, i.released
            );
            seen.trace.push(line);
        }
        (seen.mouse, seen.down) = (i.mouse, i.down);
        seen.presses += u32::from(i.pressed);
        seen.releases += u32::from(i.released);
        seen.let_gos += u32::from(i.let_go);
        let style = KnobStyle { label: "Knob", value_text: "", bipolar: false, color: ui.theme.accent };
        let slide = ui.knob(Ui::id("knob"), KNOB, seen.knob, 0.5, style);
        if let Some(v) = slide.value {
            seen.knob = v;
        }
        if slide.ended {
            seen.knob_gestures += 1;
        }
        if let Some(v) = ui.slider(Ui::id("slider"), SLIDER, seen.slider, 0.5, ui.theme.accent2).value {
            seen.slider = v;
        }
        seen.clicks += u32::from(ui.button(Ui::id("button"), BUTTON, "Button"));
    }
}

/// Finds the deepest window titled `title`.
///
/// The window manager wraps the window in a frame that carries the same title, and events sent
/// to the frame go nowhere, so the innermost match is the one that belongs to the toolkit.
fn find_window(conn: &RustConnection, parent: Window, title: &[u8], depth: u32) -> Option<(u32, Window)> {
    let children = conn.query_tree(parent).ok()?.reply().ok()?.children;
    let deeper = children.into_iter().filter_map(|child| find_window(conn, child, title, depth + 1)).max_by_key(|m| m.0);
    deeper.or_else(|| {
        let name = conn.get_property(false, parent, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 256).ok()?.reply().ok()?;
        (name.value == title).then_some((depth, parent))
    })
}

/// A window with a knob and a slider, plus an X connection to feed it events.
///
/// There is one at a time. The real pointer may rest where the windows are, and the server tells a window
/// where it is whenever that window comes up under it, or another one that was over it goes. That is right,
/// but it is not what the test says of the pointer.
struct Rig {
    window: ui_kit::baseview::Window,
    conn: RustConnection,
    root: Window,
    id: Window,
    seen: Arc<Mutex<Seen>>,
    /// Physical pixels per logical pixel.
    scale: f32,
    /// Given back when the window is gone.
    _turn: MutexGuard<'static, ()>,
}

impl Rig {
    fn new(title: &str) -> Option<Self> {
        if std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
            return None;
        }
        static TURN: Mutex<()> = Mutex::new(());
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let seen = Arc::new(Mutex::new(Seen { knob: 0.5, slider: 0.5, ..Seen::default() }));
        let options = WindowOptions { title: title.to_owned(), width: 400.0, height: 200.0, ..WindowOptions::default() };
        let window = open(options, None, {
            let seen = Arc::clone(&seen);
            move |waker| {
                seen.lock().unwrap().waker = Some(waker);
                Probe(seen)
            }
        })
        .unwrap();
        window.show().unwrap();

        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        // Wait until the window is drawing and the window manager has finished re-parenting it.
        let mut id = None;
        let mut stable = 0;
        for _ in 0..300 {
            let found = find_window(&conn, root, title.as_bytes(), 0);
            stable = if found.is_some() && found == id { stable + 1 } else { 0 };
            id = found;
            if stable >= 10 && seen.lock().unwrap().frames > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let id = id.expect("the window should appear").1;
        let geometry = conn.get_geometry(id).unwrap().reply().unwrap();
        Some(Self { window, conn, root, id, seen, scale: f32::from(geometry.width) / 400.0, _turn: turn })
    }

    fn send(&self, event: impl Into<[u8; 32]>) {
        self.conn.send_event(false, self.id, EventMask::NO_EVENT, event).unwrap();
        self.conn.flush().unwrap();
    }

    /// Waits until a frame has seen it, however long a busy machine takes for that.
    #[track_caller]
    fn until(&self, what: &str, so: impl Fn(&Seen) -> bool) {
        let begun = Instant::now();
        while !so(&self.seen()) {
            assert!(begun.elapsed() < Duration::from_secs(20), "never {what}\n{}", self.seen().trace.join("\n"));
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn pointer(&self, response_type: u8, x: f32, y: f32, button: u8, held: bool) -> ButtonPressEvent {
        ButtonPressEvent {
            response_type,
            detail: button,
            sequence: 0,
            time: x11rb::CURRENT_TIME,
            root: self.root,
            event: self.id,
            child: x11rb::NONE,
            root_x: 0,
            root_y: 0,
            event_x: (x * self.scale) as i16,
            event_y: (y * self.scale) as i16,
            state: if held { KeyButMask::BUTTON1 } else { KeyButMask::default() },
            same_screen: true,
        }
    }

    #[track_caller]
    fn move_to(&self, x: f32, y: f32, held: bool) {
        let e = self.pointer(MOTION_NOTIFY_EVENT, x, y, 0, held);
        self.send(MotionNotifyEvent {
            response_type: e.response_type,
            detail: x11rb::protocol::xproto::Motion::NORMAL,
            sequence: 0,
            time: e.time,
            root: e.root,
            event: e.event,
            child: e.child,
            root_x: 0,
            root_y: 0,
            event_x: e.event_x,
            event_y: e.event_y,
            state: e.state,
            same_screen: true,
        });
        // Whole pixels of the screen.
        self.until("moved", |seen| seen.mouse.distance(Pos::new(x, y)) < 1.5);
    }

    /// Where the pointer is: the window hears of a place only when it moves.
    #[track_caller]
    fn press(&self, x: f32, y: f32) {
        let before = self.seen().presses;
        self.send(self.pointer(BUTTON_PRESS_EVENT, x, y, 1, false));
        self.until("pressed", |seen| seen.presses > before);
    }

    #[track_caller]
    fn release(&self, x: f32, y: f32) {
        let (before, held) = {
            let seen = self.seen();
            (seen.releases, seen.down)
        };
        self.send(self.pointer(BUTTON_RELEASE_EVENT, x, y, 1, true));
        if held {
            self.until("released", |seen| seen.releases > before);
        } else {
            // No frame shows a release of nothing. It was heard once the window knows what came after it.
            self.move_to(x + 4.0, y, false);
        }
    }

    /// The window is told it lost keyboard focus (another window was activated, a grab, ...).
    fn lose_focus(&self) {
        self.send(FocusOutEvent {
            response_type: FOCUS_OUT_EVENT,
            detail: NotifyDetail::NONLINEAR,
            sequence: 0,
            event: self.id,
            mode: NotifyMode::NORMAL,
        });
    }

    /// Hidden and shown again with the button down; it may come up meanwhile, which the window never hears.
    /// The pointer is anywhere after that.
    #[track_caller]
    fn hide_and_show(&self) {
        let before = self.seen().let_gos;
        self.window.hide().unwrap();
        self.shown(false);
        self.seen().waker.as_ref().unwrap().let_go();
        self.window.show().unwrap();
        // What the server says to a window that comes up is on its way by then, before all that is sent later.
        self.shown(true);
        self.until("let go", |seen| seen.let_gos > before);
    }

    /// Waits until the window is on the screen, or off it.
    #[track_caller]
    fn shown(&self, on: bool) {
        let begun = Instant::now();
        let is = || self.conn.get_window_attributes(self.id).unwrap().reply().unwrap().map_state == MapState::VIEWABLE;
        while is() != on {
            assert!(begun.elapsed() < Duration::from_secs(20), "never {}", if on { "shown" } else { "hidden" });
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap()
    }
}

#[test]
fn dragging_a_knob_changes_it() {
    let Some(rig) = Rig::new("ui-kit pointer test: knob") else { return };
    let c = KNOB.center();
    rig.move_to(c.x, c.y, false);
    rig.press(c.x, c.y);
    for step in 1..=4 {
        rig.move_to(c.x, c.y - 10.0 * step as f32, true);
    }
    assert_eq!(rig.seen().knob_gestures, 0, "still held");
    rig.release(c.x, c.y - 40.0);
    let seen = rig.seen();
    // 40 px up at 200 px per full turn.
    assert!((seen.knob - 0.7).abs() < 0.02, "knob ended at {}\n{}", seen.knob, seen.trace.join("\n"));
    assert_eq!(seen.knob_gestures, 1);
}

#[test]
fn clicking_and_dragging_a_slider_sets_it() {
    let Some(rig) = Rig::new("ui-kit pointer test: slider") else { return };
    let y = SLIDER.center().y;
    rig.move_to(SLIDER.x + 50.0, y, false);
    rig.press(SLIDER.x + 50.0, y);
    let after_press = rig.seen().slider;
    assert!((after_press - 0.234).abs() < 0.03, "a press jumps to the pointer: {after_press}");
    rig.move_to(SLIDER.x + 150.0, y, true);
    rig.release(SLIDER.x + 150.0, y);
    let after_drag = rig.seen().slider;
    assert!((after_drag - 0.766).abs() < 0.03, "a drag follows the pointer: {after_drag}");
}

#[test]
fn a_drag_survives_the_window_losing_focus() {
    // Window managers and hosts shuffle keyboard focus around clicks. The button is still down.
    let Some(rig) = Rig::new("ui-kit pointer test: focus") else { return };
    let c = KNOB.center();
    rig.move_to(c.x, c.y, false);
    rig.press(c.x, c.y);
    rig.lose_focus();
    for step in 1..=4 {
        rig.move_to(c.x, c.y - 10.0 * step as f32, true);
    }
    assert_eq!(rig.seen().knob_gestures, 0, "still held");
    rig.release(c.x, c.y - 40.0);
    let seen = rig.seen();
    assert!((seen.knob - 0.7).abs() < 0.02, "knob ended at {}\n{}", seen.knob, seen.trace.join("\n"));
    assert_eq!(seen.knob_gestures, 1);
}

#[test]
fn a_window_that_was_hidden_holds_nothing_until_the_next_press() {
    let Some(rig) = Rig::new("ui-kit pointer test: hiding") else { return };
    let c = KNOB.center();
    rig.move_to(c.x, c.y, false);
    rig.press(c.x, c.y);
    rig.move_to(c.x, c.y - 20.0, true);
    let turned = rig.seen().knob;
    assert!(turned > 0.55, "held and turned: {turned}");
    rig.hide_and_show();
    assert_eq!(rig.seen().knob_gestures, 1, "the drag ended");
    rig.move_to(c.x, c.y + 20.0, false);
    rig.release(c.x, c.y + 20.0);
    {
        let seen = rig.seen();
        assert_eq!((seen.knob, seen.knob_gestures), (turned, 1), "{}", seen.trace.join("\n"));
    }
    rig.move_to(c.x, c.y, false);
    rig.press(c.x, c.y);
    rig.move_to(c.x, c.y + 20.0, true);
    rig.release(c.x, c.y + 20.0);
    {
        let seen = rig.seen();
        let trace = seen.trace.join("\n");
        assert!(seen.knob < turned && seen.knob_gestures == 2, "a new press takes hold of it: {}\n{trace}", seen.knob);
    }

    let b = BUTTON.center();
    rig.move_to(b.x, b.y, false);
    rig.press(b.x, b.y);
    rig.hide_and_show();
    rig.move_to(b.x, b.y, false);
    rig.release(b.x, b.y);
    assert_eq!(rig.seen().clicks, 0, "a press that was let go of is no click");
    rig.move_to(b.x, b.y, false);
    rig.press(b.x, b.y);
    rig.release(b.x, b.y);
    assert_eq!(rig.seen().clicks, 1);
}
