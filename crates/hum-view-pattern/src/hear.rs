//! Sound under the hand: notes as they are typed, the row or the note under the cursor, and recording what is
//! played while the song runs.

use crate::cursor::Cursor;
use crate::playing::{first_heard, lane_of, pattern_on, row_alone, row_and_delay, row_at};
use crate::typing::add_note_column;
use crate::PatternView;
use hum_link::Happened;
use hum_screen::input::{Key, KeyEvent, Physical};
use hum_song::{Column, Note, ParamTarget, Pattern, PatternId, Place};
use hum_ui::{Ctx, Held};

/// A row that was played from the menu has no key that comes up: it rings this long, in seconds.
const RING: f64 = 1.5;
/// So long the engine may take to tell of a note that this view itself has played.
const ECHO: f64 = 1.0;
/// Notes that follow each other within this time are a chord.
const TOGETHER: f64 = 0.06;

/// The notes that sound because of a key, and what was recorded of them.
pub struct Hand {
    held: Held,
    keys: Vec<(Physical, u8, u8)>,
    /// Notes of our own that the engine will report as played: a start or an end, instrument, key, when.
    echoes: Vec<(bool, u8, u8, f64)>,
    /// Recorded notes whose key is still down.
    recorded: Vec<Recorded>,
    /// The chord that is being written at the cursor from a MIDI keyboard.
    stacked: Option<Stacked>,
    /// From playing a row.
    ringing: Vec<(u8, u8)>,
    ring_until: f64,
    /// When a note was started last.
    struck: f64,
    /// The key that went down last.
    pub down: Option<(Physical, Key)>,
}

struct Recorded {
    pattern: PatternId,
    at: Place,
    instrument: u8,
    key: u8,
    /// When it was struck.
    struck: f64,
}

struct Stacked {
    pattern: PatternId,
    struck: f64,
    /// Where its next note goes, and what the view keeps of a chord.
    next: Cursor,
    chord: (Cursor, bool),
    /// Where the cursor went after its first note.
    after: Cursor,
}

impl Default for Hand {
    fn default() -> Self {
        Self {
            held: Held::default(),
            keys: Vec::new(),
            echoes: Vec::new(),
            recorded: Vec::new(),
            stacked: None,
            ringing: Vec::new(),
            ring_until: 0.0,
            struck: f64::NEG_INFINITY,
            down: None,
        }
    }
}

impl Hand {
    /// Starts a note. False if its key was down already.
    pub fn press(&mut self, ctx: &mut Ctx, key: Physical, instrument: u8, midi: u8, velocity: f32) -> bool {
        if !self.held.press(ctx.link(), key, instrument, midi, velocity) {
            return false;
        }
        self.keys.push((key, instrument, midi));
        self.struck = ctx.now;
        self.expect(ctx.now, true, instrument, midi);
        true
    }

    fn expect(&mut self, now: f64, start: bool, instrument: u8, key: u8) {
        self.echoes.retain(|(.., at)| now - at < ECHO);
        self.echoes.push((start, instrument, key, now));
    }

    /// True if this news is of a note that the view played itself.
    fn is_echo(&mut self, now: f64, start: bool, instrument: u8, key: u8) -> bool {
        self.echoes.retain(|(.., at)| now - at < ECHO);
        let found = self.echoes.iter().position(|echo| (echo.0, echo.1, echo.2) == (start, instrument, key));
        found.map(|i| self.echoes.remove(i)).is_some()
    }

    fn quiet(&mut self, ctx: &mut Ctx) {
        for (instrument, key) in self.ringing.drain(..) {
            ctx.ws.link().note_off(instrument, key);
        }
    }

    /// Something was struck just now, is held, or rings: there is something for the meters to show.
    pub fn sounds(&self, now: f64) -> bool {
        !self.ringing.is_empty() || !self.keys.is_empty() || (0.0..ECHO).contains(&(now - self.struck))
    }
}

/// The instrument that plays the note of a cell: its own, else the last one named above it, else the track's.
pub fn instrument_of(pattern: &Pattern, at: Place) -> u8 {
    let Some(track) = pattern.tracks.get(at.track) else { return 0 };
    let Some(Column::Notes(notes)) = track.columns.get(at.column) else { return track.instrument };
    let named = notes.cells.iter().take(at.row as usize + 1).rev().find(|cell| cell.instrument != 0);
    named.map_or(track.instrument, |cell| cell.instrument)
}

impl PatternView {
    /// A key came up. True if it held a note.
    pub(crate) fn released(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        let same = |(place, key): (Physical, Key)| place == event.physical && place != Physical::Unknown || key == event.key;
        if self.hand.down.is_some_and(same) {
            self.hand.quiet(ctx);
        }
        let Some(i) = self.hand.keys.iter().position(|(key, ..)| *key == event.physical) else { return false };
        let (key, instrument, midi) = self.hand.keys.remove(i);
        self.hand.held.release(ctx.link(), key);
        self.hand.expect(ctx.now, false, instrument, midi);
        self.record_end(ctx, instrument, midi, None);
        true
    }

    /// Ends whatever sounds because of this view.
    pub(crate) fn let_go(&mut self, ctx: &mut Ctx) {
        self.hand.held.release_all(ctx.link());
        self.hand.keys.clear();
        self.hand.recorded.clear();
        self.hand.quiet(ctx);
    }

    /// Called for every frame: ends a row that has rung long enough.
    pub(crate) fn ring_out(&mut self, ctx: &mut Ctx) {
        if !self.hand.ringing.is_empty() && ctx.now >= self.hand.ring_until {
            self.hand.quiet(ctx);
        }
    }

    pub(crate) fn play_row(&mut self, ctx: &mut Ctx) {
        let Some((song, id)) = self.open(ctx) else { return };
        let Some(pattern) = song.pattern(id) else { return };
        self.hand.quiet(ctx);
        let row = self.cursor.row;
        for (track, content) in pattern.tracks.iter().enumerate().filter(|(_, track)| !track.muted) {
            for column in 0..content.columns.len() {
                self.sound(ctx, pattern, Place { track, column, row });
            }
        }
        self.hand.ring_until = ctx.now + RING;
        let before = self.cursor;
        self.cursor.down(pattern, 1);
        self.moved(ctx, before);
    }

    pub(crate) fn play_note(&mut self, ctx: &mut Ctx) {
        let Some((song, id)) = self.open(ctx) else { return };
        self.hand.quiet(ctx);
        self.hand.ring_until = ctx.now + RING;
        song.pattern(id).into_iter().for_each(|pattern| self.sound(ctx, pattern, self.cursor.place()));
    }

    fn sound(&mut self, ctx: &mut Ctx, pattern: &Pattern, at: Place) {
        let Ok(cell) = pattern.note(at) else { return };
        let Note::Key(key) = cell.note else { return };
        let instrument = instrument_of(pattern, at);
        let velocity = f32::from(cell.volume.unwrap_or(crate::block_edit::FULL)) / 127.0;
        ctx.link().note_on(instrument, key, velocity);
        self.hand.ringing.push((instrument, key));
    }

    /// Where in the shown pattern one hears the song, or heard it at a beat: the row and how late in it.
    fn live(&self, ctx: &mut Ctx, beat: Option<f64>) -> Option<(u32, u8)> {
        let status = ctx.link().status();
        let (song, id) = self.open(ctx).filter(|_| status.playing)?;
        let row = match status.pattern {
            Some((auditioned, row)) if auditioned == id => {
                let lpb = f64::from(song.lpb_of(song.pattern(id)?).max(1));
                row_alone(&song, id, beat.unwrap_or(row / lpb - status.ahead))
            }
            Some(_) => None,
            None => row_at(&song, id, beat.unwrap_or(status.beat - status.ahead), self.lane.or(ctx.session.lane)),
        };
        let rows = song.pattern(id)?.rows;
        row.map(row_and_delay).filter(|(row, _)| *row < rows)
    }

    /// Writes a note into the row that plays, if there is a recording and this pattern plays.
    pub(crate) fn record_note(
        &mut self, ctx: &mut Ctx, _key: Option<Physical>, instrument: u8, midi: u8, volume: Option<u8>, beat: Option<f64>,
    ) -> bool {
        if !ctx.session.record {
            return false;
        }
        let Some((row, delay)) = self.live(ctx, beat) else { return false };
        let Some((song, id)) = self.open(ctx) else { return false };
        let Some((column, is_new)) = song.pattern(id).and_then(|pattern| self.free_column(pattern, ctx.now)) else {
            ctx.say("This track has no column for notes");
            return true;
        };
        let at = Place { track: self.cursor.track, column, row };
        let edit = |pattern: &mut Pattern| {
            let mut cell = pattern.note(at)?;
            let track = &mut pattern.tracks[at.track];
            if let Column::Notes(notes) = &mut track.columns[column] {
                // A note that is late has to be seen to be late.
                notes.shown.delay |= delay > 0;
                cell.instrument = if instrument == track.instrument && !notes.shown.instrument { 0 } else { instrument };
                cell.volume = volume.filter(|_| notes.shown.volume);
            }
            (cell.note, cell.delay) = (Note::Key(midi), delay);
            pattern.set_note(at, cell)
        };
        let written = ctx.edit_more("Record", |song| {
            if is_new {
                add_note_column(song, id, at.track, column - 1).map_err(|why| why.to_string())?;
            }
            song.edit_pattern(id, edit).map_err(|why| why.to_string())
        });
        if written.is_some() {
            if is_new && self.cursor.column >= column {
                self.cursor.column += 1;
            }
            self.hand.recorded.push(Recorded { pattern: id, at, instrument, key: midi, struck: ctx.now });
        }
        true
    }

    /// The column for the next recorded note: the cursor's, or one after it if a key still holds a note there. True if it
    /// has to be made first: no note of a chord takes the place of another one.
    fn free_column(&self, pattern: &Pattern, now: f64) -> Option<(usize, bool)> {
        let columns = &pattern.tracks.get(self.cursor.track)?.columns;
        let notes = |i: &usize| matches!(columns[*i], Column::Notes(_));
        let taken = |i: usize| self.hand.recorded.iter().any(|note| (note.at.track, note.at.column) == (self.cursor.track, i));
        let first = (self.cursor.column..columns.len()).find(notes).or_else(|| (0..columns.len()).find(notes))?;
        if let Some(free) = (first..columns.len()).filter(notes).find(|i| !taken(*i)) {
            return Some((free, false));
        }
        let chord = self.hand.recorded.iter().any(|note| note.at.track == self.cursor.track && now - note.struck < TOGETHER);
        let last = (first..columns.len()).rev().find(notes)?;
        Some(if chord { (last + 1, true) } else { (first, false) })
    }

    /// The key of a recorded note came up: a note off where the song is now.
    fn record_end(&mut self, ctx: &mut Ctx, instrument: u8, midi: u8, beat: Option<f64>) {
        let Some(i) = self.hand.recorded.iter().position(|note| (note.instrument, note.key) == (instrument, midi)) else { return };
        let Recorded { pattern: id, at, .. } = self.hand.recorded.remove(i);
        let live = self.live(ctx, beat).filter(|_| Some(id) == ctx.session.pattern);
        let Some((row, delay)) = live else { return };
        let song = ctx.song().clone();
        let Some(rows) = song.pattern(id).map(|pattern| pattern.rows) else { return };
        // One cell cannot hold both ends of a note.
        let (row, delay) = if row == at.row { ((row + 1) % rows, 0) } else { (row, delay) };
        let at = Place { row, ..at };
        let is_free = song.pattern(id).and_then(|pattern| pattern.note(at).ok()).is_some_and(|cell| cell.note == Note::Empty);
        if is_free {
            let edit = |pattern: &mut Pattern| {
                let cell = pattern.note(at)?;
                pattern.set_note(at, hum_song::NoteCell { note: Note::Off, delay, ..cell })
            };
            ctx.edit_more("Record", |song| song.edit_pattern(id, edit).map_err(|why| why.to_string()));
        }
    }

    /// News from the engine: notes of a MIDI keyboard are recorded, or typed at the cursor while the song stands.
    pub(crate) fn heard(&mut self, ctx: &mut Ctx, what: &Happened) {
        match *what {
            Happened::NotePlayed { instrument, key, velocity, beat } => {
                if self.hand.is_echo(ctx.now, true, instrument, key) || !ctx.session.record || key > hum_song::TOP_KEY {
                    return;
                }
                let volume = Some((velocity * 127.0).round().clamp(1.0, 127.0) as u8);
                if self.record_note(ctx, None, instrument, key, volume, Some(beat)) {
                    return;
                }
                let before = std::mem::replace(&mut self.last.volume, volume);
                self.stack_note(ctx, instrument, key);
                self.last.volume = before;
            }
            Happened::NoteReleased { instrument, key, beat } => {
                if !self.hand.is_echo(ctx.now, false, instrument, key) {
                    self.record_end(ctx, instrument, key, Some(beat));
                }
            }
            Happened::ParamMoved { target, plain } if ctx.session.record => self.record_move(ctx, target, plain),
            _ => {}
        }
    }

    /// Writes a note at the cursor, which goes on by the step. What is struck together with it goes beside it.
    fn stack_note(&mut self, ctx: &mut Ctx, instrument: u8, key: u8) {
        let Some((_, id)) = self.open(ctx) else { return };
        let going = self.hand.stacked.take();
        let going = going.filter(|chord| chord.pattern == id && chord.after == self.cursor && ctx.now - chord.struck < TOGETHER);
        let here = self.cursor;
        // One that is typed with Shift goes on with that key.
        let typed = self.chord.take();
        if let Some(chord) = &going {
            (self.cursor, self.chord) = (chord.next, Some(chord.chord));
        }
        self.chord_note(ctx, instrument, key);
        let (next, chord) = (self.cursor, std::mem::replace(&mut self.chord, typed));
        self.cursor = here;
        let Some(chord) = chord else { return };
        if going.is_none() {
            self.advance(ctx);
        }
        self.hand.stacked = Some(Stacked { pattern: id, struck: ctx.now, next, chord, after: self.cursor });
    }

    /// A knob was moved: its value goes into the row that plays, or to the cursor while the song stands, if the
    /// pattern has a column for it.
    fn record_move(&mut self, ctx: &mut Ctx, target: ParamTarget, plain: f64) {
        let live = self.live(ctx, None);
        let Some((song, id)) = self.open(ctx) else { return };
        let (Some(pattern), Ok(param)) = (song.pattern(id), song.target(target)) else { return };
        let is_for = |&(track, column): &(usize, usize)| {
            matches!(&pattern.tracks[track].columns[column], Column::Param(param) if param.target == target)
        };
        let here = Some((self.cursor.track, self.cursor.column)).filter(|_| self.cursor.on(pattern).is_some()).filter(is_for);
        let place = match live {
            Some((row, _)) => here.or_else(|| pattern.places().into_iter().find(is_for)).map(|place| (place, row)),
            None if ctx.link().status().playing => None,
            None => here.map(|place| (place, self.cursor.row)),
        };
        let Some(((track, column), row)) = place else { return };
        let share = param.normalized(plain);
        let edit = |pattern: &mut Pattern| crate::typing::set_share(pattern, Place { track, column, row }, share);
        ctx.edit_more("Record values", |song| song.edit_pattern(id, edit).map_err(|why| why.to_string()));
    }

    /// Goes along with the song: when the lane that played this pattern goes on to another one, so does the view.
    pub(crate) fn follow_lane(&mut self, ctx: &mut Ctx) {
        let status = ctx.link().status();
        let starts = !std::mem::replace(&mut self.playing, status.playing) && status.playing;
        if !status.playing || status.pattern.is_some() {
            self.lane = None;
            return;
        }
        let Some((song, id)) = self.open(ctx) else { return };
        if let Some(lane) = lane_of(&song, id, status.beat) {
            self.lane = Some(lane);
        } else if starts && ctx.session.follow && self.popup.is_none() {
            // A pattern that waits for its turn, or has none, would show nothing of the song that was just started.
            if let Some((lane, next)) = first_heard(&song, status.beat, ctx.session.lane) {
                ctx.session.pattern = Some(next);
                self.settle(ctx);
                self.lane = Some(lane);
            }
        } else if let Some(next) = self.lane.and_then(|lane| pattern_on(&song, lane, status.beat)) {
            if ctx.session.follow && !self.stays(ctx) && self.popup.is_none() {
                let lane = self.lane;
                ctx.session.pattern = Some(next);
                self.settle(ctx);
                self.lane = lane;
            }
        }
    }

    /// The cursor was used a moment ago: the view stays with it.
    pub(crate) fn stays(&self, ctx: &Ctx) -> bool {
        self.stay.is_some_and(|until| ctx.now < until)
    }
}
