//! The panel at the right: everything about the box or the cable that is selected.

mod act;
mod draw;
mod lines;
mod pictures;

pub use act::{change_gain as change, set_key, transfer, Move};
pub use lines::{lines, Field, Line, Selected};

use crate::curve::Curve;
use hum_screen::Cells;
use hum_song::MachineId;

/// What the panel remembers. All else it reads from the song each time.
#[derive(Default)]
pub struct Panel {
    /// The field that keys work on, and its line, for when the field is gone.
    field: Option<Field>,
    line: usize,
    /// The first line that is seen.
    scroll: usize,
    /// The cursor moved: the next drawing scrolls to it.
    reveal: bool,
    /// Letters typed to find a parameter.
    pub typed: String,
    pub curve: Curve,
    /// The sounds that the selected machine offers.
    sounds: Option<(MachineId, Vec<(String, String)>)>,
    /// The sound loaded last, by its place in that list.
    sound: Option<(MachineId, usize)>,
    placed: Vec<Placed>,
    /// Where the mark stands that folds it.
    mark: Cells,
    /// How wide its lines are.
    cols: i32,
    /// The bar that the mouse holds.
    pulled: Option<Placed>,
    of: Option<Selected>,
}

/// Where a line was drawn last.
#[derive(Clone, Copy, Debug)]
struct Placed {
    field: Field,
    cells: Cells,
    /// The cells of its bar, if it has one.
    bar: Option<Cells>,
}

impl Panel {
    /// The field of the cursor, for these lines: the same as before, or what is now in its place.
    pub fn at(&mut self, lines: &[Line]) -> Option<Field> {
        let is = |line: &Line, field: Field| matches!(line, Line::Field(f) if *f == field);
        if let Some(line) = self.field.and_then(|field| lines.iter().position(|line| is(line, field))) {
            self.line = line;
            return self.field;
        }
        let fields = lines.iter().enumerate().filter_map(|(i, line)| if let Line::Field(f) = line { Some((i, *f)) } else { None });
        let nearest = fields.min_by_key(|(i, _)| i.abs_diff(self.line));
        self.field = nearest.map(|(_, field)| field);
        self.line = nearest.map_or(0, |(i, _)| i);
        self.field
    }

    pub fn go(&mut self, field: Field) {
        self.field = Some(field);
        self.reveal = true;
    }

    /// Moves the cursor by so many fields.
    pub fn step(&mut self, lines: &[Line], by: isize) {
        let now = self.at(lines);
        let fields: Vec<Field> = lines.iter().filter_map(|line| if let Line::Field(f) = line { Some(*f) } else { None }).collect();
        let Some(at) = fields.iter().position(|f| Some(*f) == now) else { return };
        self.go(fields[at.saturating_add_signed(by).min(fields.len() - 1)]);
        self.curve.reset();
    }

    /// Something else is selected: the panel starts at its top.
    fn turn_to(&mut self, selected: Selected) {
        if self.of != Some(selected) {
            let sounds = (self.sounds.take(), self.sound);
            *self = Self { of: Some(selected), reveal: true, sounds: sounds.0, sound: sounds.1, ..Self::default() };
        }
    }

    /// The mouse holds a bar or a point of the curve: it may leave the panel meanwhile.
    pub fn is_held(&self) -> bool {
        self.pulled.is_some() || self.curve.is_dragging()
    }

    /// The machine changed what it offers.
    pub fn forget_sounds(&mut self) {
        self.sounds = None;
    }
}
