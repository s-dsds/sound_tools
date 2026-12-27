//! Keys by what they do.

macro_rules! named {
    ($($name:ident)*) => {
        /// What the layout makes of a key: a character, or one of the keys that type none.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Key {
            /// As typed: `Char('S')` with shift. The space bar is [`Key::Space`].
            Char(char),
            $($name,)*
        }

        impl Key {
            pub const NAMED: &'static [Key] = &[$(Key::$name),*];

            /// The character itself, or a name such as `PageUp`.
            pub fn name(self) -> String {
                match self {
                    Key::Char(ch) => ch.to_string(),
                    $(Key::$name => stringify!($name).to_string(),)*
                }
            }
        }
    };
}

named! {
    Enter Esc Tab Space Backspace Insert Delete Home End PageUp PageDown Up Down Left Right
    F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 F13 F14 F15 F16 F17 F18 F19 F20 F21 F22 F23 F24
    Control Shift Alt AltGr Meta CapsLock NumLock ScrollLock PrintScreen Pause Menu
    PlayPause Stop NextTrack PreviousTrack VolumeUp VolumeDown Mute
    Unidentified
}

const OTHER_NAMES: [(&str, Key); 10] = [
    ("Return", Key::Enter), ("Escape", Key::Esc), ("Ins", Key::Insert), ("Del", Key::Delete), ("PgUp", Key::PageUp),
    ("PgDn", Key::PageDown), ("ArrowUp", Key::Up), ("ArrowDown", Key::Down), ("ArrowLeft", Key::Left), ("ArrowRight", Key::Right),
];

impl Key {
    /// Names in any case of letters, some of them also as other programs write them. A single
    /// character is itself.
    pub fn from_name(name: &str) -> Option<Self> {
        let mut chars = name.chars();
        if let (Some(ch), None) = (chars.next(), chars.next()) {
            return Some(if ch == ' ' { Key::Space } else { Key::Char(ch) });
        }
        let named = Self::NAMED.iter().copied().find(|key| key.name().eq_ignore_ascii_case(name));
        named.or_else(|| OTHER_NAMES.iter().find(|(other, _)| other.eq_ignore_ascii_case(name)).map(|(_, key)| *key))
    }
}
