//! Keys by their place on the keyboard.

macro_rules! positions {
    ($($name:ident)*) => {
        /// A place on the keyboard, named as in the web standard: after what a US keyboard has there.
        /// `KeyQ` is the first letter key of the top row, which types an A in France.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        pub enum Physical {
            $($name,)*
            #[default]
            Unknown,
        }

        impl Physical {
            pub const ALL: &'static [Physical] = &[$(Physical::$name,)* Physical::Unknown];

            pub const fn name(self) -> &'static str {
                match self {
                    $(Physical::$name => stringify!($name),)*
                    Physical::Unknown => "Unknown",
                }
            }
        }
    };
}

positions! {
    Escape F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12
    F13 F14 F15 F16 F17 F18 F19 F20 F21 F22 F23 F24
    PrintScreen ScrollLock Pause
    Backquote Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 Digit0 Minus Equal Backspace
    Tab KeyQ KeyW KeyE KeyR KeyT KeyY KeyU KeyI KeyO KeyP BracketLeft BracketRight Backslash
    CapsLock KeyA KeyS KeyD KeyF KeyG KeyH KeyJ KeyK KeyL Semicolon Quote Enter
    ShiftLeft IntlBackslash KeyZ KeyX KeyC KeyV KeyB KeyN KeyM Comma Period Slash IntlRo IntlYen ShiftRight
    ControlLeft MetaLeft AltLeft Space AltRight MetaRight ContextMenu ControlRight
    Insert Delete Home End PageUp PageDown ArrowUp ArrowDown ArrowLeft ArrowRight
    NumLock NumpadDivide NumpadMultiply NumpadSubtract NumpadAdd NumpadEnter NumpadDecimal NumpadComma NumpadEqual
    Numpad0 Numpad1 Numpad2 Numpad3 Numpad4 Numpad5 Numpad6 Numpad7 Numpad8 Numpad9
    MediaPlayPause MediaStop MediaTrackNext MediaTrackPrevious AudioVolumeUp AudioVolumeDown AudioVolumeMute
}

const SIGNS: [(Physical, char); 17] = [
    (Physical::Backquote, '`'), (Physical::Minus, '-'), (Physical::Equal, '='), (Physical::BracketLeft, '['),
    (Physical::BracketRight, ']'), (Physical::Backslash, '\\'), (Physical::Semicolon, ';'), (Physical::Quote, '\''),
    (Physical::Comma, ','), (Physical::Period, '.'), (Physical::Slash, '/'), (Physical::IntlBackslash, '<'),
    (Physical::NumpadDivide, '/'), (Physical::NumpadMultiply, '*'), (Physical::NumpadSubtract, '-'), (Physical::NumpadAdd, '+'),
    (Physical::NumpadDecimal, '.'),
];

impl Physical {
    /// In any case of letters.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|key| key.name().eq_ignore_ascii_case(name))
    }

    /// The digit of the top row or the numeric pad.
    pub fn digit(self) -> Option<u32> {
        let digit = self.name().strip_prefix("Digit").or(self.name().strip_prefix("Numpad"))?;
        digit.parse().ok()
    }

    /// What a US keyboard types there without shift.
    pub fn us_char(self) -> Option<char> {
        let letter = self.name().strip_prefix("Key").and_then(|letter| letter.chars().next()).map(|ch| ch.to_ascii_lowercase());
        let digit = || self.digit().and_then(|digit| char::from_digit(digit, 10));
        letter.or_else(digit).or_else(|| SIGNS.iter().find(|(key, _)| *key == self).map(|(_, ch)| *ch))
    }

    /// The key of a US keyboard that types this character without shift, or the letter with it.
    pub fn of_us_char(ch: char) -> Option<Self> {
        Self::ALL.iter().copied().find(|key| key.us_char() == Some(ch.to_ascii_lowercase()))
    }
}
