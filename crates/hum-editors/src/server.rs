//! What is asked of the X server and, through it, of the window manager.
//!
//! Most requests are sent and not waited for. If one is refused the server says so among the events. If the whole
//! connection is gone the next look at the events shows it, so that is not checked here.

use crate::keys::Layout;
use crate::Error;
use plugin_host::EditorSize;
use x11rb::connection::Connection;
use x11rb::cookie::VoidCookie;
use x11rb::errors::{ConnectionError, ReplyError, ReplyOrIdError};
use x11rb::properties::{WmHints, WmHintsState, WmSizeHints};
use x11rb::protocol::xkb::{self, ConnectionExt as _};
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        UTF8_STRING,
        WM_CLIENT_MACHINE,
        WM_DELETE_WINDOW,
        WM_PROTOCOLS,
        _NET_ACTIVE_WINDOW,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _NET_WM_WINDOW_TYPE_NORMAL,
    }
}

/// Windows that are smaller could hardly be taken hold of again.
const LEAST: EditorSize = EditorSize { width: 80, height: 40 };

pub(crate) struct Server {
    x: RustConnection,
    root: Window,
    black: u32,
    atoms: Atoms,
}

/// Nobody waits for the answer.
fn send(asked: Result<VoidCookie<'_, RustConnection>, ConnectionError>) {
    drop(asked);
}

impl Server {
    pub fn connect(display: Option<&str>) -> Result<Self, Error> {
        let failed = |error: &dyn std::error::Error| Error::NoDisplay(error.to_string());
        let (x, screen) = RustConnection::connect(display).map_err(|error| failed(&error))?;
        let screen = x.setup().roots.get(screen).ok_or(Error::NoDisplay("it has no screen".to_owned()))?;
        let (root, black) = (screen.root, screen.black_pixel);
        let atoms = Atoms::new(&x).map_err(|error| failed(&error))?.reply().map_err(|error| failed(&error))?;
        let server = Self { x, root, black, atoms };
        // Every server of today can do it. On one that cannot, a key that is held down looks as if it were struck
        // again and again.
        let _ = server.prepare_keyboard();
        Ok(server)
    }

    fn prepare_keyboard(&self) -> Result<(), ReplyError> {
        self.x.xkb_use_extension(1, 0)?.reply()?;
        let keyboard = xkb::ID::USE_CORE_KBD.into();
        // A key that repeats is not to look like one that comes up and goes down.
        let (flag, none) = (xkb::PerClientFlag::DETECTABLE_AUTO_REPEAT, xkb::BoolCtrl::default());
        self.x.xkb_per_client_flags(keyboard, flag, flag, none, none, none)?.reply()?;
        // Who uses this extension is told of another layout in its way only, and must ask for that.
        let changes = xkb::EventType::NEW_KEYBOARD_NOTIFY | xkb::EventType::MAP_NOTIFY;
        let parts = xkb::MapPart::KEY_TYPES | xkb::MapPart::KEY_SYMS | xkb::MapPart::MODIFIER_MAP;
        let nothing = xkb::EventType::default();
        self.x.xkb_select_events(keyboard, nothing, changes, parts, parts, &xkb::SelectEventsAux::new())?.check()
    }

    /// None if there is nothing to read just now.
    pub fn event(&self) -> Result<Option<Event>, ConnectionError> {
        self.x.poll_for_event()
    }

    pub fn flush(&self) {
        let _ = self.x.flush();
    }

    /// Returns when the server has done all that was asked so far.
    pub fn sync(&self) {
        let _ = x11rb::wrapper::ConnectionExt::sync(&self.x);
    }

    pub fn layout(&self) -> Option<Layout> {
        Layout::read(&self.x).ok()
    }

    /// A bit for every key that is down now.
    pub fn keys_down(&self) -> Option<[u8; 32]> {
        Some(self.x.query_keymap().ok()?.reply().ok()?.keys)
    }

    pub fn is_delete(&self, message: &ClientMessageEvent) -> bool {
        let first = message.data.as_data32()[0];
        message.format == 32 && message.type_ == self.atoms.WM_PROTOCOLS && first == self.atoms.WM_DELETE_WINDOW
    }

    /// A window that is not to be seen yet. It exists when this returns, so that others can use it.
    pub fn create(&self) -> Result<Window, ReplyOrIdError> {
        let window = self.x.generate_id()?;
        let events = EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::STRUCTURE_NOTIFY | EventMask::FOCUS_CHANGE;
        let look = CreateWindowAux::new().background_pixel(self.black).event_mask(events);
        let (depth, class) = (COPY_DEPTH_FROM_PARENT, WindowClass::INPUT_OUTPUT);
        let (EditorSize { width, height }, visual) = (LEAST, COPY_FROM_PARENT);
        let made = self.x.create_window(depth, window, self.root, 0, 0, width as u16, height as u16, 0, class, visual, &look)?;
        made.check()?;
        Ok(window)
    }

    /// What does not change as long as the window lives.
    pub fn introduce(&self, window: Window) {
        let (x, atoms) = (&self.x, &self.atoms);
        send(x.change_property8(PropMode::REPLACE, window, AtomEnum::WM_CLASS, AtomEnum::STRING, b"hum-editor\0Hum\0"));
        send(x.change_property32(PropMode::REPLACE, window, atoms.WM_PROTOCOLS, AtomEnum::ATOM, &[atoms.WM_DELETE_WINDOW]));
        send(x.change_property32(PropMode::REPLACE, window, atoms._NET_WM_PID, AtomEnum::CARDINAL, &[std::process::id()]));
        let machine = gethostname::gethostname();
        let machine = machine.as_encoded_bytes();
        send(x.change_property8(PropMode::REPLACE, window, atoms.WM_CLIENT_MACHINE, AtomEnum::STRING, machine));
        let hints = WmHints { input: Some(true), initial_state: Some(WmHintsState::Normal), ..WmHints::default() };
        send(hints.set(x, window));
    }

    pub fn title(&self, window: Window, title: &str) {
        let latin: Vec<u8> = title.chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect();
        send(self.x.change_property8(PropMode::REPLACE, window, AtomEnum::WM_NAME, AtomEnum::STRING, &latin));
        let (name, utf8) = (self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING);
        send(self.x.change_property8(PropMode::REPLACE, window, name, utf8, title.as_bytes()));
    }

    /// The window stays above its owner, and goes with it when that is minimised.
    pub fn owner(&self, window: Window, owner: Option<Window>) {
        let (atoms, property) = (&self.atoms, AtomEnum::WM_TRANSIENT_FOR);
        let kind = if let Some(owner) = owner {
            send(self.x.change_property32(PropMode::REPLACE, window, property, AtomEnum::WINDOW, &[owner]));
            atoms._NET_WM_WINDOW_TYPE_DIALOG
        } else {
            send(self.x.delete_property(window, property.into()));
            atoms._NET_WM_WINDOW_TYPE_NORMAL
        };
        send(self.x.change_property32(PropMode::REPLACE, window, atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &[kind]));
    }

    /// How far the user may drag the borders around an editor of this size.
    pub fn limits(&self, window: Window, size: EditorSize, resizable: bool) {
        let pair = |size: EditorSize| Some((size.width as i32, size.height as i32));
        let least = EditorSize { width: size.width.min(LEAST.width), height: size.height.min(LEAST.height) };
        let hints = if resizable {
            WmSizeHints { min_size: pair(least), ..WmSizeHints::default() }
        } else {
            WmSizeHints { min_size: pair(size), max_size: pair(size), ..WmSizeHints::default() }
        };
        send(hints.set_normal_hints(&self.x, window));
    }

    pub fn resize(&self, window: Window, size: EditorSize) {
        send(self.x.configure_window(window, &ConfigureWindowAux::new().width(size.width).height(size.height)));
    }

    pub fn show(&self, window: Window) {
        send(self.x.map_window(window));
    }

    /// To the front, also if it was minimised.
    pub fn raise(&self, window: Window) {
        self.show(window);
        send(self.x.configure_window(window, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE)));
        // The window manager may well ignore the above, but not this: the user asked for it in our own window (1).
        let message = ClientMessageEvent::new(32, window, self.atoms._NET_ACTIVE_WINDOW, [1, CURRENT_TIME, NONE, 0, 0]);
        let to = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        send(self.x.send_event(false, self.root, to, message));
    }

    /// Asks the server, and waits for the answer.
    pub fn exists(&self, window: Window) -> bool {
        self.x.get_window_attributes(window).is_ok_and(|asked| asked.reply().is_ok())
    }

    /// It may be gone already.
    pub fn destroy(&self, window: Window) {
        if let Ok(asked) = self.x.destroy_window(window) {
            asked.ignore_error();
        }
    }
}
