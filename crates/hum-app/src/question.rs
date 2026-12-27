//! The box that asks about unsaved changes, before they would be lost.

use hum_screen::input::{Key, KeyEvent, MouseButton, MouseEvent, MouseKind};
use hum_screen::{Align, Border, Cells, Color, Screen, Theme};
use std::path::PathBuf;

/// What the user is about to do, with which the open song would be gone.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    New,
    Open(PathBuf),
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Save,
    Discard,
    Cancel,
}

/// The letter that gives each answer, and its word.
const ANSWERS: [(Answer, char, &str); 3] = [(Answer::Save, 'S', "Save"), (Answer::Discard, 'D', "Discard"), (Answer::Cancel, 'C', "Cancel")];
const COLS: i32 = 52;
const ROWS: i32 = 7;
/// Narrower than this, the answers stand below each other.
const ONE_LINE: i32 = 38;

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub intent: Intent,
    /// The name of the song that would be lost.
    pub song: String,
}

impl Question {
    /// The answer a key gives, if any. Esc is Cancel.
    pub fn key(&self, event: &KeyEvent) -> Option<Answer> {
        if !event.down || event.repeat || event.mods.ctrl || event.mods.alt || event.mods.meta {
            return None;
        }
        match event.key {
            Key::Esc => Some(Answer::Cancel),
            Key::Char(typed) => ANSWERS.iter().find(|(_, letter, _)| typed.eq_ignore_ascii_case(letter)).map(|(answer, ..)| *answer),
            _ => None,
        }
    }

    /// The answer a click gives, on a screen of these cells.
    pub fn mouse(&self, event: &MouseEvent, all: Cells, cell: (i32, i32)) -> Option<Answer> {
        let pressed = event.kind == MouseKind::Down(MouseButton::Left);
        places(all).into_iter().find(|(_, place)| pressed && place.contains(cell.0, cell.1)).map(|(answer, _)| answer)
    }

    pub fn draw(&self, screen: &mut Screen, theme: &Theme) {
        let all = screen.cells();
        let outer = outer(all);
        screen.fill_cells(outer, ' ', theme.text, theme.raised);
        screen.frame(outer, Border::Double, Some("Unsaved changes"), theme.accent, theme.raised);
        let inside = inside(outer);
        // The words give way to the answers where there is no room for both.
        for (row, text) in self.words().iter().enumerate().take((inside.rows - answer_rows(inside) - 1).max(0) as usize) {
            screen.print_in(inside.line(row as i32), Align::Center, text, theme.text, theme.raised);
        }
        for ((answer, place), (_, letter, word)) in places(all).into_iter().zip(ANSWERS) {
            screen.print_in(place, Align::Left, &format!(" {letter}  {word}"), theme.text, theme.panel);
            let color = if answer == Answer::Discard { theme.record } else { theme.accent };
            screen.put(place.col + 1, place.row, letter, color, Color::NONE);
        }
    }

    fn words(&self) -> [String; 2] {
        let what = match &self.intent {
            Intent::New => "Save it before a new one is started?".to_owned(),
            Intent::Open(path) => {
                let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                format!("Save it before {name} is opened?")
            }
            Intent::Quit => "Save it before leaving?".to_owned(),
        };
        [format!("{} was changed since it was saved.", self.song), what]
    }
}

fn outer(all: Cells) -> Cells {
    all.centered(COLS, ROWS)
}

fn inside(outer: Cells) -> Cells {
    outer.inset(1)
}

fn answer_rows(inside: Cells) -> i32 {
    if inside.cols >= ONE_LINE { 1 } else { ANSWERS.len() as i32 }
}

/// Where the answers are on a screen of these cells: along the bottom of the box.
fn places(all: Cells) -> [(Answer, Cells); 3] {
    let inside = inside(outer(all));
    let rows = answer_rows(inside);
    let (_, bottom) = inside.split_bottom(rows);
    std::array::from_fn(|at| {
        let nth = at as i32;
        let place = if rows == 1 {
            let each = bottom.cols / 3;
            let cols = 13.min(each - 1);
            Cells::new(bottom.col + each * nth + (each - cols) / 2, bottom.row, cols, 1)
        } else {
            Cells { rows: i32::from(nth < bottom.rows), ..bottom.line(nth) }
        };
        (ANSWERS[at].0, place)
    })
}
