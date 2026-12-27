//! The keys that arrive at a plugin's window, and what is printed on them.

use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::xproto::{ConnectionExt, Keycode};

const NUM_LOCK: u32 = 0xff7f;
/// AltGr on most layouts.
const THIRD_LEVEL: u32 = 0xfe03;
const ALT: [u32; 2] = [0xffe9, 0xffea];
const META: [u32; 2] = [0xffeb, 0xffec];
/// The keys of the numeric pad that Num Lock changes.
const PAD: std::ops::RangeInclusive<u32> = 0xff80..=0xffbd;

/// The modifier keys that were held before the key went down or up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// The Windows key.
    pub meta: bool,
}

impl Mods {
    pub fn is_none(self) -> bool {
        self == Self::default()
    }
}

/// A key went down, was repeated, or came up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// X11's number for the place of the key, on every layout the same: 8 more than what the Linux kernel calls it.
    /// The letter rows begin at 24, 38 and 52, the digits at 10. Notes go by this.
    pub code: u8,
    /// The keysym that the layout gives it, with Shift, Caps Lock, Num Lock and AltGr applied and without Ctrl:
    /// 0x61 for `a`, 0xffbe for F1. 0 if nothing is printed on it. A release has the symbol of its press.
    pub symbol: u32,
    pub mods: Mods,
    /// False when it is let go.
    pub down: bool,
    /// It is held down, and the X server repeats it.
    pub repeat: bool,
}

impl Key {
    /// The character that the symbol stands for. None for keys that type nothing, and for the alphabets that X11
    /// had numbers for before Unicode (Greek and Cyrillic letters, and some of eastern Europe).
    pub fn char(self) -> Option<char> {
        match self.symbol {
            symbol @ (0x20..=0x7e | 0xa0..=0xff) => char::from_u32(symbol),
            symbol @ 0x0100_0000..=0x0110_ffff => char::from_u32(symbol - 0x0100_0000),
            // The digits of the numeric pad and what is around them.
            symbol @ (0xffaa..=0xffb9 | 0xffbd) => char::from_u32(symbol - 0xff80),
            _ => None,
        }
    }
}

/// What is printed on the keys, and which of the eight modifiers of X11 is what.
#[derive(Default)]
pub(crate) struct Layout {
    first: Keycode,
    per_key: usize,
    symbols: Vec<u32>,
    alt: u16,
    meta: u16,
    num_lock: u16,
    third_level: u16,
}

impl Layout {
    pub fn read(x: &impl Connection) -> Result<Self, ReplyError> {
        let (first, last) = (x.setup().min_keycode, x.setup().max_keycode);
        let keys = x.get_keyboard_mapping(first, last.saturating_sub(first).saturating_add(1))?.reply()?;
        let held = x.get_modifier_mapping()?.reply()?;
        Ok(Self::new(first, keys.keysyms_per_keycode.into(), keys.keysyms, &held.keycodes))
    }

    /// `held`: the keys of each of the eight modifiers in turn, 0 where there are fewer than of another.
    fn new(first: Keycode, per_key: usize, symbols: Vec<u32>, held: &[Keycode]) -> Self {
        let mut layout = Self { first, per_key, symbols, ..Self::default() };
        let modifier = |wanted: &[u32]| {
            let has = |key: &Keycode| *key != 0 && layout.printed(*key).iter().any(|symbol| wanted.contains(symbol));
            // Shift, Caps Lock and Ctrl have their places; the other five are free.
            let place = held.chunks((held.len() / 8).max(1)).take(8).skip(3).position(|keys| keys.iter().any(has));
            place.map_or(0, |place| 1 << (place + 3))
        };
        let [alt, meta, num_lock, third_level] = [&ALT[..], &META, &[NUM_LOCK], &[THIRD_LEVEL]].map(modifier);
        (layout.alt, layout.meta, layout.num_lock, layout.third_level) = (alt, meta, num_lock, third_level);
        layout
    }

    /// Two symbols of the first layout, two of the second, then the first layout's with AltGr.
    fn printed(&self, key: Keycode) -> &[u32] {
        let at = key.checked_sub(self.first).map(|key| usize::from(key) * self.per_key);
        at.and_then(|at| self.symbols.get(at..at + self.per_key)).unwrap_or(&[])
    }

    pub fn symbol(&self, key: Keycode, state: u16) -> u32 {
        let printed = self.printed(key);
        let of = |place: usize| printed.get(place).copied().unwrap_or(0);
        // Bits 13 and 14 say which layout is chosen.
        let second = (state >> 13) & 3 == 1 && (of(2), of(3)) != (0, 0);
        let third = !second && state & self.third_level != 0 && (of(4), of(5)) != (0, 0);
        let at = if second { 2 } else if third { 4 } else { 0 };
        let (plain, shifted) = (of(at), if of(at + 1) == 0 { of(at) } else { of(at + 1) });
        let shift = state & 1 != 0;
        let upper = if PAD.contains(&shifted) {
            shift != (state & self.num_lock != 0)
        } else {
            shift != (state & 2 != 0 && is_letter(plain, shifted))
        };
        if upper { shifted } else { plain }
    }

    pub fn mods(&self, state: u16) -> Mods {
        let has = |modifier: u16| state & modifier != 0;
        Mods { ctrl: has(4), shift: has(1), alt: has(self.alt), meta: has(self.meta) }
    }
}

/// Whether Caps Lock works on it as Shift does.
fn is_letter(plain: u32, shifted: u32) -> bool {
    let of = |symbol| Key { code: 0, symbol, mods: Mods::default(), down: true, repeat: false }.char();
    match (of(plain), of(shifted)) {
        (Some(plain), Some(shifted)) => plain.is_lowercase() && shifted.is_uppercase(),
        // The old alphabets have different numbers for small and large.
        (None, None) => plain != shifted && (0x100..0xfd00).contains(&plain),
        _ => false,
    }
}

/// The keys that went down in a window and have not come up yet.
///
/// The release may never come: the keyboard goes elsewhere, or the pointer to an editor that listens itself. Then a
/// note would hang, so whoever holds this looks at the keyboard now and then while a key is down.
pub(crate) struct Held {
    keys: Vec<Key>,
    looked: Instant,
}

impl Held {
    const LOOK: Duration = Duration::from_millis(50);

    pub fn new() -> Self {
        Self { keys: Vec::new(), looked: Instant::now() }
    }

    pub fn press(&mut self, key: Key) -> Key {
        let repeat = self.keys.iter().any(|held| held.code == key.code);
        if !repeat {
            if self.keys.is_empty() {
                self.looked = Instant::now();
            }
            self.keys.push(key);
        }
        Key { repeat, ..key }
    }

    /// None for a key whose press went to somebody else.
    pub fn release(&mut self, code: Keycode, mods: Mods) -> Option<Key> {
        let at = self.keys.iter().position(|held| held.code == code)?;
        Some(Key { mods, down: false, ..self.keys.remove(at) })
    }

    pub fn release_all(&mut self) -> impl Iterator<Item = Key> + '_ {
        self.keys.drain(..).map(|key| Key { down: false, ..key })
    }

    /// Whether it is time to look which keys are down.
    pub fn wants_a_look(&mut self, now: Instant) -> bool {
        let due = !self.keys.is_empty() && now.saturating_duration_since(self.looked) >= Self::LOOK;
        if due {
            self.looked = now;
        }
        due
    }

    /// `down` has a bit for every key.
    pub fn look(&mut self, down: &[u8; 32]) -> Vec<Key> {
        let is_down = |key: &Key| down[usize::from(key.code / 8)] & (1 << (key.code % 8)) != 0;
        let up: Vec<Key> = self.keys.iter().filter(|key| !is_down(key)).map(|key| Key { down: false, ..*key }).collect();
        self.keys.retain(is_down);
        up
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIFT: u16 = 1;
    const CAPS: u16 = 2;

    fn key(symbol: u32) -> Key {
        Key { code: 9, symbol, mods: Mods::default(), down: true, repeat: false }
    }

    /// Keys from 8 on: a, 1, the 7 of the numeric pad, e with a euro sign, a Cyrillic letter in the second layout,
    /// then Alt, Num Lock, AltGr and the Windows key.
    fn layout() -> Layout {
        let keys: [[u32; 6]; 9] = [
            [0x61, 0x41, 0, 0, 0, 0],
            [0x31, 0x21, 0, 0, 0, 0],
            [0xff95, 0xffb7, 0, 0, 0, 0],
            [0x65, 0x45, 0, 0, 0x20ac + 0x0100_0000, 0],
            [0x7a, 0x5a, 0x6d1, 0x6f1, 0, 0],
            [0xffe9, 0, 0, 0, 0, 0],
            [NUM_LOCK, 0, 0, 0, 0, 0],
            [THIRD_LEVEL, 0, 0, 0, 0, 0],
            [0xffeb, 0, 0, 0, 0, 0],
        ];
        let held = [0, 0, 0, 0, 0, 0, 13, 0, 14, 0, 0, 0, 16, 0, 15, 0];
        Layout::new(8, 6, keys.concat(), &held)
    }

    #[test]
    fn shift_and_the_locks_choose_between_what_is_printed_on_a_key() {
        let layout = layout();
        let symbols = |key| [0, SHIFT, CAPS, SHIFT | CAPS, 1 << 4].map(|state| layout.symbol(key, state));
        assert_eq!(symbols(8), [0x61, 0x41, 0x41, 0x61, 0x61], "a letter");
        assert_eq!(symbols(9), [0x31, 0x21, 0x31, 0x21, 0x31], "a digit does not mind Caps Lock");
        assert_eq!(symbols(10), [0xff95, 0xffb7, 0xff95, 0xffb7, 0xffb7], "the numeric pad minds Num Lock");
        assert_eq!(layout.symbol(10, SHIFT | 1 << 4), 0xff95);
        assert_eq!(symbols(200), [0; 5], "there is no such key");
        assert_eq!(symbols(0), [0; 5], "nor this one");
    }

    #[test]
    fn altgr_and_the_second_layout_are_followed_where_they_have_something() {
        let layout = layout();
        assert_eq!(layout.symbol(11, 1 << 7), 0x0100_20ac);
        assert_eq!(layout.symbol(11, SHIFT | 1 << 7), 0x0100_20ac, "nothing else there with Shift");
        assert_eq!(layout.symbol(8, 1 << 7), 0x61, "nothing there at all");
        assert_eq!([0, SHIFT, CAPS].map(|state| layout.symbol(12, state | 1 << 13)), [0x6d1, 0x6f1, 0x6f1]);
        assert_eq!(layout.symbol(8, 1 << 13), 0x61);
    }

    #[test]
    fn modifiers_are_found_where_the_layout_puts_them() {
        let layout = layout();
        assert_eq!(layout.mods(1 | 4), Mods { ctrl: true, shift: true, ..Mods::default() });
        assert_eq!(layout.mods(1 << 3), Mods { alt: true, ..Mods::default() });
        assert_eq!(layout.mods(1 << 6), Mods { meta: true, ..Mods::default() });
        assert!(layout.mods(2 | 1 << 4 | 1 << 7 | 1 << 13).is_none(), "the locks, AltGr and the layout are none");
        let empty = Layout::new(8, 0, Vec::new(), &[]);
        assert_eq!((empty.symbol(20, 0), empty.mods(0xffff).alt), (0, false));
    }

    #[test]
    fn a_symbol_stands_for_a_character_if_it_types_one() {
        let chars = [0x61, 0xe9, 0x0100_20ac, 0xffb7, 0xffab, 0xffbe, 0xff0d, 0x6d1, 0, 0x0110_ffff].map(|symbol| key(symbol).char());
        let expected = [Some('a'), Some('é'), Some('€'), Some('7'), Some('+'), None, None, None, None, char::from_u32(0x10_ffff)];
        assert_eq!(chars, expected);
    }

    #[test]
    fn a_key_that_is_seen_up_is_let_go_of_and_the_others_stay() {
        let mut held = Held::new();
        assert!(!held.wants_a_look(Instant::now() + Duration::from_secs(9)), "no key, no look");
        held.press(Key { code: 38, ..key(0x61) });
        held.press(Key { code: 40, ..key(0x64) });
        assert!(held.press(Key { code: 38, ..key(0x61) }).repeat);
        assert!(!held.wants_a_look(Instant::now()));
        let later = Instant::now() + Duration::from_secs(1);
        assert!(held.wants_a_look(later) && !held.wants_a_look(later));
        let mut down = [0; 32];
        down[5] = 1;
        assert_eq!(held.look(&down), [Key { code: 38, down: false, ..key(0x61) }]);
        assert_eq!(held.release(38, Mods::default()), None);
        assert_eq!(held.release_all().map(|key| key.code).collect::<Vec<_>>(), [40]);
    }
}
