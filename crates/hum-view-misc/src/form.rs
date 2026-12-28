//! Labelled fields under each other. Up and Down go from field to field as in the DOS trackers, Left and Right
//! change the one that one is on; the widgets do the rest.

use crate::look;
use hum_screen::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use hum_screen::widgets::{Button, Clipboard, NumberField, Reply, Tabs, TextField, Toggle};
use hum_screen::{Cells, Color, Rect, Screen, Theme};

pub enum Field {
    Text(TextField),
    Number(NumberField),
    /// One of a few names side by side.
    Choice(Tabs),
    Switch(Toggle),
    Press(Button),
}

/// What a field holds after it was changed.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Number(f64),
    Choice(usize),
    Switch(bool),
    Pressed,
}

/// Cells from which on a note may go on in the next row.
const WORDS: i32 = 16;

pub struct Line<T> {
    id: T,
    label: &'static str,
    field: Field,
    /// Cells of the field; it takes what there is if that is less.
    width: i32,
    /// Stands behind the field: a unit, what the value comes to.
    pub note: String,
    /// Stands there instead where the note has no room. Without room for this one there is nothing.
    pub short: String,
    /// Where it was drawn last.
    place: Rect,
}

impl<T> Line<T> {
    pub fn new(id: T, label: &'static str, width: i32, field: Field) -> Self {
        Self { id, label, field, width, note: String::new(), short: String::new(), place: Rect::default() }
    }

    /// What stands behind the field in so many cells, in no more than so many rows.
    fn words(&self, cols: i32, rows: i32) -> Vec<String> {
        let fits = |lines: &Vec<String>| lines.len() as i32 <= rows && lines.iter().all(|line| line.chars().count() as i32 <= cols);
        // Broken into scraps a sentence is no easier to read than cut.
        let lines = if cols >= WORDS || rows == 1 { look::wrap(&self.note, cols.max(1) as usize) } else { Vec::new() };
        Some(lines).filter(|lines| !lines.is_empty() && fits(lines)).unwrap_or_else(|| {
            Some(vec![self.short.clone()]).filter(fits).unwrap_or_default()
        })
    }

    /// Other words on a button.
    pub fn rename(&mut self, label: &str) {
        if let Field::Press(button) = &mut self.field {
            button.set_label(label);
        }
    }
}

pub fn choice(names: &[&str]) -> Field {
    Field::Choice(Tabs::new(names.iter().copied()))
}

pub struct Form<T> {
    lines: Vec<Line<T>>,
    at: usize,
    label_cols: i32,
}

impl<T: Copy + PartialEq> Form<T> {
    pub fn new(label_cols: i32, lines: Vec<Line<T>>) -> Self {
        Self { lines, at: 0, label_cols }
    }

    /// The field that has the keys.
    #[cfg(test)]
    pub fn at(&self) -> T {
        self.lines[self.at].id
    }

    pub fn go_to(&mut self, id: T) {
        self.at = self.lines.iter().position(|line| line.id == id).unwrap_or(self.at);
    }

    /// To the first or the last field: where one comes from decides.
    pub fn enter(&mut self, from_below: bool) {
        self.at = if from_below { self.lines.len() - 1 } else { 0 };
    }

    pub fn rows(&self) -> i32 {
        self.lines.len() as i32
    }

    /// The rows it takes in cells of this width: the note of the last field may go on below.
    pub fn rows_in(&self, cols: i32) -> i32 {
        let more = self.lines.last().map_or(0, |line| line.words(cols - self.label_cols - line.width - 2, 3).len() as i32 - 1);
        self.rows() + more.max(0)
    }

    pub fn line(&mut self, id: T) -> &mut Line<T> {
        let at = self.lines.iter().position(|line| line.id == id).expect("a field of this form");
        &mut self.lines[at]
    }

    /// Shows what the value is now. A field one is typing a number into keeps what was typed.
    pub fn show(&mut self, id: T, value: Value) {
        match (&mut self.line(id).field, value) {
            (Field::Text(field), Value::Text(text)) => {
                if field.text() != text {
                    field.set_text(&text);
                }
            }
            (Field::Number(field), Value::Number(value)) => {
                if !field.is_editing() {
                    field.set(value);
                }
            }
            (Field::Choice(field), Value::Choice(index)) => field.select(index),
            (Field::Switch(field), Value::Switch(on)) => field.set(on),
            _ => {}
        }
    }

    /// Ends typing: gives the number that was typed, if there was one.
    pub fn leave(&mut self) -> Option<(T, Value)> {
        let line = &mut self.lines[self.at];
        match &mut line.field {
            Field::Number(field) if field.is_editing() => field.commit().map(|value| (line.id, Value::Number(value))),
            _ => None,
        }
    }

    /// Ignores the keys that lead out of the form at its ends: Up and Shift+Tab, Down and Tab.
    pub fn key(&mut self, event: &KeyEvent, clipboard: &mut dyn Clipboard) -> Reply<(T, Value)> {
        if !event.down {
            return Reply::Ignored;
        }
        let step = match (event.key, event.mods) {
            (Key::Down, Mods::NONE) | (Key::Tab, Mods::NONE) => 1,
            (Key::Up, Mods::NONE) | (Key::Tab, Mods::SHIFT) => -1,
            _ => 0,
        };
        if step != 0 {
            let typed = self.leave();
            let to = self.at.checked_add_signed(step).filter(|to| *to < self.lines.len());
            return match (typed, to) {
                (Some(typed), to) => {
                    self.at = to.unwrap_or(self.at);
                    Reply::Changed(typed)
                }
                (None, Some(to)) => {
                    self.at = to;
                    Reply::Used
                }
                (None, None) => Reply::Ignored,
            };
        }
        let line = &mut self.lines[self.at];
        let reply = match &mut line.field {
            Field::Text(field) => told(field.key(event, clipboard), |_| Value::Text(String::new())),
            Field::Number(field) => {
                let sideways = match event.key {
                    Key::Left if !field.is_editing() => Some(Key::Down),
                    Key::Right if !field.is_editing() => Some(Key::Up),
                    _ => None,
                };
                let event = sideways.map_or(event.clone(), |key| KeyEvent { key, ..event.clone() });
                told(field.key(&event, clipboard), Value::Number)
            }
            Field::Choice(field) => told(field.key(event), Value::Choice),
            Field::Switch(field) if event.mods.is_none() && matches!(event.key, Key::Left | Key::Right) => {
                let on = event.key == Key::Right;
                let same = field.is_on() == on;
                field.set(on);
                if same { Reply::Used } else { Reply::Changed(Value::Switch(on)) }
            }
            Field::Switch(field) => told(field.key(event), Value::Switch),
            Field::Press(field) => told(field.key(event), |()| Value::Pressed),
        };
        let reply = with_id(line, reply);
        // Enter takes a number or a text and goes on to the next field.
        if matches!(reply, Reply::Chosen((_, Value::Text(_) | Value::Number(_)))) && self.at + 1 < self.lines.len() {
            self.at += 1;
        }
        reply
    }

    /// A click also takes the keys there.
    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<(T, Value)> {
        let mut answer = Reply::Ignored;
        for i in 0..self.lines.len() {
            let line = &mut self.lines[i];
            let over = line.place.contains(event.x, event.y);
            if matches!(event.kind, MouseKind::Wheel { .. }) && !over {
                continue;
            }
            let reply = match &mut line.field {
                Field::Text(field) => told(field.mouse(event), |_| Value::Text(String::new())),
                Field::Number(field) => told(field.mouse(event), Value::Number),
                Field::Choice(field) => told(field.mouse(event), Value::Choice),
                Field::Switch(field) => told(field.mouse(event), Value::Switch),
                Field::Press(field) => told(field.mouse(event), |()| Value::Pressed),
            };
            let reply = with_id(line, reply);
            if over && matches!(event.kind, MouseKind::Down(MouseButton::Left)) {
                let typed = if self.at == i { None } else { self.leave() };
                self.at = i;
                if let Some(typed) = typed {
                    return Reply::Changed(typed);
                }
            }
            if !reply.is_ignored() && answer.is_ignored() {
                answer = reply;
            }
        }
        answer
    }

    /// One field in a row. With fewer rows than fields the one that has the keys stays in sight.
    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, focused: bool) {
        let first = (self.at as i32 - cells.rows + 1).max(0);
        let last = self.rows() - 1;
        for (i, line) in (0..).zip(&mut self.lines) {
            line.place = Rect::default();
            if i < first || i - first >= cells.rows {
                continue;
            }
            let (left, right) = cells.line(i - first).split_left(self.label_cols);
            look::label(screen, theme, left, line.label);
            let (field, rest) = right.split_left(line.width);
            line.place = screen.rect_of(field);
            let focused = focused && i as usize == self.at;
            match &mut line.field {
                Field::Text(widget) => widget.draw(screen, theme, field, focused),
                Field::Number(widget) => widget.draw(screen, theme, field, focused),
                Field::Choice(widget) => widget.draw(screen, theme, field, focused),
                Field::Switch(widget) => widget.draw(screen, theme, field, focused),
                Field::Press(widget) => widget.draw(screen, theme, field, focused),
            }
            let below = if i == last { cells.rows - (i - first) } else { 1 };
            for (row, words) in (rest.row..).zip(line.words(rest.cols - 2, below)) {
                screen.print(rest.col + 2, row, &words, theme.dim, Color::NONE);
            }
        }
    }
}

/// The same answer with another value.
fn told<A, B>(reply: Reply<A>, value: impl FnOnce(A) -> B) -> Reply<B> {
    match reply {
        Reply::Ignored => Reply::Ignored,
        Reply::Used => Reply::Used,
        Reply::Cancelled => Reply::Cancelled,
        Reply::Changed(a) => Reply::Changed(value(a)),
        Reply::Chosen(a) => Reply::Chosen(value(a)),
    }
}

/// The answer of a field with its name; a text field's answer gets its text.
fn with_id<T: Copy>(line: &Line<T>, reply: Reply<Value>) -> Reply<(T, Value)> {
    told(reply, |value| match &line.field {
        Field::Text(field) => (line.id, Value::Text(field.text())),
        _ => (line.id, value),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> Form<u8> {
        Form::new(10, vec![
            Line::new(0, "Name", 20, Field::Text(TextField::new(""))),
            Line::new(1, "Number", 8, Field::Number(NumberField::new(5.0, 0.0, 99.0))),
            Line::new(2, "Kind", 20, choice(&["a", "b", "c"])),
            Line::new(3, "On", 8, Field::Switch(Toggle::new("yes", false))),
        ])
    }

    fn press(form: &mut Form<u8>, key: Key) -> Reply<(u8, Value)> {
        form.key(&KeyEvent::press(key), &mut String::new())
    }

    #[test]
    fn up_and_down_go_from_field_to_field_and_out_at_the_ends() {
        let mut form = form();
        assert_eq!(press(&mut form, Key::Up), Reply::Ignored);
        for at in 1..4 {
            assert_eq!(press(&mut form, Key::Down), Reply::Used);
            assert_eq!(form.at(), at);
        }
        assert_eq!(press(&mut form, Key::Tab), Reply::Ignored);
        assert_eq!(form.at(), 3);
    }

    #[test]
    fn left_and_right_change_numbers_choices_and_switches() {
        let mut form = form();
        press(&mut form, Key::Down);
        assert_eq!(press(&mut form, Key::Right), Reply::Changed((1, Value::Number(6.0))));
        assert_eq!(press(&mut form, Key::Left), Reply::Changed((1, Value::Number(5.0))));
        press(&mut form, Key::Down);
        assert_eq!(press(&mut form, Key::Right), Reply::Changed((2, Value::Choice(1))));
        press(&mut form, Key::Down);
        assert_eq!(press(&mut form, Key::Right), Reply::Changed((3, Value::Switch(true))));
        assert_eq!(press(&mut form, Key::Right), Reply::Used);
    }

    #[test]
    fn a_number_typed_counts_when_one_goes_on_without_enter() {
        let mut form = form();
        press(&mut form, Key::Down);
        for ch in ['4', '2'] {
            form.key(&KeyEvent::typed(ch), &mut String::new());
        }
        assert_eq!(press(&mut form, Key::Down), Reply::Changed((1, Value::Number(42.0))));
        assert_eq!(form.at(), 2);
    }

    #[test]
    fn a_text_field_gives_its_whole_text() {
        let mut form = form();
        form.key(&KeyEvent::typed('a'), &mut String::new());
        assert_eq!(form.key(&KeyEvent::typed('b'), &mut String::new()), Reply::Changed((0, Value::Text("ab".into()))));
        assert_eq!(press(&mut form, Key::Enter), Reply::Chosen((0, Value::Text("ab".into()))));
        assert_eq!(form.at(), 1);
    }
}
