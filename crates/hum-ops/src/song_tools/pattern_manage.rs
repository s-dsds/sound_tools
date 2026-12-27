//! `pattern_manage`: patterns as a whole.

use super::args::{change, changes, Args, Done};
use super::patterns::select_all;
use crate::text::find::{self, pattern_name};
use crate::text::head::{heads, track_name};
use crate::text::names::{list, unquote};
use crate::text::pattern::column_names;
use crate::text::units::{count, number};
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use hum_song::{Block, ClipContent, Column, PatternId, Place, Song, MAX_ROWS};
use serde_json::{json, Value};

const ACTIONS: [&str; 7] = ["copy", "rename", "resize", "remove", "remove_columns", "mute", "unmute"];

pub fn tool() -> Tool {
    Tool {
        name: "pattern_manage",
        title: "Copy, rename, resize or remove patterns",
        description: "Work on a pattern as a whole. copy new_name=\"Beat 2\" (then change the copy with pattern_write; \
                      transpose=+2 moves its notes, those of columns=[\"Lead\"] only if you name some, since drums and slices should stay), rename new_name=..., resize rows=128 \
                      (repeat=true fills the new rows with what is there), remove (its clips in the sequence go too), remove_columns columns=[\"Drums:3\", \
                      \"Bass.Cutoff\"], mute and unmute columns=[\"Hats\"] (whole tracks)."
            .into(),
        schema: changes(
            json!({
                "action": {"type": "string", "enum": ACTIONS},
                "pattern": {"type": "string", "description": "Its name"},
                "new_name": {"type": "string", "description": "For copy and rename"},
                "rows": {"type": "integer", "minimum": 1, "maximum": MAX_ROWS, "description": "For resize, in decimal; also for copy"},
                "repeat": {"type": "boolean", "default": false, "description": "For resize: new rows repeat the old ones"},
                "transpose": {"type": "string", "description": "For copy: semitones, \"+2\" or \"-12\""},
                "columns": {"type": "array", "items": {"type": "string"}, "description": "For remove_columns, mute and unmute, and for copy with transpose"}
            }),
            &["action", "pattern"],
        ),
        effect: Effect::Changes,
        idempotent: false,
        run,
    }
}

fn resize(song: &mut Song, id: PatternId, rows: u32, repeat: bool) -> Result<(), String> {
    song.edit_pattern(id, |pattern| {
        let old = pattern.rows as usize;
        pattern.resize(rows)?;
        for column in pattern.tracks.iter_mut().flat_map(|track| &mut track.columns).filter(|_| repeat) {
            match column {
                Column::Notes(notes) => (old..notes.cells.len()).for_each(|row| notes.cells[row] = notes.cells[row - old]),
                Column::Param(param) => (old..param.cells.len()).for_each(|row| param.cells[row] = param.cells[row - old]),
            }
        }
        Ok(())
    })?;
    Ok(())
}

fn free(song: &Song, id: Option<PatternId>, name: &str) -> Result<String, String> {
    let name = unquote(name);
    let taken = song.patterns.iter().any(|pattern| Some(pattern.id) != id && pattern.name.eq_ignore_ascii_case(&name));
    if taken { Err(format!("There is a pattern called \"{name}\" already.")) } else { Ok(name) }
}

fn run(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["action", "pattern", "new_name", "rows", "repeat", "columns", "transpose"])?;
    args.need("action", "copy")?;
    let action = args.choice("action", &ACTIONS, "copy")?;
    let raw = args.need("pattern", "Beat")?;
    let rows = args.whole("rows", 1, MAX_ROWS)?;
    let repeat = args.flag("repeat")?.unwrap_or(false);
    let columns = args.list("columns")?;
    let transpose = args.number("transpose")?;
    if transpose.is_some_and(|by| by.fract() != 0.0 || by.abs() > 120.0) {
        return Err("transpose is a whole number of semitones, like +2 or -12.".into());
    }
    if transpose.is_some() && action != "copy" {
        return Err("transpose goes with action=copy. pattern_edit op=transpose moves the notes of a pattern that is there.".into());
    }
    change(ws, &args, &format!("{action} {raw}"), |ws| {
        ws.edit(action, |song| {
            let id = find::pattern(song, &raw)?;
            let name = pattern_name(song, id);
            let mut warnings = Vec::new();
            let mut shown = Some(id);
            let what = match action {
                "copy" => {
                    let new_name = args.text("new_name")?.map(|new| free(song, None, &new)).transpose()?;
                    let new = song.copy_pattern(id)?;
                    if let Some(new_name) = new_name {
                        song.rename_pattern(new, &new_name)?;
                    }
                    if let Some(rows) = rows {
                        resize(song, new, rows, repeat)?;
                    }
                    let mut moved = String::new();
                    if let Some(by) = transpose {
                        let places = if columns.is_empty() { None } else { Some(select_all(song, song.pattern(new).ok_or("the pattern is gone")?, &columns)?) };
                        song.edit_pattern(new, |pattern| {
                            let places = places.clone().unwrap_or_else(|| pattern.places());
                            let last = pattern.rows - 1;
                            let whole = |(track, column)| Block { first: Place { track, column, row: 0 }, last: Place { track, column, row: last } };
                            places.into_iter().try_for_each(|place| pattern.transpose_block(whole(place), by as i32))
                        })?;
                        moved = format!(", {by:+} semitones");
                    }
                    shown = Some(new);
                    format!("Copied {name} to {}{moved}.", pattern_name(song, new))
                }
                "rename" => {
                    let new = free(song, Some(id), &args.need("new_name", "\"Beat 2\"")?)?;
                    song.rename_pattern(id, &new)?;
                    format!("{name} is now called {}.", pattern_name(song, id))
                }
                "resize" => {
                    let rows = rows.ok_or("resize needs rows, in decimal: rows=128.")?;
                    let old = song.pattern(id).map_or(0, |pattern| pattern.rows);
                    let whole = song.pattern(id).map_or(1.0, |pattern| song.pattern_beats(pattern));
                    resize(song, id, rows, repeat)?;
                    let is_whole = |clip: &&hum_song::Clip| matches!(clip.content, ClipContent::Pattern { pattern, .. } if pattern == id) && clip.length == whole;
                    let clips = song.lanes.iter().flat_map(|lane| &lane.clips).filter(is_whole).count();
                    if clips > 0 && rows != old {
                        warnings.push(format!("{} in the sequence still last {} beats: sequence_write places them anew.", count(clips, "clip"), number(whole, 2)));
                    }
                    format!("{name} has {rows} rows (it had {old}).")
                }
                "remove" => {
                    let clips = song.lanes.iter().flat_map(|lane| &lane.clips);
                    let clips = clips.filter(|clip| matches!(clip.content, ClipContent::Pattern { pattern, .. } if pattern == id)).count();
                    song.remove_pattern(id)?;
                    shown = None;
                    let clips = if clips > 0 { format!(" and {} that played it", count(clips, "clip")) } else { String::new() };
                    format!("Removed {name}{clips}.")
                }
                _ => {
                    if columns.is_empty() {
                        return Err(format!("{action} needs columns, like columns=[\"Drums:2\"]."));
                    }
                    let places = select_all(song, song.pattern(id).ok_or("the pattern is gone")?, &columns)?;
                    let names = list(&column_names(song, id, &places));
                    if action == "remove_columns" {
                        song.edit_pattern(id, |pattern| {
                            let mut places = places.clone();
                            places.sort_unstable();
                            places.iter().rev().try_for_each(|&(track, column)| pattern.remove_column(track, column).map(|_| ()))?;
                            pattern.tracks.retain(|track| !track.columns.is_empty());
                            Ok(())
                        })?;
                        format!("Removed {names} from {name}.")
                    } else {
                        let mut tracks: Vec<usize> = places.iter().map(|at| at.0).collect();
                        tracks.dedup();
                        let pattern = song.pattern_mut(id).ok_or("the pattern is gone")?;
                        tracks.iter().for_each(|&track| pattern.tracks[track].muted = action == "mute");
                        let names: Vec<_> = tracks.iter().map(|&track| track_name(pattern, track)).collect();
                        format!("{} {} in {name}.", if action == "mute" { "Muted" } else { "Unmuted" }, list(&names))
                    }
                }
            };
            let state = shown.and_then(|id| song.pattern(id)).map_or(String::new(), |pattern| {
                let columns = if pattern.tracks.is_empty() { "no columns".into() } else { heads(song, pattern, &pattern.places(), false).join(" | ") };
                format!("{} ; {columns}", crate::text::song_out::pattern_head(song, pattern))
            });
            Ok(Done { what, warnings, state })
        })
    })
}
