//! A view's commands as one table: its keys, its menu and its help all come from there.

use hum_screen::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind, Shortcut};
use hum_screen::widgets::{Menu, MenuItem, Reply};
use hum_screen::{Screen, Theme};
use hum_ui::HelpLine;

/// One command. The first of its keys stands in the menu.
#[derive(Clone, Copy)]
pub struct Command<T> {
    pub group: &'static str,
    pub keys: &'static [&'static str],
    pub what: &'static str,
    pub id: T,
}

pub const fn command<T>(group: &'static str, keys: &'static [&'static str], what: &'static str, id: T) -> Command<T> {
    Command { group, keys, what, id }
}

fn shortcut(text: &str) -> Shortcut {
    text.parse().unwrap_or_else(|e| panic!("{e}"))
}

/// The command this key stands for.
pub fn find<T: Copy>(table: &[Command<T>], event: &KeyEvent) -> Option<T> {
    let hit = |command: &&Command<T>| command.keys.iter().any(|key| shortcut(key).matches(event));
    event.down.then(|| table.iter().find(hit).map(|command| command.id)).flatten()
}

pub fn help<T>(table: &[Command<T>]) -> Vec<HelpLine> {
    let keys = |keys: &[&str]| keys.iter().map(|key| plainly(key)).collect::<Vec<_>>().join("  ");
    table.iter().map(|command| HelpLine::new(command.group, &keys(command.keys), command.what)).collect()
}

/// A key as people read it: one that is named by its place stands in brackets.
fn plainly(key: &str) -> &str {
    match key {
        "[NumpadMultiply]" => "Numpad *",
        "[NumpadDivide]" => "Numpad /",
        key => key.trim_matches(['[', ']']),
    }
}

/// The right button goes down: it opens the menu everywhere.
pub fn is_right_press(event: &MouseEvent) -> bool {
    event.kind == MouseKind::Down(MouseButton::Right)
}

/// The menu of a view while it is open.
pub struct Popup<T> {
    menu: Menu<T>,
    /// The command of each line, none for the lines between groups.
    ids: Vec<Option<T>>,
    /// The pixel its corner stands at.
    at: (i32, i32),
}

/// How a command stands in the menu now.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    Plain,
    /// With a tick.
    On,
    /// It cannot be used now.
    Off,
    /// It has no place here at all.
    Hidden,
}

impl<T: Copy> Popup<T> {
    pub fn open(table: &[Command<T>], at: (i32, i32), state: impl Fn(T) -> State) -> Self {
        let (mut items, mut ids, mut group) = (Vec::new(), Vec::new(), "");
        for command in table {
            let state = state(command.id);
            if state == State::Hidden {
                continue;
            }
            if command.group != group && !ids.is_empty() {
                items.push(MenuItem::separator());
                ids.push(None);
            }
            group = command.group;
            let mut item = MenuItem::new(command.what, command.id).enabled(state != State::Off).checked(state == State::On);
            if let Some(key) = command.keys.first() {
                item = item.with_shortcut(key);
            }
            items.push(item);
            ids.push(Some(command.id));
        }
        Self { menu: Menu::new(items), ids, at }
    }

    pub fn key(&mut self, event: &KeyEvent) -> Reply<T> {
        // Enter runs the line one is on, also where some line shows Enter as its own key.
        if event.down && event.key == Key::Enter && event.mods == Mods::NONE {
            let id = self.menu.selected().and_then(|line| self.ids[line]);
            return id.map_or(Reply::Used, Reply::Chosen);
        }
        self.menu.key(event)
    }

    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<T> {
        self.menu.mouse(event)
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme) {
        let (col, row) = screen.cell_under(self.at.0, self.at.1);
        self.menu.draw(screen, theme, col, row);
    }
}

/// The answer to a question, whichever widget asked it.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// Not yet.
    None,
    Cancel,
    Index(usize),
    Text(String),
}

impl From<Reply<usize>> for Answer {
    fn from(reply: Reply<usize>) -> Self {
        match reply {
            Reply::Chosen(index) => Answer::Index(index),
            Reply::Cancelled => Answer::Cancel,
            _ => Answer::None,
        }
    }
}

impl From<Reply<String>> for Answer {
    fn from(reply: Reply<String>) -> Self {
        match reply {
            Reply::Chosen(text) => Answer::Text(text),
            Reply::Cancelled => Answer::Cancel,
            _ => Answer::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: [Command<u8>; 4] = [
        command("One", &["Enter"], "Choose", 1),
        command("One", &["Ctrl+B", "Insert"], "Other", 2),
        command("Two", &[], "Without a key", 3),
        command("Two", &["Esc"], "Back", 4),
    ];

    #[test]
    fn every_key_of_a_command_finds_it() {
        for (key, id) in [("Enter", 1), ("Ctrl+B", 2), ("Insert", 2), ("Esc", 4)] {
            assert_eq!(find(&TABLE, &shortcut(key).event()), Some(id), "{key}");
        }
        assert_eq!(find(&TABLE, &shortcut("B").event()), None);
    }

    #[test]
    fn enter_in_the_menu_runs_the_line_one_is_on_and_not_the_one_that_shows_enter() {
        let mut popup = Popup::open(&TABLE, (0, 0), |_| State::Plain);
        popup.key(&KeyEvent::press(Key::Down));
        assert_eq!(popup.key(&KeyEvent::press(Key::Enter)), Reply::Chosen(2));
        assert_eq!(popup.key(&KeyEvent::press(Key::Esc)), Reply::Chosen(4), "Esc twice goes back");
    }

    #[test]
    fn help_has_a_line_for_every_command_with_all_its_keys() {
        let help = help(&TABLE);
        assert_eq!(help.len(), 4);
        assert_eq!(help[1], HelpLine::new("One", "Ctrl+B  Insert", "Other"));
    }
}
