//! What the audio thread needs of a song.

use crate::score::{LaneScore, Score};
use hum_song::{
    CableKind, ClipContent, ClipId, EnvTarget, LaneId, Machine, MachineId, MachineKind, ParamTarget, Pattern, PatternId, Song,
    Transfer, MASTER_TEMPO, MASTER_VOLUME,
};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

/// A song made ready for playing. Made off the audio thread, after every edit; nothing in it changes afterwards.
/// All of it is in beats, so it does not know the sample rate.
#[derive(Debug)]
pub struct Plan {
    /// The parameters that something in the song moves, sorted by target.
    pub(crate) slots: Vec<Slot>,
    /// The control cables, those of one parameter behind each other.
    pub(crate) wires: Vec<Wire>,
    /// By number.
    pub(crate) instruments: Vec<Option<Voicing>>,
    /// Sorted by id.
    pub(crate) patterns: Vec<PatternPlan>,
    pub(crate) lanes: Vec<Arc<LaneScore>>,
    pub(crate) envelopes: Vec<EnvelopePlan>,
    /// The pattern clips that can be heard, sorted by start.
    pub(crate) clips: Vec<ClipPlan>,
    pub(crate) master: Master,
    /// A command of a note column that sets a parameter ends up at the tempo through control cables.
    pub(crate) commands_reach_tempo: bool,
    pub(crate) ticks: u8,
    pub(crate) beats_per_bar: u8,
    pub(crate) loop_range: Option<(f64, f64)>,
    length: f64,
}

/// A parameter with its range, and the control cables that leave it.
#[derive(Clone, Debug)]
pub(crate) struct Slot {
    pub target: ParamTarget,
    min: f64,
    max: f64,
    stepped: bool,
    pub wires: Range<usize>,
    /// It is the tempo, or moves it through control cables.
    pub reaches_tempo: bool,
}

impl Slot {
    pub fn plain(&self, normalized: f64) -> f64 {
        let plain = self.min + normalized.clamp(0.0, 1.0) * (self.max - self.min);
        if self.stepped { plain.round() } else { plain }
    }

    pub fn normalized(&self, plain: f64) -> f64 {
        if self.max > self.min { ((plain - self.min) / (self.max - self.min)).clamp(0.0, 1.0) } else { 0.0 }
    }

    pub fn within(&self, plain: f64) -> f64 {
        // Not `clamp`, which panics if a plugin has its minimum above its maximum.
        if plain.is_nan() { self.min } else { plain.min(self.max).max(self.min) }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Wire {
    pub to: usize,
    pub transfer: Transfer,
}

/// What an instrument number stands for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Voicing {
    pub machine: MachineId,
    pub transpose: i8,
    pub offset: Option<usize>,
    pub free: Option<usize>,
}

#[derive(Debug)]
pub(crate) struct PatternPlan {
    pub id: PatternId,
    pub score: Arc<Score>,
    pub rows_per_beat: f64,
    /// For each line of the score its slot; none if the song has no such parameter.
    pub slots: Vec<Option<usize>>,
    /// Something in it may change the tempo.
    pub changes_tempo: bool,
}

/// What an envelope moves.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Goal {
    Slot(usize),
    Cable(hum_song::CableId),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct EnvelopePlan {
    pub lane: usize,
    pub index: usize,
    pub goal: Goal,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ClipPlan {
    pub id: ClipId,
    pub lane: LaneId,
    /// Index into `patterns`.
    pub pattern: usize,
    pub start: f64,
    pub end: f64,
    pub first_row: u32,
}

/// The master's two parameters, with the values the song starts with.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Master {
    pub tempo: f64,
    pub volume: f64,
    pub tempo_slot: Option<usize>,
    pub volume_slot: Option<usize>,
}

impl Plan {
    /// Takes over from `previous` what belongs to patterns and lanes that are still the same `Arc`.
    pub fn compile(song: &Song, previous: Option<&Plan>) -> Self {
        let scores = scores(song, previous);
        let lanes = lanes(song, previous);
        let (slots, wires) = wiring(song, &scores, &lanes);
        let find = |target: ParamTarget| find(&slots, target);

        let mut instruments = vec![None; 256];
        for i in &song.instruments {
            let offset = i.offset_param.and_then(|param| find(ParamTarget { machine: i.machine, param }));
            let free = i.z_param.and_then(find);
            instruments[usize::from(i.number)] = Some(Voicing { machine: i.machine, transpose: i.transpose, offset, free });
        }

        let reaches_tempo = |slot: &Option<usize>| slot.is_some_and(|slot| slots[slot].reaches_tempo);
        let patterns: Vec<PatternPlan> = scores
            .into_iter()
            .map(|score| {
                let slots: Vec<_> = score.lines.iter().map(|line| find(line.target)).collect();
                let changes_tempo = score.changes_tempo || slots.iter().any(reaches_tempo);
                let rows_per_beat = f64::from(song.lpb_of(&score.source));
                PatternPlan { id: score.source.id, score, rows_per_beat, slots, changes_tempo }
            })
            .collect();

        let mut envelopes = Vec::new();
        for (lane, score) in lanes.iter().enumerate().filter(|(_, lane)| !lane.source.muted) {
            for (index, envelope) in score.envelopes.iter().enumerate() {
                let goal = match envelope.target {
                    EnvTarget::Param(target) => find(target).map(Goal::Slot),
                    EnvTarget::CableGain(cable) => Some(Goal::Cable(cable)),
                };
                envelopes.extend(goal.map(|goal| EnvelopePlan { lane, index, goal }));
            }
        }

        let master = master(song, &slots);
        let commands = instruments.iter().flatten().flat_map(|i| [i.offset, i.free]).chain([master.volume_slot]);
        Self {
            commands_reach_tempo: commands.into_iter().any(|slot| reaches_tempo(&slot)),
            clips: clips(song, &patterns),
            master,
            ticks: song.tpl.max(1),
            beats_per_bar: song.beats_per_bar.max(1),
            loop_range: song.loop_on.then_some((song.loop_start, song.loop_end)),
            length: length(song),
            slots,
            wires,
            instruments,
            patterns,
            lanes,
            envelopes,
        }
    }

    /// Where the last clip ends, in beats. Muted clips count, so that muting does not change how long a song is;
    /// envelopes do not.
    pub fn length(&self) -> f64 {
        self.length
    }

    /// The tempo the song starts with.
    pub fn tempo(&self) -> f64 {
        self.master.tempo
    }

    /// How long one pass of a pattern lasts, in beats.
    pub fn pattern_length(&self, id: PatternId) -> Option<f64> {
        self.pattern(id).map(|index| f64::from(self.patterns[index].score.source.rows) / self.patterns[index].rows_per_beat)
    }

    pub(crate) fn pattern(&self, id: PatternId) -> Option<usize> {
        self.patterns.binary_search_by_key(&id, |p| p.id).ok()
    }

    pub(crate) fn slot(&self, target: ParamTarget) -> Option<usize> {
        find(&self.slots, target)
    }

    pub(crate) fn drawn(&self, envelope: &EnvelopePlan) -> &crate::score::Drawn {
        &self.lanes[envelope.lane].envelopes[envelope.index]
    }
}

fn find(slots: &[Slot], target: ParamTarget) -> Option<usize> {
    slots.binary_search_by_key(&key(target), |slot| key(slot.target)).ok()
}

fn key(target: ParamTarget) -> (MachineId, u32) {
    (target.machine, target.param)
}

fn scores(song: &Song, previous: Option<&Plan>) -> Vec<Arc<Score>> {
    let mut sources: Vec<_> = song.patterns.iter().filter(|p| p.rows > 0).collect();
    sources.sort_by_key(|p| p.id);
    sources.dedup_by_key(|p| p.id);
    let score = |source: &Arc<Pattern>| {
        let old = previous.and_then(|plan| plan.pattern(source.id).map(|index| &plan.patterns[index].score));
        old.filter(|old| Arc::ptr_eq(&old.source, source)).cloned().unwrap_or_else(|| Arc::new(Score::new(source)))
    };
    sources.into_iter().map(score).collect()
}

fn lanes(song: &Song, previous: Option<&Plan>) -> Vec<Arc<LaneScore>> {
    let old: HashMap<_, _> = previous.iter().flat_map(|plan| &plan.lanes).map(|lane| (Arc::as_ptr(&lane.source), lane)).collect();
    // The old plan holds the lanes it was made of, so an equal address is the same lane.
    let lane = |source| old.get(&Arc::as_ptr(source)).map_or_else(|| Arc::new(LaneScore::new(source)), |lane| Arc::clone(lane));
    song.lanes.iter().map(lane).collect()
}

fn master(song: &Song, slots: &[Slot]) -> Master {
    let machine = song.machines.iter().find(|m| m.kind == MachineKind::Master);
    let value = |param, or| machine.and_then(|m| m.params.iter().find(|p| p.id == param)).map_or(or, |p| p.value);
    let slot = |param| machine.and_then(|m| find(slots, ParamTarget { machine: m.id, param }));
    Master {
        tempo: value(MASTER_TEMPO, 125.0),
        volume: value(MASTER_VOLUME, 1.0),
        tempo_slot: slot(MASTER_TEMPO),
        volume_slot: slot(MASTER_VOLUME),
    }
}

/// A slot for every parameter that something in the song can move, and the control cables between them.
fn wiring(song: &Song, scores: &[Arc<Score>], lanes: &[Arc<LaneScore>]) -> (Vec<Slot>, Vec<Wire>) {
    let machines: HashMap<MachineId, &Machine> = song.machines.iter().map(|m| (m.id, &**m)).collect();
    let cables: Vec<(ParamTarget, ParamTarget, &Transfer)> = song
        .cables
        .iter()
        .filter(|cable| !cable.muted)
        .filter_map(|cable| match &cable.kind {
            CableKind::Control { knob, param, transfer } => {
                let from = ParamTarget { machine: cable.from, param: *knob };
                Some((from, ParamTarget { machine: cable.to, param: *param }, transfer))
            }
            _ => None,
        })
        .collect();

    let mut targets: Vec<ParamTarget> = Vec::new();
    for master in song.machines.iter().filter(|m| m.kind == MachineKind::Master) {
        targets.extend([MASTER_VOLUME, MASTER_TEMPO].map(|param| ParamTarget { machine: master.id, param }));
    }
    targets.extend(cables.iter().flat_map(|(from, to, _)| [*from, *to]));
    targets.extend(scores.iter().flat_map(|score| &score.lines).map(|line| line.target));
    targets.extend(lanes.iter().flat_map(|lane| &lane.envelopes).filter_map(|envelope| match envelope.target {
        EnvTarget::Param(target) => Some(target),
        EnvTarget::CableGain(_) => None,
    }));
    for i in &song.instruments {
        targets.extend(i.offset_param.map(|param| ParamTarget { machine: i.machine, param }));
        targets.extend(i.z_param);
    }
    targets.sort_by_key(|target| key(*target));
    targets.dedup();

    let slot = |target: ParamTarget| {
        let param = machines.get(&target.machine)?.params.iter().find(|p| p.id == target.param)?;
        let (min, max, stepped) = (param.min, param.max, param.stepped);
        Some(Slot { target, min, max, stepped, wires: 0..0, reaches_tempo: false })
    };
    let mut slots: Vec<Slot> = targets.into_iter().filter_map(slot).collect();

    let ends = |(from, to, transfer): (_, _, &Transfer)| Some((find(&slots, from)?, find(&slots, to)?, transfer.clone()));
    let mut wires: Vec<(usize, usize, Transfer)> = cables.into_iter().filter_map(ends).collect();
    // Stable: cables of one knob stay in the order of the song.
    wires.sort_by_key(|(from, _, _)| *from);
    for (n, slot) in slots.iter_mut().enumerate() {
        slot.wires = wires.partition_point(|(from, _, _)| *from < n)..wires.partition_point(|(from, _, _)| *from <= n);
        let is_master = machines.get(&slot.target.machine).is_some_and(|m| m.kind == MachineKind::Master);
        slot.reaches_tempo = is_master && slot.target.param == MASTER_TEMPO;
    }
    loop {
        let mut more = false;
        for (from, to, _) in &wires {
            if slots[*to].reaches_tempo && !slots[*from].reaches_tempo {
                slots[*from].reaches_tempo = true;
                more = true;
            }
        }
        if !more {
            break;
        }
    }
    (slots, wires.into_iter().map(|(_, to, transfer)| Wire { to, transfer }).collect())
}

fn clips(song: &Song, patterns: &[PatternPlan]) -> Vec<ClipPlan> {
    let any_solo = song.lanes.iter().any(|lane| lane.solo);
    let mut clips = Vec::new();
    for lane in song.lanes.iter().filter(|lane| !lane.muted && (lane.solo || !any_solo)) {
        for clip in lane.clips.iter().filter(|clip| !clip.muted && clip.start.is_finite() && clip.length > 0.0) {
            let ClipContent::Pattern { pattern, first_row } = clip.content else { continue };
            let Ok(pattern) = patterns.binary_search_by_key(&pattern, |p| p.id) else { continue };
            let (start, end) = (clip.start, clip.start + clip.length);
            clips.push(ClipPlan { id: clip.id, lane: lane.id, pattern, start, end, first_row });
        }
    }
    clips.sort_by(|a, b| a.start.total_cmp(&b.start));
    clips
}

fn length(song: &Song) -> f64 {
    let ends = song.lanes.iter().flat_map(|lane| &lane.clips).map(|clip| clip.start + clip.length);
    ends.filter(|end| end.is_finite()).fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::Lane;

    #[test]
    fn a_plan_takes_over_what_belongs_to_patterns_and_lanes_that_did_not_change() {
        let mut song = Song::new();
        for id in [9, 3] {
            let (name, tracks, curves) = (String::new(), Vec::new(), Vec::new());
            song.patterns.push(Arc::new(Pattern { id: PatternId(id), name, rows: 16, lpb: 0, tracks, curves }));
            let (name, clips, envelopes) = (String::new(), Vec::new(), Vec::new());
            song.lanes.push(Arc::new(Lane { id: LaneId(id), name, muted: false, solo: false, tape: None, clips, envelopes }));
        }
        let first = Plan::compile(&song, None);
        song.pattern_mut(PatternId(9)).unwrap().rows = 32;
        song.lane_mut(LaneId(3)).unwrap().muted = true;
        let second = Plan::compile(&song, Some(&first));

        let score = |plan: &Plan, id| plan.patterns[plan.pattern(PatternId(id)).unwrap()].score.clone();
        assert!(Arc::ptr_eq(&score(&first, 3), &score(&second, 3)));
        assert!(!Arc::ptr_eq(&score(&first, 9), &score(&second, 9)));
        assert_eq!(second.pattern_length(PatternId(9)), Some(8.0));
        assert!(Arc::ptr_eq(&first.lanes[0], &second.lanes[0]));
        assert!(!Arc::ptr_eq(&first.lanes[1], &second.lanes[1]));
    }
}
