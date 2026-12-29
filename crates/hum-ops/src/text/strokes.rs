//! The short forms for the text of a pattern, which only writing knows.
//!
//! * `hits Drums:2 D-3 step=2  ..X...X.`: one sound, a mark for every `step` rows. `X` is loud, `x` less, `o` a ghost,
//!   `1` to `9` are tenths, `.` is nothing, `-` ends the note, `^` cuts it. `R=D-3/60/Q82` gives a letter a meaning.
//! * `line Bass step=2  D-3*3 F-3/60 . ===`: a melody, or values: one word for every `step` rows, `*3` for one that
//!   lasts three steps, `x3` behind one that is played three times, `C-5+E-5+G-5` for a chord in columns side by side.
//!   `===` ends the chord that the line itself began; `===+` ends whatever sounds in its column and all to its right.
//!
//! * `slices Break step=2  1 2 3 4 1*2 16/60`: a melody whose notes are the slices of a sampler by their numbers.
//!
//! All fill the pattern from `at` on (its first row) and start again until its end, unless `once` or `to` ends them.

use super::find::machine_name;
use super::head::{track_name, voices, At, Columns};
use super::names::{setting, short, words};
use super::pattern::{read_value, Stroke};
use super::units::{hex, parse_number, read_row, read_step};
use super::value::{Scale, Voice};
use crate::deed::sampler;
use hum_song::{Column, Fx, Note, NoteCell};
use std::collections::HashMap;
use std::ops::Range;

/// The first word of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Hits,
    Line,
    Slices,
}

/// What a line writes.
#[derive(Debug, Default)]
pub struct Strokes {
    /// The columns, with the rows that the line speaks for.
    pub places: Vec<(At, Range<u32>)>,
    pub cells: Vec<(At, u32, Stroke)>,
    /// The first column of a melody, with what the text may yet do or say about its note-offs.
    pub ends: Option<(At, Ends)>,
    /// What the line says and nobody can hear.
    pub lost: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum First {
    Notes,
    Off,
}

/// The beginning and the note-offs of a melody that concern columns which it does not write itself.
#[derive(Clone, Debug, Default)]
pub struct Ends {
    /// How many columns it writes.
    pub width: usize,
    /// Those with a `+`, for columns that lines after this one make.
    pub all: Vec<(u32, NoteCell)>,
    /// The row of its first word, if that is a note, a chord or a note-off without `+`: it speaks for as many columns as it
    /// has notes, and what an earlier line holds in others sounds on.
    pub first: Option<(u32, First)>,
}

/// More than this is no rhythm but a mistake.
const MOST_VOICES: usize = 12;

struct Settings {
    step: f64,
    rows: Range<u32>,
    once: bool,
    volume: Option<u8>,
    instrument: u8,
    /// Rows after which a note is released.
    gate: Option<f64>,
    marks: HashMap<char, NoteCell>,
}

/// One thing at one place, for each voice.
struct Event<T> {
    /// Steps from the beginning of the figure.
    at: f64,
    what: T,
}

pub fn read(columns: &mut Columns, voice: &mut dyn Voice, text: &str, form: Form) -> Result<Strokes, String> {
    let hits = form == Form::Hits;
    let all = words(text);
    let (name, rest) = split_name(columns, &all, form)?;
    let rows = columns.pattern()?.rows;
    let mut settings = Settings { step: 1.0, rows: 0..rows, once: false, volume: None, instrument: 0, gate: None, marks: HashMap::new() };
    let mut body = Vec::new();
    for word in rest {
        match setting(word).filter(|setting| !setting.key.is_empty() && !setting.quoted_key) {
            Some(setting) => read_setting(&mut settings, &setting.key, &setting.value, rows, hits)?,
            None if word.eq_ignore_ascii_case("once") => settings.once = true,
            None => body.push(word),
        }
    }
    if settings.rows.is_empty() {
        return Err("The line ends before it begins: \"to\" is the first row that it leaves alone.".into());
    }
    if form == Form::Slices {
        let notes = slice_notes(columns, &name, &body)?;
        read_melody(columns, &name, &notes.iter().map(String::as_str).collect::<Vec<_>>(), &settings)
    } else if hits {
        read_hits(columns, &name, &body, &settings)
    } else if columns.is_value(&name) {
        read_values(columns, voice, &name, &body, &settings)
    } else {
        read_melody(columns, &name, &body, &settings)
    }
}

/// The words of a line for slices with the notes of the keys that the slices are on, which only the sampler knows.
fn slice_notes(columns: &mut Columns, name: &str, body: &[&str]) -> Result<Vec<String>, String> {
    let at = columns.find(name, &[])?;
    let track = &columns.pattern()?.tracks[at.0];
    let cut = "Cut its sample with sample_edit op=slice, then instrument_set layers=[{\"sample\": NAME, \"slices\": true}]";
    let instrument = columns.song.instruments.iter().find(|instrument| instrument.number == track.instrument);
    let machine = instrument.and_then(|instrument| columns.song.machine(instrument.machine)).ok_or_else(|| format!("{name} has no machine, and so no slices."))?;
    let label = machine_name(columns.song, machine.id);
    let state = sampler::read(machine)?;
    let layer = state.instrument.layers.iter().find(|layer| layer.slices.on);
    let slices = &layer.ok_or_else(|| format!("{label} plays no slices. {cut}."))?.slices;
    let (base, count) = (usize::from(slices.base_key), slices.markers.len());
    let note = |digits: &str| match digits.parse::<usize>() {
        Ok(number) if (1..=count).contains(&number) => Ok(Note::Key((base + number - 1) as u8).to_string()),
        _ if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) => Ok(digits.to_owned()),
        _ => Err(format!("{label} has the slices 1 to {count}, and no {}.", short(digits, 20))),
    };
    let word = |word: &&str| {
        let end = word.find(['/', '*']).unwrap_or(word.len());
        let notes = word[..end].split('+').map(note).collect::<Result<Vec<_>, _>>()?;
        Ok(notes.join("+") + &word[end..])
    };
    body.iter().map(word).collect()
}

/// The words that name the column: as many as make a name that is known.
fn split_name<'a>(columns: &Columns, all: &[&'a str], form: Form) -> Result<(String, Vec<&'a str>), String> {
    let example = match form {
        Form::Hits => "hits Drums:2 D-3 step=1  ....X.......X...",
        Form::Line => "line Bass step=2  D-3 . F-3 ===",
        Form::Slices => "slices Break step=2  1 2 3 4 1 1 7 8",
    };
    let Some(first) = all.first() else { return Err(format!("The line is empty. Write it like: {example}")) };
    // A word of signs alone (a rest, a note off, a bar line) is never part of a name: names are compared without them.
    let is_end = |word: &&str| {
        setting(word).is_some()
            || !word.contains(char::is_alphanumeric)
            || word.parse::<Note>().is_ok_and(|note| matches!(note, Note::Key(_)))
    };
    let end = all.iter().skip(1).position(is_end).map_or(all.len(), |at| at + 1).min(4);
    if !columns.is_value(first) {
        let longest = (2..=end).rev().map(|count| (all[..count].join(" "), count)).find(|(name, _)| columns.knows(name));
        if let Some((name, count)) = longest {
            return Ok((name, all[count..].to_vec()));
        }
    }
    Ok(((*first).to_owned(), all[1..].to_vec()))
}

fn read_setting(settings: &mut Settings, key: &str, value: &str, rows: u32, hits: bool) -> Result<(), String> {
    let volume = |text: &str| {
        let digits = text.strip_prefix('v').unwrap_or(text);
        hex(digits).filter(|&value| value <= 0x7F && digits.len() <= 2).map(|value| value as u8)
    };
    match key.to_lowercase().as_str() {
        "step" => settings.step = read_step(value)?,
        "at" | "from" => settings.rows.start = read_row(value, rows)?,
        // One behind the last row is where a pattern ends.
        "to" => settings.rows.end = if hex(value) == Some(rows) { rows } else { read_row(value, rows)? },
        "vol" | "volume" => settings.volume = Some(volume(value).ok_or("the volume is two hex digits, 00 to 7F")?),
        "ins" | "instrument" => settings.instrument = super::units::read_instrument(value)?,
        "gate" if !hits => {
            let gate = parse_number(value).filter(|&gate| gate > 0.0);
            settings.gate = Some(gate.ok_or("gate is how many rows a note sounds before it is released, like 1 or 2.5")?);
        }
        _ => {
            let mut letters = key.chars();
            match (letters.next(), letters.next()) {
                (Some(mark), None) if hits && mark.is_alphabetic() => _ = settings.marks.insert(mark, read_mark(value)?),
                _ => {
                    let more = if hits { "R=D-3/60/Q82 gives the mark R a meaning" } else { "gate=1 releases every note after a row" };
                    let known = "step=2 (rows for each), at=10 and to=20 (hex rows), once, vol=60, ins=02";
                    return Err(format!("\"{}\" is not a setting here. There are {known}; {more}.", short(key, 30)));
                }
            }
        }
    }
    Ok(())
}

/// `D-3/60/Q82`: note, volume and effects in one word, all of them optional.
fn read_mark(text: &str) -> Result<NoteCell, String> {
    let mut cell = NoteCell::default();
    let mut effects = 0;
    for part in text.split('/').filter(|part| !part.is_empty()) {
        let digits = part.strip_prefix('v').unwrap_or(part);
        if let Some(value) = hex(digits).filter(|_| digits.len() <= 2) {
            cell.volume = Some(u8::try_from(value).ok().filter(|&value| value <= 0x7F).ok_or("the volume goes from 00 to 7F")?);
        } else if let Ok(fx) = part.parse::<Fx>() {
            if effects == 2 {
                return Err(format!("\"{}\" has more than two effects.", short(text, 40)));
            }
            cell.fx[effects] = fx;
            effects += 1;
        } else {
            match part.parse::<Note>() {
                Ok(note) if cell.note == Note::Empty => cell.note = note,
                _ => return Err(format!("\"{}\" is not understood: write NOTE/VOLUME/EFFECT, like D-3/60/Q82.", short(text, 40))),
            }
        }
    }
    Ok(cell)
}

const LOUD: u8 = 0x7F;

fn read_hits(columns: &mut Columns, name: &str, body: &[&str], settings: &Settings) -> Result<Strokes, String> {
    let has_note = body.first().is_some_and(|word| word.parse::<Note>().is_ok_and(|note| matches!(note, Note::Key(_))) || word.contains('/'));
    let mut base = if has_note { read_mark(body[0])? } else { NoteCell::default() };
    let mut marks = &body[usize::from(has_note)..];
    // The instrument right behind the note, as in a cell.
    if let Some(number) = marks.first().filter(|word| has_note && word.len() == 2).and_then(|word| hex(word)) {
        base.instrument = number as u8;
        marks = &marks[1..];
    }
    if settings.instrument != 0 {
        base.instrument = settings.instrument;
    }
    let full = settings.volume.or(base.volume).unwrap_or(LOUD);
    let mut events = Vec::new();
    for mark in marks.iter().flat_map(|word| word.chars()).filter(|&c| c != '|') {
        let hit = |share: f64| Some(NoteCell { volume: Some((f64::from(full) * share).round() as u8), ..base });
        let what = match mark {
            mark if settings.marks.contains_key(&mark) => {
                let own = settings.marks[&mark];
                let note = if own.note == Note::Empty { base.note } else { own.note };
                let fx = if own.fx == [Fx::default(); 2] { base.fx } else { own.fx };
                Some(NoteCell { note, volume: own.volume.or(Some(full)), fx, ..base })
            }
            '.' | '_' => None,
            'X' => hit(1.0),
            'x' => hit(0.75),
            'o' => hit(0.31),
            '1'..='9' => hit(f64::from(mark as u8 - b'0') / 10.0),
            '-' | '=' => Some(NoteCell { note: Note::Off, ..NoteCell::default() }),
            '^' => Some(NoteCell { note: Note::Cut, ..NoteCell::default() }),
            other => {
                return Err(format!(
                    "\"{other}\" is not a mark: X loud, x less, o ghost, 1 to 9 tenths, . nothing, - note off, ^ cut. \
                     To give a letter a meaning write it before the marks, like R=D-3/60/Q82."
                ))
            }
        };
        if what.is_some_and(|cell| cell.note == Note::Empty) {
            return Err("There is no note for these marks. Write it before them: hits Drums:2 D-3  ....X...".into());
        }
        events.push(Event { at: events.len() as f64, what });
    }
    if events.is_empty() {
        return Err("There are no marks. Write one for every step: hits Drums:2 D-3 step=1  ....X.......X...".into());
    }
    let length = events.len() as f64;
    let at = columns.find(name, &[])?;
    let mut strokes = Strokes { places: vec![(at, settings.rows.clone())], ..Strokes::default() };
    place(&events, length, settings, |row, delay, cell| {
        strokes.cells.extend(cell.map(|cell| (at, row, Stroke::Note(NoteCell { delay, ..cell }))));
        cell.is_some()
    })?;
    Ok(strokes)
}

/// Every event at its row, again and again until the rows are full. A place between rows becomes a delay. `put` gets the
/// row, the delay and the event, and answers whether it wrote something.
fn place<T>(events: &[Event<T>], length: f64, settings: &Settings, mut put: impl FnMut(u32, u8, &T) -> bool) -> Result<(), String> {
    let (start, end) = (f64::from(settings.rows.start), settings.rows.end);
    let mut last_row = None;
    let mut round = 0.0;
    loop {
        let offset = round * length * settings.step;
        for event in events {
            let at = start + offset + event.at * settings.step;
            let (mut row, mut delay) = ((at + 1e-6).floor(), 0.0);
            if at > row {
                delay = ((at - row) * 256.0).round();
            }
            if delay >= 256.0 {
                (row, delay) = (row + 1.0, 0.0);
            }
            if row >= f64::from(end) {
                return Ok(());
            }
            if !put(row as u32, delay as u8, &event.what) {
                continue;
            }
            if last_row.replace(row) == Some(row) {
                return Err("Two steps fall on the same row: a pattern with more rows in a beat (lpb) has room for them, or the \
                            retrigger effect Qxy within one row."
                    .into());
            }
        }
        if settings.once {
            return Ok(());
        }
        round += 1.0;
    }
}

/// `*3` behind a word: it lasts three steps.
fn split_length(word: &str) -> Result<(&str, f64), String> {
    let Some((what, count)) = word.rsplit_once('*') else { return Ok((word, 1.0)) };
    let length = parse_number(count).filter(|length| (0.01..=65536.0).contains(length));
    Ok((what, length.ok_or_else(|| format!("\"{}\": behind the * stands for how many steps it lasts, like D-3*4.", short(word, 40)))?))
}

/// The words of a line, with those that `x4` repeats.
fn steps<'a>(body: &[&'a str]) -> Result<Vec<&'a str>, String> {
    const MOST: usize = 65_536;
    let mut all: Vec<&str> = Vec::new();
    for word in body.iter().filter(|word| **word != "|") {
        let times = word.strip_prefix(['x', 'X']).filter(|digits| !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()));
        let Some(times) = times else {
            all.push(word);
            continue;
        };
        let last = *all.last().ok_or_else(|| format!("\"{word}\" repeats the word before it, and there is none."))?;
        let times = times.parse::<usize>().ok().filter(|times| (1..=MOST).contains(times) && all.len() + times <= MOST);
        let times = times.ok_or_else(|| format!("\"{}\" are too many.", short(word, 20)))?;
        all.extend(std::iter::repeat_n(last, times - 1));
    }
    Ok(all)
}

/// What a word of a melody does.
enum Tone {
    Hold,
    /// With `+`: in all columns to the right too.
    Stop(Note, bool),
    /// The notes with what they have in common.
    Chord(Vec<Note>, NoteCell),
}

fn read_tone(word: &str) -> Result<Tone, String> {
    let only = |sign: char| !word.is_empty() && word.chars().all(|c| c == sign);
    if only('.') || only('_') {
        return Ok(Tone::Hold);
    }
    let (end, is_all) = word.strip_suffix('+').map_or((word, false), |end| (end, true));
    if !end.is_empty() && end.chars().all(|c| c == '-') {
        return Ok(Tone::Stop(Note::Off, is_all));
    }
    if let (true, Ok(note @ (Note::Off | Note::Cut | Note::Fade))) = (is_all, end.parse()) {
        return Ok(Tone::Stop(note, true));
    }
    let (notes, rest) = word.split_once('/').unwrap_or((word, ""));
    let notes = notes.trim_start_matches('[').trim_end_matches(']').split('+').map(|note| note.trim().parse::<Note>());
    let notes = notes.collect::<Result<Vec<_>, _>>()?;
    match notes[..] {
        [Note::Off | Note::Cut | Note::Fade] => return Ok(Tone::Stop(notes[0], false)),
        [first, .., last] if !matches!(first, Note::Key(_)) && first == last => {
            return Err(format!("\"{}\": one {first} releases the whole chord, so write it alone.", short(word, 40)));
        }
        _ if notes.iter().any(|note| !matches!(note, Note::Key(_))) => {
            return Err(format!("\"{}\" is not a chord: write notes with + between them, like C-5+E-5+G-5.", short(word, 40)));
        }
        _ => {}
    }
    if notes.len() > MOST_VOICES {
        return Err(format!("A chord has at most {MOST_VOICES} notes."));
    }
    let common = read_mark(rest)?;
    if common.note != Note::Empty {
        return Err(format!("\"{}\": behind the / stand a volume and effects, like D-3/60/G20.", short(word, 40)));
    }
    Ok(Tone::Chord(notes, common))
}

fn read_melody(columns: &mut Columns, name: &str, body: &[&str], settings: &Settings) -> Result<Strokes, String> {
    let mut events = Vec::new();
    let mut lost: Vec<String> = Vec::new();
    let mut at = 0.0;
    for word in steps(body)? {
        let (what, length) = split_length(word)?;
        let tone = read_tone(what)?;
        if let (Tone::Stop(note, _), Some((_, rest))) = (&tone, what.split_once('/')) {
            let text = format!(
                "\"{}\" in line {name}: a note-off has no volume and no effects here, so \"/{}\" was left out. A note-off between two \
                 rows is made by the length of the word before it: D-3*1.5 {note}*.5",
                short(what, 20), short(rest, 20)
            );
            if !lost.contains(&text) {
                lost.push(text);
            }
        }
        events.push(Event { at, what: tone });
        at += length;
    }
    if events.is_empty() {
        return Err("There are no notes. Write a word for every step: line Bass step=2  D-3*3 F-3 === .".into());
    }
    let chords = events.iter().map(|event| if let Tone::Chord(notes, _) = &event.what { notes.len() } else { 1 }).max().unwrap_or(1);
    let first = columns.find(name, &[])?;
    let ends_all = events.iter().any(|event| matches!(event.what, Tone::Stop(_, true)));
    let width = if ends_all { chords.max(to_the_right(columns, first)?) } else { chords };
    let places = side_by_side(columns, first, width)?;
    let mut strokes = Strokes { places: places.iter().map(|&place| (place, settings.rows.clone())).collect(), lost, ..Strokes::default() };
    let mut ends = Ends { width, ..Ends::default() };
    let mut is_fresh = true;
    let mut sounding = vec![false; width];
    // When the gate lets a note go: its row, the time of the release, the voice.
    let mut releases: Vec<(u32, f64, usize)> = Vec::new();
    let mut starts: Vec<Vec<u32>> = vec![Vec::new(); width];
    let stop = |note: Note, delay: u8| Stroke::Note(NoteCell { note, delay, ..NoteCell::default() });
    place(&events, at, settings, |row, delay, tone| match tone {
        Tone::Hold => false,
        Tone::Stop(note, is_all) => {
            if *is_all {
                ends.all.push((row, NoteCell { note: *note, delay, ..NoteCell::default() }));
            } else if is_fresh {
                ends.first = Some((row, First::Off));
            }
            is_fresh = false;
            for voice in 0..width {
                if std::mem::take(&mut sounding[voice]) || voice == 0 || *is_all {
                    strokes.cells.push((places[voice], row, stop(*note, delay)));
                    starts[voice].push(row);
                }
            }
            true
        }
        Tone::Chord(notes, common) => {
            if std::mem::take(&mut is_fresh) {
                ends.first = Some((row, First::Notes));
            }
            for voice in 0..width {
                match notes.get(voice) {
                    Some(&note) => {
                        let volume = common.volume.or(settings.volume);
                        let cell = NoteCell { note, volume, instrument: settings.instrument, delay, ..*common };
                        strokes.cells.push((places[voice], row, Stroke::Note(cell)));
                        sounding[voice] = true;
                        let begin = f64::from(row) + f64::from(delay) / 256.0;
                        releases.extend(settings.gate.map(|gate| (row, begin + gate, voice)));
                    }
                    // A smaller chord ends the voices that it does not have.
                    None if std::mem::take(&mut sounding[voice]) => strokes.cells.push((places[voice], row, stop(Note::Off, delay))),
                    None => continue,
                }
                starts[voice].push(row);
            }
            true
        }
    })?;
    for (begin, at, voice) in releases {
        let (row, delay) = (at.floor() as u32, ((at - at.floor()) * 256.0) as u8);
        // What came in the meantime has ended the note already, and is not to be let go in its place.
        let ended = starts[voice].iter().any(|start| (begin + 1..=row).contains(start));
        if row > begin && row < settings.rows.end && !ended {
            strokes.cells.push((places[voice], row, stop(Note::Off, delay)));
        }
    }
    strokes.ends = Some((first, ends));
    Ok(strokes)
}

/// How many note columns the track has from this one on.
fn to_the_right(columns: &Columns, first: At) -> Result<usize, String> {
    Ok(voices(&columns.pattern()?.tracks[first.0]).iter().filter(|&&column| column >= first.1).count())
}

/// The note column and those behind it in its track, which are made if they are missing.
fn side_by_side(columns: &mut Columns, first: At, width: usize) -> Result<Vec<At>, String> {
    let pattern = columns.pattern()?;
    let start = voices(&pattern.tracks[first.0]).iter().position(|&column| column == first.1).unwrap_or(0);
    let track = track_name(pattern, first.0);
    (start..start + width).map(|voice| if voice == start { Ok(first) } else { columns.find(&format!("{track}:{}", voice + 1), &[]) }).collect()
}

fn read_values(columns: &mut Columns, voice: &mut dyn Voice, name: &str, body: &[&str], settings: &Settings) -> Result<Strokes, String> {
    let at = columns.find(name, &[])?;
    let target = match columns.pattern()?.column(at.0, at.1)? {
        Column::Param(param) => param.target,
        Column::Notes(_) => return Err("this column holds notes".into()),
    };
    let mut scale = Scale::new(columns.song, voice, target)?;
    let mut events = Vec::new();
    let mut time = 0.0;
    for word in steps(body)? {
        let (what, length) = split_length(word)?;
        let cell = Some(what).filter(|what| !what.chars().all(|c| c == '.' || c == '_'));
        let cell = cell.map(|what| read_value(&mut scale, what)).transpose()?;
        events.push(Event { at: time, what: cell });
        time += length;
    }
    if events.is_empty() {
        return Err("There are no values. Write a word for every step: line Bass.Cutoff step=4  20%~ 80%~".into());
    }
    let mut strokes = Strokes { places: vec![(at, settings.rows.clone())], ..Strokes::default() };
    place(&events, time, settings, |row, _, cell| {
        strokes.cells.extend(cell.map(|cell| (at, row, Stroke::Value(cell))));
        cell.is_some()
    })?;
    Ok(strokes)
}
