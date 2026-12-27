//! Writing into the field under the cursor: notes, digits, effect letters, and taking them away again.

use crate::commands::Span;
use crate::cursor::Cursor;
use crate::fields::{Field, Stop};
use crate::PatternView;
use hum_screen::input::Physical;
use hum_song::{Column, ColumnSpec, Edit, Fx, Note, NoteCell, ParamCell, Pattern, PatternId, Place, Scope, Shown, Song, TOP_KEY};
use hum_ui::{piano, Ctx};

/// What was typed last in each field: Space writes it again, and some of it goes along with every note.
#[derive(Clone, Copy, Debug, Default)]
pub struct Last {
    pub note: Note,
    pub volume: Option<u8>,
    pub pan: Option<u8>,
    pub delay: u8,
    pub fx: Fx,
    pub value: ParamCell,
}

impl Last {
    /// The volume that goes along with a note. One that was silenced on purpose does not silence what is typed next.
    pub fn loudness(&self) -> Option<u8> {
        self.volume.filter(|volume| *volume > 0)
    }
}

/// The fields that a typed note writes besides itself and its instrument.
#[derive(Clone, Copy, Debug)]
pub struct Mask {
    pub volume: bool,
    pub pan: bool,
    pub effect: bool,
}

impl Default for Mask {
    fn default() -> Self {
        Self { volume: true, pan: false, effect: false }
    }
}

/// The piano keys of the editor: two and a half octaves. The signs to the right of the bottom row are commands here.
pub fn is_piano(key: Physical) -> bool {
    use Physical::*;
    piano::semitone(key).is_some() && !matches!(key, Comma | KeyL | Period | Semicolon | Slash)
}

impl PatternView {
    /// A piano key went down on the note field.
    pub(crate) fn type_note(&mut self, ctx: &mut Ctx, key: Physical, chord: bool) {
        let Some(midi) = piano::key_of(key, ctx.session.octave).filter(|midi| *midi <= TOP_KEY) else { return };
        let instrument = ctx.session.instrument;
        let shown = self.shown(ctx);
        let volume = self.last.loudness().filter(|_| self.mask.volume && shown.volume);
        let velocity = volume.map_or(ctx.session.velocity, |volume| f32::from(volume) / 127.0);
        if !self.hand.press(ctx, key, instrument, midi, velocity) {
            return;
        }
        if self.record_note(ctx, Some(key), instrument, midi, volume, None) {
            return;
        }
        if chord {
            self.chord_note(ctx, instrument, midi);
        } else if self.write_note(ctx, Note::Key(midi), instrument) {
            self.advance(ctx);
        }
        self.last.note = Note::Key(midi);
    }

    /// What the column under the cursor shows.
    fn shown(&self, ctx: &Ctx) -> Shown {
        let song = ctx.song();
        let pattern = ctx.session.pattern.and_then(|id| song.pattern(id));
        match pattern.and_then(|pattern| self.cursor.on(pattern)) {
            Some(Column::Notes(notes)) => notes.shown,
            _ => Shown::default(),
        }
    }

    /// The note with its instrument and what the mask adds. False if nothing was written.
    pub(crate) fn write_note(&mut self, ctx: &mut Ctx, note: Note, instrument: u8) -> bool {
        let (at, last, mask) = (self.cursor.place(), self.last, self.mask);
        let label = match note {
            Note::Off => "Note off",
            Note::Cut => "Note cut",
            Note::Fade => "Note fade",
            _ => "Note",
        };
        self.change(ctx, label, |pattern| set_note(pattern, at, note, instrument, last, mask)).is_some()
    }

    /// While Shift is held notes stay in the row and go from column to column; a new column is made when the
    /// track has no more.
    pub(crate) fn chord_note(&mut self, ctx: &mut Ctx, instrument: u8, midi: u8) {
        let Some((_, id)) = self.open(ctx) else { return };
        let (start, grow) = self.chord.unwrap_or((self.cursor, false));
        let (last, mask) = (self.last, self.mask);
        let mut cursor = self.cursor;
        let written = self.reshape(ctx, "Chord", |song| {
            if grow {
                add_note_column(song, id, cursor.track, cursor.column)?;
                cursor.column += 1;
            }
            song.edit_pattern(id, |pattern| set_note(pattern, cursor.place(), Note::Key(midi), instrument, last, mask))
        });
        if written.is_none() {
            return;
        }
        self.cursor = cursor;
        let song = ctx.song().clone();
        let columns = song.pattern(id).map_or(&[][..], |pattern| &pattern.tracks[cursor.track].columns);
        let next = (cursor.column + 1..columns.len()).find(|i| matches!(columns[*i], Column::Notes(_)));
        self.cursor.column = next.unwrap_or(cursor.column);
        self.chord = Some((start, next.is_none()));
    }

    /// Shift came up: back to where the chord began, and on by the step.
    pub(crate) fn end_chord(&mut self, ctx: &mut Ctx) {
        if let Some((start, _)) = self.chord.take() {
            self.cursor = start;
            self.advance(ctx);
        }
    }

    /// Down by the step after something was written, if that stays inside the pattern.
    pub(crate) fn advance(&mut self, ctx: &mut Ctx) {
        let before = self.cursor;
        self.cursor.stop = self.cursor.stop.start();
        let step = i64::from(ctx.session.step);
        if let Some((song, id)) = self.open(ctx) {
            song.pattern(id).into_iter().for_each(|pattern| self.cursor.down(pattern, step));
        }
        self.moved(ctx, before);
    }

    /// Digits that go into one field are one undo step.
    fn begin_typing(&mut self, ctx: &mut Ctx, id: PatternId) {
        let field = Cursor { stop: self.cursor.stop.start(), ..self.cursor };
        if self.typing != Some((field, id)) {
            ctx.ws.settle();
            self.typing = Some((field, id));
        }
    }

    /// Changes the cell under the cursor in the stream of what is typed there.
    fn type_into(&mut self, ctx: &mut Ctx, label: &str, edit: impl FnOnce(&mut Pattern, Place) -> Edit) -> bool {
        let Some((_, id)) = self.open(ctx) else { return false };
        self.begin_typing(ctx, id);
        let at = self.cursor.place();
        let edit = |song: &mut Song| song.edit_pattern(id, |pattern| edit(pattern, at)).map_err(|why| why.to_string());
        ctx.edit_more(label, edit).is_some()
    }

    /// The cell of notes under the cursor.
    fn note_cell(&self, ctx: &Ctx) -> Option<NoteCell> {
        let pattern = ctx.session.pattern.and_then(|id| ctx.song().pattern(id))?;
        pattern.note(self.cursor.place()).ok()
    }

    /// A hex digit was typed. False where digits mean nothing.
    pub(crate) fn type_digit(&mut self, ctx: &mut Ctx, digit: u8) -> bool {
        let put = |old: u8, place: u8| if place == 0 { digit << 4 | old & 0x0F } else { old & 0xF0 | digit };
        let place = match self.cursor.stop {
            Stop::Note | Stop::Strip | Stop::Effect(_, 0) => return false,
            Stop::Octave => {
                self.type_octave(ctx, digit);
                return true;
            }
            Stop::Value(place) => {
                self.type_value(ctx, digit, place);
                return true;
            }
            Stop::Instrument(place) | Stop::Volume(place) | Stop::Pan(place) | Stop::Delay(place) => place,
            Stop::Effect(_, part) => part - 1,
        };
        let Some(mut cell) = self.note_cell(ctx) else { return false };
        let label = match self.cursor.stop {
            Stop::Instrument(_) => {
                cell.instrument = put(cell.instrument, place);
                "Instrument"
            }
            Stop::Volume(_) => {
                cell.volume = Some(put(cell.volume.unwrap_or(0), place).min(0x7F));
                self.last.volume = cell.volume;
                "Volume"
            }
            Stop::Pan(_) => {
                cell.pan = Some(put(cell.pan.unwrap_or(0), place).min(0x80));
                self.last.pan = cell.pan;
                "Pan"
            }
            Stop::Delay(_) => {
                cell.delay = put(cell.delay, place);
                self.last.delay = cell.delay;
                "Delay"
            }
            Stop::Effect(which, _) => {
                let fx = &mut cell.fx[usize::from(which)];
                if fx.command == 0 {
                    if self.last.fx.command == 0 {
                        ctx.say("First the letter of an effect, then its value");
                        return true;
                    }
                    fx.command = self.last.fx.command;
                }
                fx.value = put(fx.value, place);
                self.last.fx = *fx;
                "Effect"
            }
            _ => return false,
        };
        if self.type_into(ctx, label, |pattern, at| pattern.set_note(at, cell)) {
            if let Stop::Instrument(1) = self.cursor.stop {
                if ctx.song().instrument(cell.instrument).is_some() {
                    self.choose_instrument(ctx, cell.instrument);
                }
            }
            self.next_digit(ctx);
        }
        true
    }

    /// To the next digit of the field, or from its last one down by the step.
    fn next_digit(&mut self, ctx: &mut Ctx) {
        let (song, id) = match self.open(ctx) {
            Some(open) => open,
            None => return,
        };
        let fields = song.pattern(id).and_then(|pattern| crate::cursor::fields(pattern, self.cursor.track, self.cursor.column));
        match fields.and_then(|fields| fields.after(self.cursor.stop)).filter(|next| next.field() == self.cursor.stop.field()) {
            Some(next) => {
                self.cursor.stop = next;
                self.moved(ctx, self.cursor);
            }
            None => self.advance(ctx),
        }
    }

    fn type_octave(&mut self, ctx: &mut Ctx, digit: u8) {
        let Some(mut cell) = self.note_cell(ctx) else { return };
        let Note::Key(key) = cell.note else { return };
        let Some(key) = digit.checked_mul(12).map(|octave| octave + key % 12).filter(|key| digit < 10 && *key <= TOP_KEY) else { return };
        cell.note = Note::Key(key);
        if self.type_into(ctx, "Octave", |pattern, at| pattern.set_note(at, cell)) {
            let stop = self.cursor.stop;
            self.advance(ctx);
            // Octaves are typed in a row, one below the other.
            self.cursor.stop = stop;
        }
    }

    fn type_value(&mut self, ctx: &mut Ctx, digit: u8, place: u8) {
        let Some((song, id)) = self.open(ctx) else { return };
        let Some(Column::Param(param)) = song.pattern(id).and_then(|pattern| self.cursor.on(pattern)) else { return };
        let mut cell = param.cells[self.cursor.row as usize];
        let old = cell.value.unwrap_or(0);
        let digit = u16::from(digit);
        cell.value = Some(if param.digits == 2 {
            let old = old >> 8;
            (if place == 0 { digit << 4 | old & 0x0F } else { old & 0xF0 | digit }) * 0x101
        } else {
            let shift = 12 - 4 * u16::from(place.min(3));
            old & !(0xF << shift) | digit << shift
        });
        self.last.value = cell;
        if self.type_into(ctx, "Value", |pattern, at| pattern.set_value(at, cell)) {
            self.next_digit(ctx);
        }
    }

    /// A letter was typed on the letter of an effect.
    pub(crate) fn type_letter(&mut self, ctx: &mut Ctx, letter: char) -> bool {
        let Stop::Effect(which, 0) = self.cursor.stop else { return false };
        let Some(mut cell) = self.note_cell(ctx).filter(|_| letter.is_ascii_alphabetic()) else { return false };
        let fx = &mut cell.fx[usize::from(which)];
        fx.command = letter.to_ascii_uppercase() as u8;
        self.last.fx = *fx;
        if self.type_into(ctx, "Effect", |pattern, at| pattern.set_note(at, cell)) {
            self.next_digit(ctx);
        }
        true
    }

    /// Note off, cut and fade: on the note field they stand alone in their cell.
    pub(crate) fn end_note(&mut self, ctx: &mut Ctx, note: Note) {
        if self.write_note(ctx, note, 0) {
            self.last.note = note;
            self.advance(ctx);
        }
    }

    pub(crate) fn clear_field(&mut self, ctx: &mut Ctx) {
        let (stop, mask) = (self.cursor.stop, self.mask);
        if stop == Stop::Strip {
            return;
        }
        let at = self.cursor.place();
        let cleared = self.change(ctx, "Clear", |pattern| {
            if stop.field() == Field::Value {
                return pattern.set_value(at, ParamCell::default());
            }
            let mut cell = pattern.note(at)?;
            match stop {
                Stop::Note | Stop::Octave => {
                    // With the note goes what was written with it.
                    (cell.note, cell.instrument, cell.delay) = (Note::Empty, 0, 0);
                    cell.volume = cell.volume.filter(|_| !mask.volume);
                    cell.pan = cell.pan.filter(|_| !mask.pan);
                    if mask.effect {
                        cell.fx[0] = Fx::default();
                    }
                }
                Stop::Instrument(_) => cell.instrument = 0,
                Stop::Volume(_) => cell.volume = None,
                Stop::Pan(_) => cell.pan = None,
                Stop::Delay(_) => cell.delay = 0,
                Stop::Effect(which, 0) => cell.fx[usize::from(which)] = Fx::default(),
                Stop::Effect(which, _) => cell.fx[usize::from(which)].value = 0,
                _ => {}
            }
            pattern.set_note(at, cell)
        });
        if cleared.is_some() {
            self.advance(ctx);
        }
    }

    /// Space: what was typed last into such a field, once more.
    pub(crate) fn again(&mut self, ctx: &mut Ctx) {
        let (stop, last, instrument) = (self.cursor.stop, self.last, ctx.session.instrument);
        let written = match stop {
            Stop::Strip => false,
            Stop::Note | Stop::Octave => {
                let number = if matches!(last.note, Note::Key(_)) { instrument } else { 0 };
                last.note != Note::Empty && self.write_note(ctx, last.note, number)
            }
            Stop::Value(_) => {
                let at = self.cursor.place();
                last.value.value.is_some() && self.change(ctx, "Value", |pattern| pattern.set_value(at, last.value)).is_some()
            }
            _ => {
                let at = self.cursor.place();
                let edit = |pattern: &mut Pattern| {
                    let mut cell = pattern.note(at)?;
                    match stop {
                        Stop::Instrument(_) => cell.instrument = instrument,
                        Stop::Volume(_) => cell.volume = last.volume.or(cell.volume),
                        Stop::Pan(_) => cell.pan = last.pan.or(cell.pan),
                        Stop::Delay(_) => cell.delay = last.delay,
                        Stop::Effect(which, _) => cell.fx[usize::from(which)] = last.fx,
                        _ => {}
                    }
                    pattern.set_note(at, cell)
                };
                self.change(ctx, "Write again", edit).is_some()
            }
        };
        if written {
            self.advance(ctx);
        }
    }

    /// Enter: what is under the cursor is what will be typed next.
    pub(crate) fn pick_up(&mut self, ctx: &mut Ctx) {
        // Without any pattern Enter makes the first one, as the empty screen says.
        let Some((song, id)) = self.open(ctx) else { return self.shape(ctx, crate::commands::Command::NewPattern) };
        let Some(pattern) = song.pattern(id) else { return };
        let at = self.cursor.place();
        if let Ok(cell) = pattern.note(at) {
            if cell.note != Note::Empty {
                self.last.note = cell.note;
            }
            (self.last.volume, self.last.pan) = (cell.volume, cell.pan);
            if let Some(fx) = cell.fx.into_iter().find(|fx| fx.command != 0) {
                self.last.fx = fx;
            }
            let number = crate::hear::instrument_of(pattern, at);
            if song.instrument(number).is_some() {
                self.choose_instrument(ctx, number);
            }
            ctx.say(format!("Picked up {cell}"));
        } else if let Some(cell) = pattern.value(at).ok().filter(|cell| cell.value.is_some()) {
            self.last.value = cell;
            ctx.say(format!("Picked up {:04X}", cell.value.unwrap_or(0)));
        }
    }

    /// Switches whether the field under the cursor is written along with notes.
    pub(crate) fn switch_mask(&mut self, ctx: &mut Ctx) {
        let (name, on) = match self.cursor.stop.field() {
            Field::Volume => ("volume", &mut self.mask.volume),
            Field::Pan => ("pan", &mut self.mask.pan),
            Field::Effect(_) => ("effect", &mut self.mask.effect),
            _ => return ctx.say("Put the cursor on a volume, a pan or an effect to have it written with notes, or not"),
        };
        *on = !*on;
        let what = if *on { "write" } else { "leave out" };
        ctx.say(format!("New notes {what} the last {name}"));
    }

    pub(crate) fn switch_glide(&mut self, ctx: &mut Ctx) {
        let at = self.cursor.place();
        self.change(ctx, "Glide", |pattern| {
            let mut cell = pattern.value(at)?;
            if cell.value.is_none() {
                return Err(hum_song::EditError::BadValue("a glide begins at a value: type one first".to_owned()));
            }
            cell.glide = !cell.glide;
            pattern.set_value(at, cell)
        });
    }

    /// The value that the parameter has at this moment, as a plugin's window or the song has set it.
    pub(crate) fn write_present(&mut self, ctx: &mut Ctx) {
        let Some((song, id)) = self.open(ctx) else { return };
        let target = match song.pattern(id).and_then(|pattern| self.cursor.on(pattern)) {
            Some(Column::Param(param)) => param.target,
            _ => return ctx.say("Put the cursor in a column of values first"),
        };
        let Ok(param) = song.target(target) else { return ctx.say("The parameter of this column is gone") };
        let plain = ctx.link().param_now(target).unwrap_or(param.value);
        let share = param.normalized(plain);
        let at = self.cursor.place();
        if self.change(ctx, "Present value", |pattern| set_share(pattern, at, share)).is_some() {
            self.advance(ctx);
        }
    }

    pub(crate) fn shift_rows(&mut self, ctx: &mut Ctx, span: Span, insert: bool) {
        let at = self.cursor;
        let scope = match span {
            Span::Pattern => Scope::Pattern,
            Span::Column if at.stop != Stop::Strip => Scope::Column { track: at.track, column: at.column },
            _ => Scope::Track(at.track),
        };
        let label = if insert { "Insert row" } else { "Delete row" };
        self.change(ctx, label, |pattern| match insert {
            true => pattern.insert_rows(scope, at.row, 1),
            false => pattern.delete_rows(scope, at.row, 1),
        });
    }
}

/// Writes a value from 0 to 1 as finely as its column shows it. A glide that is there stays.
pub fn set_share(pattern: &mut Pattern, at: Place, share: f64) -> Edit {
    let Column::Param(param) = pattern.column(at.track, at.column)? else { return Ok(()) };
    let share = share.clamp(0.0, 1.0);
    let value = if param.digits == 2 { (share * 255.0).round() as u16 * 0x101 } else { (share * 65535.0).round() as u16 };
    let cell = pattern.value(at)?;
    pattern.set_value(at, ParamCell { value: Some(value), ..cell })
}

/// Writes a note as it is typed: the fields that belong to it change, the others stay.
fn set_note(pattern: &mut Pattern, at: Place, note: Note, instrument: u8, last: Last, mask: Mask) -> Edit {
    let mut cell = pattern.note(at)?;
    let track = &pattern.tracks[at.track];
    let Column::Notes(notes) = &track.columns[at.column] else { return Ok(()) };
    let shown = notes.shown;
    cell.note = note;
    // The track's own instrument goes without saying where the numbers are hidden.
    cell.instrument = if instrument == track.instrument && !shown.instrument { 0 } else { instrument };
    if matches!(note, Note::Key(_)) {
        if mask.volume && shown.volume {
            cell.volume = last.loudness().or(cell.volume);
        }
        if mask.pan && shown.pan {
            cell.pan = last.pan.or(cell.pan);
        }
        if mask.effect && shown.effects > 0 && last.fx.command != 0 {
            cell.fx[0] = last.fx;
        }
    } else {
        cell.volume = cell.volume.filter(|_| !mask.volume);
    }
    pattern.set_note(at, cell)
}

/// A note column right behind another one, showing the same parts.
pub fn add_note_column(song: &mut Song, id: PatternId, track: usize, behind: usize) -> Edit {
    let columns = song.pattern(id).and_then(|pattern| pattern.tracks.get(track)).map_or(&[][..], |track| &track.columns);
    let shown = columns.get(..=behind).unwrap_or(columns).iter().rev().find_map(|column| match column {
        Column::Notes(notes) => Some(notes.shown),
        Column::Param(_) => None,
    });
    let index = (behind + 1).min(columns.len());
    song.add_column(id, track, index, ColumnSpec::Notes)?;
    song.edit_pattern(id, |pattern| {
        if let (Column::Notes(notes), Some(shown)) = (&mut pattern.tracks[track].columns[index], shown) {
            notes.shown = shown;
        }
        Ok(())
    })
}
