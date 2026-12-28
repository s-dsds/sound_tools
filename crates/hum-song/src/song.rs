//! The whole song.

use crate::serial::is_default;
use crate::{
    Cable, Lane, LaneId, Machine, MachineId, MachineKind, Marker, Param, ParamTarget, Pattern, PatternId, Ports, Sample,
    SampleId, MASTER_TEMPO, MASTER_VOLUME,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Version of the song file. Raised when an older program could not read the file any more, or would lose work with it: a
/// key that it does not know is told of, but not kept.
pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Song {
    pub format: u32,
    pub title: String,
    pub author: String,
    /// Free text that travels with the song.
    pub message: String,
    /// Rows in a beat, for patterns that do not say.
    pub lpb: u8,
    /// Ticks in a row: how finely slides, vibrato and retriggers of the effect columns run.
    pub tpl: u8,
    /// Quarter notes in a bar.
    pub beats_per_bar: u8,
    pub machines: Vec<Arc<Machine>>,
    pub cables: Vec<Cable>,
    /// The boxes stand where the layout put them, and it may move them when machines or cables change
    /// ([`stay_tidy`](Self::stay_tidy)). False once somebody has moved one, and in files from before there was a layout.
    #[serde(default, skip_serializing_if = "is_default")]
    pub tidy: bool,
    /// What the instrument column of a pattern names. Sorted by number.
    pub instruments: Vec<Instrument>,
    pub patterns: Vec<Arc<Pattern>>,
    pub lanes: Vec<Arc<Lane>>,
    pub samples: Vec<Arc<Sample>>,
    pub markers: Vec<Marker>,
    pub loop_on: bool,
    /// Beats.
    pub loop_start: f64,
    pub loop_end: f64,
    /// The next id to hand out, shared by all kinds of ids.
    pub next_id: u32,
}

/// A number that notes can name, and the machine that plays them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instrument {
    /// 1 to 255.
    pub number: u8,
    #[serde(default)]
    pub name: String,
    pub machine: MachineId,
    /// Semitones added to every note.
    #[serde(default, skip_serializing_if = "is_default")]
    pub transpose: i8,
    /// The parameter that the sample-offset command (`Oxx`) sets before a note, if the machine has one.
    #[serde(default, skip_serializing_if = "is_default")]
    pub offset_param: Option<u32>,
    /// The parameter that the free command (`Zxx`) sets.
    #[serde(default, skip_serializing_if = "is_default")]
    pub z_param: Option<ParamTarget>,
}

impl Default for Song {
    fn default() -> Self {
        Self::new()
    }
}

impl Song {
    /// An empty song: a master at 125 beats per minute and nothing else.
    pub fn new() -> Self {
        let param = |id, name: &str, min, max, value| Param {
            id,
            name: name.to_owned(),
            module: String::new(),
            min,
            max,
            default: value,
            value,
            stepped: false,
            hidden: false,
            automatable: true,
        };
        let master = Machine {
            id: MachineId(0),
            name: "Master".to_owned(),
            kind: MachineKind::Master,
            place: (0, 0),
            muted: false,
            bypassed: false,
            solo: false,
            ports: Ports { audio_in: vec!["In".to_owned()], ..Ports::default() },
            params: vec![param(MASTER_VOLUME, "Volume", 0.0, 1.0, 1.0), param(MASTER_TEMPO, "Tempo", 20.0, 999.0, 125.0)],
            state: None,
        };
        Self {
            format: FORMAT,
            title: String::new(),
            author: String::new(),
            message: String::new(),
            lpb: 4,
            tpl: 6,
            beats_per_bar: 4,
            machines: vec![Arc::new(master)],
            cables: Vec::new(),
            tidy: true,
            instruments: Vec::new(),
            patterns: Vec::new(),
            lanes: Vec::new(),
            samples: Vec::new(),
            markers: Vec::new(),
            loop_on: false,
            loop_start: 0.0,
            loop_end: 16.0,
            next_id: 1,
        }
    }

    /// A number no part of this song has had.
    pub fn fresh_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn machine(&self, id: MachineId) -> Option<&Machine> {
        self.machines.iter().find(|m| m.id == id).map(|m| &**m)
    }

    /// For changing it: the copy of the song gets a machine of its own.
    pub fn machine_mut(&mut self, id: MachineId) -> Option<&mut Machine> {
        self.machines.iter_mut().find(|m| m.id == id).map(Arc::make_mut)
    }

    pub fn master(&self) -> &Machine {
        self.machines.iter().find(|m| m.kind == MachineKind::Master).expect("a song always has a master")
    }

    /// The tempo the song starts with.
    pub fn tempo(&self) -> f64 {
        self.master().params.iter().find(|p| p.id == MASTER_TEMPO).map_or(125.0, |p| p.value)
    }

    pub fn pattern(&self, id: PatternId) -> Option<&Pattern> {
        self.patterns.iter().find(|p| p.id == id).map(|p| &**p)
    }

    pub fn pattern_mut(&mut self, id: PatternId) -> Option<&mut Pattern> {
        self.patterns.iter_mut().find(|p| p.id == id).map(Arc::make_mut)
    }

    pub fn lane(&self, id: LaneId) -> Option<&Lane> {
        self.lanes.iter().find(|l| l.id == id).map(|l| &**l)
    }

    pub fn lane_mut(&mut self, id: LaneId) -> Option<&mut Lane> {
        self.lanes.iter_mut().find(|l| l.id == id).map(Arc::make_mut)
    }

    pub fn sample(&self, id: SampleId) -> Option<&Sample> {
        self.samples.iter().find(|s| s.id == id).map(|s| &**s)
    }

    pub fn sample_mut(&mut self, id: SampleId) -> Option<&mut Sample> {
        self.samples.iter_mut().find(|s| s.id == id).map(Arc::make_mut)
    }

    pub fn instrument(&self, number: u8) -> Option<&Instrument> {
        self.instruments.iter().find(|i| i.number == number)
    }

    /// Rows in a beat for this pattern.
    pub fn lpb_of(&self, pattern: &Pattern) -> u8 {
        if pattern.lpb == 0 {
            self.lpb.max(1)
        } else {
            pattern.lpb
        }
    }
}
