//! The shape of patterns: which there are, their rows, tracks and columns, and which parts are shown.

use crate::commands::{Command, Part, Span};
use crate::fields::Stop;
use crate::typing::add_note_column;
use crate::{resolution, PatternView};
use hum_song::{ClipContent, Column, ColumnSpec, Edit, EditError, ParamTarget, Pattern, PatternId, Song, TrackSpec};
use hum_song::{MASTER_TEMPO, MAX_ROWS};
use hum_ui::Ctx;

const NEW_ROWS: u32 = 64;

/// An empty pattern with the tracks of another one, as on a tracker whose channels stay the same.
fn like(song: &mut Song, model: Option<PatternId>, instrument: u8) -> Edit<PatternId> {
    let Some(model) = model.and_then(|id| song.pattern(id)).cloned() else {
        let number = song.instrument(instrument).map_or(0, |instrument| instrument.number);
        let name = track_name(song, number);
        return song.add_pattern("", NEW_ROWS, &[TrackSpec::notes(&name, number, 1)]);
    };
    let columns = |column: &Column| match column {
        Column::Notes(_) => ColumnSpec::Notes,
        Column::Param(param) => ColumnSpec::Param { target: param.target, digits: param.digits },
    };
    let tracks = model.tracks.iter().map(|track| TrackSpec {
        name: track.name.clone(),
        instrument: track.instrument,
        columns: track.columns.iter().map(columns).collect(),
    });
    let id = song.add_pattern("", model.rows, &tracks.collect::<Vec<_>>())?;
    song.edit_pattern(id, |pattern| {
        pattern.lpb = model.lpb;
        for (track, model) in pattern.tracks.iter_mut().zip(&model.tracks) {
            track.collapsed = model.collapsed;
            for column in track.columns.iter_mut().zip(&model.columns) {
                if let (Column::Notes(notes), Column::Notes(model)) = column {
                    notes.shown = model.shown;
                }
            }
        }
        Ok(id)
    })
}

/// What a track for an instrument is called at first.
pub fn track_name(song: &Song, number: u8) -> String {
    let Some(instrument) = song.instrument(number) else { return "Track".to_owned() };
    let machine = || song.machine(instrument.machine).map_or(String::new(), |machine| machine.name.clone());
    if instrument.name.is_empty() { machine() } else { instrument.name.clone() }
}

/// How many clips of the arrangement play a pattern.
pub fn uses(song: &Song, id: PatternId) -> usize {
    let clips = song.lanes.iter().flat_map(|lane| &lane.clips);
    clips.filter(|clip| matches!(clip.content, ClipContent::Pattern { pattern, .. } if pattern == id)).count()
}

impl PatternView {
    pub(crate) fn shape(&mut self, ctx: &mut Ctx, command: Command) {
        match command {
            Command::NewPattern => {
                let (model, instrument) = (ctx.session.pattern, ctx.session.instrument);
                let new = self.reshape(ctx, "New pattern", |song| like(song, model, instrument));
                self.show_pattern(ctx, new);
                return;
            }
            Command::ChoosePattern => return self.ask_pattern(ctx, ctx.session.pattern),
            _ => {}
        }
        let Some((song, id)) = self.open(ctx) else {
            return ctx.say("There is no pattern yet: Enter or Ctrl+N makes one");
        };
        let Some(pattern) = song.pattern(id) else { return };
        let track = self.cursor.track;
        match command {
            Command::GoToPattern(by) => {
                let index = song.patterns.iter().position(|pattern| pattern.id == id).unwrap_or(0);
                let next = index.checked_add_signed(by).and_then(|index| song.patterns.get(index)).map(|pattern| pattern.id);
                self.show_pattern(ctx, next);
            }
            Command::CopyPattern => {
                let new = self.reshape(ctx, "Copy pattern", |song| song.copy_pattern(id));
                self.show_pattern(ctx, new);
            }
            Command::DeletePattern => match uses(&song, id) {
                0 => self.delete_pattern(ctx, id),
                clips => self.ask_delete(&song, id, clips),
            },
            Command::RenamePattern => self.ask_pattern_name(pattern),
            Command::Rows => self.ask_rows(pattern),
            Command::RowsPerBeat => self.ask_rows_per_beat(&song, pattern),
            Command::DoubleResolution => {
                if self.reshape(ctx, "Double resolution", |song| resolution::double(song, id)).is_some() {
                    (self.cursor.row, self.mark) = (self.cursor.row * 2, None);
                }
            }
            Command::HalveResolution => {
                if self.reshape(ctx, "Halve resolution", |song| resolution::halve(song, id)).is_some() {
                    (self.cursor.row, self.mark) = (self.cursor.row / 2, None);
                }
            }
            Command::SideBySide => self.ask_beside(&song, id),
            Command::AddTrack => self.ask_new_track(&song),
            _ if pattern.tracks.is_empty() => ctx.say("There is no track yet: Ctrl+T adds one"),
            Command::RemoveTrack => _ = self.change(ctx, "Remove track", |pattern| pattern.remove_track(track)),
            Command::MoveTrack(by) => {
                let Some(to) = track.checked_add_signed(by).filter(|to| *to < pattern.tracks.len()) else { return };
                if self.change(ctx, "Move track", |pattern| pattern.move_track(track, to)).is_some() {
                    (self.cursor.track, self.mark) = (to, None);
                }
            }
            Command::RenameTrack => self.ask_track_name(pattern, track),
            Command::TrackInstrument => self.ask_track_instrument(&song, pattern.tracks[track].instrument),
            Command::MuteTrack => self.mute_track(ctx, track),
            Command::SoloTrack => {
                let others = || pattern.tracks.iter().enumerate().filter(|(i, _)| *i != track);
                let mute = others().any(|(_, other)| !other.muted) || pattern.tracks[track].muted;
                self.change(ctx, if mute { "Mute all others" } else { "Unmute all" }, |pattern| {
                    pattern.tracks.iter_mut().enumerate().for_each(|(i, other)| other.muted = mute && i != track);
                    Ok(())
                });
            }
            Command::Fold => self.fold(ctx, |i, folded| if i == track { !folded } else { folded }),
            Command::FoldOthers => {
                let open = |(i, other): (usize, &hum_song::Track)| i != track && !other.collapsed;
                let fold = pattern.tracks.iter().enumerate().any(open);
                self.fold(ctx, |i, _| fold && i != track);
            }
            Command::AddNoteColumn => {
                let column = self.cursor.column;
                if self.reshape(ctx, "Add note column", |song| add_note_column(song, id, track, column)).is_some() {
                    let has_columns = !pattern.tracks[track].columns.is_empty();
                    (self.cursor.column, self.cursor.stop) = (column + usize::from(has_columns), Stop::Note);
                }
            }
            Command::AddParamColumn => self.ask_machine(&song),
            _ if self.cursor.on(pattern).is_none() => ctx.say("Put the cursor in a column first"),
            Command::RemoveColumn => {
                let column = self.cursor.column;
                self.change(ctx, "Remove column", |pattern| pattern.remove_column(track, column));
            }
            Command::MoveColumn(by) => self.move_column(ctx, pattern, by),
            Command::Parts => self.open_parts(),
            Command::ShowPart(part) => self.switch_part(ctx, Span::Track, part),
            Command::Digits => {
                let column = self.cursor.column;
                self.change(ctx, "Digits", |pattern| match &mut pattern.tracks[track].columns[column] {
                    Column::Param(param) => {
                        param.digits = if param.digits == 2 { 4 } else { 2 };
                        Ok(())
                    }
                    Column::Notes(_) => Err(EditError::BadValue("Only a column of values has two or four digits".to_owned())),
                });
            }
            Command::Graph => match self.cursor.on(pattern) {
                Some(Column::Param(param)) => {
                    let graph = (id, param.target);
                    if !self.graphs.remove(&graph) {
                        self.graphs.insert(graph);
                    }
                }
                _ => ctx.say("Only a column of values has a graph"),
            },
            _ => {}
        }
    }

    pub(crate) fn show_pattern(&mut self, ctx: &mut Ctx, id: Option<PatternId>) {
        if let Some(id) = id {
            ctx.session.pattern = Some(id);
            // Chosen by hand: the lane that is heard has no say until this one plays.
            self.lane = None;
            self.settle(ctx);
            self.moved(ctx, self.cursor);
        }
    }

    pub(crate) fn delete_pattern(&mut self, ctx: &mut Ctx, id: PatternId) {
        let song = ctx.song().clone();
        let Some(index) = song.patterns.iter().position(|pattern| pattern.id == id) else { return };
        let neighbour = song.patterns.get(index + 1).or(index.checked_sub(1).and_then(|before| song.patterns.get(before)));
        if self.reshape(ctx, "Delete pattern", |song| song.remove_pattern(id)).is_some() {
            self.show_pattern(ctx, neighbour.map(|pattern| pattern.id));
        }
    }

    pub(crate) fn mute_track(&mut self, ctx: &mut Ctx, track: usize) {
        let song = ctx.song().clone();
        let muted = ctx.session.pattern.and_then(|id| song.pattern(id)).and_then(|pattern| pattern.tracks.get(track)).map(|t| t.muted);
        if let Some(muted) = muted {
            self.change(ctx, if muted { "Unmute track" } else { "Mute track" }, |pattern| {
                pattern.tracks[track].muted = !muted;
                Ok(())
            });
        }
    }

    fn fold(&mut self, ctx: &mut Ctx, folded: impl Fn(usize, bool) -> bool) {
        self.change(ctx, "Fold track", |pattern| {
            pattern.tracks.iter_mut().enumerate().for_each(|(i, track)| track.collapsed = folded(i, track.collapsed));
            Ok(())
        });
    }

    /// Within the track, and from its edge on into the next one.
    fn move_column(&mut self, ctx: &mut Ctx, pattern: &Pattern, by: isize) {
        let from = (self.cursor.track, self.cursor.column);
        let columns = pattern.tracks[from.0].columns.len();
        let to = match from.1.checked_add_signed(by) {
            Some(column) if column < columns => (from.0, column),
            Some(_) if from.0 + 1 < pattern.tracks.len() => (from.0 + 1, 0),
            None if from.0 > 0 => (from.0 - 1, pattern.tracks[from.0 - 1].columns.len()),
            _ => return,
        };
        let moved = self.change(ctx, "Move column", |pattern| {
            // One can only see where it went if the track is open.
            pattern.tracks[to.0].collapsed = false;
            pattern.move_column(from, to)
        });
        if moved.is_some() {
            (self.cursor.track, self.cursor.column, self.mark) = (to.0, to.1, None);
        }
    }

    pub(crate) fn add_track(&mut self, ctx: &mut Ctx, number: u8) {
        let Some((song, id)) = self.open(ctx) else { return };
        let count = song.pattern(id).map_or(0, |pattern| pattern.tracks.len());
        let index = (self.cursor.track + 1).min(count);
        let spec = TrackSpec::notes(&track_name(&song, number), number, 1);
        if self.reshape(ctx, "Add track", |song| song.add_track(id, index, &spec)).is_some() {
            let before = self.cursor;
            if let Some(pattern) = ctx.song().clone().pattern(id) {
                self.cursor.to_track(pattern, index);
            }
            self.mark = None;
            self.moved(ctx, before);
        }
    }

    pub(crate) fn add_param_column(&mut self, ctx: &mut Ctx, target: ParamTarget) {
        let Some((song, id)) = self.open(ctx) else { return };
        // A tempo is told in more than 256 steps.
        let digits = if target == (ParamTarget { machine: song.master_id(), param: MASTER_TEMPO }) { 4 } else { 2 };
        let spec = ColumnSpec::Param { target, digits };
        let track = self.cursor.track;
        let Some(pattern) = song.pattern(id) else { return };
        let columns = pattern.tracks.get(track).map_or(0, |track| track.columns.len());
        let index = (self.cursor.column + 1).min(columns);
        let added = self.reshape(ctx, "Add parameter column", |song| {
            if track >= song.pattern(id).map_or(0, |pattern| pattern.tracks.len()) {
                return song.add_track(id, track, &TrackSpec { name: "Control".to_owned(), instrument: 0, columns: vec![spec] });
            }
            song.add_column(id, track, index, spec)?;
            song.edit_pattern(id, |pattern| Ok(pattern.tracks[track].collapsed = false))
        });
        if added.is_some() {
            (self.cursor.column, self.cursor.stop, self.mark) = (index, Stop::Value(0), None);
            self.moved(ctx, self.cursor);
        }
    }

    pub(crate) fn set_rows(&mut self, ctx: &mut Ctx, text: &str) {
        match text.trim().parse::<u32>().ok().filter(|rows| (1..=MAX_ROWS).contains(rows)) {
            Some(rows) => _ = self.change(ctx, "Number of rows", |pattern| pattern.resize(rows)),
            None => ctx.say(format!("A pattern has 1 to {MAX_ROWS} rows")),
        }
    }

    pub(crate) fn set_rows_per_beat(&mut self, ctx: &mut Ctx, text: &str) {
        match text.trim().parse::<u8>() {
            Ok(lpb) => _ = self.change(ctx, "Rows per beat", |pattern| Ok(pattern.lpb = lpb)),
            Err(_) => ctx.say("Rows per beat are 1 to 255, or 0 for the song's"),
        }
    }

    /// Shows a part of the note columns, or hides it where the cursor's column shows it. Effects go 0, 1, 2.
    pub(crate) fn switch_part(&mut self, ctx: &mut Ctx, span: Span, part: Part) {
        let Some((song, id)) = self.open(ctx) else { return };
        let Some(pattern) = song.pattern(id) else { return };
        let here = self.cursor;
        let columns = pattern.tracks.get(here.track).map_or(&[][..], |track| &track.columns);
        let shown = |column: &Column| if let Column::Notes(notes) = column { Some(notes.shown) } else { None };
        let Some(mut new) = columns.get(here.column).and_then(shown).or_else(|| columns.iter().find_map(shown)) else {
            return ctx.say("Only a column of notes has parts to show and hide");
        };
        let switch = |is_on: &mut bool| {
            *is_on = !*is_on;
            !*is_on
        };
        // Whether it was shown until now; of effects two are the most.
        let on = match part {
            Part::Instrument => switch(&mut new.instrument),
            Part::Volume => switch(&mut new.volume),
            Part::Pan => switch(&mut new.pan),
            Part::Delay => switch(&mut new.delay),
            Part::Effects => {
                new.effects = (new.effects + 1) % 3;
                new.effects == 0
            }
        };
        let label = format!("{} {}", if on { "Hide" } else { "Show" }, part.name());
        self.change(ctx, &label, |pattern| {
            for (t, track) in pattern.tracks.iter_mut().enumerate().filter(|(t, _)| span == Span::Pattern || *t == here.track) {
                for (c, column) in track.columns.iter_mut().enumerate() {
                    let Column::Notes(notes) = column else { continue };
                    if span == Span::Column && (t, c) != (here.track, here.column) {
                        continue;
                    }
                    match part {
                        Part::Instrument => notes.shown.instrument = new.instrument,
                        Part::Volume => notes.shown.volume = new.volume,
                        Part::Pan => notes.shown.pan = new.pan,
                        Part::Delay => notes.shown.delay = new.delay,
                        Part::Effects => notes.shown.effects = new.effects,
                    }
                }
            }
            Ok(())
        });
    }
}

impl Part {
    pub const ALL: [Part; 5] = [Part::Instrument, Part::Volume, Part::Pan, Part::Delay, Part::Effects];

    pub fn name(self) -> &'static str {
        match self {
            Part::Instrument => "instruments",
            Part::Volume => "volumes",
            Part::Pan => "pans",
            Part::Delay => "delays",
            Part::Effects => "effects",
        }
    }
}
