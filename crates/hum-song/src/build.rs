//! Making a song in a few lines, for tests and demo songs.

use crate::{CableId, ClipId, Edit, LaneId, MachineId, Param, ParamTarget, PatternId, PluginRef, Ports, SampleId, Song};
use crate::{TrackSpec, MASTER_TEMPO, MASTER_VOLUME};

/// A song in the making. Every function panics with the reason if the song would not take the edit: this is for
/// code that knows what it does. `song` is open, for everything that is not here.
///
/// ```
/// use hum_song::{Builder, TrackSpec};
/// let mut b = Builder::new("Four notes", 170.0);
/// let bass = b.synth("Bass", &["Cutoff", "Offset"]);
/// let number = b.instrument(bass);
/// let tracks = [TrackSpec::notes("Bass", number, 1).value(bass, 0)];
/// let pattern = b.pattern("A", 16, &tracks, "00: C-3 .. 7F  40~ \n 04: G-3 \n 08: C-4  80 \n 0C: ===");
/// b.play(pattern, 0.0);
/// b.play(pattern, 4.0);
/// assert_eq!(b.build().length(), 8.0);
/// ```
#[derive(Clone, Debug)]
pub struct Builder {
    pub song: Song,
}

#[track_caller]
fn must<T>(edit: Edit<T>) -> T {
    match edit {
        Ok(value) => value,
        Err(why) => panic!("{why}"),
    }
}

impl Builder {
    #[track_caller]
    pub fn new(title: &str, tempo: f64) -> Self {
        let mut song = Song::new();
        song.title = title.to_owned();
        let target = ParamTarget { machine: song.master_id(), param: MASTER_TEMPO };
        must(song.set_param(target, tempo));
        Self { song }
    }

    /// A stand-in for a plugin that plays notes: a note input, an audio output cabled to the master, and parameters
    /// from 0 to 1 with ids from 0 on.
    #[track_caller]
    pub fn synth(&mut self, name: &str, params: &[&str]) -> MachineId {
        let ports = Ports { note_in: vec!["Notes".to_owned()], audio_out: vec!["Out".to_owned()], ..Ports::default() };
        self.stand_in(name, ports, params)
    }

    /// A stand-in for a plugin that changes sound, cabled to the master.
    #[track_caller]
    pub fn effect(&mut self, name: &str, params: &[&str]) -> MachineId {
        let ports = Ports { audio_in: vec!["In".to_owned()], audio_out: vec!["Out".to_owned()], ..Ports::default() };
        self.stand_in(name, ports, params)
    }

    #[track_caller]
    fn stand_in(&mut self, name: &str, ports: Ports, params: &[&str]) -> MachineId {
        let id = format!("test.{}", name.to_lowercase().replace(' ', "-"));
        let params = params.iter().zip(0..).map(|(name, id)| Param::unit(id, name)).collect();
        self.plugin(name, &id, ports, params)
    }

    /// A CLAP plugin by its id, cabled to the master from its first audio output if it has one.
    #[track_caller]
    pub fn plugin(&mut self, name: &str, id: &str, ports: Ports, params: Vec<Param>) -> MachineId {
        let plugin = PluginRef { format: "clap".to_owned(), id: id.to_owned(), name: name.to_owned(), path: String::new() };
        let place = (24 * (self.song.machines.len() as i32 % 4), 6 * (self.song.machines.len() as i32 / 4));
        let has_output = !ports.audio_out.is_empty();
        let machine = must(self.song.add_plugin(name, plugin, ports, params, place));
        if has_output {
            must(self.song.connect_audio(machine, self.song.master_id()));
        }
        machine
    }

    /// Takes the sound of a machine away from the master and sends it through another one.
    #[track_caller]
    pub fn through(&mut self, from: MachineId, effect: MachineId) -> CableId {
        let master = self.song.master_id();
        let to_master = self.song.cables_out_of(from).find(|cable| cable.to == master).map(|cable| cable.id);
        if let Some(cable) = to_master {
            must(self.song.disconnect(cable));
        }
        must(self.song.connect_audio(from, effect))
    }

    /// The next free instrument number for a machine.
    #[track_caller]
    pub fn instrument(&mut self, machine: MachineId) -> u8 {
        must(self.song.add_instrument(machine, None, ""))
    }

    /// Sets a parameter by its name.
    #[track_caller]
    pub fn set(&mut self, machine: MachineId, param: &str, plain: f64) -> &mut Self {
        let target = self.param(machine, param);
        must(self.song.set_param(target, plain));
        self
    }

    /// A parameter by its name.
    #[track_caller]
    pub fn param(&self, machine: MachineId, name: &str) -> ParamTarget {
        let of = self.song.machine(machine).expect("the machine exists");
        let param = of.params.iter().find(|param| param.name.eq_ignore_ascii_case(name));
        let param = param.unwrap_or_else(|| panic!("\"{}\" has no parameter \"{name}\"", of.name)).id;
        ParamTarget { machine, param }
    }

    /// The master's level, 0 to 1.
    #[track_caller]
    pub fn volume(&mut self, level: f64) -> &mut Self {
        let target = ParamTarget { machine: self.song.master_id(), param: MASTER_VOLUME };
        must(self.song.set_param(target, level));
        self
    }

    /// A pattern from text; see [`Pattern::set_text`](crate::Pattern::set_text).
    #[track_caller]
    pub fn pattern(&mut self, name: &str, rows: u32, tracks: &[TrackSpec], text: &str) -> PatternId {
        let id = must(self.song.add_pattern(name, rows, tracks));
        must(self.song.edit_pattern(id, |pattern| Ok(pattern.set_text(text)?)));
        id
    }

    /// The first lane with this name, made if there is none.
    pub fn lane(&mut self, name: &str) -> LaneId {
        let there = self.song.lanes.iter().find(|lane| lane.name == name).map(|lane| lane.id);
        there.unwrap_or_else(|| self.song.add_lane(name))
    }

    /// Plays a pattern once from a beat on, in the first lane.
    #[track_caller]
    pub fn play(&mut self, pattern: PatternId, start: f64) -> ClipId {
        let lane = self.song.lanes.first().map(|lane| lane.id);
        let lane = lane.unwrap_or_else(|| self.song.add_lane("Song"));
        self.clip(lane, pattern, start)
    }

    #[track_caller]
    pub fn clip(&mut self, lane: LaneId, pattern: PatternId, start: f64) -> ClipId {
        must(self.song.add_pattern_clip(lane, pattern, start))
    }

    /// A stereo sample at 48 kHz.
    #[track_caller]
    pub fn sample(&mut self, name: &str, file: &str, frames: u64) -> SampleId {
        must(self.song.add_sample(name, file, frames, 48_000, 2))
    }

    #[track_caller]
    pub fn audio(&mut self, lane: LaneId, sample: SampleId, start: f64) -> ClipId {
        must(self.song.add_audio_clip(lane, sample, start))
    }

    /// The finished song. Panics if something in it is wrong, which can only be after changes to `song` by hand.
    #[track_caller]
    pub fn build(self) -> Song {
        let problems = self.song.validate();
        assert!(problems.is_empty(), "the song has problems: {problems:#?}");
        self.song
    }
}
