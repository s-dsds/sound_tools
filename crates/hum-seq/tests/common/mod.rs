//! A small song to play, a short way to write cells, and a sink that writes down what comes.
//!
//! At 125 quarter notes per minute, 48 kHz, 4 rows a beat and 6 ticks a row, a tick has 960 frames, a row 5760 and a
//! beat 23040.
#![allow(dead_code)]

pub mod big;

use hum_seq::{Event, EventKind, Expression, Plan, Player, Sink, Transport};
use hum_song::*;
use std::sync::Arc;

pub const RATE: f64 = 48_000.0;
pub const TICK: i64 = 960;
pub const ROW: i64 = 5_760;
pub const BEAT: i64 = 23_040;

/// The two instruments' machines, and a box of knobs.
pub const LEAD: MachineId = MachineId(1);
pub const BASS: MachineId = MachineId(2);
pub const KNOBS: MachineId = MachineId(3);
pub const MASTER: MachineId = MachineId(0);
/// Parameters of the lead and the bass. The first goes from 0 to 1, the second from 100 to 200, the third is whole
/// numbers from 0 to 10.
pub const CUTOFF: u32 = 10;
pub const WIDTH: u32 = 11;
pub const MODE: u32 = 12;
pub const OFFSET: u32 = 13;
pub const FREE: u32 = 14;

pub fn at(machine: MachineId, param: u32) -> ParamTarget {
    ParamTarget { machine, param }
}

fn param(id: u32, min: f64, max: f64, stepped: bool) -> Param {
    let (name, module) = (format!("p{id}"), String::new());
    Param { id, name, module, min, max, default: min, value: min, stepped, hidden: false, automatable: true }
}

fn machine(id: MachineId, kind: MachineKind, params: Vec<Param>) -> Arc<Machine> {
    let (name, ports) = (format!("m{}", id.0), Ports::default());
    Arc::new(Machine { id, name, kind, place: (0, 0), muted: false, bypassed: false, solo: false, ports, params, state: None })
}

/// Instrument 1 is the lead, 2 the bass an octave up. No patterns, no lanes.
pub fn song() -> Song {
    let mut song = Song::new();
    for id in [LEAD, BASS] {
        let plugin = PluginRef { format: "clap".into(), id: "x".into(), name: "x".into(), path: String::new() };
        let params = vec![
            param(CUTOFF, 0.0, 1.0, false),
            param(WIDTH, 100.0, 200.0, false),
            param(MODE, 0.0, 10.0, true),
            param(OFFSET, 0.0, 1.0, false),
            param(FREE, 0.0, 127.0, false),
        ];
        song.machines.push(machine(id, MachineKind::Plugin(plugin), params));
    }
    let knobs = (0..12).map(|id| param(id, 0.0, 1.0, false)).collect();
    song.machines.push(machine(KNOBS, MachineKind::Macro, knobs));
    for (number, machine, transpose) in [(1, LEAD, 0), (2, BASS, 12)] {
        let z_param = Some(at(machine, FREE));
        song.instruments.push(Instrument { number, name: String::new(), machine, transpose, offset_param: Some(OFFSET), z_param });
    }
    song.next_id = 100;
    song
}

/// One cell from words: a note (`C-5`, `F#4`, `===`, `^^^`, `~~~`), `i2` instrument, `v40` volume, `p20` pan, `d80` delay,
/// and up to two commands (`D04`).
pub fn cell(text: &str) -> NoteCell {
    let mut cell = NoteCell::default();
    let mut effects = 0;
    for word in text.split_whitespace() {
        let hex = |digits: &str| u8::from_str_radix(digits, 16).unwrap_or_else(|_| panic!("{word}"));
        match (word, &word[..1], &word[1..]) {
            ("===", _, _) => cell.note = Note::Off,
            ("^^^", _, _) => cell.note = Note::Cut,
            ("~~~", _, _) => cell.note = Note::Fade,
            (_, "i", rest) => cell.instrument = hex(rest),
            (_, "v", rest) => cell.volume = Some(hex(rest)),
            (_, "p", rest) => cell.pan = Some(hex(rest)),
            (_, "d", rest) => cell.delay = hex(rest),
            (_, letter, rest) if rest.starts_with(['-', '#']) => {
                let key = "C D EF G A B".find(letter).unwrap() as u8 + u8::from(rest.starts_with('#'));
                cell.note = Note::Key(key + 12 * rest[1..].parse::<u8>().unwrap());
            }
            (_, letter, rest) => {
                cell.fx[effects] = Fx { command: letter.as_bytes()[0], value: hex(rest) };
                effects += 1;
            }
        }
    }
    cell
}

/// A note column with the cells that are given and empty ones between.
pub fn notes(rows: u32, given: &[(usize, &str)]) -> Column {
    let mut cells = vec![NoteCell::default(); rows as usize];
    for (row, text) in given {
        cells[*row] = cell(text);
    }
    Column::Notes(NoteColumn { cells, shown: Shown::default() })
}

/// A parameter column: row, value, glide.
pub fn values(target: ParamTarget, rows: u32, given: &[(usize, u16, bool)]) -> Column {
    let mut cells = vec![ParamCell::default(); rows as usize];
    for &(row, value, glide) in given {
        cells[row] = ParamCell { value: Some(value), glide };
    }
    Column::Param(ParamColumn { target, cells, digits: 4 })
}

pub fn track(instrument: u8, columns: Vec<Column>) -> Track {
    Track { name: String::new(), instrument, muted: false, collapsed: false, columns }
}

pub fn points(given: &[(f64, f32, Shape)]) -> Vec<Point> {
    given.iter().map(|&(at, value, shape)| Point { at, value, shape }).collect()
}

pub fn add_pattern(song: &mut Song, rows: u32, tracks: Vec<Track>) -> PatternId {
    let id = PatternId(song.fresh_id());
    song.patterns.push(Arc::new(Pattern { id, name: String::new(), rows, lpb: 0, tracks, curves: Vec::new() }));
    id
}

/// A lane of pattern clips: pattern, start, length, first row.
pub fn add_lane(song: &mut Song, clips: &[(PatternId, f64, f64, u32)]) -> LaneId {
    let id = LaneId(song.fresh_id());
    let clips = clips
        .iter()
        .map(|&(pattern, start, length, first_row)| {
            let content = ClipContent::Pattern { pattern, first_row };
            Clip { id: ClipId(song.fresh_id()), start, length, muted: false, content }
        })
        .collect();
    let (name, envelopes) = (String::new(), Vec::new());
    song.lanes.push(Arc::new(Lane { id, name, muted: false, solo: false, tape: None, clips, envelopes }));
    id
}

pub fn add_envelope(song: &mut Song, target: EnvTarget, given: &[(f64, f32, Shape)]) -> EnvelopeId {
    let id = EnvelopeId(song.fresh_id());
    if song.lanes.is_empty() {
        add_lane(song, &[]);
    }
    let envelope = Envelope { id, target, points: points(given), shown: true };
    Arc::make_mut(song.lanes.last_mut().unwrap()).envelopes.push(envelope);
    id
}

pub fn add_control(song: &mut Song, from: ParamTarget, to: ParamTarget, transfer: Transfer) {
    let id = CableId(song.fresh_id());
    let kind = CableKind::Control { knob: from.param, param: to.param, transfer };
    song.cables.push(Cable { id, from: from.machine, to: to.machine, muted: false, kind });
}

/// A song of one track of the lead, in one clip that plays its pattern once.
pub fn one_track(rows: u32, columns: Vec<Column>) -> Song {
    let mut song = song();
    let pattern = add_pattern(&mut song, rows, vec![track(1, columns)]);
    add_lane(&mut song, &[(pattern, 0.0, f64::from(rows) / 4.0, 0)]);
    song
}

/// A song of one note column of the lead, 8 rows.
pub fn one_column(given: &[(usize, &str)]) -> Song {
    one_track(8, vec![notes(8, given)])
}

/// Changes the cell of a song's first pattern.
pub fn set_cell(song: &mut Song, track: usize, column: usize, row: usize, text: &str) {
    let pattern = Arc::make_mut(&mut song.patterns[0]);
    let Column::Notes(notes) = &mut pattern.tracks[track].columns[column] else { panic!("not a note column") };
    notes.cells[row] = cell(text);
}

pub fn plan(song: &Song) -> Arc<Plan> {
    Arc::new(Plan::compile(song, None))
}

/// Writes down every event with its frame since the recorder was made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tape {
    /// Where the segment being played begins.
    pub start: i64,
    pub events: Vec<(i64, MachineId, Event)>,
    pub gains: Vec<(i64, CableId, f32)>,
    /// Of every segment: its start, and its transport.
    pub segments: Vec<(i64, Transport)>,
}

impl Sink for Tape {
    fn event(&mut self, machine: MachineId, event: Event) {
        let frame = self.start + i64::from(event.frame);
        self.events.push((frame, machine, Event { frame: 0, ..event }));
    }

    fn cable_gain(&mut self, cable: CableId, frame: u32, gain: f32) {
        self.gains.push((self.start + i64::from(frame), cable, gain));
    }
}

impl Tape {
    /// One line for each event: frame, machine, what. The note's id comes last.
    pub fn lines(&self) -> Vec<String> {
        self.events.iter().map(|(frame, machine, event)| format!("{frame} m{} {}", machine.0, what(&event.kind))).collect()
    }

    /// The lines of the notes only, without their expressions.
    pub fn note_lines(&self) -> Vec<String> {
        self.lines().into_iter().filter(|line| [" on ", " off ", " cut "].iter().any(|word| line.contains(word))).collect()
    }

    /// Frame and value of an expression.
    pub fn expression(&self, wanted: Expression) -> Vec<(i64, f64)> {
        let value = |(frame, _, event): &(i64, MachineId, Event)| match event.kind {
            EventKind::NoteExpression { expression, value, .. } if expression == wanted => Some((*frame, value)),
            _ => None,
        };
        self.events.iter().filter_map(value).collect()
    }

    /// Frame and value of a parameter.
    pub fn param(&self, target: ParamTarget) -> Vec<(i64, f64)> {
        let value = |(frame, machine, event): &(i64, MachineId, Event)| match event.kind {
            EventKind::ParamValue { id, value } if (*machine, id) == (target.machine, target.param) => Some((*frame, value)),
            _ => None,
        };
        self.events.iter().filter_map(value).collect()
    }

    pub fn clear(&mut self) {
        self.events.clear();
        self.gains.clear();
        self.segments.clear();
    }
}

fn what(kind: &EventKind) -> String {
    match kind {
        EventKind::NoteOn { note, velocity } => format!("on {} {velocity} #{}", note.key, note.id),
        EventKind::NoteOff { note, .. } => format!("off {} #{}", note.key, note.id),
        EventKind::NoteChoke { note } => format!("cut {} #{}", note.key, note.id),
        EventKind::NoteExpression { note, expression, value } => format!("{expression:?} {value} {} #{}", note.key, note.id),
        EventKind::ParamValue { id, value } => format!("p{id} = {value}"),
        other => format!("{other:?}"),
    }
}

/// Plays `frames` in segments of at most `sizes`, taken in turn, and checks what every segment has to keep.
pub fn run(player: &mut Player, tape: &mut Tape, frames: i64, sizes: &[usize]) {
    let end = tape.start + frames;
    let mut sizes = sizes.iter().cycle();
    while tape.start < end {
        let mut left = (*sizes.next().unwrap()).min((end - tape.start) as usize);
        while left > 0 {
            let before = tape.events.len();
            let segment = player.segment(left, tape);
            assert!((1..=left).contains(&segment.frames));
            let inside = tape.start..tape.start + segment.frames as i64;
            for pair in tape.events[before..].windows(2) {
                let rank = |(frame, _, event): &(i64, MachineId, Event)| (*frame, !matches!(event.kind, EventKind::ParamValue { .. }));
                assert!(rank(&pair[0]) <= rank(&pair[1]), "out of order: {pair:?}");
            }
            assert!(tape.events[before..].iter().all(|(frame, ..)| inside.contains(frame)), "outside of the segment");
            tape.segments.push((tape.start, segment.transport));
            tape.start += segment.frames as i64;
            left -= segment.frames;
        }
    }
}

/// Plays a song from its start.
pub fn play(song: &Song, frames: i64) -> Tape {
    let mut player = Player::new(plan(song), RATE);
    let mut tape = Tape::default();
    player.play();
    run(&mut player, &mut tape, frames, &[512]);
    assert_eq!(player.lost(), 0);
    tape
}
