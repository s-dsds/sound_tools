//! The rest of [`Song::repair`](crate::Song::repair): ids, lanes and cells.

use crate::check::{mend_points, ProblemKind, Report};
use crate::{CableId, Clip, ClipContent, Column, EnvTarget, Fx, Lane, LaneId, MachineId, MachineKind, Note, NoteCell};
use crate::{ClipId, EnvelopeId, ParamTarget, PatternId, SampleId, Song, TOP_KEY};
use std::collections::HashSet;
use std::sync::Arc;

/// Places and lengths beyond this one, which are years of music at any tempo, are taken for damage. The longest clip that the
/// tools make, a pattern a hundred thousand times over, is shorter.
pub(crate) const MOST_BEATS: f64 = 1e10;

/// Ids beyond this one are taken for damage: there would soon be none left to hand out.
pub(crate) const MAX_ID: u32 = u32::MAX / 2;

impl ClipContent {
    pub fn is_audio(&self) -> bool {
        matches!(self, ClipContent::Audio(_))
    }
}

impl NoteCell {
    /// What is left of a cell that [`checked`](Self::checked) refuses.
    pub(crate) fn forced(mut self) -> Self {
        if matches!(self.note, Note::Key(key) if key > TOP_KEY) {
            self.note = Note::Empty;
        }
        self.volume = self.volume.map(|volume| volume.min(0x7F));
        self.pan = self.pan.map(|pan| pan.min(0x80));
        for fx in &mut self.fx {
            fx.command = fx.command.to_ascii_uppercase();
            if !fx.command.is_ascii_alphanumeric() {
                *fx = Fx::default();
            }
        }
        self
    }
}

/// Which kind of thing an id is of. The names go into the report.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Of {
    Machine,
    Cable,
    Pattern,
    Sample,
    Lane,
    Clip,
    Envelope,
}

impl Of {
    fn word(self) -> &'static str {
        match self {
            Of::Machine => "machine",
            Of::Cable => "cable",
            Of::Pattern => "pattern",
            Of::Sample => "sample",
            Of::Lane => "lane",
            Of::Clip => "clip",
            Of::Envelope => "envelope",
        }
    }
}

/// Hands out new ids where an old one cannot stay.
struct Sorter<'a> {
    seen: HashSet<u32>,
    seen_of: HashSet<(Of, u32)>,
    /// Things that got another id and that others may point at.
    moved: Vec<(Of, u32, u32)>,
    next_id: u32,
    report: &'a mut Report,
}

impl Sorter<'_> {
    /// The new id, if it needs one.
    fn check(&mut self, of: Of, id: u32) -> Option<u32> {
        let first_of_kind = self.seen_of.insert((of, id));
        if id <= MAX_ID && self.seen.insert(id) {
            return None;
        }
        let new = self.next_id;
        self.next_id += 1;
        self.seen.insert(new);
        let what = if id > MAX_ID { "is out of range" } else { "is in use twice" };
        self.report.add(ProblemKind::Id, format!("id {id} of a {} {what}", of.word()), format!("now {new}"));
        // Two of the same kind: what points at the id goes on meaning the first.
        if first_of_kind {
            self.moved.push((of, id, new));
        }
        Some(new)
    }
}

impl Song {
    /// Every id in the song, whatever it is of.
    pub(crate) fn ids(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.machines.iter().map(|machine| machine.id.0).collect();
        ids.extend(self.cables.iter().map(|cable| cable.id.0));
        ids.extend(self.patterns.iter().map(|pattern| pattern.id.0));
        ids.extend(self.samples.iter().map(|sample| sample.id.0));
        for lane in &self.lanes {
            ids.push(lane.id.0);
            ids.extend(lane.clips.iter().map(|clip| clip.id.0));
            ids.extend(lane.envelopes.iter().map(|envelope| envelope.id.0));
        }
        ids
    }

    /// Every id that some part of the song points at.
    fn named_ids(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.cables.iter().flat_map(|cable| [cable.from.0, cable.to.0]).collect();
        ids.extend(self.instruments.iter().flat_map(|i| [i.machine.0, i.z_param.map_or(0, |target| target.machine.0)]));
        for pattern in &self.patterns {
            ids.extend(pattern.curves.iter().map(|curve| curve.target.machine.0));
            ids.extend(pattern.tracks.iter().flat_map(|track| &track.columns).filter_map(|column| match column {
                Column::Param(param) => Some(param.target.machine.0),
                Column::Notes(_) => None,
            }));
        }
        for lane in &self.lanes {
            ids.extend(lane.tape.map(|tape| tape.0));
            ids.extend(lane.clips.iter().map(|clip| match &clip.content {
                ClipContent::Pattern { pattern, .. } => pattern.0,
                ClipContent::Audio(audio) => audio.sample.0,
            }));
            ids.extend(lane.envelopes.iter().map(|envelope| match envelope.target {
                EnvTarget::Param(target) => target.machine.0,
                EnvTarget::CableGain(cable) => cable.0,
            }));
        }
        ids
    }

    /// Gives a new id to whatever has one that is taken, and points at it what pointed at it before.
    pub(crate) fn mend_ids(&mut self, report: &mut Report) {
        let (seen, seen_of) = (HashSet::new(), HashSet::new());
        // Not a number that something points at in vain: it would come to life as something else.
        let next_id = self.next_id.max(self.named_ids().into_iter().filter(|&id| id <= MAX_ID).max().unwrap_or(0) + 1);
        let mut sorter = Sorter { seen, seen_of, moved: Vec::new(), next_id, report };
        for machine in &mut self.machines {
            if let Some(id) = sorter.check(Of::Machine, machine.id.0) {
                Arc::make_mut(machine).id = MachineId(id);
            }
        }
        for cable in &mut self.cables {
            cable.id = sorter.check(Of::Cable, cable.id.0).map_or(cable.id, CableId);
        }
        for pattern in &mut self.patterns {
            if let Some(id) = sorter.check(Of::Pattern, pattern.id.0) {
                Arc::make_mut(pattern).id = PatternId(id);
            }
        }
        for sample in &mut self.samples {
            if let Some(id) = sorter.check(Of::Sample, sample.id.0) {
                Arc::make_mut(sample).id = SampleId(id);
            }
        }
        for lane in &mut self.lanes {
            if let Some(id) = sorter.check(Of::Lane, lane.id.0) {
                Arc::make_mut(lane).id = LaneId(id);
            }
            for index in 0..lane.clips.len() {
                if let Some(id) = sorter.check(Of::Clip, lane.clips[index].id.0) {
                    Arc::make_mut(lane).clips[index].id = ClipId(id);
                }
            }
            for index in 0..lane.envelopes.len() {
                if let Some(id) = sorter.check(Of::Envelope, lane.envelopes[index].id.0) {
                    Arc::make_mut(lane).envelopes[index].id = EnvelopeId(id);
                }
            }
        }
        if sorter.next_id > next_id {
            self.next_id = sorter.next_id;
        }
        let moved = sorter.moved;
        if !moved.is_empty() {
            self.follow(&moved);
        }
    }

    fn follow(&mut self, moved: &[(Of, u32, u32)]) {
        let new = |of: Of, id: u32| moved.iter().find(|m| m.0 == of && m.1 == id).map_or(id, |m| m.2);
        let machine = |id: &mut MachineId| id.0 = new(Of::Machine, id.0);
        let target = |target: &mut ParamTarget| machine(&mut target.machine);
        for cable in &mut self.cables {
            machine(&mut cable.from);
            machine(&mut cable.to);
        }
        for instrument in &mut self.instruments {
            machine(&mut instrument.machine);
            instrument.z_param.iter_mut().for_each(target);
        }
        for pattern in &mut self.patterns {
            let mut copy = pattern.as_ref().clone();
            copy.curves.iter_mut().for_each(|curve| target(&mut curve.target));
            for column in copy.tracks.iter_mut().flat_map(|track| &mut track.columns) {
                if let Column::Param(param) = column {
                    target(&mut param.target);
                }
            }
            if copy != **pattern {
                *pattern = Arc::new(copy);
            }
        }
        for lane in &mut self.lanes {
            let mut copy = lane.as_ref().clone();
            copy.tape.iter_mut().for_each(machine);
            for clip in &mut copy.clips {
                match &mut clip.content {
                    ClipContent::Pattern { pattern, .. } => pattern.0 = new(Of::Pattern, pattern.0),
                    ClipContent::Audio(audio) => audio.sample.0 = new(Of::Sample, audio.sample.0),
                }
            }
            for envelope in &mut copy.envelopes {
                match &mut envelope.target {
                    EnvTarget::Param(param) => target(param),
                    EnvTarget::CableGain(cable) => cable.0 = new(Of::Cable, cable.0),
                }
            }
            if copy != **lane {
                *lane = Arc::new(copy);
            }
        }
    }
}

pub(crate) fn mend_lane(song: &Song, lane: &mut Lane, report: &mut Report) {
    let name = lane.name.clone();
    if let Some(tape) = lane.tape {
        if song.machine(tape).map(|machine| &machine.kind) != Some(&MachineKind::Tape) {
            report.add(ProblemKind::Tape, format!("lane \"{name}\" names machine {}, which is no tape", tape.0), "cleared");
            lane.tape = None;
        }
    }
    lane.clips.retain_mut(|clip| mend_clip(song, clip, &name, report));
    for envelope in &mut lane.envelopes {
        mend_points(&mut envelope.points, &format!("envelope {} of lane \"{name}\"", envelope.id.0), report);
    }
}

/// False if nothing is left of it.
fn mend_clip(song: &Song, clip: &mut Clip, lane: &str, report: &mut Report) -> bool {
    let whose = format!("clip {} of lane \"{lane}\"", clip.id.0);
    let missing = match &clip.content {
        ClipContent::Pattern { pattern, .. } if song.pattern(*pattern).is_none() => Some(format!("pattern {}", pattern.0)),
        ClipContent::Audio(audio) if song.sample(audio.sample).is_none() => Some(format!("sample {}", audio.sample.0)),
        _ => None,
    };
    if let Some(missing) = missing {
        report.add(ProblemKind::ClipContent, format!("{whose} plays {missing}, which does not exist"), "removed");
        return false;
    }
    if !clip.length.is_finite() || clip.length <= 0.0 {
        report.add(ProblemKind::Clip, format!("{whose} is {} beats long", clip.length), "removed");
        return false;
    }
    if clip.length > MOST_BEATS {
        report.add(ProblemKind::Clip, format!("{whose} is {} beats long", clip.length), format!("shortened to {MOST_BEATS}"));
        clip.length = MOST_BEATS;
    }
    if clip.start.is_finite() && clip.start > MOST_BEATS {
        report.add(ProblemKind::Clip, format!("{whose} starts at beat {}", clip.start), format!("moved to {MOST_BEATS}"));
        clip.start = MOST_BEATS;
    }
    if !clip.start.is_finite() || clip.start < 0.0 {
        report.add(ProblemKind::Clip, format!("{whose} starts at beat {}", clip.start), "moved to 0");
        clip.start = 0.0;
    }
    match &mut clip.content {
        ClipContent::Pattern { pattern, first_row } => {
            let rows = song.pattern(*pattern).map_or(1, |pattern| pattern.rows.max(1));
            if *first_row >= rows {
                report.add(ProblemKind::Clip, format!("{whose} begins at row {first_row} of {rows}"), "set to the first row");
                *first_row = 0;
            }
        }
        ClipContent::Audio(audio) => {
            let before = audio.clone();
            for time in [&mut audio.offset, &mut audio.fade_in, &mut audio.fade_out] {
                *time = if time.is_finite() { time.max(0.0) } else { 0.0 };
            }
            audio.gain = if audio.gain.is_finite() { audio.gain } else { 1.0 };
            audio.pitch = if audio.pitch.is_finite() { audio.pitch } else { 0.0 };
            if *audio != before {
                report.add(ProblemKind::Clip, format!("{whose} has an impossible offset, gain, fade or pitch"), "corrected");
            }
        }
    }
    true
}
