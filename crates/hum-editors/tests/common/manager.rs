//! A window manager of the least kind: it puts windows into frames, gives them the keyboard, and holds them to the
//! sizes they allow. Real ones do the same, so what goes wrong here goes wrong there.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::properties::WmSizeHints;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::CURRENT_TIME;

/// The border at the top, with the name.
pub const TOP: i16 = 24;

#[derive(Default)]
pub struct Seen {
    /// The frame of each window.
    pub frames: HashMap<Window, Window>,
    /// Every size that a window asked for after it was there.
    pub asked: Vec<(u16, u16)>,
    /// Windows that wanted to be the active one, and who said so: 1 is a program, 2 the user.
    pub activated: Vec<(Window, u32)>,
}

pub struct Manager {
    seen: Arc<Mutex<Seen>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Manager {
    /// `tile`: every window gets this size, whatever it wants.
    pub fn start(tile: Option<(u16, u16)>) -> Self {
        let (x, screen) = x11rb::connect(None).unwrap();
        let root = x.setup().roots[screen].root;
        let rule = ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY);
        x.change_window_attributes(root, &rule).unwrap().check().expect("no other window manager");
        let (seen, stop) = (Arc::new(Mutex::new(Seen::default())), Arc::new(AtomicBool::new(false)));
        let active = x.intern_atom(false, b"_NET_ACTIVE_WINDOW").unwrap().reply().unwrap().atom;
        let work = Work { x, root, active, tile, seen: Arc::clone(&seen) };
        let over = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            while !over.load(SeqCst) {
                while let Some(event) = work.x.poll_for_event().unwrap() {
                    work.handle(&event);
                }
                work.x.flush().unwrap();
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        Self { seen, stop, thread: Some(thread) }
    }

    pub fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap()
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        let _ = self.thread.take().map(JoinHandle::join);
    }
}

struct Work {
    x: RustConnection,
    root: Window,
    active: Atom,
    tile: Option<(u16, u16)>,
    seen: Arc<Mutex<Seen>>,
}

impl Work {
    /// Windows may go at any time, so no answer is a must.
    fn handle(&self, event: &Event) {
        match event {
            Event::MapRequest(event) => self.show(event.window),
            Event::ConfigureRequest(event) => {
                let framed = self.seen.lock().unwrap().frames.contains_key(&event.window);
                let sized = event.value_mask.contains(ConfigWindow::WIDTH);
                if framed && sized {
                    self.seen.lock().unwrap().asked.push((event.width, event.height));
                }
                if sized {
                    self.size(event.window, (event.width, event.height));
                }
            }
            Event::ClientMessage(event) if event.type_ == self.active => {
                self.seen.lock().unwrap().activated.push((event.window, event.data.as_data32()[0]));
                self.to_front(event.window);
            }
            Event::DestroyNotify(event) => {
                if let Some(frame) = self.seen.lock().unwrap().frames.remove(&event.window) {
                    let _ = self.x.destroy_window(frame);
                }
            }
            _ => {}
        }
    }

    fn show(&self, window: Window) {
        let known = self.seen.lock().unwrap().frames.contains_key(&window);
        if !known {
            let x = &self.x;
            let Ok(place) = x.get_geometry(window).unwrap().reply() else { return };
            let frame = x.generate_id().unwrap();
            let look = CreateWindowAux::new().event_mask(EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY);
            let (depth, visual) = (x11rb::COPY_DEPTH_FROM_PARENT, x11rb::COPY_FROM_PARENT);
            let (width, height) = (place.width, place.height + TOP as u16);
            x.create_window(depth, frame, self.root, 50, 50, width, height, 0, WindowClass::INPUT_OUTPUT, visual, &look).unwrap();
            x.reparent_window(window, frame, 0, TOP).unwrap();
            x.map_window(frame).unwrap();
            self.seen.lock().unwrap().frames.insert(window, frame);
            self.size(window, (place.width, place.height));
        }
        self.x.map_window(window).unwrap();
        self.to_front(window);
    }

    fn to_front(&self, window: Window) {
        let Some(frame) = self.seen.lock().unwrap().frames.get(&window).copied() else { return };
        self.x.configure_window(frame, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE)).unwrap();
        self.x.sync().unwrap();
        self.x.set_input_focus(InputFocus::POINTER_ROOT, window, CURRENT_TIME).unwrap();
    }

    fn size(&self, window: Window, wanted: (u16, u16)) {
        let hints = WmSizeHints::get_normal_hints(&self.x, window).unwrap().reply().ok().flatten().unwrap_or_default();
        let (least, most) = (hints.min_size.unwrap_or((1, 1)), hints.max_size.unwrap_or((30_000, 30_000)));
        let allowed = (i32::from(wanted.0).clamp(least.0, most.0), i32::from(wanted.1).clamp(least.1, most.1));
        let (width, height) = self.tile.unwrap_or((allowed.0 as u16, allowed.1 as u16));
        let size = ConfigureWindowAux::new().width(u32::from(width)).height(u32::from(height));
        self.x.configure_window(window, &size).unwrap();
        if let Some(frame) = self.seen.lock().unwrap().frames.get(&window) {
            let size = ConfigureWindowAux::new().width(u32::from(width)).height(u32::from(height) + TOP as u32);
            self.x.configure_window(*frame, &size).unwrap();
        }
    }
}
