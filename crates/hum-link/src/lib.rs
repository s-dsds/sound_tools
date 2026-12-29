//! What the rest of Hum sees of its engine.
//!
//! The views, the operations, the MCP server and the program itself talk to the engine through [`Link`] and
//! nothing else. The real engine implements it; [`Fake`] stands in for it in tests, so that a view or an operation
//! can be tested without plugins, threads or a sound card.
//!
//! Everything here is called on the main thread. Nothing blocks for long except [`Link::render`].

mod fake;
mod types;

pub use fake::Fake;
pub use types::{Happened, NoteSeen, Output, Play, PluginChoice, Point, Recorded, Render, Rendered, RunUp, Source, Status, Template};

use hum_song::{CableId, MachineId, ParamTarget, SampleId, Song};
use sample_kit::sample::{Peaks, SampleData};
use std::path::Path;
use std::sync::Arc;

pub type Result<T> = std::result::Result<T, String>;

pub trait Link {
    /// The engine as itself, for code that knows which one it has: tests reach the [`Fake`] this way.
    fn as_any(&mut self) -> &mut dyn std::any::Any;

    // The song.

    /// The song as it is now. Called after every edit and every undo; cheap when little changed. The engine loads
    /// and removes plugins, rewires, and takes over patterns, clips and parameter values as needed.
    fn set_song(&mut self, song: &Arc<Song>);

    /// Writes what the plugins hold into the song: their state and their parameters' values and lists. Before
    /// saving, before rendering, and before a machine is removed (so that undo brings it back as it was).
    fn capture(&mut self, song: &mut Song);

    /// The machines whose plugins would not say at the last [`capture`](Self::capture) what they hold. The song has
    /// what it knew of them before, and the next capture asks them again.
    fn not_captured(&self) -> Vec<MachineId> {
        Vec::new()
    }

    // Plugins.

    /// What is installed, as last scanned.
    fn plugins(&self) -> Vec<PluginChoice>;

    /// Looks for plugins again. Slow.
    fn rescan(&mut self) -> Result<usize>;

    /// What a plugin offers, to add it to the song as a machine: loads it for a moment if need be.
    fn template(&mut self, format: &str, id: &str) -> Result<Template>;

    /// The plugin's own words for a value of a parameter ("-6.0 dB", "Saw").
    fn param_text(&mut self, target: ParamTarget, plain: f64) -> Option<String>;

    /// The sounds (presets) a plugin brings, as (group, name), in its own order. Empty if it has none to offer.
    fn sounds(&mut self, machine: MachineId) -> Vec<(String, String)>;
    /// Loads one of them by its place in that list. The machine's parameters change: [`capture`](Self::capture)
    /// afterwards brings them into the song.
    fn load_sound(&mut self, machine: MachineId, index: usize) -> Result<()>;

    fn has_editor(&self, machine: MachineId) -> bool;
    /// Opens the plugin's own window, or brings it to the front.
    fn open_editor(&mut self, machine: MachineId) -> Result<()>;
    fn close_editor(&mut self, machine: MachineId);

    // Transport.

    fn status(&self) -> Status;
    fn play(&mut self, what: Play);
    fn stop(&mut self);
    fn seek(&mut self, beat: f64);

    // Playing by hand.

    /// A note on the machine of an instrument, now. Not part of the song.
    fn note_on(&mut self, instrument: u8, key: u8, velocity: f32);
    fn note_off(&mut self, instrument: u8, key: u8);
    /// Everything quiet at once.
    fn hush(&mut self);
    /// Where notes from MIDI devices go when no cable says otherwise.
    fn follow(&mut self, instrument: u8);
    /// A parameter moved by hand, now. Control cables follow. An edit of the song comes separately, if at all.
    fn set_param(&mut self, target: ParamTarget, plain: f64);
    /// The value a parameter has at this moment, automation included.
    fn param_now(&self, target: ParamTarget) -> Option<f64>;

    // Looking and listening.

    /// Peak, left and right, since this was last asked. Linear.
    fn level(&mut self, point: Point) -> (f32, f32);
    /// Sets what watch `slot` (0 to 3) looks at, for [`scope`](Self::scope).
    fn watch(&mut self, slot: usize, point: Option<Point>);
    /// Appends the frames that passed the watched point since the last call (never more than a second).
    fn scope(&mut self, slot: usize, out: &mut Vec<[f32; 2]>);
    /// How many frames [`scope`](Self::scope) had to leave out since the watch was set, because nobody asked in time.
    fn scope_lost(&self, _slot: usize) -> u64 {
        0
    }
    /// Appends the notes that went through a note cable since the last call.
    fn notes_seen(&mut self, cable: CableId, out: &mut Vec<NoteSeen>);
    /// What the engine noticed since the last call: see [`Happened`].
    fn happened(&mut self, out: &mut Vec<Happened>);

    // Samples.

    /// The decoded sound of a sample of the pool. None while it is still loading (a `Happened::SampleReady` follows).
    fn sound(&mut self, sample: SampleId) -> Option<Arc<SampleData>>;
    fn peaks(&mut self, sample: SampleId) -> Option<Arc<Peaks>>;
    /// Plays a sound straight to the output, outside the song: for the sample editor and the file browser.
    fn audition(&mut self, sound: Arc<SampleData>, frames: std::ops::Range<usize>, looped: bool);
    fn audition_stop(&mut self);

    // Rendering and recording.

    /// Plays the given song (not necessarily the current one) from start to end into memory or a file, as fast as
    /// it goes, with plugins of its own. `progress` gets 0 to 1 and returns false to give up.
    fn render(&mut self, what: &Render, progress: &mut dyn FnMut(f32) -> bool) -> Result<Rendered>;

    /// Starts writing what passes a point into a sound file, as the song plays or as one plays by hand.
    fn record_start(&mut self, point: Point, file: &Path) -> Result<()>;
    fn record_stop(&mut self) -> Result<Recorded>;

    // The sound card and MIDI devices.

    /// Output devices as (name, description).
    fn outputs(&self) -> Vec<(String, String)>;
    /// The one that is open now, or why there is none.
    fn output(&self) -> Output {
        Output::default()
    }
    /// Opens a device; the empty name closes the output.
    fn open_output(&mut self, device: &str, sample_rate: u32, period_frames: u32) -> Result<()>;
    fn sources(&self) -> Vec<Source>;
    fn connect_source(&mut self, id: u32, on: bool);
}
