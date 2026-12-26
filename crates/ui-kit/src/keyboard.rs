//! Who gets the keys: this window, or the host it sits in.
//!
//! A host starts and stops with the space bar and has keys of its own for nearly everything else. So
//! a window inside a host has the keyboard only while a text field or a menu is open, and otherwise no
//! more than the few [`Shortcut`]s its app asks for, and the keys of a page that is open on top
//! ([`Ui::own_keys`](crate::Ui::own_keys), [`Ui::own_shortcuts`](crate::Ui::own_shortcuts)). A window of
//! our own keeps all its keys.

#[cfg(target_os = "linux")]
use crate::keyboard_x11::Keyboard;
use crate::ui::UiState;
use baseview::WindowContext;
use keyboard_types::{Code, Modifiers};
use std::borrow::Cow;

/// Ctrl and a letter: a key an app needs even while the host has the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    /// The small letter, as printed on the key.
    pub letter: char,
    pub shift: bool,
}

impl Shortcut {
    /// Ctrl+Z, and both ways to take it back.
    pub const UNDO_AND_REDO: &'static [Self] =
        &[Self { letter: 'z', shift: false }, Self { letter: 'z', shift: true }, Self { letter: 'y', shift: false }];
}

pub(crate) struct Keys {
    /// The host gets the keys we have no use for.
    share: bool,
    /// A text field or a menu had them in the last frame.
    #[cfg(not(target_os = "linux"))]
    wanted: bool,
    #[cfg(target_os = "linux")]
    x11: Option<Keyboard>,
}

impl Keys {
    #[cfg(target_os = "linux")]
    pub fn new(ctx: &WindowContext, embedded: bool, own: &[Shortcut]) -> Self {
        let mut x11 = Keyboard::new(ctx.platform_handle());
        // If it cannot be done we keep all keys, which is a nuisance but leaves the text fields working.
        let share = embedded && x11.as_mut().is_some_and(|x11| x11.share(own));
        Self { share, x11 }
    }

    /// Without X11 the host does not get our keys back while we have the focus, and there are no
    /// shortcuts while we do not; but we only take it for a text field or a menu.
    #[cfg(not(target_os = "linux"))]
    pub fn new(_: &WindowContext, embedded: bool, _: &[Shortcut]) -> Self {
        Self { share: embedded, wanted: false }
    }

    /// The left button went down on the window.
    pub fn pressed(&self, ctx: &WindowContext) {
        if !self.share {
            let _ = ctx.focus();
        }
    }

    /// A frame is done. `pressed`: the button went down in it.
    pub fn after_frame(&mut self, ctx: &WindowContext, ui: &UiState, pressed: bool) {
        if !self.share {
            return;
        }
        let wanted = ui.wants_keyboard();
        #[cfg(target_os = "linux")]
        if let Some(x11) = &mut self.x11 {
            let _ = ctx;
            x11.want(wanted, pressed);
            // With a field or menu open all keys are ours as it is.
            if !wanted {
                x11.own(ui.own_keys);
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            if wanted && (pressed || !self.wanted) {
                let _ = ctx.focus();
            }
            self.wanted = wanted;
        }
    }

    /// Many times a second, drawing or not.
    pub fn tick(&mut self) {
        #[cfg(target_os = "linux")]
        if let Some(x11) = &mut self.x11 {
            x11.hand_back();
        }
    }

    /// The letter printed on a key. With Ctrl down baseview names it after its place on an American
    /// keyboard, where Z is what others have as W or Y.
    pub fn letter(&self, code: Code) -> Option<char> {
        #[cfg(target_os = "linux")]
        return self.x11.as_ref()?.letter(code);
        #[cfg(not(target_os = "linux"))]
        {
            let _ = code;
            None
        }
    }

    /// What was typed, large or small by the modifiers that came with it. baseview (X11) goes by the
    /// keys it has seen go down, and Caps Lock may well have been pressed while the host had them.
    pub fn typed<'a>(&self, text: &'a str, modifiers: Modifiers) -> Cow<'a, str> {
        let one_letter = text.len() == 1 && text.as_bytes()[0].is_ascii_alphabetic();
        if !cfg!(target_os = "linux") || !one_letter {
            return Cow::Borrowed(text);
        }
        let large = modifiers.contains(Modifiers::SHIFT) != modifiers.contains(Modifiers::CAPS_LOCK);
        Cow::Owned(if large { text.to_ascii_uppercase() } else { text.to_ascii_lowercase() })
    }
}
