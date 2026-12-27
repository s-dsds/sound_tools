//! Boxes that ask something and have to be answered before anything else goes on.

use super::{Button, Clipboard, Focus, Reply, TextField};
use crate::input::{Key, KeyEvent, MouseEvent};
use crate::{Border, Cells, Color, Screen, Theme};

/// The widest a message gets before it goes on in the next line.
const WIDTH: usize = 56;

/// A message and buttons.
#[derive(Clone, Debug)]
pub struct Prompt {
    title: String,
    message: String,
    buttons: Vec<Button>,
    focus: Focus,
}

impl Prompt {
    /// The first button is the one Enter presses at once.
    pub fn new(title: &str, message: &str, buttons: &[&str]) -> Self {
        Self {
            title: title.to_string(),
            message: message.to_string(),
            buttons: buttons.iter().map(|label| Button::new(label)).collect(),
            focus: Focus::new(buttons.len()),
        }
    }

    /// Gives the number of the button. A letter presses the button that begins with it, if only one
    /// does.
    pub fn key(&mut self, event: &KeyEvent) -> Reply<usize> {
        if !event.down || self.focus.key(event) {
            return Reply::Used;
        }
        match event.key {
            Key::Esc => return Reply::Cancelled,
            Key::Left => self.focus.previous(),
            Key::Right => self.focus.next(),
            Key::Enter | Key::Space if !self.buttons.is_empty() => return Reply::Chosen(self.focus.at()),
            _ => {
                let typed = event.typed_text().map(str::to_lowercase);
                let begins =
                    |button: &Button| typed.as_ref().is_some_and(|typed| button.label().to_lowercase().starts_with(typed));
                let mut found = (0..self.buttons.len()).filter(|i| begins(&self.buttons[*i]));
                if let (Some(only), None) = (found.next(), found.next()) {
                    return Reply::Chosen(only);
                }
            }
        }
        Reply::Used
    }

    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<usize> {
        press(&mut self.buttons, event).map_or(Reply::Used, Reply::Chosen)
    }

    /// In the middle of the screen, on top of everything.
    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme) {
        let inside = open_box(screen, theme, &self.title, &self.message, &self.buttons, 0);
        draw_buttons(screen, theme, inside, &mut self.buttons, Some(self.focus.at()));
    }
}

/// A message, a text field and two buttons.
#[derive(Clone, Debug)]
pub struct TextPrompt {
    title: String,
    message: String,
    field: TextField,
    /// The field, then OK, then Cancel.
    focus: Focus,
    buttons: Vec<Button>,
}

impl TextPrompt {
    /// The text it starts with is selected: typing replaces it.
    pub fn new(title: &str, message: &str, text: &str) -> Self {
        let mut field = TextField::new(text);
        field.select_all();
        let buttons = ["OK", "Cancel"].map(Button::new).to_vec();
        Self { title: title.to_string(), message: message.to_string(), field, focus: Focus::new(3), buttons }
    }

    pub fn text(&self) -> String {
        self.field.text()
    }

    /// Enter gives the text, also from the field.
    pub fn key(&mut self, event: &KeyEvent, clipboard: &mut dyn Clipboard) -> Reply<String> {
        if !event.down || self.focus.key(event) {
            return Reply::Used;
        }
        if self.focus.is(0) {
            return match self.field.key(event, clipboard) {
                Reply::Chosen(()) => Reply::Chosen(self.text()),
                Reply::Changed(()) => Reply::Changed(self.text()),
                Reply::Cancelled => Reply::Cancelled,
                Reply::Used | Reply::Ignored => Reply::Used,
            };
        }
        match event.key {
            Key::Esc => return Reply::Cancelled,
            Key::Enter | Key::Space => return self.answer(self.focus.at() - 1),
            Key::Left | Key::Up => self.focus.previous(),
            Key::Right | Key::Down => self.focus.next(),
            _ => {}
        }
        Reply::Used
    }

    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<String> {
        if !self.field.mouse(event).is_ignored() {
            self.focus.set(0);
            return Reply::Used;
        }
        press(&mut self.buttons, event).map_or(Reply::Used, |button| self.answer(button))
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme) {
        let inside = open_box(screen, theme, &self.title, &self.message, &self.buttons, 2);
        self.field.draw(screen, theme, inside.line(inside.rows - 3), self.focus.is(0));
        draw_buttons(screen, theme, inside, &mut self.buttons, self.focus.at().checked_sub(1));
    }

    fn answer(&self, button: usize) -> Reply<String> {
        if button == 0 { Reply::Chosen(self.text()) } else { Reply::Cancelled }
    }
}

fn press(buttons: &mut [Button], event: &MouseEvent) -> Option<usize> {
    // All of them are asked: one that was pressed has to hear that the button came up elsewhere.
    let pressed: Vec<bool> = buttons.iter_mut().map(|button| button.mouse(event) == Reply::Chosen(())).collect();
    pressed.iter().position(|pressed| *pressed)
}

fn button_width(button: &Button) -> i32 {
    (button.label().chars().count() as i32 + 4).max(10)
}

/// Dims the screen, draws the box with its message, and gives the cells inside. The last row is for
/// the buttons, `more` rows above it for other things.
fn open_box(screen: &mut Screen, theme: &Theme, title: &str, message: &str, buttons: &[Button], more: i32) -> Cells {
    let lines = wrap(message, WIDTH.min((screen.cols() - 6).max(1) as usize));
    let buttons: i32 = buttons.iter().map(|button| button_width(button) + 2).sum::<i32>() - 2;
    let widest = lines.iter().map(|line| line.chars().count() as i32).max().unwrap_or(0);
    let width = widest.max(buttons).max(title.chars().count() as i32).max(if more > 0 { 40 } else { 24 });
    let cells = screen.cells().centered(width + 6, lines.len() as i32 + 5 + more);
    screen.fill_rect(screen.area(), Color::BLACK.alpha(120));
    screen.fill_cells(cells, ' ', theme.text, theme.panel);
    screen.frame(cells, Border::Double, Some(title), theme.accent, theme.panel);
    let inside = cells.inset_xy(3, 2);
    for (i, line) in (0..).zip(&lines) {
        screen.print(inside.col, cells.row + 2 + i, line, theme.text, theme.panel);
    }
    Cells { row: cells.row + 2, rows: cells.rows - 3, ..inside }
}

fn draw_buttons(screen: &mut Screen, theme: &Theme, inside: Cells, buttons: &mut [Button], focused: Option<usize>) {
    let all: i32 = buttons.iter().map(|button| button_width(button) + 2).sum::<i32>() - 2;
    let mut col = inside.right() - all;
    for (i, button) in buttons.iter_mut().enumerate() {
        let width = button_width(button);
        button.draw(screen, theme, Cells::new(col, inside.bottom() - 1, width, 1), focused == Some(i));
        col += width + 2;
    }
}

/// Lines of no more than so many characters, broken between words where that is possible.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let mut word: Vec<char> = word.chars().collect();
            let used = line.chars().count();
            if used > 0 && used + 1 + word.len() > width {
                lines.push(std::mem::take(&mut line));
            }
            while word.len() > width {
                lines.push(word.drain(..width).collect());
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.extend(word);
        }
        lines.push(line);
    }
    lines
}
