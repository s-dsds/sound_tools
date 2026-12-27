//! The audio thread side of the plugin.
//!
//! [`Player`] is everything the audio thread does apart from CLAP: it keeps the engine up to date
//! with the [`Core`], turns notes, expressions, controllers and the sustain pedal into engine
//! calls and renders. [`Processor`] feeds it the host's events at their frames.

use crate::core::{Command, Core, MAILBOX_LIMIT};
use crate::{MainThread, Shared};
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::event_types::NoteExpressionType;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::Match;
use clack_plugin::prelude::*;
use clack_plugin::process::audio::SampleType;
use horns_engine::{Engine, Expression};
use plugin_kit::DenormalGuard;

/// Telemetry is reported this often per second, whatever the host's block size.
const REPORTS: f64 = 90.0;

/// The audio thread's work, apart from CLAP. Created on the main thread; after that nothing in it
/// allocates, waits or frees.
pub struct Player {
    pub engine: Engine,
    /// Reused mailbox buffer, so taking commands never allocates.
    commands: Vec<Command>,
    /// Keys down, and keys let go of while the pedal is down.
    held: [bool; 128],
    pedalled: [bool; 128],
    /// The host's id of the latest note on each key, if it gave one.
    ids: [Option<u32>; 128],
    pedal: bool,
    /// Frames since telemetry was last reported.
    unreported: usize,
}

impl Player {
    /// An engine at `sample_rate` playing the core's sound.
    pub fn new(core: &Core, sample_rate: f64) -> Self {
        let mut engine = Engine::new(sample_rate);
        crate::params::read(&core.params, &mut engine.values);
        engine.reset();
        core.clear_commands();
        Self {
            engine,
            commands: Vec::with_capacity(MAILBOX_LIMIT + 8),
            held: [false; 128],
            pedalled: [false; 128],
            ids: [None; 128],
            pedal: false,
            unreported: 0,
        }
    }

    /// Takes the latest sound and the notes played in the editor from the core.
    pub fn receive(&mut self, core: &Core) {
        core.read_values(&mut self.engine.values);
        core.take_commands(&mut self.commands);
        // Taken out for the loop; an empty Vec does not allocate.
        let mut commands = std::mem::take(&mut self.commands);
        for command in commands.drain(..) {
            match command {
                Command::NoteOn { key, velocity } => self.key_on(key, velocity),
                Command::NoteOff(key) => self.key_off(key),
                Command::Bend(bend) => self.engine.pitch_bend(bend),
                Command::Wheel(value) => self.engine.mod_wheel(value),
                Command::AllOff => self.all_off(),
            }
        }
        self.commands = commands;
    }

    /// A key goes down. However softly: that velocity 0 is a release is only true of MIDI.
    pub fn key_on(&mut self, key: u8, velocity: f32) {
        let Some(held) = self.held.get_mut(usize::from(key)) else { return };
        *held = true;
        self.ids[usize::from(key)] = None;
        self.pedalled[usize::from(key)] = false;
        self.engine.note_on(key, velocity);
    }

    /// A key comes up: its note goes on while the pedal is down.
    pub fn key_off(&mut self, key: u8) {
        let Some(held) = self.held.get_mut(usize::from(key)) else { return };
        if !std::mem::take(held) {
            return;
        }
        if self.pedal {
            self.pedalled[usize::from(key)] = true;
        } else {
            self.engine.note_off(key);
        }
    }

    /// Cuts a key's note at once.
    pub fn key_choke(&mut self, key: u8) {
        if let Some(held) = self.held.get_mut(usize::from(key)) {
            *held = false;
            self.pedalled[usize::from(key)] = false;
            self.engine.choke(key);
        }
    }

    fn set_pedal(&mut self, down: bool) {
        self.pedal = down;
        if !down {
            for key in 0..128u8 {
                if std::mem::take(&mut self.pedalled[usize::from(key)]) {
                    self.engine.note_off(key);
                }
            }
        }
    }

    /// Lets go of every key, whatever the pedal says.
    pub fn keys_off(&mut self) {
        self.held = [false; 128];
        self.pedalled = [false; 128];
        self.engine.all_notes_off();
    }

    /// Silence within a few milliseconds.
    pub fn all_off(&mut self) {
        self.keys_off();
        self.engine.all_off();
    }

    /// Does `act` for every key a note event is about. When a host overlaps two notes on a key,
    /// the end of the first must not cut the second: the engine has one note per key.
    fn each_key(&mut self, key: Match<u16>, id: Option<u32>, act: impl Fn(&mut Self, u8)) {
        match (key, id) {
            (Match::Specific(key), id) => {
                let Some(latest) = self.ids.get(usize::from(key)).copied() else { return };
                if id.is_none() || latest.is_none() || id == latest {
                    act(self, key as u8);
                }
            }
            (Match::All, id) => {
                for key in 0..128 {
                    if id.is_none() || self.ids[usize::from(key)] == id {
                        act(self, key);
                    }
                }
            }
        }
    }

    /// A MIDI message, on any channel.
    pub fn midi(&mut self, data: [u8; 3]) {
        let (key, value) = (data[1] & 0x7f, data[2] & 0x7f);
        let amount = |v: u8| f32::from(v) / 127.0;
        match data[0] & 0xf0 {
            0x90 if value > 0 => self.key_on(key, amount(value)),
            0x80 | 0x90 => self.key_off(key),
            0xa0 => self.engine.expression(Some(key), Expression::Pressure, amount(value)),
            0xb0 => match key {
                1 => self.engine.mod_wheel(amount(value)),
                // Breath controller and expression pedal.
                2 | 11 => self.engine.pedal(amount(value)),
                64 => self.set_pedal(value >= 64),
                120 => self.all_off(),
                121 => {
                    self.engine.mod_wheel(0.0);
                    self.engine.pitch_bend(0.0);
                    self.engine.pressure(0.0);
                    self.engine.pedal(1.0);
                    self.set_pedal(false);
                }
                123 => self.keys_off(),
                _ => {}
            },
            0xd0 => self.engine.pressure(amount(key)),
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

    /// Silences everything at once and forgets keys, pedal, wheels and expressions.
    pub fn reset(&mut self) {
        self.held = [false; 128];
        self.pedalled = [false; 128];
        self.pedal = false;
        self.engine.reset();
    }

    /// Applies a host event.
    fn event(&mut self, core: &Core, event: &UnknownEvent) {
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Some(key) = e.key().into_specific().filter(|key| *key < 128) {
                    self.key_on(key as u8, e.velocity() as f32);
                    self.ids[usize::from(key)] = e.note_id().into_specific();
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => self.each_key(e.key(), e.note_id().into_specific(), Self::key_off),
            Some(CoreEventSpace::NoteChoke(e)) => self.each_key(e.key(), e.note_id().into_specific(), Self::key_choke),
            Some(CoreEventSpace::NoteExpression(e)) => {
                let value = e.value() as f32;
                let what = match e.expression_type() {
                    Some(NoteExpressionType::Tuning) => (Expression::Tuning, value),
                    Some(NoteExpressionType::Volume) => (Expression::Volume, value),
                    // 0 left, 1 right.
                    Some(NoteExpressionType::Pan) => (Expression::Pan, 2.0 * value - 1.0),
                    Some(NoteExpressionType::Pressure) => (Expression::Pressure, value),
                    Some(NoteExpressionType::Vibrato) => (Expression::Vibrato, value),
                    // Half is as it was.
                    Some(NoteExpressionType::Brightness) => (Expression::Brightness, 2.0 * value - 1.0),
                    _ => return,
                };
                match (e.key(), e.note_id().into_specific()) {
                    (Match::All, None) => self.engine.expression(None, what.0, what.1),
                    (key, id) => self.each_key(key, id, |this, key| this.engine.expression(Some(key), what.0, what.1)),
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

/// The main output as the host gave it: `right` is None for a mono port. Channels past the second
/// and further ports are filled with silence. Like the other plugins here, a main port with only
/// 64-bit buffers is an error.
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
        let spare = plugin_kit::audio::spare_channel(config.max_frames_count);
        Ok(Self { core, player: Player::new(core, config.sample_rate), spare })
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
