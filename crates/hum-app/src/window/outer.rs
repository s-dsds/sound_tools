//! The window as the desktop sees it: its frame, title, size and close button.
//!
//! It is ours and not baseview's, which closes its own window as soon as its close button is pressed, with no way
//! to ask about the unsaved song first. baseview's window lies inside this one and fills it.

use super::layout::Layout;
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, WindowHandle, XcbWindowHandle};
use std::num::NonZeroU32;
use x11rb::connection::Connection;
use x11rb::errors::ReplyOrIdError;
use x11rb::properties::WmSizeHints;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, InputFocus, NotifyDetail, NotifyMode, PropMode, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

x11rb::atom_manager! {
    /// The words the window and its manager use with each other.
    Words: WordsCookie { WM_PROTOCOLS, WM_DELETE_WINDOW, _NET_WM_NAME, _NET_WM_PID, UTF8_STRING, }
}

pub struct Outer {
    conn: RustConnection,
    words: Words,
    root: u32,
    pub id: NonZeroU32,
    size: (u32, u32),
    title: String,
}

/// What happened to the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Notice {
    Resized,
    /// The close button.
    Close,
    /// The keyboard is ours now.
    Focused,
    /// The user has chosen another layout.
    Keyboard,
}

impl Outer {
    /// `size` and `least` in window pixels; without a size it takes `wanted`, or less on a smaller screen.
    pub fn open(size: Option<(u32, u32)>, wanted: (u32, u32), least: (u32, u32), grain: (u32, u32)) -> Result<Self, String> {
        let (conn, screen) = x11rb::connect(None).map_err(|why| format!("There is no X server to open a window on: {why}"))?;
        let root = conn.setup().roots[screen].root;
        let size = size.unwrap_or_else(|| first_size(wanted, monitor(&conn, screen), least, grain));
        Self::make(conn, root, screen, size, least).map_err(|why| format!("The window could not be opened: {why}"))
    }

    fn make(conn: RustConnection, root: u32, screen: usize, size: (u32, u32), least: (u32, u32)) -> Result<Self, ReplyOrIdError> {
        let words = Words::new(&conn)?.reply()?;
        let id = conn.generate_id()?;
        let black = conn.setup().roots[screen].black_pixel;
        let events = EventMask::STRUCTURE_NOTIFY | EventMask::FOCUS_CHANGE;
        let look = CreateWindowAux::new().background_pixel(black).event_mask(events);
        let (w, h) = (size.0.clamp(1, 32_000) as u16, size.1.clamp(1, 32_000) as u16);
        conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT, id, root, 0, 0, w, h, 0, WindowClass::INPUT_OUTPUT, 0, &look)?.check()?;
        conn.change_property32(PropMode::REPLACE, id, words.WM_PROTOCOLS, AtomEnum::ATOM, &[words.WM_DELETE_WINDOW])?;
        conn.change_property32(PropMode::REPLACE, id, words._NET_WM_PID, AtomEnum::CARDINAL, &[std::process::id()])?;
        conn.change_property8(PropMode::REPLACE, id, AtomEnum::WM_CLASS, AtomEnum::STRING, b"hum\0Hum\0")?;
        let hints = WmSizeHints { min_size: Some((least.0 as i32, least.1 as i32)), ..WmSizeHints::new() };
        hints.set_normal_hints(&conn, id)?;
        conn.flush()?;
        // The server never gives out zero.
        let id = NonZeroU32::new(id).ok_or(x11rb::errors::ReplyOrIdError::IdsExhausted)?;
        Ok(Self { conn, words, root, id, size: (u32::from(w), u32::from(h)), title: String::new() })
    }

    /// Puts it on the screen, once there is something in it.
    pub fn show(&self) -> Result<(), String> {
        self.conn.map_window(self.id.get()).map_err(|why| why.to_string())?;
        self.conn.flush().map_err(|why| why.to_string())
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn set_title(&mut self, title: &str) {
        if self.title == title {
            return;
        }
        self.title = title.to_owned();
        let (id, words) = (self.id.get(), &self.words);
        let _ = self.conn.change_property8(PropMode::REPLACE, id, words._NET_WM_NAME, words.UTF8_STRING, title.as_bytes());
        let _ = self.conn.change_property8(PropMode::REPLACE, id, AtomEnum::WM_NAME, words.UTF8_STRING, title.as_bytes());
        let _ = self.conn.flush();
    }

    /// The smallest it can be made, in window pixels.
    pub fn set_least(&self, least: (u32, u32)) {
        let hints = WmSizeHints { min_size: Some((least.0 as i32, least.1 as i32)), ..WmSizeHints::new() };
        let _ = hints.set_normal_hints(&self.conn, self.id.get());
        let _ = self.conn.flush();
    }

    /// What happened since the last time. An error: the server is gone.
    pub fn notices(&mut self) -> Result<Vec<Notice>, String> {
        let mut notices = Vec::new();
        while let Some(event) = self.conn.poll_for_event().map_err(|why| format!("The connection to the screen was lost: {why}"))? {
            let notice = match event {
                Event::ConfigureNotify(now) if now.window == self.id.get() => {
                    let size = (u32::from(now.width), u32::from(now.height));
                    if std::mem::replace(&mut self.size, size) == size {
                        continue;
                    }
                    Notice::Resized
                }
                Event::ClientMessage(message)
                    if message.type_ == self.words.WM_PROTOCOLS
                        && message.format == 32
                        && message.data.as_data32()[0] == self.words.WM_DELETE_WINDOW =>
                {
                    Notice::Close
                }
                Event::FocusIn(focus)
                    if focus.mode != NotifyMode::GRAB && focus.mode != NotifyMode::UNGRAB && focus.detail != NotifyDetail::POINTER =>
                {
                    Notice::Focused
                }
                Event::MappingNotify(_) => Notice::Keyboard,
                Event::DestroyNotify(gone) if gone.window == self.id.get() => return Err("The window was destroyed.".into()),
                _ => continue,
            };
            if !notices.contains(&notice) {
                notices.push(notice);
            }
        }
        Ok(notices)
    }

    /// Passes the keyboard on to the window inside, which is where keys are listened to.
    pub fn focus(&self, inside: u32) {
        let focused = self.conn.get_input_focus().ok().and_then(|asked| asked.reply().ok());
        // Not when it has moved on meanwhile, to a window that would lose it to us.
        if focused.is_some_and(|there| there.focus == self.id.get()) {
            let _ = self.conn.set_input_focus(InputFocus::PARENT, inside, x11rb::CURRENT_TIME);
            let _ = self.conn.flush();
        }
    }

    pub fn layout(&self) -> Option<Layout> {
        let setup = self.conn.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let table = self.conn.get_keyboard_mapping(first, last.checked_sub(first)?.checked_add(1)?).ok()?.reply().ok()?;
        Some(Layout::new(first, usize::from(table.keysyms_per_keycode), table.keysyms))
    }

    /// Which of several layouts is chosen now.
    pub fn group(&self) -> usize {
        let pointer = self.conn.query_pointer(self.root).ok().and_then(|asked| asked.reply().ok());
        // XKB tells it in two bits of the state that every key and the pointer carry.
        pointer.map_or(0, |pointer| usize::from(u16::from(pointer.mask) >> 13 & 3))
    }
}

impl Drop for Outer {
    fn drop(&mut self) {
        let _ = self.conn.destroy_window(self.id.get());
        let _ = self.conn.flush();
    }
}

impl HasWindowHandle for Outer {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: the window lives as long as self, which the handle borrows.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Xcb(XcbWindowHandle::new(self.id))) })
    }
}

/// The size of the main monitor, or of the whole screen if the server does not tell.
fn monitor(conn: &RustConnection, screen: usize) -> (u32, u32) {
    let whole = &conn.setup().roots[screen];
    let all = conn.randr_get_monitors(whole.root, true).ok().and_then(|asked| asked.reply().ok()).map(|reply| reply.monitors);
    let main = all.and_then(|all| all.iter().find(|monitor| monitor.primary).or(all.first()).cloned());
    let size = main.map(|monitor| (u32::from(monitor.width), u32::from(monitor.height))).filter(|size| size.0 > 0 && size.1 > 0);
    size.unwrap_or((u32::from(whole.width_in_pixels), u32::from(whole.height_in_pixels)))
}

/// The size a window opens with: what is wanted, if the monitor has room for it and for a panel and a title bar;
/// a whole number of cells either way.
fn first_size(wanted: (u32, u32), monitor: (u32, u32), least: (u32, u32), grain: (u32, u32)) -> (u32, u32) {
    let fit = |wanted: u32, room: u32, least: u32, grain: u32| {
        let size = wanted.min(room.max(least));
        (size - size % grain.max(1)).max(1)
    };
    (
        fit(wanted.0, monitor.0.saturating_sub(monitor.0 / 24), least.0, grain.0),
        fit(wanted.1, monitor.1.saturating_sub(monitor.1 / 10), least.1, grain.1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_size_leaves_room_on_a_small_screen_and_is_made_of_whole_cells() {
        let (wanted, least, cell) = ((1600, 1000), (640, 400), (8, 16));
        assert_eq!(first_size(wanted, (1920, 1080), least, cell), (1600, 960), "972 pixels are free above the panel");
        assert_eq!(first_size(wanted, (3840, 2160), least, cell), (1600, 992));
        assert_eq!(first_size(wanted, (1366, 768), least, cell), (1304, 688));
        assert_eq!(first_size((3200, 2000), (3840, 2160), (1280, 800), (16, 32)), (3200, 1920));
        assert_eq!(first_size(wanted, (320, 200), least, cell), (640, 400), "but never too small to be used");
        assert_eq!(first_size((0, 0), (0, 0), (0, 0), (0, 0)), (1, 1));
    }
}
