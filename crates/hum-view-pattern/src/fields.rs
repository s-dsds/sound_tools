//! The fields of a column: what the cursor can stand on, and where in the column that is.

use hum_song::{Column, ParamColumn, Shown};

/// What the cursor stands on in a cell. Digits count from the left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Stop {
    #[default]
    Note,
    /// The octave digit of the note.
    Octave,
    Instrument(u8),
    Volume(u8),
    Pan(u8),
    Delay(u8),
    /// Which effect, then its letter (0) or a digit of its value (1, 2).
    Effect(u8, u8),
    /// A digit of a parameter's value.
    Value(u8),
    /// A track that is folded away or has no columns: nothing to type on.
    Strip,
}

/// A field as a whole, whichever of its digits the cursor is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Note,
    Instrument,
    Volume,
    Pan,
    Delay,
    Effect(u8),
    Value,
    Strip,
}

impl Stop {
    pub fn field(self) -> Field {
        match self {
            Stop::Note | Stop::Octave => Field::Note,
            Stop::Instrument(_) => Field::Instrument,
            Stop::Volume(_) => Field::Volume,
            Stop::Pan(_) => Field::Pan,
            Stop::Delay(_) => Field::Delay,
            Stop::Effect(which, _) => Field::Effect(which),
            Stop::Value(_) => Field::Value,
            Stop::Strip => Field::Strip,
        }
    }

    /// Where typing into the field begins.
    pub fn start(self) -> Stop {
        match self {
            Stop::Note | Stop::Octave => Stop::Note,
            Stop::Instrument(_) => Stop::Instrument(0),
            Stop::Volume(_) => Stop::Volume(0),
            Stop::Pan(_) => Stop::Pan(0),
            Stop::Delay(_) => Stop::Delay(0),
            Stop::Effect(which, _) => Stop::Effect(which, 0),
            Stop::Value(_) => Stop::Value(0),
            Stop::Strip => Stop::Strip,
        }
    }

    /// From left to right in a cell, for finding the nearest one when a field is hidden.
    fn rank(self) -> i32 {
        match self {
            Stop::Note => 0,
            Stop::Octave => 1,
            Stop::Instrument(digit) => 2 + i32::from(digit),
            Stop::Volume(digit) => 4 + i32::from(digit),
            Stop::Pan(digit) => 6 + i32::from(digit),
            Stop::Delay(digit) => 8 + i32::from(digit),
            Stop::Effect(which, part) => 10 + 3 * i32::from(which) + i32::from(part),
            Stop::Value(digit) => i32::from(digit),
            Stop::Strip => 0,
        }
    }
}

/// The fields that a column shows, from left to right: each with its place in the column and its width in cells.
#[derive(Clone, Copy, Debug)]
pub struct Fields {
    list: [(Field, i32, i32); 7],
    len: usize,
}

impl Fields {
    pub fn of(column: &Column) -> Self {
        match column {
            Column::Notes(notes) => Self::of_notes(notes.shown),
            Column::Param(param) => Self::of_param(param),
        }
    }

    pub fn of_notes(shown: Shown) -> Self {
        let mut fields = Self { list: [(Field::Strip, 0, 0); 7], len: 0 };
        fields.push(Field::Note, 3);
        for (is_shown, field) in
            [(shown.instrument, Field::Instrument), (shown.volume, Field::Volume), (shown.pan, Field::Pan), (shown.delay, Field::Delay)]
        {
            if is_shown {
                fields.push(field, 2);
            }
        }
        for which in 0..shown.effects.min(2) {
            fields.push(Field::Effect(which), 3);
        }
        fields
    }

    fn of_param(param: &ParamColumn) -> Self {
        let mut fields = Self { list: [(Field::Strip, 0, 0); 7], len: 0 };
        fields.push(Field::Value, i32::from(param.digits));
        fields
    }

    fn push(&mut self, field: Field, width: i32) {
        self.list[self.len] = (field, self.width() + i32::from(self.len > 0), width);
        self.len += 1;
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (Field, i32, i32)> + '_ {
        self.list[..self.len].iter().copied()
    }

    /// All fields with one space between them.
    pub fn width(&self) -> i32 {
        self.list[..self.len].last().map_or(0, |(_, at, width)| at + width)
    }

    /// Every place the cursor can be at: the stop, where it is in the column, and how wide the cursor is there.
    pub fn stops(&self) -> impl Iterator<Item = (Stop, i32, i32)> + '_ {
        self.iter().flat_map(|(field, at, width)| {
            let count = if field == Field::Note { 2 } else { width };
            (0..count).map(move |i| {
                let digit = i as u8;
                match field {
                    Field::Note if i == 0 => (Stop::Note, at, 3),
                    Field::Note => (Stop::Octave, at + 2, 1),
                    Field::Instrument => (Stop::Instrument(digit), at + i, 1),
                    Field::Volume => (Stop::Volume(digit), at + i, 1),
                    Field::Pan => (Stop::Pan(digit), at + i, 1),
                    Field::Delay => (Stop::Delay(digit), at + i, 1),
                    Field::Effect(which) => (Stop::Effect(which, digit), at + i, 1),
                    Field::Value => (Stop::Value(digit), at + i, 1),
                    Field::Strip => (Stop::Strip, at, 1),
                }
            })
        })
    }

    pub fn first(&self) -> Stop {
        self.stops().next().map_or(Stop::Strip, |(stop, ..)| stop)
    }

    pub fn last(&self) -> Stop {
        self.stops().last().map_or(Stop::Strip, |(stop, ..)| stop)
    }

    pub fn after(&self, stop: Stop) -> Option<Stop> {
        self.stops().map(|(stop, ..)| stop).skip_while(|other| *other != stop).nth(1)
    }

    pub fn before(&self, stop: Stop) -> Option<Stop> {
        self.stops().map(|(stop, ..)| stop).take_while(|other| *other != stop).last()
    }

    /// The same stop if the column shows it, else the one nearest to where it would be.
    pub fn nearest(&self, stop: Stop) -> Stop {
        let stops = || self.stops().map(|(stop, ..)| stop);
        if stops().any(|other| other == stop) {
            return stop;
        }
        let far = |other: &Stop| (other.rank() - stop.rank()).abs();
        // A field that went away leaves the cursor at the start of its neighbour.
        stops().min_by_key(far).map_or(Stop::Strip, Stop::start)
    }

    /// The stop under a place in the column, for the mouse.
    pub fn at(&self, col: i32) -> Stop {
        let stops = || self.stops();
        let distance = |(_, at, width): &(Stop, i32, i32)| (at - col).max(col - (at + width - 1)).max(0);
        // The octave lies on the note: a click on it means the note.
        let reachable = stops().filter(|(stop, ..)| *stop != Stop::Octave);
        reachable.min_by_key(distance).map_or(Stop::Strip, |(stop, ..)| stop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Shown = Shown { instrument: true, volume: true, pan: true, delay: true, effects: 2 };

    #[test]
    fn a_full_note_column_has_a_stop_for_every_digit() {
        let fields = Fields::of_notes(ALL);
        assert_eq!(fields.width(), 23, "C-5 01 7F 40 80 O40 D04");
        assert_eq!(fields.stops().count(), 2 + 4 * 2 + 2 * 3);
        assert_eq!(fields.first(), Stop::Note);
        assert_eq!(fields.last(), Stop::Effect(1, 2));
    }

    #[test]
    fn hidden_fields_take_no_room_and_no_stops() {
        let fields = Fields::of_notes(Shown { instrument: false, volume: true, pan: false, delay: false, effects: 0 });
        assert_eq!(fields.width(), 6, "C-5 7F");
        assert_eq!(fields.after(Stop::Octave), Some(Stop::Volume(0)));
        assert_eq!(fields.before(Stop::Volume(0)), Some(Stop::Octave));
        assert_eq!(fields.after(Stop::Volume(1)), None);
    }

    #[test]
    fn a_cursor_on_a_field_that_was_hidden_goes_to_its_neighbour() {
        let fields = Fields::of_notes(Shown { instrument: true, volume: false, pan: false, delay: false, effects: 1 });
        assert_eq!(fields.nearest(Stop::Volume(0)), Stop::Instrument(0));
        assert_eq!(fields.nearest(Stop::Delay(1)), Stop::Effect(0, 0));
        assert_eq!(fields.nearest(Stop::Effect(0, 2)), Stop::Effect(0, 2));
    }

    #[test]
    fn a_click_beside_a_digit_goes_to_the_nearest_one() {
        let fields = Fields::of_notes(ALL);
        assert_eq!(fields.at(-1), Stop::Note);
        assert_eq!(fields.at(2), Stop::Note);
        assert_eq!(fields.at(5), Stop::Instrument(1));
        assert_eq!(fields.at(40), Stop::Effect(1, 2));
    }
}
