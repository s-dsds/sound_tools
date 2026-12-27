//! What can be done in the files screen.

use crate::commands::{command, Command};
use hum_ui::HelpLine;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Choose,
    TakeFolder,
    Up,
    Type,
    MakeFolder,
    Again,
    All,
    Hidden,
    Hear,
    HearEach,
    Raw,
    Bits,
    Sign,
    Channels,
    Order,
    Back,
}

pub const TABLE: &[Command<Do>] = &[
    command("Files", &["Enter"], "Go into the folder, or choose the file", Do::Choose),
    command("Files", &["Ctrl+Enter"], "Choose the folder that is shown", Do::TakeFolder),
    command("Files", &["Backspace"], "Up to the folder above", Do::Up),
    command("Files", &["Ctrl+L"], "Type a path or a name", Do::Type),
    command("Files", &["Insert", "Ctrl+N"], "Make a new folder", Do::MakeFolder),
    command("Files", &["Ctrl+R"], "Read the folder again", Do::Again),
    command("Shown", &["Ctrl+A"], "Files of every kind", Do::All),
    command("Shown", &["Ctrl+H"], "Hidden files", Do::Hidden),
    command("Hearing", &["Space"], "Hear the sound, or stop it", Do::Hear),
    command("Hearing", &["Ctrl+P"], "Hear each sound one comes to", Do::HearEach),
    command("Raw bytes", &["Ctrl+B"], "Read the file as raw bytes", Do::Raw),
    command("Raw bytes", &["Alt+B"], "Bits: 8, 16, 24, 32, float", Do::Bits),
    command("Raw bytes", &["Alt+S"], "Signed or unsigned", Do::Sign),
    command("Raw bytes", &["Alt+C"], "Mono or stereo", Do::Channels),
    command("Raw bytes", &["Alt+O"], "Low byte first or last", Do::Order),
    command("Leave", &["Esc"], "Go back and choose nothing", Do::Back),
];

/// The keys that are no commands of the menu.
pub fn more_help() -> Vec<HelpLine> {
    [
        ("Moving", "Up  Down  PgUp  PgDn  Home  End", "Move in the list"),
        ("Moving", "letters", "Find a name in the list; Esc forgets the letters"),
        ("Moving", "Tab  Shift+Tab", "Next, previous part of the screen"),
        ("Moving", "Left  Right", "To the places, back to the files, to the raw bytes"),
        ("Moving", "Alt+1 to Alt+9", "Go to a place by its number"),
        ("Moving", "Esc  right button", "Open the menu; Esc again goes back"),
    ]
    .map(|(group, keys, what)| HelpLine::new(group, keys, what))
    .into()
}
