//! Which columns of a pattern a text means, and the names it gives them.
//!
//! * `Drums` is the first note column of the track Drums, `Drums:2` its second; `Drums (01)` also names the
//!   instrument of notes that name none.
//! * `Bass.Cutoff` is a column of values for that parameter, `Bass.Cutoff:4` one with four digits.
//! * `Perc > Room.Mix` is a column of values in the track Perc. Without the track it is the one that stands there, or
//!   goes to the track of its machine.
//! * `#3` is the third track, where its name does not tell it from the others.

use super::find::{self, instrument_of, machine_name, target, target_name};
use super::names::{cut, find_outside, loose, quote, short, unknown, unquote};
use super::units::read_instrument;
use hum_song::{Column, ColumnSpec, MachineId, ParamTarget, Pattern, PatternId, Song, Track, TrackSpec};

/// The place of a column: track and column, both from 0.
pub type At = (usize, usize);

/// More note columns side by side than this are a slip.
const MOST_VOICES: usize = 32;

pub fn track_name(pattern: &Pattern, index: usize) -> String {
    let name = pattern.tracks.get(index).map_or("", |track| &track.name);
    let same = pattern.tracks.iter().filter(|track| track.name.eq_ignore_ascii_case(name)).count();
    if same == 1 && !name.trim().is_empty() {
        quote(name)
    } else {
        format!("#{}", index + 1)
    }
}

fn find_track(pattern: &Pattern, raw: &str) -> Option<usize> {
    let name = unquote(raw);
    let by_number = raw.trim().strip_prefix('#').and_then(|number| number.parse::<usize>().ok());
    let by = |is_it: &dyn Fn(&str) -> bool| pattern.tracks.iter().position(|track| is_it(&track.name));
    by(&|track| track == name)
        .or_else(|| by(&|track| track.eq_ignore_ascii_case(&name)))
        .or_else(|| by(&|track| !loose(&name).is_empty() && loose(track) == loose(&name)))
        .or_else(|| by_number.filter(|number| (1..=pattern.tracks.len()).contains(number)).map(|number| number - 1))
}

/// The note columns of a track, as places.
pub fn voices(track: &Track) -> Vec<usize> {
    let notes = track.columns.iter().enumerate().filter(|(_, column)| matches!(column, Column::Notes(_)));
    notes.map(|(index, _)| index).collect()
}

/// `(01)` at the end of a name.
fn split_instrument(raw: &str) -> Result<(&str, Option<u8>), String> {
    let Some(rest) = raw.trim().strip_suffix(')') else { return Ok((raw.trim(), None)) };
    match rest.rfind('(') {
        Some(at) if find_outside(&rest[at..], "(") == Some(0) => {
            let number = read_instrument(&rest[at + 1..])?;
            Ok((rest[..at].trim(), Some(number)))
        }
        _ => Ok((raw.trim(), None)),
    }
}

/// `Drums:2`, or `Drums 2` where no track or machine is called that.
fn split_voice(raw: &str) -> Option<(&str, usize)> {
    let (name, number) = match cut(raw, ":") {
        Some(sides) => sides,
        None => raw.trim_end_matches(|c: char| c.is_ascii_digit()).strip_suffix(' ').map(|name| (name, &raw[name.len() + 1..]))?,
    };
    number.trim().parse::<usize>().ok().filter(|number| (1..=MOST_VOICES).contains(number)).map(|number| (name.trim(), number))
}

/// What a name in a head means, before anything is made.
enum Meaning {
    /// `track` if one was named, `digits` too.
    Value { track: Option<String>, target: ParamTarget, digits: Option<u8> },
    /// `voice` from 1, if it was named.
    Notes { track: String, voice: Option<usize>, instrument: Option<u8> },
}

fn value_of(song: &Song, raw: &str) -> Result<(ParamTarget, Option<u8>), String> {
    let digits = [(":4", 4), (":2", 2)].into_iter().find_map(|(sign, digits)| Some((raw.strip_suffix(sign)?, digits)));
    if let Some((name, digits)) = digits {
        if let Ok(target) = target(song, name) {
            return Ok((target, Some(digits)));
        }
    }
    target(song, raw).map(|target| (target, None))
}

fn meaning(song: &Song, pattern: &Pattern, raw: &str) -> Result<Meaning, String> {
    if raw.trim().is_empty() {
        return Err("There is an empty name in the head: name every column, like: row: Drums | Drums:2 | Bass.Cutoff".into());
    }
    if let Some((track, value)) = cut(raw, ">") {
        let (target, digits) = value_of(song, value)?;
        return Ok(Meaning::Value { track: Some(track.to_owned()), target, digits });
    }
    let (name, instrument) = split_instrument(raw)?;
    let notes = |track: &str, voice| Ok(Meaning::Notes { track: track.to_owned(), voice, instrument });
    let is_known = |name: &str| {
        find_track(pattern, name).is_some() || find::machine(song, name).is_ok() || instrument_named(song, name).is_some()
    };
    if is_known(name) {
        return notes(name, None);
    }
    let value = value_of(song, name);
    if let Ok((target, digits)) = value {
        return Ok(Meaning::Value { track: None, target, digits });
    }
    if let Some((track, voice)) = split_voice(name).filter(|(track, _)| is_known(track) || instrument.is_some()) {
        return notes(track, Some(voice));
    }
    if instrument.is_some() {
        return notes(name, None);
    }
    if find_outside(name, ".").is_some() {
        return Err(value.err().unwrap_or_default());
    }
    let mut names: Vec<_> = (0..pattern.tracks.len()).map(|index| track_name(pattern, index)).collect();
    let machines: Vec<_> = song.machines.iter().map(|machine| machine_name(song, machine.id)).filter(|name| !names.contains(name)).collect();
    names.extend(machines);
    let text = unknown("track or machine", &unquote(name), &names).replace("track or machines", "tracks and machines");
    Err(format!("{text} For a new track with a name of its own give its instrument: {} (01).", quote(&unquote(name))))
}

fn instrument_named(song: &Song, raw: &str) -> Option<u8> {
    let name = unquote(raw);
    song.instruments.iter().find(|instrument| instrument.name.eq_ignore_ascii_case(&name)).map(|instrument| instrument.number)
}

/// The first track that stands for a machine: by its name or by its instrument.
fn home(song: &Song, tracks: &[Track], machine: MachineId) -> Option<usize> {
    let name = song.machine(machine).map_or("", |machine| &machine.name);
    let plays = |track: &Track| song.instrument(track.instrument).is_some_and(|instrument| instrument.machine == machine);
    tracks.iter().position(|track| track.name == name || plays(track))
}

/// Finds the columns that a text names in one pattern, and makes those that are missing.
pub struct Columns<'a> {
    pub song: &'a mut Song,
    pub pattern: PatternId,
    /// What was made, in words.
    pub made: Vec<String>,
    /// Columns of values that were made without a word about their digits.
    pub open_digits: Vec<At>,
}

impl<'a> Columns<'a> {
    pub fn new(song: &'a mut Song, pattern: PatternId) -> Self {
        Self { song, pattern, made: Vec::new(), open_digits: Vec::new() }
    }

    pub fn pattern(&self) -> Result<&Pattern, String> {
        self.song.pattern(self.pattern).ok_or_else(|| "the pattern is gone".to_owned())
    }

    /// Whether [`find`](Self::find) would know what this means.
    pub fn knows(&self, raw: &str) -> bool {
        self.pattern().is_ok_and(|pattern| meaning(self.song, pattern, raw).is_ok())
    }

    pub fn is_value(&self, raw: &str) -> bool {
        self.pattern().is_ok_and(|pattern| matches!(meaning(self.song, pattern, raw), Ok(Meaning::Value { .. })))
    }

    /// The column of a name. `used` are those that the same head named before: a name that comes again means the next
    /// one.
    pub fn find(&mut self, raw: &str, used: &[At]) -> Result<At, String> {
        let meaning = meaning(self.song, self.pattern()?, raw)?;
        let at = match meaning {
            Meaning::Value { track, target, digits } => self.value(track, target, digits, used)?,
            Meaning::Notes { track, voice, instrument } => self.notes(&track, voice, instrument, used)?,
        };
        if used.contains(&at) {
            return Err(format!("The column \"{}\" is named twice.", short(raw, 60)));
        }
        Ok(at)
    }

    fn value(&mut self, track: Option<String>, target: ParamTarget, digits: Option<u8>, used: &[At]) -> Result<At, String> {
        let track = track.map(|name| self.track(&name, None)).transpose()?;
        let pattern = self.pattern()?;
        let is_it = |&(t, c): &At| {
            matches!(&pattern.tracks[t].columns[c], Column::Param(param) if param.target == target) && track.is_none_or(|track| track == t)
        };
        let there = pattern.places().into_iter().filter(is_it).find(|at| !used.contains(at));
        let at = match there {
            Some(at) => at,
            None => {
                let track = match track.or_else(|| home(self.song, &pattern.tracks, target.machine)) {
                    Some(track) => track,
                    None => self.add_track(&self.song.machine(target.machine).map_or(String::new(), |m| m.name.clone()), 0)?,
                };
                self.made.push(target_name(self.song, target));
                let at = self.add_column(track, ColumnSpec::Param { target, digits: digits.unwrap_or(2) })?;
                self.open_digits.extend(digits.is_none().then_some(at));
                at
            }
        };
        if let (Some(digits), Some(pattern)) = (digits, self.song.pattern_mut(self.pattern)) {
            if let Some(Column::Param(param)) = pattern.tracks[at.0].columns.get_mut(at.1) {
                param.digits = digits;
            }
        }
        Ok(at)
    }

    fn notes(&mut self, name: &str, voice: Option<usize>, instrument: Option<u8>, used: &[At]) -> Result<At, String> {
        let track = self.track(name, instrument)?;
        if instrument.is_none() {
            self.give_instrument(track)?;
        }
        loop {
            let voices = voices(&self.pattern()?.tracks[track]);
            let wanted = match voice {
                Some(voice) => voices.get(voice - 1),
                None => voices.iter().find(|&&column| !used.contains(&(track, column))),
            };
            if let Some(&column) = wanted {
                return Ok((track, column));
            }
            if voices.len() >= MOST_VOICES {
                return Err(format!("A track has at most {MOST_VOICES} note columns."));
            }
            if !voices.is_empty() {
                self.made.push(format!("{}:{}", track_name(self.pattern()?, track), voices.len() + 1));
            }
            self.add_column(track, ColumnSpec::Notes)?;
        }
    }

    /// The track of that name. A machine's or an instrument's name makes one that plays it.
    pub fn track(&mut self, raw: &str, instrument: Option<u8>) -> Result<usize, String> {
        if let Some(index) = find_track(self.pattern()?, raw) {
            let pattern = self.song.pattern_mut(self.pattern).ok_or("the pattern is gone")?;
            if let Some(number) = instrument.filter(|&number| number != pattern.tracks[index].instrument) {
                pattern.tracks[index].instrument = number;
            }
            return Ok(index);
        }
        let machine = find::machine(self.song, raw).ok();
        let name = match machine.and_then(|id| self.song.machine(id)) {
            Some(machine) => machine.name.clone(),
            None => unquote(raw),
        };
        let number = match (instrument, machine) {
            (Some(number), _) => number,
            (None, Some(machine)) => self.number_for(machine)?,
            (None, None) => match instrument_named(self.song, raw) {
                Some(number) => number,
                None => return Err(format!("There is no track \"{}\" in the pattern.", short(&name, 60))),
            },
        };
        self.add_track(&name, number)
    }

    /// A track that a column of values made plays nothing yet. With its first notes it plays the machine it is named after.
    fn give_instrument(&mut self, track: usize) -> Result<(), String> {
        let (name, plays) = {
            let track = &self.pattern()?.tracks[track];
            (quote(&track.name), track.instrument != 0 || !voices(track).is_empty())
        };
        let machine = if plays { None } else { find::machine(self.song, &name).ok() };
        let Some(machine) = machine else { return Ok(()) };
        let number = self.number_for(machine)?;
        self.song.pattern_mut(self.pattern).ok_or("the pattern is gone")?.tracks[track].instrument = number;
        Ok(())
    }

    fn number_for(&mut self, machine: MachineId) -> Result<u8, String> {
        if let Some(number) = instrument_of(self.song, machine) {
            return Ok(number);
        }
        let takes_notes = self.song.machine(machine).is_some_and(|machine| !machine.ports.note_in.is_empty());
        if !takes_notes {
            let name = machine_name(self.song, machine);
            return Err(format!("{name} takes no notes. For a column of values name one of its parameters: {name}.Parameter."));
        }
        Ok(self.song.add_instrument(machine, None, "")?)
    }

    pub fn add_track(&mut self, name: &str, instrument: u8) -> Result<usize, String> {
        let index = self.pattern()?.tracks.len();
        let spec = TrackSpec { name: name.to_owned(), instrument, columns: Vec::new() };
        self.song.add_track(self.pattern, index, &spec)?;
        self.made.push(format!("track {}", track_name(self.pattern()?, index)));
        Ok(index)
    }

    fn add_column(&mut self, track: usize, spec: ColumnSpec) -> Result<At, String> {
        let index = self.pattern()?.tracks[track].columns.len();
        self.song.add_column(self.pattern, track, index, spec)?;
        Ok((track, index))
    }
}

/// The existing columns that a name stands for: a track or a machine for all of its columns.
pub fn select(song: &Song, pattern: &Pattern, raw: &str) -> Result<Vec<At>, String> {
    let all = pattern.places();
    let of_track = |track: usize| all.iter().copied().filter(|at| at.0 == track).collect::<Vec<_>>();
    let found = match meaning(song, pattern, raw)? {
        Meaning::Value { track, target, .. } => {
            let track = track.and_then(|name| find_track(pattern, &name));
            let is_it = |&(t, c): &At| {
                matches!(&pattern.tracks[t].columns[c], Column::Param(p) if p.target == target) && track.is_none_or(|track| track == t)
            };
            all.iter().copied().filter(is_it).collect()
        }
        Meaning::Notes { track, voice, .. } => match (find_track(pattern, &track), voice) {
            (Some(track), None) => of_track(track),
            (Some(track), Some(voice)) => voices(&pattern.tracks[track]).get(voice - 1).map(|&column| (track, column)).into_iter().collect(),
            (None, _) => {
                let machine = find::machine(song, &track).ok();
                let plays = |t: usize| {
                    let instrument = song.instrument(pattern.tracks[t].instrument);
                    machine.is_some() && instrument.map(|instrument| instrument.machine) == machine
                };
                all.iter().copied().filter(|&(t, _)| plays(t)).collect()
            }
        },
    };
    if found.is_empty() {
        let names = heads(song, pattern, &all, true);
        return Err(format!("The pattern has no column \"{}\". Its columns are: {}.", short(raw, 60), names.join(" | ")));
    }
    Ok(found)
}

/// Two digits stand for the same two twice; a new column with other values gets four.
pub fn needs_four_digits(column: &Column) -> bool {
    let Column::Param(param) = column else { return false };
    param.cells.iter().filter_map(|cell| cell.value).any(|value| value >> 8 != value & 0xFF)
}

/// Whether the head alone cannot say what the tracks are: then each has a line of its own before it.
pub fn needs_track_lines(pattern: &Pattern) -> bool {
    let is_plain = |(index, track): (usize, &Track)| {
        let starts_well = match track.columns.first() {
            Some(Column::Notes(_)) => true,
            Some(Column::Param(_)) => track.instrument == 0,
            None => false,
        };
        starts_well && !track.muted && !track.collapsed && !track_name(pattern, index).starts_with('#')
    };
    !pattern.tracks.iter().enumerate().all(is_plain)
}

/// Names for columns that lead back to them, also when the pattern is made anew from the text. `known` says that the
/// tracks are there already.
pub fn heads(song: &Song, pattern: &Pattern, places: &[At], known: bool) -> Vec<String> {
    let mut used: Vec<At> = Vec::new();
    let mut names = Vec::new();
    for &(t, c) in places {
        let track = &pattern.tracks[t];
        names.push(match &track.columns[c] {
            Column::Notes(_) => match voices(track).iter().position(|&column| column == c) {
                Some(0) | None => format!("{} ({:02X})", track_name(pattern, t), track.instrument),
                Some(voice) => format!("{}:{}", track_name(pattern, t), voice + 1),
            },
            Column::Param(param) => {
                let seen = if known { pattern.tracks.len() } else { used.iter().map(|at| at.0 + 1).max().unwrap_or(0) };
                let is_same = |&(t, c): &At| matches!(&pattern.tracks[t].columns[c], Column::Param(p) if p.target == param.target);
                let is_next = pattern.places().into_iter().filter(is_same).find(|at| !used.contains(at)) == Some((t, c));
                let name = song.machine(param.target.machine).map_or("", |machine| &machine.name);
                let is_home = match home(song, &pattern.tracks[..seen], param.target.machine) {
                    Some(home) => home == t,
                    None => !known && t == seen && c == 0 && track.name == name && track.instrument == 0,
                };
                let digits = match param.digits {
                    4 if needs_four_digits(&track.columns[c]) => "",
                    4 => ":4",
                    _ if needs_four_digits(&track.columns[c]) => ":2",
                    _ => "",
                };
                let target = target_name(song, param.target);
                if is_next && is_home { format!("{target}{digits}") } else { format!("{} > {target}{digits}", track_name(pattern, t)) }
            }
        });
        used.push((t, c));
    }
    names
}
