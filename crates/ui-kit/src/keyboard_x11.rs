//! Sharing the keyboard with the host, on X11.
//!
//! A key press goes to the window under the pointer if that lies in the window with the focus. If
//! nobody listens for keys there it goes to the window around it, and so on up to the one with the
//! focus. baseview listens for keys all the time, and the host never hears of what we do not use. So we
//! turn that off on its connection (every connection has its own list of what a window listens for),
//! and on again while a text field or a menu is open. Then we also take the focus, as the pointer may
//! leave, and give it back afterwards. The few keys we need at other times are grabbed one by one.
//!
//! This goes through baseview's XCB connection and not through Xlib, where a request that comes too
//! late for a window ends the process, unless one swaps an error handler that all libraries share. Here
//! an error is an answer to the one who asked.

use crate::input::{Key, KeySet};
use crate::keyboard::Shortcut;
use baseview::PlatformHandle;
use keyboard_types::Code;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ConnectionExt, EventMask, GrabMode, InputFocus, Keycode, ModMask, Window,
};
use x11rb::xcb_ffi::XCBConnection;
use x11rb::CURRENT_TIME;

/// How long a key that closed a text field may be held before the host gets the keyboard all the same.
const PATIENCE: Duration = Duration::from_secs(1);

pub(crate) struct Keyboard {
    /// baseview's connection, borrowed: it is `_handle` that keeps it open.
    conn: XCBConnection,
    window: Window,
    layout: Layout,
    listening: bool,
    /// The field or menu is closed, since then, and a key is still down.
    closing: Option<Instant>,
    /// Who had the focus before us, and where it was to go if that window went away.
    before: Option<(Window, InputFocus)>,
    /// What the app needs all the time.
    always: KeySet,
    /// The keys of the page on top.
    own: KeySet,
    /// Behind `conn`, so it is dropped after it.
    _handle: PlatformHandle,
}

impl Keyboard {
    /// None if the window is not on X11, or something about it cannot be read.
    pub fn new(handle: PlatformHandle) -> Option<Self> {
        let RawWindowHandle::Xcb(window) = handle.window_handle().ok()?.as_raw() else { return None };
        let RawDisplayHandle::Xcb(display) = handle.display_handle().ok()?.as_raw() else { return None };
        let raw = display.connection?.as_ptr();
        // SAFETY: baseview gives out the pointer of the open connection its window lives on. The handle
        // owns a share of that connection, and this struct keeps the handle for as long as `conn`, which
        // does not close it (`false`). libxcb connections may be used by several owners at once.
        let conn = unsafe { XCBConnection::from_raw_xcb_connection(raw, false) }.ok()?;
        let layout = Layout::read(&conn).ok()?;
        let (window, none) = (window.window.get(), KeySet::default());
        Some(Self { conn, window, layout, listening: true, closing: None, before: None, always: none, own: none, _handle: handle })
    }

    /// From now on the host has the keys, but for `own`. False if that failed; then nothing has changed.
    pub fn share(&mut self, own: &[Shortcut]) -> bool {
        self.listening = self.listen(false).is_err();
        if !self.listening {
            own.iter().for_each(|shortcut| self.always.add_shortcut(*shortcut));
            self.always.shortcuts().for_each(|shortcut| self.grab_shortcut(shortcut, true));
        }
        !self.listening
    }

    /// Whether a text field or a menu is open, and whether the button was just pressed.
    pub fn want(&mut self, wanted: bool, pressed: bool) {
        if wanted {
            self.closing = None;
            let opened = !self.listening;
            if opened {
                self.listening = self.listen(true).is_ok();
            }
            // A press takes it again: the user may have been in another window meanwhile.
            if opened || pressed {
                let _ = self.take_focus();
            }
        } else if self.listening && self.closing.is_none() {
            self.closing = Some(Instant::now());
            self.hand_back();
        }
    }

    /// Gives the host its keys once the field or menu is closed and the keys are up.
    ///
    /// The Enter that closed it belongs to us until then: held a little long it repeats, and the host
    /// would hear it. And a Shift whose release we miss would stay down for baseview.
    pub fn hand_back(&mut self) {
        let Some(since) = self.closing else { return };
        if since.elapsed() < PATIENCE && self.a_key_is_down() {
            return;
        }
        self.closing = None;
        let _ = self.give_focus_back();
        self.listening = self.listen(false).is_err();
    }

    /// Which keys the page on top uses, if there is one.
    ///
    /// The key that closes it is still down when we let go of it here; it stays ours until it is up.
    pub fn own(&mut self, keys: KeySet) {
        // Those are not to be let go of with the page.
        let keys = keys.without(self.always);
        if keys == self.own {
            return;
        }
        for (changed, on) in [(self.own.without(keys), false), (keys.without(self.own), true)] {
            for key in changed.iter().flat_map(|key| self.layout.keys_named(key)) {
                [ModMask::from(0u16), ModMask::SHIFT].into_iter().for_each(|held| self.grab(key, held, on));
            }
            changed.shortcuts().for_each(|shortcut| self.grab_shortcut(shortcut, on));
        }
        self.own = keys;
    }

    pub fn letter(&self, code: Code) -> Option<char> {
        self.layout.letter(keycode(code)?)
    }

    fn a_key_is_down(&self) -> bool {
        let keys = self.conn.query_keymap().ok().and_then(|asked| asked.reply().ok());
        keys.is_some_and(|reply| reply.keys.iter().any(|eight| *eight != 0))
    }

    fn listen(&self, on: bool) -> Result<(), ReplyError> {
        let keys = u32::from(EventMask::KEY_PRESS | EventMask::KEY_RELEASE);
        let now = u32::from(self.conn.get_window_attributes(self.window)?.reply()?.your_event_mask);
        let mask = EventMask::from(if on { now | keys } else { now & !keys });
        self.conn.change_window_attributes(self.window, &ChangeWindowAttributesAux::new().event_mask(mask))?.check()
    }

    fn take_focus(&mut self) -> Result<(), ReplyError> {
        let now = self.conn.get_input_focus()?.reply()?;
        if now.focus == self.window {
            return Ok(());
        }
        self.before = Some((now.focus, now.revert_to));
        // If our window goes away while it has the focus, the host's window around it gets it.
        self.conn.set_input_focus(InputFocus::PARENT, self.window, CURRENT_TIME)?.check()
    }

    fn give_focus_back(&mut self) -> Result<(), ReplyError> {
        let before = self.before.take();
        if self.conn.get_input_focus()?.reply()?.focus != self.window {
            // The user has gone elsewhere since.
            return Ok(());
        }
        if let Some((window, revert_to)) = before {
            if self.conn.set_input_focus(revert_to, window, CURRENT_TIME)?.check().is_ok() {
                return Ok(());
            }
        }
        // That window is gone or hidden. The keys must not stay with us: nobody would hear them.
        let host = self.conn.query_tree(self.window)?.reply()?.parent;
        self.conn.set_input_focus(InputFocus::PARENT, host, CURRENT_TIME)?.check()
    }

    fn grab_shortcut(&self, shortcut: Shortcut, on: bool) {
        let held = if shortcut.shift { ModMask::CONTROL | ModMask::SHIFT } else { ModMask::CONTROL };
        self.layout.keys_with(shortcut.letter).for_each(|key| self.grab(key, held, on));
    }

    /// A grab brings us a key while the pointer is over the window or it has the focus, whoever else
    /// listens for it. If it cannot be had the window works without it.
    fn grab(&self, key: Keycode, held: ModMask, on: bool) {
        let asked = self.layout.locks.iter().map(|lock| match on {
            true => self.conn.grab_key(false, self.window, held | *lock, key, GrabMode::ASYNC, GrabMode::ASYNC),
            false => self.conn.ungrab_key(key, self.window, held | *lock),
        });
        // All are sent before the first answer is waited for.
        let asked: Vec<_> = asked.collect();
        asked.into_iter().flatten().for_each(|one| drop(one.check()));
    }
}

/// What is printed on the keys. Read once: a layout chosen while the window is open is not followed.
struct Layout {
    first: Keycode,
    per_key: usize,
    symbols: Vec<u32>,
    /// Every way Caps Lock and Num Lock may be: X11 takes them for a different key each time.
    locks: Vec<ModMask>,
}

impl Layout {
    fn read(conn: &XCBConnection) -> Result<Self, ReplyError> {
        const NUM_LOCK: u32 = 0xff7f;
        let (first, last) = (conn.setup().min_keycode, conn.setup().max_keycode);
        let keys = conn.get_keyboard_mapping(first, last.saturating_sub(first).saturating_add(1))?.reply()?;
        let mut layout = Self { first, per_key: usize::from(keys.keysyms_per_keycode), symbols: keys.keysyms, locks: Vec::new() };
        let held = conn.get_modifier_mapping()?.reply()?;
        let per_modifier = held.keycodes.len() / 8;
        layout.locks = vec![ModMask::from(0u16), ModMask::LOCK];
        if let Some(place) = held.keycodes.iter().position(|key| *key != 0 && layout.printed(*key).contains(&NUM_LOCK)) {
            let num = ModMask::from(1u16 << (place / per_modifier.max(1)).min(7));
            layout.locks.extend([num, num | ModMask::LOCK]);
        }
        Ok(layout)
    }

    /// The symbols of a key: alone, with Shift, and then the same for further layouts.
    fn printed(&self, key: Keycode) -> &[u32] {
        let at = usize::from(key.saturating_sub(self.first)) * self.per_key;
        self.symbols.get(at..at + self.per_key).unwrap_or(&[])
    }

    /// The letter or sign on a key; for one that has none we know, a Cyrillic one say, the Latin
    /// letter of another layout.
    fn letter(&self, key: Keycode) -> Option<char> {
        let plain = |symbol: &u32| char::from_u32(*symbol).filter(char::is_ascii_graphic).map(|c| c.to_ascii_lowercase());
        let printed = self.printed(key);
        printed.first().and_then(plain).or_else(|| printed.iter().filter_map(plain).find(char::is_ascii_lowercase))
    }

    fn keys_with(&self, letter: char) -> impl Iterator<Item = Keycode> + '_ {
        (self.first..=Keycode::MAX).filter(move |key| self.letter(*key) == Some(letter))
    }

    fn keys_named(&self, name: Key) -> impl Iterator<Item = Keycode> + '_ {
        let symbols = symbols(name);
        (self.first..=Keycode::MAX).filter(move |key| self.printed(*key).first().is_some_and(|s| symbols.contains(s)))
    }
}

/// What X11 calls a key: Enter is there twice.
fn symbols(key: Key) -> &'static [u32] {
    match key {
        Key::Enter => &[0xff0d, 0xff8d],
        Key::Escape => &[0xff1b],
        Key::Backspace => &[0xff08],
        Key::Delete => &[0xffff],
        Key::Left => &[0xff51],
        Key::Up => &[0xff52],
        Key::Right => &[0xff53],
        Key::Down => &[0xff54],
        Key::Tab => &[0xff09],
        Key::Space => &[0x20],
        Key::Home => &[0xff50],
        Key::End => &[0xff57],
        Key::Char(_) => &[],
    }
}

/// The number of a key that has a letter somewhere in the world, from the name baseview gives it by its
/// place.
fn keycode(code: Code) -> Option<Keycode> {
    use Code::*;
    const ROWS: [(Keycode, &[Code]); 3] = [
        (24, &[KeyQ, KeyW, KeyE, KeyR, KeyT, KeyY, KeyU, KeyI, KeyO, KeyP, BracketLeft, BracketRight]),
        (38, &[KeyA, KeyS, KeyD, KeyF, KeyG, KeyH, KeyJ, KeyK, KeyL, Semicolon, Quote]),
        (52, &[KeyZ, KeyX, KeyC, KeyV, KeyB, KeyN, KeyM, Comma, Period, Slash]),
    ];
    ROWS.iter().find_map(|(first, row)| row.iter().position(|c| *c == code).map(|at| first + at as Keycode))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(keys: &[[u32; 4]]) -> Layout {
        Layout { first: 8, per_key: 4, symbols: keys.concat(), locks: Vec::new() }
    }

    #[test]
    fn a_key_goes_by_what_is_printed_on_it() {
        let french = layout(&[[0x7a, 0x5a, 0, 0], [0x77, 0x57, 0, 0], [0x2c, 0x3f, 0, 0]]);
        assert_eq!((french.letter(8), french.letter(9), french.letter(10)), (Some('z'), Some('w'), Some(',')));
        assert_eq!(french.keys_with('z').collect::<Vec<_>>(), [8]);
    }

    #[test]
    fn a_key_with_a_letter_we_do_not_know_goes_by_its_latin_one() {
        // Cyrillic ya, and z in the second layout; then a key with nothing on it, and one that does not exist.
        let russian = layout(&[[0x6d1, 0x6f1, 0x7a, 0x5a], [0; 4]]);
        assert_eq!((russian.letter(8), russian.letter(9), russian.letter(200)), (Some('z'), None, None));
    }

    #[test]
    fn keys_have_the_numbers_baseview_reads_them_from() {
        let found = [Code::KeyZ, Code::KeyW, Code::KeyY, Code::Slash, Code::Semicolon].map(keycode);
        assert_eq!(found, [Some(52), Some(25), Some(29), Some(61), Some(47)]);
        assert_eq!((keycode(Code::Escape), keycode(Code::Digit1)), (None, None));
    }
}
