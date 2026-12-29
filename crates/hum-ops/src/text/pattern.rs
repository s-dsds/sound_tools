//! Reads the text of a pattern: a grid, `hits` for drums and `line` for melodies, in any mixture.
//!
//! ```text
//! row: Drums | Bass | Bass.Cutoff
//! 00: C-3 .. 7F | D-3 .. 60 | 35%~
//! 10-3F = 00-0F
//! hits Drums:2 D-3 step=2  ..X...X.
//! line Bass step=2 vol=60  D-3*3 F-3 G-3*4
//! slices Break step=2  1 2 3 4 | 1 1 7*2
//! curve Bass.Cutoff 00=20% 3F=80%
//! ```

use super::emptied::{self, Emptied};
use super::find::{target, target_name};
use super::grid::{row_name, shown_by_itself};
use super::head::{needs_four_digits, track_name, voices, At, Columns};
use super::names::{cut, setting, short, split, unquote, without_comment, words};
use super::points;
use super::ringing::{self, Melody};
use super::strokes::{self, Form};
use super::units::{hex, parse_number, read_row, read_rows};
use super::value::{Scale, Voice};
use hum_song::{Column, Curve, Note, NoteCell, ParamCell, Pattern, PatternId, Shape, Shown, Song};
use std::collections::HashSet;
use std::ops::Range;

/// What happens to cells of the named columns that the text leaves empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// They stay.
    #[default]
    Merge,
    /// They become empty.
    Replace,
}

/// What writing came to.
#[derive(Debug, Default)]
pub struct Written {
    pub cells: usize,
    /// Every column that the text names.
    pub places: Vec<At>,
    /// What was made for it.
    pub made: Vec<String>,
    /// What its lines emptied, see [`emptied`](super::emptied).
    pub emptied: Vec<Emptied>,
    pub warnings: Vec<String>,
}

/// What a cell of the text does to the cell of the pattern.
#[derive(Clone, Copy, Debug)]
pub enum Stroke {
    Clear,
    /// With a note: the whole cell.
    Note(NoteCell),
    /// Without one: only the parts that are given.
    Parts(NoteCell),
    Value(ParamCell),
}

#[derive(Clone, Debug)]
pub enum Op {
    Cell(At, u32, Stroke),
    ClearRows(At, Range<u32>),
    Repeat { places: Vec<At>, to: Range<u32>, from: Range<u32> },
}

/// Lines of a text with their numbers, for the messages.
pub type Line<'a> = (usize, &'a str);

pub fn lines(text: &str) -> Vec<Line<'_>> {
    (1..).zip(text.lines()).collect()
}

const FORMS: &str = "A pattern's text has a head (row: Drums | Drums:2 | Bass.Cutoff) with rows under it (0C: C-3 .. 7F | ... | 35%), \
                     or lines that begin with hits, line, slices, curve, track or show, or repeats like 10-3F = 00-0F.";

/// Writes a text into a pattern. After an error the song is half changed: work on a copy.
pub fn write(song: &mut Song, voice: &mut dyn Voice, id: PatternId, text: &[Line], mode: Mode) -> Result<Written, String> {
    let known: HashSet<u8> = song.pattern(id).ok_or("the pattern is gone")?.instruments().into_iter().collect();
    let mut reader = Reader {
        columns: Columns::new(song, id),
        voice,
        ops: Vec::new(),
        grid: None,
        repeats: Vec::new(),
        touched: Vec::new(),
        rows_seen: Vec::new(),
        tracks: Vec::new(),
        shown: Vec::new(),
        melodies: Vec::new(),
        lost: Vec::new(),
    };
    for &(number, line) in text {
        let line = without_comment(line);
        if line.is_empty() || line.starts_with("```") {
            continue;
        }
        reader.line(line).map_err(|why| format!("Line {number}: {why}"))?;
    }
    let later = ringing::end_later_columns(reader.columns.pattern()?, &reader.melodies, &reader.ops);
    reader.ops.extend(later);
    let Reader { columns, ops, repeats, touched, rows_seen, shown, melodies, lost, .. } = reader;
    let ordered = with_repeats(ops, repeats);
    let ops = ordered.ops;
    let mut written = Written { places: touched, made: columns.made.clone(), ..Written::default() };
    let open_digits = columns.open_digits.clone();
    check_instruments(song, id, &ops, &known)?;
    written.warnings.extend(warn_of_decimal_rows(&rows_seen));
    written.warnings.extend(lost);
    written.warnings.extend(warn_of_commands(song, id, &ops));
    let by_hand = song.pattern(id).map(shown_by_hand).unwrap_or_default();
    let pattern = song.pattern_mut(id).ok_or("the pattern is gone")?;
    if mode == Mode::Replace {
        let rows = 0..pattern.rows;
        written.places.iter().for_each(|&at| clear(pattern, at, rows.clone()));
    }
    let full = emptied::full(pattern, &ops);
    for (index, op) in ops.iter().enumerate() {
        let cells = apply(pattern, op);
        // A row that is said once more after a repeat is no new cell.
        written.cells += if ordered.again.contains(&index) { 0 } else { cells };
    }
    written.emptied = emptied::since(pattern, full);
    for (t, c) in open_digits {
        let column = &mut pattern.tracks[t].columns[c];
        if needs_four_digits(column) {
            if let Column::Param(param) = column {
                param.digits = 4;
            }
        }
    }
    for &(t, c) in &written.places {
        // What was written shall be seen, but what somebody hid stays hidden.
        let is_chosen = by_hand.contains(&(t, c)) || shown.contains(&(t, c));
        let used = shown_by_itself(&pattern.tracks[t].columns[c]);
        if let (Column::Notes(notes), false) = (&mut pattern.tracks[t].columns[c], is_chosen) {
            notes.shown = used;
        }
    }
    written.warnings.extend(warn_of_silence(song, id, &written.places));
    written.warnings.extend(ringing::warn(song, id, &melodies));
    Ok(written)
}

struct Ordered {
    ops: Vec<Op>,
    /// Those that were done once already.
    again: HashSet<usize>,
}

/// The repeats come after all rows, since a repeat may stand above the rows it takes. What has a row of its own in the
/// text differs from the repeat on purpose, so it is said again on top of it.
fn with_repeats(mut ops: Vec<Op>, repeats: Vec<Op>) -> Ordered {
    let said = ops.len();
    let mut again = HashSet::new();
    for repeat in repeats {
        let Op::Repeat { places, to, .. } = &repeat else { continue };
        let is_inside = |op: &&Op| matches!(op, Op::Cell(at, row, _) if places.contains(at) && to.contains(row));
        let inside: Vec<Op> = ops[..said].iter().filter(is_inside).cloned().collect();
        ops.push(repeat);
        again.extend(ops.len()..ops.len() + inside.len());
        ops.extend(inside);
    }
    Ordered { ops, again }
}

struct Reader<'a> {
    columns: Columns<'a>,
    voice: &'a mut dyn Voice,
    ops: Vec<Op>,
    /// Done after everything else, in their order.
    repeats: Vec<Op>,
    /// The columns of the last head.
    grid: Option<Vec<At>>,
    touched: Vec<At>,
    /// Row numbers of the grids as they were written.
    rows_seen: Vec<String>,
    /// Names on lines for tracks.
    tracks: Vec<String>,
    /// Columns with a line that says what they show.
    shown: Vec<At>,
    melodies: Vec<Melody>,
    /// What lines said and nobody can hear.
    lost: Vec<String>,
}

impl Reader<'_> {
    fn rows(&self) -> Result<u32, String> {
        Ok(self.columns.pattern()?.rows)
    }

    fn line(&mut self, line: &str) -> Result<(), String> {
        let line = line.strip_prefix('|').map_or(line, str::trim);
        let first = words(line).first().copied().unwrap_or("");
        let rest = line[first.len()..].trim();
        let keyword = first.trim_end_matches(':').to_lowercase();
        match keyword.as_str() {
            "row" | "rows" => self.head(rest.trim_start_matches([':', '|']).trim()),
            "hits" | "lane" => self.strokes(rest, Form::Hits),
            "line" => self.strokes(rest, Form::Line),
            "slices" => self.strokes(rest, Form::Slices),
            "curve" => self.curve(rest),
            "track" => self.track(rest),
            "show" => self.show(rest),
            _ => self.row_or_repeat(line),
        }
    }

    fn head(&mut self, line: &str) -> Result<(), String> {
        let mut used = Vec::new();
        for name in split(line.trim_end_matches('|'), '|') {
            let at = self.columns.find(name, &used)?;
            used.push(at);
        }
        self.touch(&used);
        self.grid = Some(used);
        Ok(())
    }

    fn touch(&mut self, places: &[At]) {
        for at in places {
            if !self.touched.contains(at) {
                self.touched.push(*at);
            }
        }
    }

    fn row_or_repeat(&mut self, line: &str) -> Result<(), String> {
        if let Some((to, from)) = cut(line, "=").filter(|(to, _)| is_rows(to)) {
            return self.repeat(to, from);
        }
        let end = line.find([':', '|']).or_else(|| line.find(char::is_whitespace)).unwrap_or(line.len());
        let (label, cells) = line.split_at(end);
        let label = label.trim();
        if hex(label).is_none() {
            return Err(format!("\"{}\" is not understood. {FORMS}", short(line, 60)));
        }
        let row = read_row(label, self.rows()?)?;
        self.rows_seen.push(label.to_owned());
        let cells = cells.strip_prefix([':', '|']).unwrap_or(cells).trim();
        let places = self.grid()?;
        let mut texts = split(cells, '|');
        // A frame around the cells is no cell.
        while texts.len() > places.len() && texts.last().is_some_and(|text| text.is_empty()) {
            texts.pop();
        }
        if texts.len() == places.len() + 1 && texts[0].is_empty() {
            texts.remove(0);
        }
        if texts.len() > places.len() {
            return Err(format!("Row {label} has {} cells, but the head names {}.", texts.len(), super::units::count(places.len(), "column")));
        }
        for (&at, text) in places.iter().zip(texts) {
            if let Some(stroke) = self.cell(at, text).map_err(|why| format!("row {label}: {why}"))? {
                self.ops.push(Op::Cell(at, row, stroke));
            }
        }
        Ok(())
    }

    /// The columns of the last head; without one, all that the pattern has.
    fn grid(&mut self) -> Result<Vec<At>, String> {
        if let Some(places) = &self.grid {
            return Ok(places.clone());
        }
        let all = self.columns.pattern()?.places();
        if all.is_empty() {
            return Err("There is no head yet. Begin with the names of the columns: row: Drums | Drums:2 | Bass.Cutoff".into());
        }
        self.touch(&all);
        self.grid = Some(all.clone());
        Ok(all)
    }

    fn repeat(&mut self, to: &str, from: &str) -> Result<(), String> {
        let rows = self.rows()?;
        let (to, from) = (read_rows(to, rows)?, read_rows(from, rows)?);
        if to.contains(&from.start) || from.contains(&to.start) {
            return Err("The rows that are filled and the rows they come from overlap. Write like 10-3F = 00-0F.".into());
        }
        let places = self.grid()?;
        self.repeats.push(Op::Repeat { places, to, from });
        Ok(())
    }

    fn cell(&mut self, at: At, text: &str) -> Result<Option<Stroke>, String> {
        let is_empty = text.chars().all(|c| c == '.' || c.is_whitespace());
        if !text.is_empty() && text.chars().all(|c| c == '-') {
            return Ok(Some(Stroke::Clear));
        }
        if is_empty {
            return Ok(None);
        }
        let target = match &self.columns.pattern()?.tracks[at.0].columns[at.1] {
            Column::Notes(_) => None,
            Column::Param(param) => Some(param.target),
        };
        match target {
            None => read_notes(text).map(Some),
            Some(target) => {
                let mut scale = Scale::new(self.columns.song, self.voice, target)?;
                read_value(&mut scale, text).map(|cell| Some(Stroke::Value(cell)))
            }
        }
    }

    fn strokes(&mut self, text: &str, form: Form) -> Result<(), String> {
        let before = self.touched.len();
        let made = strokes::read(&mut self.columns, self.voice, text, form)?;
        self.lost.extend(made.lost);
        if let (Some((at, ends)), Some((_, rows))) = (made.ends, made.places.first()) {
            self.melodies.push(Melody { at, rows: rows.clone(), ends });
        }
        for (at, rows) in made.places {
            // What a line says of its rows is all there is; a second line for the same column adds to the first.
            if !self.touched[..before].contains(&at) {
                self.ops.push(Op::ClearRows(at, rows));
            }
            self.touch(&[at]);
        }
        self.ops.extend(made.cells.into_iter().map(|(at, row, stroke)| Op::Cell(at, row, stroke)));
        Ok(())
    }

    /// `curve Bass.Cutoff 00=20% 1C+0.5=80% smooth`: all of the curve; without points it goes.
    fn curve(&mut self, text: &str) -> Result<(), String> {
        let rows = self.rows()?;
        let all = words(text);
        let start = all.iter().position(|word| setting(word).is_some()).unwrap_or(all.len());
        let target = target(self.columns.song, &all[..start].join(" "))?;
        let mut scale = Scale::new(self.columns.song, self.voice, target)?;
        let at = |text: &str| {
            let (row, rest) = cut(text, "+").unwrap_or((text, "0"));
            let rest = parse_number(rest).filter(|rest| (0.0..65536.0).contains(rest)).ok_or("write a place between rows as 1C+0.5")?;
            // The end of the last row is a place too.
            let row = hex(row).filter(|&row| row <= rows).map_or_else(|| read_row(row, rows), Ok)?;
            Ok(f64::from(row) + rest)
        };
        let points = points::read(&all[start..], Shape::Line, at, |text| scale.read_share(text))?;
        let pattern = self.columns.song.pattern_mut(self.columns.pattern).ok_or("the pattern is gone")?;
        match pattern.curves.iter().position(|curve| curve.target == target) {
            Some(index) if points.is_empty() => _ = pattern.curves.remove(index),
            Some(index) => pattern.curves[index].points = points,
            None => pattern.curves.push(Curve { target, points }),
        }
        Ok(())
    }

    /// `track Hats (03) muted collapsed`
    fn track(&mut self, text: &str) -> Result<(), String> {
        let mut words = words(text);
        let (mut muted, mut collapsed) = (false, false);
        while let Some(last) = words.last() {
            match last.to_lowercase().as_str() {
                "muted" => muted = true,
                "collapsed" => collapsed = true,
                _ => break,
            }
            words.pop();
        }
        let text = words.join(" ");
        let at = text.rfind('(').filter(|_| text.ends_with(')'));
        let (name, number) = match at {
            Some(at) => (text[..at].trim(), super::units::read_instrument(&text[at + 1..text.len() - 1])?),
            None => return Err("Write a track with its instrument, like: track Hats (03)".into()),
        };
        let name = unquote(name);
        // The same name again means the next track that has it.
        let before = self.tracks.iter().filter(|other| **other == name).count();
        let named = self.columns.pattern()?.tracks.iter().enumerate().filter(|(_, track)| track.name == name).map(|(index, _)| index);
        let index = match named.into_iter().nth(before) {
            Some(index) => index,
            None => self.columns.add_track(&name, number)?,
        };
        self.tracks.push(name);
        let pattern = self.columns.song.pattern_mut(self.columns.pattern).ok_or("the pattern is gone")?;
        let track = &mut pattern.tracks[index];
        (track.instrument, track.muted, track.collapsed) = (number, muted, collapsed);
        Ok(())
    }

    /// `show Drums:2 ins vol pan delay fx2`: which parts of a column can be seen.
    fn show(&mut self, text: &str) -> Result<(), String> {
        let all = words(text);
        let known = |word: &&str| ["ins", "vol", "pan", "delay", "fx0", "fx1", "fx2"].contains(&word.to_lowercase().as_str());
        let start = all.iter().position(|word| known(word)).ok_or("write show Drums:2 and then some of: ins vol pan delay fx1 fx2")?;
        let at = self.columns.find(&all[..start].join(" "), &[])?;
        let mut shown = Shown { instrument: false, volume: false, pan: false, delay: false, effects: 0 };
        for word in &all[start..] {
            match word.to_lowercase().as_str() {
                "ins" => shown.instrument = true,
                "vol" => shown.volume = true,
                "pan" => shown.pan = true,
                "delay" => shown.delay = true,
                "fx0" => shown.effects = 0,
                "fx1" => shown.effects = 1,
                "fx2" => shown.effects = 2,
                other => return Err(format!("\"{}\" is no part of a column: ins, vol, pan, delay, fx1, fx2.", short(other, 30))),
            }
        }
        let pattern = self.columns.song.pattern_mut(self.columns.pattern).ok_or("the pattern is gone")?;
        if let Column::Notes(notes) = &mut pattern.tracks[at.0].columns[at.1] {
            notes.shown = shown;
            self.shown.push(at);
        }
        Ok(())
    }
}

fn is_rows(text: &str) -> bool {
    text.split('-').all(|part| hex(part.trim()).is_some())
}

/// `v60` for a volume, whatever the place: the part most easily put in the wrong one.
fn split_volume(text: &str) -> Result<(String, Option<u8>), String> {
    let mut volume = None;
    let mut rest = Vec::new();
    for word in text.split_whitespace() {
        let digits = word.strip_prefix('v').filter(|digits| matches!(digits.len(), 1 | 2)).and_then(hex);
        match digits {
            Some(value) if value <= 0x7F => volume = Some(value as u8),
            Some(value) => return Err(format!("the volume goes from 00 to 7F in hex, not {value:02X}")),
            None => rest.push(word),
        }
    }
    Ok((rest.join(" "), volume))
}

pub fn read_notes(text: &str) -> Result<Stroke, String> {
    let (rest, volume) = split_volume(text)?;
    let cell: NoteCell = match rest.as_str() {
        "" => NoteCell::default(),
        rest => rest.parse().map_err(|error: hum_song::NotationError| {
            format!("\"{}\": {}. A cell is NOTE INSTRUMENT VOLUME PAN DELAY EFFECT EFFECT, like C-5 .. 60 .. .. O40; the end can be left off", short(text, 40), error.message)
        })?,
    };
    let cell = NoteCell { volume: volume.or(cell.volume), ..cell }.checked()?;
    Ok(if cell.note == Note::Empty { Stroke::Parts(cell) } else { Stroke::Note(cell) })
}

/// Hex as on the screen (`80`, `8000`), or the parameter's own words; both with `~` behind to glide to the next one.
/// Digits alone are hex; `=80` is the number 80.
pub fn read_value(scale: &mut Scale, text: &str) -> Result<ParamCell, String> {
    let (value, glide) = match text.trim().strip_suffix('~') {
        Some(value) => (value.trim(), true),
        None => (text.trim(), false),
    };
    if value.is_empty() || value.chars().all(|c| c == '.') {
        return Ok(ParamCell { value: None, glide });
    }
    let as_hex = value.parse::<ParamCell>().ok().filter(|_| value.bytes().all(|b| b.is_ascii_hexdigit()));
    let value = match (as_hex, value.strip_prefix('=')) {
        (Some(cell), _) => cell.value,
        (None, Some(words)) => Some(scale.read_cell(&unquote(words))?),
        (None, None) => Some(scale.read_cell(&unquote(value))?),
    };
    Ok(ParamCell { value, glide })
}

fn clear(pattern: &mut Pattern, (t, c): At, rows: Range<u32>) {
    let rows = rows.start as usize..rows.end as usize;
    match &mut pattern.tracks[t].columns[c] {
        Column::Notes(notes) => notes.cells[rows].fill(NoteCell::default()),
        Column::Param(param) => param.cells[rows].fill(ParamCell::default()),
    }
}

/// Answers how many cells it wrote something into.
fn apply(pattern: &mut Pattern, op: &Op) -> usize {
    match op {
        Op::ClearRows(at, rows) => {
            clear(pattern, *at, rows.clone());
            0
        }
        Op::Cell((t, c), row, stroke) => {
            let row = *row as usize;
            match (&mut pattern.tracks[*t].columns[*c], stroke) {
                (Column::Notes(notes), Stroke::Clear) => notes.cells[row] = NoteCell::default(),
                (Column::Param(param), Stroke::Clear) => param.cells[row] = ParamCell::default(),
                (Column::Notes(notes), Stroke::Note(cell)) => notes.cells[row] = *cell,
                (Column::Notes(notes), Stroke::Parts(parts)) => overlay(&mut notes.cells[row], parts),
                (Column::Param(param), Stroke::Value(cell)) => param.cells[row] = *cell,
                _ => return 0,
            }
            1
        }
        Op::Repeat { places, to, from } => {
            let (start, length) = (from.start as usize, (from.end - from.start) as usize);
            for &(t, c) in places {
                for (index, row) in (to.start as usize..to.end as usize).enumerate() {
                    match &mut pattern.tracks[t].columns[c] {
                        Column::Notes(notes) => notes.cells[row] = notes.cells[start + index % length],
                        Column::Param(param) => param.cells[row] = param.cells[start + index % length],
                    }
                }
            }
            (to.end - to.start) as usize * places.len()
        }
    }
}

fn overlay(cell: &mut NoteCell, parts: &NoteCell) {
    if parts.instrument != 0 {
        cell.instrument = parts.instrument;
    }
    cell.volume = parts.volume.or(cell.volume);
    cell.pan = parts.pan.or(cell.pan);
    if parts.delay != 0 {
        cell.delay = parts.delay;
    }
    for (fx, new) in cell.fx.iter_mut().zip(parts.fx) {
        if new.command != 0 {
            *fx = new;
        }
    }
}

/// The columns whose parts somebody chose to show or hide.
fn shown_by_hand(pattern: &Pattern) -> Vec<At> {
    let is_chosen = |&(t, c): &At| match &pattern.tracks[t].columns[c] {
        Column::Notes(notes) => notes.shown != shown_by_itself(&pattern.tracks[t].columns[c]),
        Column::Param(_) => false,
    };
    pattern.places().into_iter().filter(is_chosen).collect()
}

fn check_instruments(song: &Song, id: PatternId, ops: &[Op], known: &HashSet<u8>) -> Result<(), String> {
    for op in ops {
        let Op::Cell((t, _), row, Stroke::Note(cell) | Stroke::Parts(cell)) = op else { continue };
        if cell.instrument == 0 || known.contains(&cell.instrument) || song.instrument(cell.instrument).is_some() {
            continue;
        }
        let pattern = song.pattern(id).ok_or("the pattern is gone")?;
        let there: Vec<_> = song.instruments.iter().map(|i| format!("{:02X} {}", i.number, i.name)).collect();
        return Err(format!(
            "Row {} of {} names instrument {:02X}, which does not exist. A volume is the third part of a cell, or written with a v: \
             C-5 .. {:02X}, or C-5 v{:02X}. The instruments are: {}.",
            row_name(pattern, *row),
            track_name(pattern, *t),
            cell.instrument,
            cell.instrument.min(0x7F),
            cell.instrument.min(0x7F),
            if there.is_empty() { "none".to_owned() } else { there.join(", ") },
        ));
    }
    Ok(())
}

/// Rows are hex. A text that goes 08, 12, 16 or 09, 10 has most likely counted in tens.
fn warn_of_decimal_rows(rows: &[String]) -> Option<String> {
    let counts_in_tens = rows.len() > 2 && rows.iter().all(|row| row.bytes().all(|b| b.is_ascii_digit()));
    let steps = |of: &dyn Fn(&String) -> u32| {
        let numbers: Vec<u32> = rows.iter().map(of).collect();
        numbers.windows(2).map(|pair| pair[1].saturating_sub(pair[0])).fold(0, greatest_common)
    };
    let in_tens = steps(&|row| row.parse().unwrap_or(0));
    let in_hex = steps(&|row| hex(row).unwrap_or(0));
    let both = |a: &str, b: &str| rows.windows(2).any(|pair| pair[0].ends_with(a) && pair[1].ends_with(b));
    let consecutive = in_tens == 1 && both("9", "0");
    (counts_in_tens && (in_tens > in_hex || consecutive)).then(|| {
        "the row numbers look as if they were counted in tens, but they are hex: after 09 comes 0A, and the second bar of sixteen \
         rows begins at 10. If that was not meant, write the rows again."
            .to_owned()
    })
}

fn greatest_common(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { greatest_common(b, a % b) }
}

fn warn_of_commands(song: &Song, id: PatternId, ops: &[Op]) -> Vec<String> {
    let mut warnings: Vec<String> = Vec::new();
    for op in ops {
        let Op::Cell((t, _), row, Stroke::Note(cell) | Stroke::Parts(cell)) = op else { continue };
        let Some(pattern) = song.pattern(id) else { continue };
        for fx in cell.fx.iter().filter(|fx| fx.command != 0) {
            let number = if cell.instrument != 0 { cell.instrument } else { pattern.tracks[*t].instrument };
            let instrument = song.instrument(number);
            let why = match (fx.command, fx.value >> 4) {
                (b'A', _) => "does nothing: the speed is the song's (rows in a beat), the tempo is Txx",
                (b'B' | b'C', _) => "does nothing: the arrangement says what comes next",
                (b'O', _) if instrument.is_some_and(|i| i.offset_param.is_none()) => "does nothing: its instrument has no parameter for the start of the sound",
                (b'Z', _) if instrument.is_some_and(|i| i.z_param.is_none()) => "does nothing: its instrument has no parameter for Zxx",
                (b'S', kind) if kind != 0xC && kind != 0xD => "does nothing: only SCx (cut after x ticks) and SDx (start x ticks late) are known",
                (command, _) if command.is_ascii_digit() => "does nothing: effects are letters from D to Z",
                _ => continue,
            };
            let text = format!("row {}: {fx} {why}", row_name(pattern, *row));
            if warnings.len() < 6 && !warnings.iter().any(|other| other.ends_with(why)) {
                warnings.push(text);
            }
        }
    }
    warnings
}

/// Notes that nobody plays.
fn warn_of_silence(song: &Song, id: PatternId, places: &[At]) -> Vec<String> {
    let Some(pattern) = song.pattern(id) else { return Vec::new() };
    let mut warnings = Vec::new();
    for &(t, c) in places {
        let (track, Column::Notes(notes)) = (&pattern.tracks[t], &pattern.tracks[t].columns[c]) else { continue };
        let name = track_name(pattern, t);
        let first = notes.cells.iter().find(|cell| matches!(cell.note, Note::Key(_)));
        let nobody = track.instrument == 0 && first.is_some_and(|cell| cell.instrument == 0);
        if nobody && !warnings.iter().any(|w: &String| w.starts_with(&format!("track {name} "))) {
            warnings.push(format!("track {name} names no instrument, so its notes are silent: write {name} (01) in the head"));
        }
    }
    warnings
}

/// The names of the columns, for a line of the answer.
pub fn column_names(song: &Song, id: PatternId, places: &[At]) -> Vec<String> {
    let Some(pattern) = song.pattern(id) else { return Vec::new() };
    let name = |&(t, c): &At| match &pattern.tracks[t].columns[c] {
        Column::Notes(_) => match voices(&pattern.tracks[t]).iter().position(|&column| column == c) {
            Some(0) | None => track_name(pattern, t),
            Some(voice) => format!("{}:{}", track_name(pattern, t), voice + 1),
        },
        Column::Param(param) => target_name(song, param.target),
    };
    places.iter().map(name).collect()
}
