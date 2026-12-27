//! The audio thread side of the plugin.
//!
//! [`Player`] is everything the audio thread does apart from CLAP: it keeps the engine up to date with the
//! [`Core`], turns notes, controllers and expressions into engine calls and renders. [`Processor`] feeds it
//! the host's events at their frames.

use crate::core::{Command, Core, MAILBOX_LIMIT};
use crate::{MainThread, Shared};
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::event_types::NoteExpressionType;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::Match;
use clack_plugin::prelude::*;
use clack_plugin::process::audio::SampleType;
use keys_engine::Engine;
use plugin_kit::DenormalGuard;

/// Telemetry is reported this often per second, whatever the host's block size.
const REPORTS: f64 = 60.0;

/// The audio thread's work, apart from CLAP. Created on the main thread; after that nothing in it
/// allocates, waits or frees.
pub struct Player {
    pub engine: Engine,
    /// Reused mailbox buffer, so taking commands never allocates.
    commands: Vec<Command>,
    /// The host's id of the latest note on each key, if it gave one.
    ids: [Option<u32>; 128],
    /// Frames since telemetry was last reported.
    unreported: usize,
}

impl Player {
    /// An engine at `sample_rate` for blocks of up to `max_frames`, playing the core's sound.
    pub fn new(core: &Core, sample_rate: f64, max_frames: usize) -> Self {
        let mut engine = Engine::new(sample_rate, max_frames.max(1));
        crate::params::read(&core.params, &mut engine.values);
        core.clear_commands();
        Self { engine, commands: Vec::with_capacity(MAILBOX_LIMIT + 8), ids: [None; 128], unreported: 0 }
    }

    /// Takes the latest sound and the notes played in the editor from the core.
    pub fn receive(&mut self, core: &Core) {
        core.refresh(&mut self.engine.values);
        core.take_commands(&mut self.commands);
        for command in self.commands.drain(..) {
            match command {
                Command::NoteOn { key, velocity } => {
                    if let Some(id) = self.ids.get_mut(usize::from(key)) {
                        *id = None;
                        self.engine.note_on(key, velocity);
                    }
                }
                Command::NoteOff(key) => self.engine.note_off(key),
                Command::Bend(bend) => self.engine.pitch_bend(bend),
                Command::AllOff => self.engine.all_off(),
            }
        }
    }

    /// A key goes down. However softly: that velocity 0 is a release is only true of MIDI.
    pub fn key_on(&mut self, key: u8, velocity: f32, id: Option<u32>) {
        if let Some(held) = self.ids.get_mut(usize::from(key)) {
            *held = id;
            self.engine.note_on(key, velocity);
        }
    }

    /// Whether the end of note `id` (None: any note) on `key` is about the latest note there. A key has one
    /// tine; when a host overlaps two notes on it, the end of the first must not damp the second.
    fn is_latest(&self, key: u8, id: Option<u32>) -> bool {
        let latest = self.ids.get(usize::from(key)).copied().flatten();
        id.is_none() || latest.is_none() || id == latest
    }

    /// Runs `what` for the keys a note event is about. False if it is about every key there is.
    fn for_keys(&mut self, key: Match<u16>, id: Option<u32>, what: impl Fn(&mut Engine, u8)) -> bool {
        match (key, id) {
            (Match::Specific(key), id) => {
                if let Some(key) = u8::try_from(key).ok().filter(|key| *key < 128 && self.is_latest(*key, id)) {
                    what(&mut self.engine, key);
                }
                true
            }
            (Match::All, Some(id)) => {
                for key in (0..128u8).filter(|key| self.ids[usize::from(*key)] == Some(id)) {
                    what(&mut self.engine, key);
                }
                true
            }
            (Match::All, None) => false,
        }
    }

    /// A MIDI message, on any channel.
    pub fn midi(&mut self, data: [u8; 3]) {
        let (key, value) = (data[1] & 0x7f, data[2] & 0x7f);
        let amount = f32::from(value) / 127.0;
        match data[0] & 0xf0 {
            0x90 if value > 0 => self.key_on(key, amount, None),
            0x80 | 0x90 => self.engine.note_off(key),
            0xb0 => match key {
                64 => self.engine.pedal(amount),
                120 => self.engine.all_off(),
                121 => {
                    self.engine.pitch_bend(0.0);
                    self.engine.pedal(0.0);
                }
                123 => self.engine.all_notes_off(),
                _ => {}
            },
            0xe0 => {
                let wheel = f32::from(u16::from(value) << 7 | u16::from(key)) - 8192.0;
                // One step fewer upwards than downwards; both ends reach the full bend.
                self.engine.pitch_bend(wheel / if wheel > 0.0 { 8191.0 } else { 8192.0 });
            }
            _ => {}
        }
    }

    /// Renders the next frames over what `left` and `right` hold.
    pub fn render(&mut self, core: &Core, left: &mut [f32], right: &mut [f32]) {
        self.engine.process(left, right);
        self.unreported += left.len();
        if self.unreported as f64 * REPORTS >= self.engine.sample_rate() {
            self.unreported = 0;
            core.store_telemetry(&self.engine.telemetry());
        }
    }

    /// Silences everything at once and forgets keys, pedal and expressions.
    pub fn reset(&mut self) {
        self.ids = [None; 128];
        self.engine.reset();
    }

    /// Applies a host event.
    fn event(&mut self, core: &Core, event: &UnknownEvent) {
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Some(key) = e.key().into_specific().and_then(|k| u8::try_from(k).ok()) {
                    self.key_on(key, e.velocity() as f32, e.note_id().into_specific());
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => {
                if !self.for_keys(e.key(), e.note_id().into_specific(), |engine, key| engine.note_off(key)) {
                    self.engine.all_notes_off();
                }
            }
            Some(CoreEventSpace::NoteChoke(e)) => {
                if !self.for_keys(e.key(), e.note_id().into_specific(), |engine, key| engine.choke(key)) {
                    self.engine.all_off();
                }
            }
            Some(CoreEventSpace::NoteExpression(e)) => {
                let value = e.value() as f32;
                let change: fn(&mut Engine, Option<u8>, f32) = match e.expression_type() {
                    Some(NoteExpressionType::Volume) => Engine::note_gain,
                    Some(NoteExpressionType::Tuning) => Engine::note_tuning,
                    _ => return,
                };
                if value.is_finite() && !self.for_keys(e.key(), e.note_id().into_specific(), |engine, key| change(engine, Some(key), value)) {
                    change(&mut self.engine, None, value);
                }
            }
            Some(CoreEventSpace::Midi(e)) => self.midi(e.data()),
            Some(CoreEventSpace::ParamValue(e)) => {
                if let Some(index) = core.params.apply_value(e) {
                    self.engine.values[index] = core.params.get(index) as f32;
                }
            }
            _ => {}
        }
    }
}

/// The main output as the host gave it: `right` is None for a mono port. Channels past the second and
/// further ports are filled with silence. Like the other plugins here, a main port with only 64-bit buffers
/// is an error.
fn output<'a>(audio: &'a mut Audio<'_>) -> Result<(&'a mut [f32], Option<&'a mut [f32]>), PluginError> {
    let mut main = None;
    for (index, mut port) in audio.output_ports().enumerate() {
        match port.channels()? {
            SampleType::F32(channels) | SampleType::Both(channels, _) => {
                let mut channels = channels.into_iter();
                if index == 0 {
                    let left = channels.next().ok_or(PluginError::Message("output port has no channels"))?;
                    main = Some((left, channels.next()));
                }
                channels.for_each(|c| c.fill(0.0));
            }
            SampleType::F64(_) if index == 0 => return Err(PluginError::Message("expected 32-bit output")),
            SampleType::F64(channels) => channels.into_iter().for_each(|c| c.fill(0.0)),
        }
    }
    main.ok_or(PluginError::Message("no audio output"))
}

pub struct Processor<'a> {
    core: &'a Core,
    player: Player,
    /// Right channel when the host gives a mono output.
    spare: Vec<f32>,
}

impl<'a> PluginAudioProcessor<'a, Shared<'a>, MainThread<'a>> for Processor<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        _main_thread: &MainThread<'a>,
        shared: &'a Shared<'a>,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let core: &Core = &shared.core;
        Ok(Self {
            core,
            player: Player::new(core, config.sample_rate, config.max_frames_count as usize),
            spare: plugin_kit::audio::spare_channel(config.max_frames_count),
        })
    }

    fn process(&mut self, _process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        self.player.receive(self.core);
        let frames = audio.frames_count() as usize;
        let (left, right) = output(&mut audio)?;
        let mono = right.is_none();
        // Out of `self` while events are handled; an empty Vec does not allocate.
        let mut spare = std::mem::take(&mut self.spare);
        let result = match right.or_else(|| spare.get_mut(..frames)) {
            Some(right) => {
                self.play(left, right, events.input);
                if mono {
                    for (l, r) in left.iter_mut().zip(&*right) {
                        *l = 0.5 * (*l + *r);
                    }
                }
                Ok(ProcessStatus::Continue)
            }
            None => Err(PluginError::Message("block larger than announced")),
        };
        self.spare = spare;
        self.core.edits.drain_into(&self.core.params, events.output, 0);
        result
    }

    fn reset(&mut self) {
        self.player.reset();
    }
}

impl Processor<'_> {
    /// Renders the block with the host's events at their frames.
    fn play(&mut self, left: &mut [f32], right: &mut [f32], input: &InputEvents) {
        let frames = left.len().min(right.len());
        let mut done = 0;
        for batch in input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            self.player.render(self.core, &mut left[done..until], &mut right[done..until]);
            done = until;
            for event in batch.events() {
                self.player.event(self.core, event);
            }
        }
        self.player.render(self.core, &mut left[done..frames], &mut right[done..frames]);
    }
}

impl PluginAudioProcessorParams for Processor<'_> {
    fn flush(&mut self, input: &InputEvents, output: &mut OutputEvents) {
        for event in input {
            self.player.event(self.core, event);
        }
        self.core.edits.drain_into(&self.core.params, output, 0);
    }
}
