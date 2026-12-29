//! `pattern_edit`: changes to what is in a pattern already, without writing it again.

use super::args::{change, changes, Args, Done};
use super::feel::{self, Dice, Ground};
use super::patterns::select_all;
use crate::text::find::{self, pattern_name};
use crate::text::grid::{self, View};
use crate::text::head::{heads, At, Columns};
use crate::text::names::list;
use crate::text::pattern::column_names;
use crate::text::units::{count, hex, parse_number, read_instrument, read_row, read_rows};
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use hum_song::{Column, Note, NoteCell, Pattern, PatternId, Song, MAX_ROWS, TOP_KEY};
use serde_json::{json, Value};
use std::ops::Range;

const OPS: [&str; 15] = [
    "transpose", "volume", "ramp", "phrase", "feel", "spread", "humanize", "swing", "shift", "reverse", "stretch", "clear", "copy",
    "swap_instrument", "repeat",
];

pub fn tool() -> Tool {
    Tool {
        name: "pattern_edit",
        title: "Change what is in a pattern",
        description: "Change notes and values that are there, without writing them again. It works on the whole pattern, or on columns and rows of it.\n\
                      transpose amount=+12 (semitones) | volume amount=80% (of what it is) | ramp amount=20-7F (volumes from the first to the last note, \
                      in hex: a roll that swells) | humanize amount=10 (volumes up or down by at most 10%) delay=20 (at most 20/256 of a row late) | \
                      swing amount=58 step=1 (the off-beat steps come at 58% of the pair; 50 is straight, 66 a triplet) | shift amount=2 (rows later, \
                      round the end; -2 earlier) | reverse | stretch amount=2 (twice as slow; 0.5 twice as fast) | repeat (the rows given fill all \
                      that follows them) | clear | copy to_pattern=B to_row=20 | swap_instrument from=01 to=02.\n\
                      Notes as a player plays them: feel amount=Pocket (when and how hard each sixteenth comes, early or late; also Straight, Laid Back, \
                      Evening, Upstroke, Shuffle Light) push=-4 (ms, all of it earlier) loose=2.5 drift=3 | spread amount=12 (ms from the first \
                      to the last note of a chord) direction=up | phrase amount=70-110% (volumes swell to the middle of the rows and fall back). \
                      Order: swing, spread, feel, phrase, each once. guide topic=pattern has more.\n\
                      Example: pattern=Beat op=humanize columns=[\"Hats\"] amount=12 delay=16."
            .into(),
        schema: changes(
            json!({
                "pattern": {"type": "string"},
                "op": {"type": "string", "enum": OPS},
                "columns": {"type": "array", "items": {"type": "string"}, "description": "Only these: \"Drums\" (all of the track), \"Drums:2\", \"Bass.Cutoff\""},
                "rows": {"type": "string", "description": "Only these, in hex: \"10-1F\""},
                "amount": {"type": "string", "description": "How much, as the op says"},
                "delay": {"type": "integer", "minimum": 0, "maximum": 255, "description": "humanize: at most so late, in 256ths of a row"},
                "step": {"type": "integer", "minimum": 1, "maximum": 64, "default": 1, "description": "swing: rows in a step; 1 swings sixteenths at 4 rows in a beat, 2 eighths"},
                "seed": {"type": "integer", "description": "humanize, feel, spread: another number, other chances. feel: columns and patterns with the same one drift together"},
                "depth": {"type": "string", "description": "feel: how much of the template, 0 to 100% (100)"},
                "push": {"type": "number", "description": "feel: all notes later by so many ms, -30 (earlier) to 40 (0)"},
                "loose": {"type": "number", "description": "feel: each note by itself, ms, 0 to 12 (2.5)"},
                "drift": {"type": "number", "description": "feel: slowly to and fro, ms, 0 to 10 (3)"},
                "accent": {"type": "string", "description": "feel: how much of the template's force, 0 to 100% (60); 0 leaves the volumes alone"},
                "direction": {"type": "string", "enum": ["up", "down", "alternate"], "default": "up", "description": "spread: up begins with the lowest note"},
                "to_pattern": {"type": "string", "description": "copy: into this pattern, which may be the same"},
                "to_row": {"type": "string", "description": "copy: from this row on, in hex"},
                "from": {"type": "string", "description": "swap_instrument: this instrument, two hex digits"},
                "to": {"type": "string", "description": "swap_instrument: becomes this one"}
            }),
            &["pattern", "op"],
        ),
        effect: Effect::Changes,
        idempotent: false,
        run,
    }
}

/// The notes of the chosen columns, in the order of their rows, each with its row.
fn each_note(pattern: &mut Pattern, places: &[At], rows: &Range<u32>, mut work: impl FnMut(u32, &mut NoteCell)) {
    for &(t, c) in places {
        if let Column::Notes(notes) = &mut pattern.tracks[t].columns[c] {
            for row in rows.clone() {
                work(row, &mut notes.cells[row as usize]);
            }
        }
    }
}

/// Puts the cells of a stretch somewhere else within it, whatever kind they are.
fn rearrange(pattern: &mut Pattern, places: &[At], rows: &Range<u32>, from_row: impl Fn(usize, usize) -> Option<usize>) {
    fn stretch<T: Copy + Default>(cells: &mut [T], from_row: &impl Fn(usize, usize) -> Option<usize>) {
        let old = cells.to_vec();
        for (row, cell) in cells.iter_mut().enumerate() {
            *cell = from_row(row, old.len()).and_then(|from| old.get(from).copied()).unwrap_or_default();
        }
    }
    let rows = rows.start as usize..rows.end as usize;
    for &(t, c) in places {
        match &mut pattern.tracks[t].columns[c] {
            Column::Notes(notes) => stretch(&mut notes.cells[rows.clone()], &from_row),
            Column::Param(param) => stretch(&mut param.cells[rows.clone()], &from_row),
        }
    }
}

const FULL: u8 = 0x7F;

fn percent(text: &str) -> Option<f64> {
    parse_number(text.trim().trim_end_matches('%'))
}

struct Edit<'a> {
    args: &'a Args<'a>,
    op: &'static str,
    amount: Option<String>,
}

impl Edit<'_> {
    /// The amount as a number between two others.
    fn number(&self, low: f64, high: f64, example: &str) -> Result<f64, String> {
        let text = self.amount.as_deref().ok_or_else(|| format!("{} needs an amount, like amount={example}.", self.op))?;
        let number = percent(text).filter(|number| (low..=high).contains(number));
        number.ok_or_else(|| format!("amount=\"{text}\" is not possible for {}: a number from {low} to {high}, like {example}.", self.op))
    }

    /// Does the work. Answers what it came to, in a few words.
    fn work(&self, ground: &Ground, pattern: &mut Pattern, places: &[At], rows: &Range<u32>) -> Result<String, String> {
        let mut touched = 0;
        let length = rows.len();
        match self.op {
            "feel" => feel::feel(self.args, self.amount.as_deref(), ground, pattern, places, rows),
            "spread" => feel::spread(self.args, self.amount.as_deref(), ground, pattern, places, rows),
            "phrase" => feel::phrase(self.amount.as_deref(), pattern, places, rows),
            "transpose" => {
                let by = self.number(-120.0, 120.0, "+12")?;
                let mut lost = None;
                each_note(pattern, places, rows, |_, cell| {
                    if let Note::Key(key) = &mut cell.note {
                        let new = i32::from(*key) + by as i32;
                        match u8::try_from(new).ok().filter(|&new| new <= TOP_KEY) {
                            Some(new) => (*key, touched) = (new, touched + 1),
                            None => lost = Some(cell.note),
                        }
                    }
                });
                if let Some(note) = lost {
                    return Err(format!("{note} moved by {by} semitones would leave the keyboard (C-0 to B-9). Choose fewer notes or a smaller step."));
                }
                Ok(format!("moved {} by {by:+} semitones", count(touched, "note")))
            }
            "volume" => {
                let by = self.number(0.0, 1000.0, "80%")? / 100.0;
                each_note(pattern, places, rows, |_, cell| {
                    if matches!(cell.note, Note::Key(_)) || cell.volume.is_some() {
                        let old = f64::from(cell.volume.unwrap_or(FULL));
                        cell.volume = Some((old * by).round().clamp(0.0, FULL.into()) as u8);
                        touched += 1;
                    }
                });
                Ok(format!("{} at {} %", count(touched, "volume"), by * 100.0))
            }
            "ramp" => {
                let text = self.amount.as_deref().unwrap_or("");
                let ends = text.split_once('-').and_then(|(a, b)| Some((hex(a.trim())?, hex(b.trim())?)));
                let (first, last) = ends.filter(|(a, b)| *a.max(b) <= u32::from(FULL)).ok_or("ramp needs two volumes in hex, like amount=20-7F.")?;
                let (first, last) = (f64::from(first), f64::from(last));
                each_note(pattern, places, rows, |row, cell| {
                    if matches!(cell.note, Note::Key(_)) || cell.volume.is_some() {
                        let along = f64::from(row - rows.start) / (length.max(2) - 1) as f64;
                        cell.volume = Some((first + (last - first) * along).round() as u8);
                        touched += 1;
                    }
                });
                Ok(format!("{} from {first:02X} to {last:02X}", count(touched, "volume"), first = first as u8, last = last as u8))
            }
            "humanize" => {
                let by = if self.amount.is_some() { self.number(0.0, 100.0, "10")? / 100.0 } else { 0.1 };
                let late = self.args.whole("delay", 0, 255)?.unwrap_or(0);
                let mut dice = Dice(self.args.number("seed")?.unwrap_or(1.0).to_bits());
                each_note(pattern, places, rows, |_, cell| {
                    if matches!(cell.note, Note::Key(_)) {
                        let old = f64::from(cell.volume.unwrap_or(FULL));
                        let share = 1.0 + by * (2.0 * dice.roll() - 1.0);
                        cell.volume = Some((old * share).round().clamp(1.0, FULL.into()) as u8);
                        if late > 0 {
                            cell.delay = cell.delay.saturating_add((f64::from(late) * dice.roll()).round() as u8);
                        }
                        touched += 1;
                    }
                });
                Ok(format!("made {} less even", count(touched, "note")))
            }
            "swing" => {
                let share = self.number(50.0, 90.0, "58")? / 100.0;
                let step = self.args.whole("step", 1, 64)?.unwrap_or(1);
                let late = ((share * 2.0 - 1.0) * f64::from(step) * 256.0).round() as u32;
                let (more_rows, delay) = (late / 256, (late % 256) as u8);
                if more_rows > 0 {
                    return Err("That is more than a row late, which a delay cannot do. Use a smaller amount, or a pattern with a smaller lpb.".into());
                }
                each_note(pattern, places, rows, |row, cell| {
                    if (row / step) % 2 == 1 && row % step == 0 && !cell.is_empty() {
                        cell.delay = delay;
                        touched += 1;
                    }
                });
                Ok(format!("{} on the off-beat steps come {delay:02X} late (256ths of a row)", count(touched, "cell")))
            }
            "shift" => {
                let by = self.number(-65536.0, 65536.0, "2")? as i64;
                rearrange(pattern, places, rows, |row, all| Some((row as i64 - by).rem_euclid(all as i64) as usize));
                Ok(format!("moved by {} round the {} rows", count(by.unsigned_abs() as usize, "row"), length))
            }
            "reverse" => {
                rearrange(pattern, places, rows, |row, all| Some(all - 1 - row));
                Ok(format!("turned {} around", count(length, "row")))
            }
            "stretch" => {
                let by = self.number(0.05, 16.0, "2")?;
                rearrange(pattern, places, rows, |row, _| {
                    // The cell whose new place is this row.
                    let from = (row as f64 / by).round();
                    ((from * by).round() as usize == row).then_some(from as usize)
                });
                Ok(format!("stretched by {by}"))
            }
            "repeat" => {
                let (first, last) = (rows.start as usize, pattern.rows as usize);
                let all = first as u32..last as u32;
                rearrange(pattern, places, &all, |row, _| Some(row % length));
                Ok(format!("rows {:02X}-{:02X} fill the pattern from there on", rows.start, rows.end - 1))
            }
            "clear" => {
                rearrange(pattern, places, rows, |_, _| None);
                Ok(format!("emptied {}", count(length, "row")))
            }
            _ => {
                let number = |key: &str| read_instrument(&self.args.need(key, "01")?);
                let (from, to) = (number("from")?, number("to")?);
                for &(t, c) in places {
                    let track = &mut pattern.tracks[t];
                    let is_whole = rows.len() == pattern.rows as usize;
                    if is_whole && track.instrument == from {
                        (track.instrument, touched) = (to, touched + 1);
                    }
                    let follows = track.instrument == from;
                    let Column::Notes(notes) = &mut track.columns[c] else { continue };
                    for cell in &mut notes.cells[rows.start as usize..rows.end as usize] {
                        let plays = cell.instrument == from || (cell.instrument == 0 && follows && matches!(cell.note, Note::Key(_)));
                        if plays {
                            (cell.instrument, touched) = (to, touched + 1);
                        }
                    }
                }
                Ok(format!("instrument {from:02X} is {to:02X} in {}", count(touched, "place")))
            }
        }
    }
}

/// Copies cells into the columns of the same names of another pattern, which are made if they are missing.
fn copy(song: &mut Song, args: &Args, id: PatternId, places: &[At], rows: &Range<u32>) -> Result<(PatternId, Vec<At>, String), String> {
    let source = song.pattern(id).cloned().ok_or("the pattern is gone")?;
    let target = args.text("to_pattern")?.map_or(Ok(id), |name| find::pattern(song, &name))?;
    let to_rows = song.pattern(target).map_or(0, |pattern| pattern.rows);
    let to_row = args.text("to_row")?.map_or(Ok(0), |row| read_row(&row, to_rows))?;
    if target == id && !args.has("to_row") {
        return Err("copy needs to_pattern or to_row.".into());
    }
    let mut new = Vec::new();
    if target == id {
        new.extend_from_slice(places);
    } else {
        // Every name with its track before it, so that a column finds the same place.
        let names = heads(song, &source, places, false);
        let mut columns = Columns::new(song, target);
        for name in names {
            let at = columns.find(&name, &new)?;
            new.push(at);
        }
    }
    let pattern = song.pattern_mut(target).ok_or("the pattern is gone")?;
    let fits = rows.len().min((to_rows - to_row) as usize);
    for (&(t, c), &(to_t, to_c)) in places.iter().zip(&new) {
        for offset in 0..fits {
            let (from, to) = (rows.start as usize + offset, to_row as usize + offset);
            match (&source.tracks[t].columns[c], &mut pattern.tracks[to_t].columns[to_c]) {
                (Column::Notes(from_cells), Column::Notes(cells)) => cells.cells[to] = from_cells.cells[from],
                (Column::Param(from_cells), Column::Param(cells)) => cells.cells[to] = from_cells.cells[from],
                _ => return Err("the columns of the two patterns do not fit each other".into()),
            }
        }
    }
    let what = format!("copied {} to {} row {to_row:02X}", count(fits, "row"), pattern_name(song, target));
    Ok((target, new, what))
}

fn run(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let names = [
        "pattern", "op", "columns", "rows", "amount", "delay", "step", "seed", "depth", "push", "loose", "drift", "accent", "direction",
        "to_pattern", "to_row", "from", "to",
    ];
    let args = Args::new(value, &names)?;
    let name = args.need("pattern", "Beat")?;
    args.need("op", "transpose")?;
    let edit = Edit { args: &args, op: args.choice("op", &OPS, "clear")?, amount: args.text("amount")? };
    change(ws, &args, &format!("{} {name}", edit.op), |ws| {
        ws.edit_linked("Edit", |song, mut link| {
            let id = find::pattern(song, &name)?;
            let pattern = song.pattern(id).ok_or("the pattern is gone")?;
            let columns = args.list("columns")?;
            let places = if columns.is_empty() { pattern.places() } else { select_all(song, pattern, &columns)? };
            let rows = args.text("rows")?.map_or(Ok(0..pattern.rows), |rows| read_rows(&rows, pattern.rows))?;
            if places.is_empty() {
                return Err(format!("Pattern {} has no columns yet.", pattern_name(song, id)));
            }
            let all = columns.is_empty() && !args.has("rows");
            let (shown, places, what) = if edit.op == "copy" {
                copy(song, &args, id, &places, &rows)?
            } else {
                let ground = Ground::of(song, id, &places);
                let what = song.edit_pattern(id, |pattern| {
                    let mut rows = rows.clone();
                    // The whole pattern gets longer or shorter with what is in it.
                    let by = if edit.op == "stretch" && all { edit.number(0.05, 16.0, "2").unwrap_or(1.0) } else { 1.0 };
                    let new = (f64::from(pattern.rows) * by).round().max(1.0);
                    if by > 1.0 && new <= f64::from(MAX_ROWS) {
                        pattern.resize(new as u32)?;
                        rows = 0..new as u32;
                    }
                    let what = edit.work(&ground, pattern, &places, &rows);
                    if by < 1.0 {
                        pattern.resize(new as u32)?;
                    }
                    Ok(what)
                })??;
                (id, places, what)
            };
            let columns = list(&column_names(song, shown, &places));
            let mut warnings = Vec::new();
            if what.contains(" 0 ") || what.starts_with("0 ") {
                warnings.push(format!("There was nothing to {} in these rows and columns.", edit.op.replace('_', " ")));
            }
            let pattern = song.pattern(shown).ok_or("the pattern is gone")?;
            let view = View { places: Some(places), ..View::default() };
            let state = format!("pattern {} rows={}\n{}", pattern_name(song, shown), pattern.rows, grid::show(song, &mut link, pattern, &view));
            Ok(Done { what: format!("{}: {what} ({columns}).", pattern_name(song, id)), warnings, state })
        })
    })
}
