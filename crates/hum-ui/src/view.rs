use crate::Ctx;
use hum_link::{Happened, Play};
use hum_screen::input::{KeyEvent, MouseEvent};
use hum_screen::{Cells, Screen};

/// One line of a view's key table: for its menu and for the help screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelpLine {
    /// The heading it stands under: "Moving", "Blocks".
    pub group: String,
    /// As a person reads them: "Ctrl+C", "Alt+B".
    pub keys: String,
    pub what: String,
}

impl HelpLine {
    pub fn new(group: &str, keys: &str, what: &str) -> Self {
        Self { group: group.into(), keys: keys.into(), what: what.into() }
    }
}

/// One screen of Hum.
///
/// The program draws the top line and the status line and gives the view the cells between them as `area`; the
/// same `area` comes with mouse events, whose positions are pixels of the whole screen.
///
/// The program keeps these keys for itself unless [`View::captures_keys`] says otherwise: F1 to F12, Ctrl+S,
/// Ctrl+Z, Ctrl+Y (and Ctrl+Shift+Z), Ctrl+Q. Everything else comes to [`View::key`] first.
pub trait View {
    /// For the top line: "Pattern", "Machines".
    fn title(&self) -> &'static str;

    /// Draws everything, every time; nothing is kept on the screen between frames. The song may be another one
    /// than at the last call (an undo, another view, an assistant): whatever the view remembers must be checked
    /// against it here.
    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells);

    /// A key went down, repeats, or came up. True if the view used it.
    fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool;

    fn mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent, area: Cells) -> bool {
        let _ = (ctx, event, area);
        false
    }

    /// The engine noticed something while this view is in front: a note played on a MIDI device (to record it
    /// into a pattern), a controller moved, a sample that finished loading. The program has already done its own
    /// part (a parameter moved in a plugin's window is in the song by now).
    fn happened(&mut self, ctx: &mut Ctx, what: &Happened) {
        let _ = (ctx, what);
    }

    /// Every command of the view with its keys.
    fn help(&self) -> Vec<HelpLine>;

    /// The view comes to the front.
    fn enter(&mut self, ctx: &mut Ctx) {
        let _ = ctx;
    }

    /// The view is in front again instead of [`enter`](Self::enter), because the screen over it was left by its own way
    /// back: a file was chosen, or none. A key for a screen, like F2, enters.
    fn come_back(&mut self, ctx: &mut Ctx) {
        self.enter(ctx);
    }

    /// Another view comes to the front. Notes held on the keyboard must end here.
    fn leave(&mut self, ctx: &mut Ctx) {
        let _ = ctx;
    }

    /// A prompt, a menu or a text field is open: the program then sends every key here, its own included.
    fn captures_keys(&self) -> bool {
        false
    }

    /// One of the program's keys was pressed while [`captures_keys`](Self::captures_keys) holds. What is open only to
    /// choose from, a menu, a list or a question with buttons, is closed here, and with true the key does what it does
    /// everywhere. A text that is being typed stays open, and the view gets the key.
    fn close_menu(&mut self) -> bool {
        false
    }

    /// What "play from the cursor" (F7) plays in this view. None: the song from where it stands.
    fn play_from_cursor(&self, ctx: &Ctx) -> Option<Play> {
        let _ = ctx;
        None
    }

    /// Something moves by itself (a scope, a meter): draw again each frame even though nothing happened.
    fn lively(&self, ctx: &Ctx) -> bool {
        let _ = ctx;
        false
    }
}
