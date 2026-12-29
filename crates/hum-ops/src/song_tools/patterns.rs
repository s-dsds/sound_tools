//! `pattern_read` and `pattern_write`.

use super::args::{change, changes, page, reads, Args, Done};
use crate::text::emptied;
use crate::text::find::{self, new_name, pattern_name};
use crate::text::grid::{self, View};
use crate::text::head::select;
use crate::text::names::{list, unquote, without_comment};
use crate::text::pattern::{self, column_names, lines, Line, Mode};
use crate::text::song_in::{pattern_settings, PatternSettings};
use crate::text::song_out::pattern_head;
use crate::text::units::{bar_in_words, count, number, read_rows};
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use hum_song::{ClipContent, Pattern, PatternId, Song, MAX_ROWS};
use serde_json::{json, Value};

pub fn read_tool() -> Tool {
    Tool {
        name: "pattern_read",
        title: "Read a pattern",
        description: "A pattern as a grid, like on the screen: a head with the columns, then a line for each row that has something in it. Cells are \
                      NOTE INSTRUMENT VOLUME PAN DELAY EFFECT EFFECT, everything but parameter values in hex: C-5 01 7F. C-5 is middle C (MIDI 60). \
                      Bars that come again are written as 10-1F = 00-0F. pattern_write takes the same text."
            .into(),
        schema: reads(
            json!({
                "pattern": {"type": "string", "description": "Its name"},
                "rows": {"type": "string", "description": "Only these, in hex: \"10-1F\""},
                "columns": {"type": "array", "items": {"type": "string"}, "description": "Only these: \"Drums\" (all of the track), \"Drums:2\", \"Bass.Cutoff\""},
                "every_row": {"type": "boolean", "default": false, "description": "Also the empty rows"},
                "from_line": {"type": "integer", "minimum": 1, "description": "Go on with a long answer from this line"}
            }),
            &["pattern"],
        ),
        effect: Effect::Reads,
        idempotent: true,
        run: run_read,
    }
}

/// The columns that some names stand for, each once.
pub fn select_all(song: &Song, pattern: &Pattern, names: &[String]) -> Result<Vec<(usize, usize)>, String> {
    let mut places = Vec::new();
    for name in names {
        for at in select(song, pattern, name)? {
            if !places.contains(&at) {
                places.push(at);
            }
        }
    }
    Ok(places)
}

/// Where a pattern plays: `plays at bar 1, bar 9 x4`.
fn plays_at(song: &Song, id: PatternId) -> String {
    let whole = song.pattern(id).map_or(1.0, |pattern| song.pattern_beats(pattern));
    let mut places = Vec::new();
    for clip in song.lanes.iter().flat_map(|lane| &lane.clips) {
        if matches!(clip.content, ClipContent::Pattern { pattern, .. } if pattern == id) {
            let times = clip.length / whole.max(1e-9);
            let times = if times == 1.0 { String::new() } else { format!(" x{}", number(times, 2)) };
            places.push(format!("{}{times}", bar_in_words(song, clip.start)));
        }
    }
    match places.len() {
        0 => "not in the sequence".to_owned(),
        1..=8 => format!("plays at {}", places.join(", ")),
        many => format!("plays at {} and {} more places", places[..8].join(", "), many - 8),
    }
}

fn head_line(song: &Song, pattern: &Pattern) -> String {
    let beats = number(song.pattern_beats(pattern), 2);
    format!("{} ; {beats} beats, {}", pattern_head(song, pattern), plays_at(song, pattern.id))
}

fn run_read(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["pattern", "rows", "columns", "every_row", "from_line"])?;
    let (song, mut link) = ws.parts();
    let id = find::pattern(song, &args.need("pattern", "Beat")?)?;
    let pattern = song.pattern(id).ok_or("the pattern is gone")?;
    let columns = args.list("columns")?;
    let view = View {
        places: if columns.is_empty() { None } else { Some(select_all(song, pattern, &columns)?) },
        rows: args.text("rows")?.map(|rows| read_rows(&rows, pattern.rows)).transpose()?,
        full: args.flag("every_row")?.unwrap_or(false),
        all: false,
    };
    let body = grid::show(song, &mut link, pattern, &view);
    let body = if body.is_empty() { "; it has no columns yet".to_owned() } else { body };
    let from = args.whole("from_line", 1, 10_000_000)?.unwrap_or(1);
    let how = format!("pattern_read pattern={}", pattern_name(song, id));
    Ok(page(&format!("{}\n{body}", head_line(song, pattern)), from, &how).into())
}

pub fn write_tool() -> Tool {
    Tool {
        name: "pattern_write",
        title: "Write a pattern",
        description: "Write notes and parameter values into a pattern, many rows at once. Makes the pattern, its tracks and its columns if they are new. \
                      The text is a grid, short lines for drums and melodies, or both:\n\
                      row: Drums | Drums:2 | Bass | Bass.Cutoff\n\
                      00: C-3 .. 7F | ... | D-3 .. 60 | 35%~\n\
                      04: ... | D-3 | === | 80%\n\
                      10-3F = 00-0F\n\
                      hits Drums:3 F#3 step=2  X.x.X.xo\n\
                      line Bass step=2 vol=60  D-3*3 F-3 . === A-2 C-3\n\
                      slices Break step=2  1 2 3 4 1 1 7 8 (the slices of a sampler, by number)\n\
                      Rows, instruments and volumes are hex; C-5 is middle C (MIDI 60); a column is named after the machine that plays it. A cell is NOTE \
                      INSTRUMENT VOLUME PAN DELAY EFFECT EFFECT and may stop early; ... leaves it, --- empties it, === ends the note; ~ behind a value \
                      glides to the next. hits: X loud, x less, o ghost, . nothing, a mark for each step rows, again until the end. \
                      hits, line and slices say ALL of their column, and empty what they do not fill, from at= up to and without to= (left out: to the \
                      pattern's end, with once too). To change single rows of a pattern or a copy, write them as a grid: row: Bass, under it 0E: D-3. \
                      Answers with the columns as they are now. All of it: guide with topic=pattern."
            .into(),
        schema: changes(
            json!({
                "pattern": {"type": "string", "description": "Its name; a new name makes a new pattern"},
                "text": {"type": "string", "description": "Grid, hits, line and slices, in any mixture"},
                "rows": {"type": "integer", "minimum": 1, "maximum": MAX_ROWS, "description": "Its length, in decimal. A new pattern has 64 (4 bars at 4 rows in a beat); another stays as it is"},
                "lpb": {"type": "integer", "minimum": 0, "maximum": 255, "description": "Rows in a beat for this pattern alone, like 8 for fast rolls; 0 takes the song's"},
                "from": {"type": "string", "description": "Begin with a copy of this pattern; the text then changes the copy"},
                "mode": {"type": "string", "enum": ["merge", "replace"], "default": "merge", "description": "merge keeps the cells that the text leaves out; replace empties the named columns first"}
            }),
            &["pattern", "text"],
        ),
        effect: Effect::Changes,
        idempotent: true,
        run: run_write,
    }
}

/// The lines between the first and last one that `pattern_read` and the song text put around a grid, and what the first
/// one says besides the name.
fn inner(text: &str) -> Result<(PatternSettings, Vec<Line<'_>>), String> {
    let mut lines = lines(text);
    let mut settings = PatternSettings::default();
    if let Some(at) = lines.iter().position(|line| !line.1.trim().is_empty()) {
        let (number, first) = lines[at];
        let first = without_comment(first);
        if first.get(..8).is_some_and(|word| word.eq_ignore_ascii_case("pattern ")) {
            settings = pattern_settings(&first[8..]).map_err(|why| format!("Line {number}: {why}"))?.1;
            lines.remove(at);
        }
    }
    lines.retain(|line| !line.1.trim().eq_ignore_ascii_case("end"));
    Ok((settings, lines))
}

fn run_write(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["pattern", "text", "rows", "lpb", "from", "mode"])?;
    let name = args.need("pattern", "Beat")?;
    let text = args.text("text")?.unwrap_or_default();
    let (head, body) = inner(&text)?;
    let rows = args.whole("rows", 1, MAX_ROWS)?.or(head.rows);
    let lpb = args.whole("lpb", 0, 255)?.or(head.lpb.map(u32::from));
    let from = args.text("from")?.or(head.from);
    let mode = if args.choice("mode", &["merge", "replace"], "merge")? == "replace" { Mode::Replace } else { Mode::Merge };
    change(ws, &args, &format!("Write {}", unquote(&name)), |ws| {
        ws.edit_linked("Write", |song, mut link| {
            let there = find::pattern(song, &name).ok();
            let copy = from.as_deref().map(|from| find::pattern(song, from)).transpose()?.and_then(|from| song.pattern(from)).cloned();
            let id = match there {
                Some(id) => id,
                None => song.add_pattern(&new_name(&name), rows.unwrap_or(64), &[])?,
            };
            let pattern = song.pattern_mut(id).ok_or("the pattern is gone")?;
            if let Some(copy) = &copy {
                (pattern.rows, pattern.lpb) = (copy.rows, copy.lpb);
                (pattern.tracks, pattern.curves) = (copy.tracks.clone(), copy.curves.clone());
            }
            if let Some(rows) = rows {
                pattern.resize(rows)?;
            }
            if let Some(lpb) = lpb {
                song.pattern_mut(id).ok_or("the pattern is gone")?.lpb = lpb as u8;
            }
            let written = pattern::write(song, &mut link, id, &body, mode)?;
            let pattern = song.pattern(id).ok_or("the pattern is gone")?;
            let what = if there.is_none() { "Made" } else { "Wrote" };
            let copied = copy.map_or(String::new(), |copy| format!(" from {}", pattern_name(song, copy.id)));
            let made = if written.made.is_empty() { String::new() } else { format!(" New: {}.", list(&written.made)) };
            let columns = column_names(song, id, &written.places);
            let into = if columns.is_empty() { String::new() } else { format!(" in {}", list(&columns)) };
            let what = format!("{what} pattern {}{copied}: {}{into}.{made}", pattern_name(song, id), count(written.cells, "cell"));
            let what = what + &emptied::in_words(song, id, &written.emptied);
            let view = View { places: Some(written.places).filter(|places| !places.is_empty()), ..View::default() };
            let state = format!("{}\n{}", head_line(song, pattern), grid::show(song, &mut link, pattern, &view));
            Ok(Done { what, warnings: written.warnings, state })
        })
    })
}
