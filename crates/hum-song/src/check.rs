//! Finding and mending what is wrong with a song: one that was read from a file, or put together by hand.
//!
//! [`Song::validate`] mends a copy and tells what it met on the way. So the two can never disagree: what the one
//! reports, the other repairs, and a repaired song has no problems.

use crate::check_ids::{MAX_ID, MOST_BEATS};
use crate::{Column, EnvTarget, Lane, Machine, MachineId, MachineKind, Param, ParamTarget, Pattern, Point, Song};
use crate::{LoopMode, Sample, MAX_ROWS};
use std::fmt;
use std::sync::Arc;

/// Something that was wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub kind: ProblemKind,
    /// What is wrong, and with what.
    pub what: String,
    /// What [`Song::repair`] does about it.
    pub fix: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}; {}", self.what, self.fix)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProblemKind {
    /// No master, or more than one.
    Master,
    /// Two parts have the same id, or an id is out of range.
    Id,
    /// `next_id` would give out an id that is in use.
    NextId,
    /// A built-in machine without one of its ports or parameters.
    BuiltIn,
    /// A cable whose machine, port or parameter does not exist.
    Cable,
    /// Two cables between the same ends.
    CableTwice,
    /// Sound or notes going round.
    Loop,
    /// A gain, note rule or transfer curve that makes no sense.
    Rule,
    /// An instrument of a machine that is gone, or with a parameter that does not exist.
    Instrument,
    /// Instrument number 0, one number twice, or the list out of order.
    InstrumentNumber,
    /// A column, curve or envelope for something that is gone.
    Target,
    /// A parameter that something names and its machine does not list.
    UnknownParam,
    /// A parameter whose range or value makes no sense.
    Param,
    /// Fewer or more cells than rows.
    CellCount,
    Rows,
    /// A cell that the notation cannot write.
    Cell,
    /// A setting of a pattern's column that does not exist.
    Column,
    /// Points out of order or out of range.
    Points,
    /// A clip that plays nothing that exists.
    ClipContent,
    /// A clip with an impossible place, length or setting.
    Clip,
    /// A lane whose tape machine is gone or missing.
    Tape,
    Sample,
    Marker,
    /// A setting of the song itself.
    Song,
}

/// Collects the problems while the song is mended.
pub(crate) struct Report(pub Vec<Problem>);

impl Report {
    pub fn add(&mut self, kind: ProblemKind, what: impl Into<String>, fix: impl Into<String>) {
        self.0.push(Problem { kind, what: what.into(), fix: fix.into() });
    }
}

impl Song {
    /// Everything that is wrong with the song.
    pub fn validate(&self) -> Vec<Problem> {
        self.clone().repair()
    }

    /// Mends what is wrong and says what that was. Nothing is thrown away that could be kept. Parts that are in order
    /// stay shared with older copies of the song.
    pub fn repair(&mut self) -> Vec<Problem> {
        let mut report = Report(Vec::new());
        self.mend_settings(&mut report);
        self.mend_next_id(&mut report);
        self.mend_master(&mut report);
        self.mend_ids(&mut report);
        self.mend_machines(&mut report);
        self.mend_targets(&mut report);
        self.mend_cables(&mut report);
        self.mend_instruments(&mut report);
        each(&mut self.patterns, &mut report, mend_pattern);
        each(&mut self.samples, &mut report, mend_sample);
        self.mend_lanes(&mut report);
        self.mend_markers(&mut report);
        report.0
    }

    fn mend_settings(&mut self, report: &mut Report) {
        let mut at_least_one = |value: &mut u8, usual: u8, what: &str| {
            if *value == 0 {
                *value = usual;
                report.add(ProblemKind::Song, format!("the song has 0 {what}"), format!("set to {usual}"));
            }
        };
        at_least_one(&mut self.lpb, 4, "rows in a beat");
        at_least_one(&mut self.tpl, 6, "ticks in a row");
        at_least_one(&mut self.beats_per_bar, 4, "beats in a bar");
        let fine = self.loop_start.is_finite() && self.loop_end.is_finite();
        if !fine || self.loop_start < 0.0 || self.loop_end < self.loop_start || self.loop_end > MOST_BEATS {
            let what = format!("the loop goes from {} to {}", self.loop_start, self.loop_end);
            (self.loop_on, self.loop_start, self.loop_end) = (false, 0.0, 16.0);
            report.add(ProblemKind::Song, what, "set to the first 16 beats and switched off");
        }
    }

    fn mend_next_id(&mut self, report: &mut Report) {
        let highest = self.ids().into_iter().filter(|&id| id <= MAX_ID).max().unwrap_or(0);
        if self.next_id <= highest || self.next_id > MAX_ID + 1 {
            report.add(ProblemKind::NextId, format!("the next id is {}, but {highest} is in use", self.next_id), "corrected");
            self.next_id = highest + 1;
        }
    }

    fn mend_master(&mut self, report: &mut Report) {
        let is_master = |machine: &Arc<Machine>| machine.kind == MachineKind::Master;
        let Some(first) = self.machines.iter().position(is_master) else {
            let mut master = Song::new().master().clone();
            if self.machine(master.id).is_some() {
                master.id = MachineId(self.fresh_id());
            }
            self.machines.insert(0, Arc::new(master));
            return report.add(ProblemKind::Master, "the song has no master", "added one");
        };
        while let Some(more) = self.machines.iter().skip(first + 1).position(is_master) {
            let extra = self.machines.remove(first + 1 + more);
            report.add(ProblemKind::Master, format!("\"{}\" is a second master", extra.name), "removed");
        }
    }

    fn mend_machines(&mut self, report: &mut Report) {
        each(&mut self.machines, report, |machine, report| {
            let (ports, params) = (machine.kind.ports(), machine.kind.params());
            let lists = [
                (&mut machine.ports.audio_in, ports.audio_in),
                (&mut machine.ports.audio_out, ports.audio_out),
                (&mut machine.ports.note_in, ports.note_in),
                (&mut machine.ports.note_out, ports.note_out),
            ];
            for (there, wanted) in lists {
                if there.len() < wanted.len() {
                    report.add(ProblemKind::BuiltIn, format!("\"{}\" lacks its port \"{}\"", machine.name, wanted[0]), "added");
                    *there = wanted;
                }
            }
            for param in params {
                if machine.param(param.id).is_none() {
                    let what = format!("\"{}\" lacks its parameter \"{}\"", machine.name, param.name);
                    report.add(ProblemKind::BuiltIn, what, "added");
                    machine.params.push(param);
                }
            }
            for param in &mut machine.params {
                let before = (param.min, param.max, param.value);
                if param.tidy() {
                    let (min, max, value) = before;
                    let what = format!("\"{}\": parameter \"{}\" is {value} in {min} to {max}", machine.name, param.name);
                    let fix = format!("set to {} in {} to {}", param.value, param.min, param.max);
                    report.add(ProblemKind::Param, what, fix);
                }
            }
        });
    }

    /// Columns, curves and envelopes for machines that are gone go too. A parameter that its machine does not list is
    /// put on the list instead: the plugin may only be missing or older, and nobody's work should be lost for that.
    fn mend_targets(&mut self, report: &mut Report) {
        let mut targets: Vec<(ParamTarget, String)> = Vec::new();
        for pattern in &self.patterns {
            let columns = pattern.tracks.iter().flat_map(|track| &track.columns).filter_map(|column| match column {
                Column::Param(param) => Some(param.target),
                Column::Notes(_) => None,
            });
            targets.extend(columns.map(|target| (target, format!("a column of pattern \"{}\"", pattern.name))));
            targets.extend(pattern.curves.iter().map(|curve| (curve.target, format!("a curve of pattern \"{}\"", pattern.name))));
        }
        for lane in &self.lanes {
            targets.extend(lane.envelopes.iter().filter_map(|envelope| match envelope.target {
                EnvTarget::Param(target) => Some((target, format!("an envelope of lane \"{}\"", lane.name))),
                EnvTarget::CableGain(_) => None,
            }));
        }
        let is_gone = |song: &Song, target: ParamTarget| song.machine(target.machine).is_none();
        for (target, whose) in targets {
            if is_gone(self, target) {
                let what = format!("{whose} is for machine {}, which does not exist", target.machine.0);
                report.add(ProblemKind::Target, what, "removed");
            } else {
                self.know_param(target, &whose, report);
            }
        }
        let machines: Vec<_> = self.machines.iter().map(|machine| machine.id).collect();
        self.drop_targets(|target| !machines.contains(&target.machine));
    }

    fn know_param(&mut self, target: ParamTarget, whose: &str, report: &mut Report) {
        let Some(machine) = self.machine(target.machine) else { return };
        if machine.param(target.param).is_none() {
            let what = format!("{whose} is for parameter {} of \"{}\", which has none", target.param, machine.name);
            report.add(ProblemKind::UnknownParam, what, "added one from 0 to 1");
            let param = Param::unit(target.param, &format!("Parameter {}", target.param));
            self.machine_mut(target.machine).into_iter().for_each(|machine| machine.params.push(param.clone()));
        }
    }

    fn mend_cables(&mut self, report: &mut Report) {
        use crate::{CableKind, EditError, NoteRule, Transfer};
        let cables = std::mem::take(&mut self.cables);
        let mut kept = Vec::with_capacity(cables.len());
        for mut cable in cables {
            let whose = format!("cable {}", cable.id.0);
            if let CableKind::Control { knob, param, .. } = cable.kind {
                self.know_param(ParamTarget { machine: cable.from, param: knob }, &whose, report);
                self.know_param(ParamTarget { machine: cable.to, param }, &whose, report);
            }
            if let Err(why) = cable.kind.check_rule() {
                match &mut cable.kind {
                    CableKind::Audio { gain, pan, .. } => {
                        *gain = if gain.is_finite() { *gain } else { 1.0 };
                        *pan = if pan.is_finite() { pan.clamp(-1.0, 1.0) } else { 0.0 };
                    }
                    CableKind::Notes { rule, .. } => *rule = NoteRule::default(),
                    CableKind::Control { transfer, .. } => *transfer = Transfer::identity(),
                }
                report.add(ProblemKind::Rule, format!("{whose}: {why}"), "set to what passes everything");
            }
            match self.check_cable(cable.from, cable.to, &cable.kind, &kept) {
                Ok(()) => kept.push(cable),
                Err(why) => {
                    let kind = match why {
                        EditError::AlreadyConnected(_) => ProblemKind::CableTwice,
                        EditError::Loop(_) => ProblemKind::Loop,
                        _ => ProblemKind::Cable,
                    };
                    report.add(kind, format!("{whose}: {why}"), "removed");
                }
            }
        }
        self.cables = kept;
        let gains = self.cables.iter().filter(|cable| matches!(cable.kind, CableKind::Audio { .. }));
        let gains: Vec<_> = gains.map(|cable| cable.id).collect();
        let is_gone = |target| matches!(target, EnvTarget::CableGain(cable) if !gains.contains(&cable));
        for lane in &self.lanes {
            for envelope in lane.envelopes.iter().filter(|envelope| is_gone(envelope.target)) {
                let (envelope, lane) = (envelope.id.0, &lane.name);
                let what = format!("envelope {envelope} of lane \"{lane}\" is for an audio cable that does not exist");
                report.add(ProblemKind::Target, what, "removed");
            }
        }
        self.drop_envelopes(is_gone);
    }

    fn mend_instruments(&mut self, report: &mut Report) {
        let mut instruments = std::mem::take(&mut self.instruments);
        instruments.retain_mut(|instrument| {
            let whose = format!("instrument {:02X} \"{}\"", instrument.number, instrument.name);
            let Some(machine) = self.machine(instrument.machine) else {
                let what = format!("{whose} is of machine {}, which does not exist", instrument.machine.0);
                report.add(ProblemKind::Instrument, what, "removed");
                return false;
            };
            if instrument.offset_param.is_some_and(|param| machine.param(param).is_none()) {
                instrument.offset_param = None;
                report.add(ProblemKind::Instrument, format!("{whose} has an unknown offset parameter"), "cleared");
            }
            if instrument.z_param.is_some_and(|target| self.target(target).is_err()) {
                instrument.z_param = None;
                report.add(ProblemKind::Instrument, format!("{whose} has an unknown parameter for Zxx"), "cleared");
            }
            true
        });
        // In order, and the first of two keeps the number.
        if !instruments.is_sorted_by_key(|instrument| instrument.number) {
            instruments.sort_by_key(|instrument| instrument.number);
            report.add(ProblemKind::InstrumentNumber, "the instruments are not in the order of their numbers", "sorted");
        }
        let taken: Vec<u8> = instruments.iter().map(|instrument| instrument.number).collect();
        let mut free = (1..=u8::MAX).filter(|number| !taken.contains(number));
        let mut last = 0;
        instruments.retain_mut(|instrument| {
            if instrument.number > last {
                last = instrument.number;
                return true;
            }
            let what = format!("instrument number {:02X} of \"{}\" is taken or 0", instrument.number, instrument.name);
            let new = free.next();
            report.add(ProblemKind::InstrumentNumber, what, new.map_or("removed".to_owned(), |new| format!("now {new:02X}")));
            instrument.number = new.unwrap_or(0);
            new.is_some()
        });
        instruments.sort_by_key(|instrument| instrument.number);
        self.instruments = instruments;
    }

    fn mend_lanes(&mut self, report: &mut Report) {
        let context = self.clone();
        each(&mut self.lanes, report, |lane, report| crate::check_ids::mend_lane(&context, lane, report));
        let is_silent = |lane: &&Arc<Lane>| lane.tape.is_none() && lane.clips.iter().any(|clip| clip.content.is_audio());
        let silent: Vec<_> = self.lanes.iter().filter(is_silent).map(|lane| (lane.id, lane.name.clone())).collect();
        for (lane, name) in silent {
            let made = self.tape_for(lane).is_ok();
            let fix = if made { "added one" } else { "left as it is" };
            report.add(ProblemKind::Tape, format!("lane \"{name}\" has audio clips but no tape machine"), fix);
        }
    }

    fn mend_markers(&mut self, report: &mut Report) {
        for marker in self.markers.iter_mut().filter(|marker| !(0.0..=MOST_BEATS).contains(&marker.at)) {
            report.add(ProblemKind::Marker, format!("marker \"{}\" stands at beat {}", marker.name, marker.at), "moved to 0");
            marker.at = 0.0;
        }
        if !self.markers.is_sorted_by(|a, b| a.at <= b.at) {
            self.markers.sort_by(|a, b| a.at.total_cmp(&b.at));
            report.add(ProblemKind::Marker, "the markers are not in the order of their time", "sorted");
        }
    }
}

/// Mends copies, and keeps those for which there was something to report.
pub(crate) fn each<T: Clone>(parts: &mut [Arc<T>], report: &mut Report, mend: impl Fn(&mut T, &mut Report)) {
    for part in parts {
        let mut copy = T::clone(part);
        let before = report.0.len();
        mend(&mut copy, report);
        if report.0.len() > before {
            *part = Arc::new(copy);
        }
    }
}

fn mend_pattern(pattern: &mut Pattern, report: &mut Report) {
    let whose = format!("pattern \"{}\"", pattern.name);
    if !(1..=MAX_ROWS).contains(&pattern.rows) {
        let rows = pattern.rows.clamp(1, MAX_ROWS);
        report.add(ProblemKind::Rows, format!("{whose} has {} rows", pattern.rows), format!("set to {rows}"));
        pattern.rows = rows;
    }
    let rows = pattern.rows as usize;
    for (index, track) in pattern.tracks.iter_mut().enumerate() {
        for (number, column) in track.columns.iter_mut().enumerate() {
            let place = format!("{whose}, track {index}, column {number}");
            if column.len() != rows {
                let what = format!("{place} has {} cells for {rows} rows", column.len());
                report.add(ProblemKind::CellCount, what, "cut or filled up");
                column.resize(rows);
            }
            match column {
                Column::Notes(notes) => {
                    if notes.shown.effects > 2 {
                        notes.shown.effects = 2;
                        report.add(ProblemKind::Column, format!("{place} shows more than two effects"), "set to 2");
                    }
                    for (row, cell) in notes.cells.iter_mut().enumerate() {
                        let mended = cell.checked().unwrap_or_else(|_| cell.forced());
                        if mended != *cell {
                            let what = format!("{place}, row {row:02X} holds a cell that cannot be written");
                            report.add(ProblemKind::Cell, what, format!("now {mended}"));
                            *cell = mended;
                        }
                    }
                }
                Column::Param(param) if param.digits != 2 && param.digits != 4 => {
                    report.add(ProblemKind::Column, format!("{place} has {} digits", param.digits), "set to 4");
                    param.digits = 4;
                }
                Column::Param(_) => {}
            }
        }
    }
    for curve in &mut pattern.curves {
        mend_points(&mut curve.points, &format!("a curve of {whose}"), report);
    }
}

pub(crate) fn mend_points(points: &mut Vec<Point>, whose: &str, report: &mut Report) {
    let count = points.len();
    points.retain(|point| point.at.is_finite() && point.value.is_finite());
    if points.len() < count {
        let what = format!("{whose} has points without a place or value");
        report.add(ProblemKind::Points, what, format!("removed {}", count - points.len()));
    }
    let mut is_off = false;
    for point in points.iter_mut() {
        let inside = (point.at.clamp(0.0, MOST_BEATS), point.value.clamp(0.0, 1.0));
        is_off |= inside != (point.at, point.value);
        (point.at, point.value) = inside;
    }
    if is_off {
        report.add(ProblemKind::Points, format!("{whose} has points out of range"), "moved to the edge");
    }
    if !points.is_sorted_by(|a, b| a.at <= b.at) {
        points.sort_by(|a, b| a.at.total_cmp(&b.at));
        report.add(ProblemKind::Points, format!("the points of {whose} are not in order"), "sorted");
    }
}

fn mend_sample(sample: &mut Sample, report: &mut Report) {
    let whose = format!("sample \"{}\"", sample.name);
    if sample.rate == 0 || sample.channels == 0 {
        let what = format!("{whose} has {} channels at {} Hz", sample.channels, sample.rate);
        sample.rate = if sample.rate == 0 { 48_000 } else { sample.rate };
        sample.channels = sample.channels.max(1);
        let fix = format!("set to {} at {} Hz until the file is read", sample.channels, sample.rate);
        report.add(ProblemKind::Sample, what, fix);
    }
    if sample.root > 127 || !sample.cents.is_finite() {
        report.add(ProblemKind::Sample, format!("{whose} has an impossible pitch"), "set to its own speed on C-5");
        (sample.root, sample.cents) = (60, 0.0);
    }
    if let Some(range) = sample.looping.filter(|range| range.start >= range.end) {
        let direction = if range.mode == LoopMode::PingPong { "ping-pong loop" } else { "loop" };
        report.add(ProblemKind::Sample, format!("the {direction} of {whose} ends before it begins"), "removed");
        sample.looping = None;
    }
    if !sample.slices.is_sorted() {
        report.add(ProblemKind::Sample, format!("the slices of {whose} are not in order"), "sorted");
        sample.slices.sort_unstable();
    }
}
