//! A window that was closed is gone, its thread included: the program may end then, or a host unload the plugin.
//!
//! Needs an X11 display; skipped where there is none (CI).
#![cfg(target_os = "linux")]

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ui_kit::{open, App, Ui, WindowOptions};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, Window};
use x11rb::rust_connection::RustConnection;

#[derive(Default)]
struct Life {
    frames: AtomicU32,
    going: AtomicBool,
    gone: AtomicBool,
}

/// Takes its time to go, as an OpenGL driver may.
struct Slow(Arc<Life>);

impl App for Slow {
    fn frame(&mut self, _ui: &mut Ui) {
        self.0.frames.fetch_add(1, Ordering::SeqCst);
    }
}

impl Drop for Slow {
    fn drop(&mut self) {
        self.0.going.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(300));
        self.0.gone.store(true, Ordering::SeqCst);
    }
}

fn until(what: &str, so: impl Fn() -> bool) {
    let begun = Instant::now();
    while !so() {
        assert!(begun.elapsed() < Duration::from_secs(20), "never {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The deepest window of that title: a window manager gives its frame the same one.
fn find(conn: &RustConnection, parent: Window, title: &str) -> Option<Window> {
    let children = conn.query_tree(parent).ok()?.reply().ok()?.children;
    children.into_iter().find_map(|child| find(conn, child, title)).or_else(|| {
        let name = conn.get_property(false, parent, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 256).ok()?.reply().ok()?;
        (name.value == title.as_bytes()).then_some(parent)
    })
}

/// Clicks the cross in the window's title bar.
fn ask_to_close(title: &str) {
    let (conn, screen) = x11rb::connect(None).unwrap();
    let id = find(&conn, conn.setup().roots[screen].root, title).expect("the window is there");
    let atom = |name: &[u8]| conn.intern_atom(false, name).unwrap().reply().unwrap().atom;
    let message = ClientMessageEvent::new(32, id, atom(b"WM_PROTOCOLS"), [atom(b"WM_DELETE_WINDOW"), 0, 0, 0, 0]);
    conn.send_event(false, id, EventMask::NO_EVENT, message).unwrap().check().unwrap();
}

fn opened(title: &str) -> Option<(ui_kit::Window, Arc<Life>)> {
    if std::env::var_os("DISPLAY").is_none_or(|display| display.is_empty()) {
        return None;
    }
    let life = Arc::new(Life::default());
    let theirs = Arc::clone(&life);
    let window = open(WindowOptions { title: title.into(), ..WindowOptions::default() }, None, move |_| Slow(theirs)).unwrap();
    window.show().unwrap();
    until("drawn", || life.frames.load(Ordering::SeqCst) > 0);
    Some((window, life))
}

#[test]
fn a_window_that_is_closing_by_itself_is_waited_for() {
    let title = "ui-kit closing test";
    let Some((window, life)) = opened(title) else { return };
    ask_to_close(title);
    until("on its way out", || life.going.load(Ordering::SeqCst));
    drop(window);
    assert!(life.gone.load(Ordering::SeqCst), "its thread was still at work");
}

#[test]
fn a_window_that_the_host_closes_is_gone_every_time() {
    for round in 0..10 {
        let Some((window, life)) = opened("ui-kit closing test, by the host") else { return };
        drop(window);
        assert!(life.gone.load(Ordering::SeqCst), "its thread was still at work in round {round}");
    }
}
