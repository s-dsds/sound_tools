use hum_song::{CableId, MachineId, Param, ParamTarget, PatternId, PluginRef, Ports, SampleId, Song};
use sample_kit::sample::SampleData;
use std::path::PathBuf;
use std::sync::Arc;

/// Where the engine is, for the transport line and the play cursors.
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    /// A sound card is open.
    pub running: bool,
    pub playing: bool,
    /// Beats from the song's start. Stands still when stopped.
    pub beat: f64,
    /// By how many beats that is ahead of what is heard at this moment: the sound card has a buffer.
    pub ahead: f64,
    pub tempo: f64,
    /// Some while a single pattern is auditioned outside the arrangement: the pattern and the row it is at.
    pub pattern: Option<(PatternId, f64)>,
    pub sample_rate: u32,
    /// Share of the available time that the audio thread uses, 0 to 1.
    pub load: f32,
    pub underruns: u32,
    /// Some while a recording runs: where from, and the frames so far.
    pub recording: Option<(Point, u64)>,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            running: false,
            playing: false,
            beat: 0.0,
            ahead: 0.0,
            tempo: 125.0,
            pattern: None,
            sample_rate: 48_000,
            load: 0.0,
            underruns: 0,
            recording: None,
        }
    }
}

/// The sound card, for the setup screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    /// The device that is open; empty for none.
    pub device: String,
    /// What it agreed to, which may be something else than what was asked for.
    pub sample_rate: u32,
    pub period_frames: u32,
    /// Why there is none although one was wanted: it did not open, or it stopped by itself.
    pub trouble: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Play {
    /// The arrangement, from a beat.
    Song { from: f64 },
    /// One pattern alone, as its clips would play it.
    Pattern { pattern: PatternId, from_row: u32, looped: bool },
}

/// A place where sound passes: it can be metered, watched, rendered and recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Point {
    /// What goes to the sound card.
    Master,
    /// An output port of a machine.
    Machine { machine: MachineId, port: u16 },
    /// An audio cable, after its gain.
    Cable(CableId),
}

/// A plugin that could be added to the song.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginChoice {
    pub format: String,
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub path: String,
    /// Makes sound from notes; otherwise it is an effect.
    pub instrument: bool,
    pub features: Vec<String>,
}

/// What a plugin offers, as a machine of the song would record it.
#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub plugin: PluginRef,
    pub ports: Ports,
    pub params: Vec<Param>,
}

/// How a render that starts in the middle of a song gets there. What is played on the way is not in the sound.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum RunUp {
    /// Not at all: from a silence, and without the notes that began before.
    #[default]
    None,
    /// The song begins some seconds earlier, and as early as the notes began that are held there if that is not too far.
    /// Notes, parameters and tempo are as they are at that place of the song.
    Short,
    /// From this beat on, if it is earlier. From 0 the samples are those of a render of the whole song.
    From(f64),
}

/// An offline render.
#[derive(Clone, Debug)]
pub struct Render {
    pub song: Arc<Song>,
    /// One pattern alone instead of the arrangement; `from` and `to` are then beats from its top.
    pub pattern: Option<PatternId>,
    pub from: f64,
    pub run_up: RunUp,
    pub to: f64,
    /// Seconds rendered after `to`, with the song stopped, for what rings on.
    pub tail: f64,
    pub point: Point,
    pub sample_rate: u32,
    /// Written as a WAV file if given.
    pub file: Option<PathBuf>,
    /// 16, 24 or 32 (float).
    pub bits: u8,
    /// Also keep the sound in memory and hand it back.
    pub keep: bool,
}

#[derive(Clone)]
pub struct Rendered {
    /// The beat at which the song began to play, unheard until the start of the render.
    pub began: f64,
    pub sound: Option<Arc<SampleData>>,
    pub file: Option<PathBuf>,
    pub frames: u64,
    pub sample_rate: u32,
    /// Linear.
    pub peak: f32,
    /// Outputs that carried sound and have no cable, of machines of which another output has one: the machine, the output
    /// and its peak.
    pub leads_nowhere: Vec<(MachineId, u16, f32)>,
    /// Integrated loudness, about as the broadcast standard measures it. Very low for silence.
    pub loudness: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recorded {
    pub file: PathBuf,
    pub frames: u64,
    pub sample_rate: u32,
    /// The beat at which the recording began, if the song was playing.
    pub started_at: Option<f64>,
}

/// A MIDI device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: u32,
    pub name: String,
    pub connected: bool,
}

/// A note that went through a note cable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteSeen {
    pub key: u8,
    /// 0 for a note that ended.
    pub velocity: f32,
    /// The song's beat when it passed.
    pub beat: f64,
}

/// What the engine noticed by itself. The program answers each (mostly with an edit of the song).
#[derive(Clone, Debug, PartialEq)]
pub enum Happened {
    /// A parameter was moved in a plugin's own window.
    ParamMoved { target: ParamTarget, plain: f64 },
    /// It was taken hold of, or let go: one undo step lies between the two.
    ParamHeld { target: ParamTarget, held: bool },
    /// A plugin says its state changed (a preset was chosen in its window).
    StateChanged(MachineId),
    /// A plugin changed its list of parameters or its ports: ask [`Link::capture`](crate::Link::capture) for them.
    ShapeChanged(MachineId),
    /// A plugin could not be found or loaded, or failed while running.
    MachineFailed { machine: MachineId, why: String },
    EditorClosed(MachineId),
    /// A note played on a MIDI device, or by hand while the song runs: for writing it into a pattern. The beat is the one
    /// that was heard as it was played.
    NotePlayed { instrument: u8, key: u8, velocity: f32, beat: f64 },
    NoteReleased { instrument: u8, key: u8, beat: f64 },
    /// A controller was moved on a MIDI device.
    Controller { source: u32, channel: u8, number: u8, value: u8 },
    SampleReady(SampleId),
    SampleFailed { sample: SampleId, why: String },
    SourcesChanged,
    /// For the status line.
    Message(String),
}

impl From<CableId> for Point {
    fn from(cable: CableId) -> Self {
        Point::Cable(cable)
    }
}
