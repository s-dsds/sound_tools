//! The keys that work on every screen.

use hum_screen::input::{Key, KeyEvent, Mods, Shortcut};
use hum_ui::HelpLine;

/// What the program does itself, whichever screen is in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Global {
    Help,
    Pattern,
    Samples,
    Machines,
    PlaySong,
    PlayPattern,
    PlayHere,
    Stop,
    Open,
    SaveAs,
    Arrange,
    Song,
    Save,
    New,
    Undo,
    Redo,
    Quit,
}

const SCREENS: &str = "Screens";
const PLAYING: &str = "Playing";
const SONG: &str = "Song";

/// Every key with its command, the heading it stands under in the help, and what it does.
fn table() -> [(Shortcut, Global, &'static str, &'static str); 19] {
    let plain = |key| Shortcut::new(Mods::NONE, key);
    let ctrl = |letter| Shortcut::new(Mods::CTRL, Key::Char(letter));
    [
        (plain(Key::F1), Global::Help, SCREENS, "Help for this screen; again: the messages so far"),
        (plain(Key::F2), Global::Pattern, SCREENS, "Pattern editor"),
        (plain(Key::F3), Global::Samples, SCREENS, "Samples"),
        (plain(Key::F4), Global::Machines, SCREENS, "Machines; again: instruments"),
        (plain(Key::F11), Global::Arrange, SCREENS, "Arrangement; again: turn it on its side, or back"),
        (plain(Key::F12), Global::Song, SCREENS, "Song settings; again: setup"),
        (plain(Key::F5), Global::PlaySong, PLAYING, "Play the song from its start"),
        (plain(Key::F6), Global::PlayPattern, PLAYING, "Play the pattern, over and over"),
        (plain(Key::F7), Global::PlayHere, PLAYING, "Play from the cursor"),
        (plain(Key::F8), Global::Stop, PLAYING, "Stop; again: silence, and back to the start"),
        (ctrl('n'), Global::New, SONG, "New song"),
        (plain(Key::F9), Global::Open, SONG, "Open a song"),
        (ctrl('o'), Global::Open, SONG, "Open a song"),
        (plain(Key::F10), Global::SaveAs, SONG, "Save the song under another name"),
        (ctrl('s'), Global::Save, SONG, "Save the song"),
        (ctrl('z'), Global::Undo, SONG, "Take back the last change"),
        (ctrl('y'), Global::Redo, SONG, "Bring it again"),
        (Shortcut::new(Mods::CTRL | Mods::SHIFT, Key::Char('z')), Global::Redo, SONG, "Bring it again"),
        (ctrl('q'), Global::Quit, SONG, "Leave Hum"),
    ]
}

/// The command a key stands for, if the program keeps it. A key that is held repeats only undo and redo.
pub fn global(event: &KeyEvent) -> Option<Global> {
    let command = table().into_iter().find(|(shortcut, ..)| shortcut.matches(event)).map(|(_, command, ..)| command)?;
    (!event.repeat || matches!(command, Global::Undo | Global::Redo)).then_some(command)
}

/// True if the key belongs to the program, also when it repeats and does nothing more.
pub fn is_global(event: &KeyEvent) -> bool {
    table().iter().any(|(shortcut, ..)| shortcut.matches(event))
}

/// The table for the help screen. Two keys for one command share a line.
pub fn help() -> Vec<HelpLine> {
    let mut lines: Vec<HelpLine> = Vec::new();
    for (shortcut, _, group, what) in table() {
        match lines.iter_mut().find(|line| line.what == what) {
            Some(line) => line.keys.push_str(&format!(", {shortcut}")),
            None => lines.push(HelpLine::new(group, &shortcut.to_string(), what)),
        }
    }
    lines
}
