//! `feel`, `spread` and `phrase` of [`pattern_edit`](super::pattern_edit): notes as somebody would play them, written
//! into the pattern as volumes, delays and rows, so that they can be seen and changed there.

use super::args::Args;
use crate::text::head::At;
use crate::text::names::loose;
use crate::text::pattern::column_names;
use crate::text::units::{count, parse_number};
use hum_song::{Column, Fx, MachineId, Note, NoteCell, NoteColumn, Pattern, PatternId, Song};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};
use std::ops::Range;

const FULL: u8 = 0x7F;
/// Volumes below this are ghost notes: no accent makes them softer still.
const GHOST: u8 = 0x30;
/// 256ths in a row, the measure of the delay column.
const ROW: i64 = 256;

/// Milliseconds late and force, for each sixteenth of a bar of four beats.
struct Template {
    name: &'static str,
    late: [f64; 16],
    force: [f64; 16],
}

const fn again<const N: usize>(part: [f64; N]) -> [f64; 16] {
    let (mut all, mut step) = ([0.0; 16], 0);
    while step < 16 {
        all[step] = part[step % N];
        step += 1;
    }
    all
}

const POCKET: [f64; 16] = again([1.0, 0.72, 0.9, 0.76, 0.96, 0.72, 0.9, 0.8]);

const TEMPLATES: [Template; 6] = [
    Template { name: "Straight", late: [0.0; 16], force: again([1.0, 0.85, 0.93, 0.85]) },
    Template {
        name: "Pocket",
        late: [0.0, 5.0, 2.0, 8.0, 7.0, 6.0, 2.0, 9.0, 1.0, 5.0, 2.0, 8.0, 8.0, 6.0, 3.0, 9.0],
        force: POCKET,
    },
    Template {
        name: "Laid Back",
        late: [2.0, 9.0, 6.0, 12.0, 13.0, 10.0, 7.0, 13.0, 3.0, 9.0, 6.0, 12.0, 14.0, 10.0, 7.0, 13.0],
        force: POCKET,
    },
    Template {
        name: "Evening",
        late: [0.0, 2.0, 0.0, 3.0, 3.0, 2.0, 0.0, 3.0, 0.0, 2.0, 0.0, 3.0, 4.0, 2.0, 1.0, 3.0],
        force: again([1.0, 0.8, 0.94, 0.82]),
    },
    Template { name: "Upstroke", late: again([0.0, 0.0, -6.0, 0.0, 2.0, 0.0, -7.0, 0.0]), force: again([0.92, 0.8, 1.0, 0.8]) },
    Template { name: "Shuffle Light", late: again([0.0, 9.0]), force: again([1.0, 0.7, 0.92, 0.75]) },
];

/// A value of a template, between two sixteenths if need be.
fn at_step(table: &[f64; 16], step: f64) -> f64 {
    let (whole, part) = (step.floor() as usize, step.fract());
    table[whole % 16] * (1.0 - part) + table[(whole + 1) % 16] * part
}

/// Numbers that look like chance but are the same for the same seed.
pub(super) struct Dice(pub u64);

impl Dice {
    /// A die of its own for one row of one column, so that no other note has a say in it.
    fn of(seed: f64, name: &str, row: u32) -> Self {
        let stir = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
        Self(name.bytes().chain(row.to_le_bytes()).fold(0xCBF2_9CE4_8422_2325 ^ seed.to_bits(), stir))
    }

    /// 0 to 1.
    pub fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((x ^ (x >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Mostly near 0, with a standard deviation of 1 and never beyond 2.5.
    fn bell(&mut self) -> f64 {
        let (far, around) = ((-2.0 * (1.0 - self.roll()).ln()).sqrt(), (TAU * self.roll()).cos());
        (far * around).clamp(-2.5, 2.5)
    }
}

/// How far a whole band leans, sixteenth by sixteenth: a slow walk that hangs on the seed alone, so that all who are
/// given the same seed lean together.
fn drift(seed: f64, steps: usize) -> Vec<f64> {
    let mut dice = Dice::of(seed, "drift", 0);
    let first = dice.bell();
    let walk = std::iter::successors(Some(first), |lean| Some(0.94 * lean + 0.34 * dice.bell()));
    walk.take(steps).map(|lean| lean.clamp(-2.5, 2.5)).collect()
}

/// One of the three on some columns and rows of a pattern, for the pattern editor.
pub(crate) fn by_hand(
    song: &Song, id: PatternId, places: &[At], rows: Range<u32>, op: &str, amount: &str, args: &serde_json::Value,
) -> Result<(Pattern, String), String> {
    let mut pattern = song.pattern(id).cloned().ok_or("That pattern is not in the song any more.")?;
    let args = Args::new(args, &["push", "loose", "drift", "depth", "accent", "seed", "direction"])?;
    let ground = Ground::of(song, id, places);
    let said = match op {
        "feel" => feel(&args, Some(amount), &ground, &mut pattern, places, &rows)?,
        "spread" => spread(&args, Some(amount), &ground, &mut pattern, places, &rows)?,
        _ => phrase(Some(amount), &mut pattern, places, &rows)?,
    };
    Ok((pattern, said))
}

/// What an edit has to know of the song around the pattern.
pub(super) struct Ground {
    /// 256ths of a row in a millisecond.
    units: f64,
    /// Rows in a beat.
    lpb: f64,
    /// Of the columns, in their order.
    names: Vec<String>,
    players: BTreeMap<u8, MachineId>,
}

impl Ground {
    pub fn of(song: &Song, id: PatternId, places: &[At]) -> Self {
        let own = song.pattern(id).map_or(0, |pattern| pattern.lpb);
        let lpb = f64::from(if own == 0 { song.lpb } else { own }.max(1));
        let players = song.instruments.iter().map(|instrument| (instrument.number, instrument.machine)).collect();
        Self { units: song.tempo_of(id) * lpb / 60_000.0 * ROW as f64, lpb, names: column_names(song, id, places), players }
    }
}

/// An argument from `low` to `high`; "12 ms" and "80%" are numbers too.
fn within(args: &Args, name: &str, low: f64, high: f64, usual: f64) -> Result<f64, String> {
    let Some(text) = args.text(name)? else { return Ok(usual) };
    let number = plain(&text).filter(|number| (low..=high).contains(number));
    number.ok_or_else(|| format!("{name} has to be a number from {low} to {high}, not \"{text}\"."))
}

fn plain(text: &str) -> Option<f64> {
    let text = text.trim();
    parse_number(text.strip_suffix("ms").or(text.strip_suffix('%')).unwrap_or(text))
}

fn seed(args: &Args) -> Result<f64, String> {
    Ok(args.number("seed")?.unwrap_or(1.0))
}

/// The rows in which a value of the machine jumps. A note that is meant for the new value must not begin before it.
fn jumps(pattern: &Pattern, machine: MachineId) -> BTreeSet<u32> {
    let mut rows = BTreeSet::new();
    for column in pattern.tracks.iter().flat_map(|track| &track.columns) {
        let Column::Param(param) = column else { continue };
        if param.target.machine != machine {
            continue;
        }
        let mut last = None;
        for (row, cell) in (0..).zip(&param.cells) {
            let Some(value) = cell.value else { continue };
            if !last.is_some_and(|(old, glides)| glides || old == value) {
                rows.insert(row);
            }
            last = Some((value, cell.glide));
        }
    }
    rows
}

fn is_command(fx: &Fx, letters: &[u8]) -> bool {
    letters.contains(&fx.command.to_ascii_uppercase())
}

/// Commands that work on the ticks of their row. A cell late in its row has hardly any ticks left.
fn takes_its_row(fx: &Fx) -> bool {
    is_command(fx, b"DEFGHIJKLNPQRSTUWY")
}

fn is_held_back(cell: &NoteCell) -> bool {
    cell.fx.iter().any(|fx| is_command(fx, b"S") && fx.value >> 4 == 0xD)
}

/// A note that begins in an earlier row, and what stays behind in its own: the commands that need the row's time.
fn split(cell: NoteCell) -> (NoteCell, NoteCell) {
    let only = |keep: &dyn Fn(&Fx) -> bool| cell.fx.map(|fx| if keep(&fx) { fx } else { Fx::default() });
    // A slide needs its command in both: with the note as its aim, and in the row for the way there.
    let early = NoteCell { fx: only(&|fx| !takes_its_row(fx) || is_command(fx, b"GL")), ..cell };
    (early, NoteCell { delay: cell.delay, fx: only(&takes_its_row), ..NoteCell::default() })
}

/// What became of the notes.
#[derive(Default)]
struct Tally {
    notes: usize,
    /// They would have begun earlier than they could.
    held: usize,
    /// The earliest and the latest, in 256ths of a row from where they were.
    ends: Option<(i64, i64)>,
}

/// Moves the cells of a column in time. `shift` gives 256ths of a row for a note, `floor` the first row that it may
/// begin in; ends of notes and commands go with the note before them. The order of the cells stays.
fn move_cells(
    column: &mut NoteColumn,
    rows: &Range<u32>,
    tally: &mut Tally,
    mut shift: impl FnMut(u32) -> i64,
    mut floor: impl FnMut(u32, &NoteCell) -> u32,
) {
    let taken = rows.clone().map(|row| (row, std::mem::take(&mut column.cells[row as usize])));
    let old: Vec<(u32, NoteCell)> = taken.filter(|(_, cell)| !cell.is_empty()).collect();
    let (mut free, mut moved) = (rows.start, 0);
    for (n, &(row, cell)) in old.iter().enumerate() {
        let is_note = matches!(cell.note, Note::Key(_));
        let from = i64::from(row) * ROW + i64::from(cell.delay);
        let wanted = from + if is_note { shift(row) } else { moved };
        let is_fixed = is_held_back(&cell) || (!is_note && cell.fx.iter().any(takes_its_row));
        let first = if is_fixed { row } else { free.max(floor(row, &cell)).min(row) };
        let end = old.get(n + 1).map_or(rows.end, |next| next.0);
        let to = wanted.clamp(i64::from(first) * ROW, i64::from(end) * ROW - 1);
        if is_note {
            moved = to - from;
            tally.notes += 1;
            tally.held += usize::from(to > wanted);
            let (low, high) = tally.ends.unwrap_or((moved, moved));
            tally.ends = Some((low.min(moved), high.max(moved)));
        }
        let (new_row, delay) = ((to / ROW) as u32, (to % ROW) as u8);
        free = new_row + 1;
        let mut early = cell;
        if new_row < row && cell.fx.iter().any(takes_its_row) {
            let rest;
            (early, rest) = split(cell);
            column.cells[row as usize] = rest;
            free = row + 1;
        }
        column.cells[new_row as usize] = NoteCell { delay, ..early };
    }
    show_delays(column);
}

/// Written delays are to be seen in the editor.
fn show_delays(column: &mut NoteColumn) {
    column.shown.delay |= column.cells.iter().any(|cell| cell.delay != 0);
}

pub(super) fn feel(
    args: &Args,
    name: Option<&str>,
    ground: &Ground,
    pattern: &mut Pattern,
    places: &[At],
    rows: &Range<u32>,
) -> Result<String, String> {
    let names = || TEMPLATES.map(|template| template.name).join(", ");
    let name = name.ok_or_else(|| format!("feel needs the name of a feel, like amount=Pocket. There are: {}.", names()))?;
    let template = TEMPLATES.iter().find(|template| loose(template.name) == loose(name));
    let template = template.ok_or_else(|| format!("There is no feel \"{name}\". There are: {}.", names()))?;
    let depth = within(args, "depth", 0.0, 100.0, 100.0)? / 100.0;
    let push = within(args, "push", -30.0, 40.0, 0.0)?;
    let looseness = within(args, "loose", 0.0, 12.0, 2.5)?;
    let drifting = within(args, "drift", 0.0, 10.0, 3.0)?;
    let accent = within(args, "accent", 0.0, 100.0, 60.0)? / 100.0;
    let seed = seed(args)?;

    let sixteenth = |row: u32| f64::from(row) * 4.0 / ground.lpb;
    let lean = drift(seed, sixteenth(rows.end) as usize + 2);
    let lean = |row: u32| {
        let (whole, part) = (sixteenth(row) as usize, sixteenth(row).fract());
        lean[whole] * (1.0 - part) + lean[whole + 1] * part
    };
    let known = ground.players.values().map(|&machine| (machine, jumps(pattern, machine)));
    let known: BTreeMap<MachineId, BTreeSet<u32>> = known.collect();
    let mut tally = Tally::default();
    for (&(t, c), name) in places.iter().zip(&ground.names) {
        let track = &mut pattern.tracks[t];
        let Column::Notes(notes) = &mut track.columns[c] else { continue };
        for row in rows.clone() {
            let cell = &mut notes.cells[row as usize];
            let volume = cell.volume.unwrap_or(FULL);
            if accent == 0.0 || volume == 0 || !matches!(cell.note, Note::Key(_)) {
                continue;
            }
            let accent = if volume < GHOST { 0.0 } else { depth * accent };
            let force = 1.0 + accent * (at_step(&template.force, sixteenth(row)) - 1.0);
            let force = force * (1.0 + 0.05 * Dice::of(seed, &format!("{name} force"), row).bell());
            cell.volume = Some((f64::from(volume) * force).round().clamp(1.0, FULL.into()) as u8);
        }
        let shift = |row: u32| {
            let chance = drifting * lean(row) + looseness * Dice::of(seed, name, row).bell();
            ((push + depth * at_step(&template.late, sixteenth(row)) + chance) * ground.units).round() as i64
        };
        let mut plays = track.instrument;
        let floor = |row: u32, cell: &NoteCell| {
            if cell.instrument != 0 {
                plays = cell.instrument;
            }
            if !matches!(cell.note, Note::Key(_)) {
                return 0;
            }
            let rows = ground.players.get(&plays).and_then(|machine| known.get(machine));
            rows.and_then(|rows| rows.range(..=row).next_back().copied()).unwrap_or(0)
        };
        move_cells(notes, rows, &mut tally, shift, floor);
    }
    let (low, high) = tally.ends.unwrap_or_default();
    let (low, high) = (in_ms(low, ground), in_ms(high, ground));
    let mut what = format!("gave {} the feel {}, from {low} to {high}", count(tally.notes, "note"), template.name);
    if tally.held > 0 {
        what += &format!(
            "; {} could not come early, because the row before is taken or outside, a value for the machine begins in the \
             note's own row, or SD holds the note back",
            count(tally.held, "note")
        );
    }
    Ok(what)
}

fn in_ms(units: i64, ground: &Ground) -> String {
    let ms = units as f64 / ground.units;
    format!("{:.1} ms {}", ms.abs(), if ms < 0.0 { "early" } else { "late" })
}

pub(super) fn spread(
    args: &Args,
    amount: Option<&str>,
    ground: &Ground,
    pattern: &mut Pattern,
    places: &[At],
    rows: &Range<u32>,
) -> Result<String, String> {
    let text = amount.ok_or("spread needs the time from the first to the last note of a chord in milliseconds, like amount=12.")?;
    let ms = plain(text).filter(|ms| (0.0..=500.0).contains(ms));
    let ms = ms.ok_or_else(|| format!("amount=\"{text}\" is not possible for spread: milliseconds from 0 to 500, like amount=12."))?;
    // The chances make it a quarter longer at most.
    if ms * ground.units * 1.25 >= ROW as f64 {
        let row = ROW as f64 / ground.units;
        let most = (row / 1.25).floor();
        return Err(format!("{ms} ms may be more than a row, which lasts {row:.0} ms here, and a delay cannot do that. Use at most {most:.0}."));
    }
    let direction = args.choice("direction", &["up", "down", "alternate"], "up")?;
    let seed = seed(args)?;
    let mut chords = 0;
    for (t, track) in pattern.tracks.iter_mut().enumerate() {
        let mine = places.iter().zip(&ground.names).filter(|(at, _)| at.0 == t);
        let mine: Vec<(usize, &String)> = mine.map(|(at, name)| (at.1, name)).collect();
        let mut nth = 0;
        for row in rows.clone() {
            let key = |&(c, _): &(usize, &String)| match &track.columns[c] {
                Column::Notes(notes) => match notes.cells[row as usize].note {
                    Note::Key(key) => Some((key, c)),
                    _ => None,
                },
                Column::Param(_) => None,
            };
            let mut chord: Vec<(u8, usize)> = mine.iter().filter_map(key).collect();
            if chord.len() < 2 {
                continue;
            }
            chord.sort_unstable();
            if direction == "down" || (direction == "alternate" && nth % 2 == 1) {
                chord.reverse();
            }
            nth += 1;
            let mut dice = Dice::of(seed, mine[0].1, row);
            let gap = ms * ground.units / (chord.len() - 1) as f64;
            let mut late: f64 = 0.0;
            for (_, c) in chord {
                let Column::Notes(notes) = &mut track.columns[c] else { continue };
                let cell = &mut notes.cells[row as usize];
                cell.delay = cell.delay.saturating_add(late.round() as u8);
                late += gap * (0.75 + 0.5 * dice.roll());
            }
        }
        chords += nth;
        for (c, _) in mine {
            if let Column::Notes(notes) = &mut track.columns[c] {
                show_delays(notes);
            }
        }
    }
    let first = match direction {
        "up" => "lowest note first",
        "down" => "highest note first",
        _ => "lowest and highest note first in turn",
    };
    Ok(format!("spread {} over {ms} ms, {first}", count(chords, "chord")))
}

pub(super) fn phrase(amount: Option<&str>, pattern: &mut Pattern, places: &[At], rows: &Range<u32>) -> Result<String, String> {
    let ends = amount.and_then(|text| text.split_once('-')).and_then(|(a, b)| Some((plain(a)?, plain(b)?)));
    let ends = ends.filter(|(a, b)| (0.0..=400.0).contains(a) && (0.0..=400.0).contains(b));
    let (outer, middle) = ends.ok_or("phrase needs two percentages, for its ends and for its middle, like amount=70-110%.")?;
    let (mut touched, mut too_loud) = (0, 0);
    for &(t, c) in places {
        let Column::Notes(notes) = &mut pattern.tracks[t].columns[c] else { continue };
        for row in rows.clone() {
            let cell = &mut notes.cells[row as usize];
            if cell.volume == Some(0) || (cell.volume.is_none() && !matches!(cell.note, Note::Key(_))) {
                continue;
            }
            let along = f64::from(row - rows.start) / (rows.len().max(2) - 1) as f64;
            let share = (outer + (middle - outer) * (PI * along).sin()) / 100.0;
            let volume = f64::from(cell.volume.unwrap_or(FULL)) * share;
            cell.volume = Some(volume.round().clamp(1.0, FULL.into()) as u8);
            touched += 1;
            too_loud += usize::from(volume.round() > FULL.into());
        }
    }
    let mut what = format!("{} from {outer}% to {middle}% in the middle and back", count(touched, "volume"));
    if too_loud > 0 {
        what += &format!("; {too_loud} of them would be louder than 7F and stay at that");
    }
    Ok(what)
}
