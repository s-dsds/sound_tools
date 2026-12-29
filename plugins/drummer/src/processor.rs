//! The audio thread side of the plugin.
//!
//! [`Player`] is everything the audio thread does apart from CLAP's buffers: it keeps the engine up to date with the
//! [`Core`] and turns events into engine calls. [`Processor`] feeds it the host's events at their frames and hands the
//! engine the host's outputs: the main mix, and each microphone.

use crate::core::{Command, Core, MAILBOX_LIMIT};
use crate::params;
use crate::{MainThread, Shared};
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::Match;
use clack_plugin::prelude::*;
use clack_plugin::process::audio::SampleType;
use drummer_engine::mics::MICS;
use drummer_engine::{Engine, Note, Who, OUTPUTS};
use plugin_kit::DenormalGuard;

/// Telemetry is reported this often per second, whatever the host's block size.
const REPORTS: f64 = 60.0;

/// Left and right of the microphones, each as long as the main output (or empty: nobody listens).
pub type Direct<'a> = [[&'a mut [f32]; 2]; MICS];

/// The audio thread's work, apart from CLAP's buffers. Created on the main thread; after that nothing in it
/// allocates, waits or frees.
pub struct Player {
    pub engine: Engine,
    /// Reused mailbox buffer, so taking commands never allocates.
    commands: Vec<Command>,
    /// Frames since telemetry was last reported.
    unreported: usize,
}

impl Player {
    pub fn new(core: &Core, sample_rate: f64) -> Self {
        let mut engine = Engine::new(sample_rate);
        engine.set_values(&params::read(&core.params));
        engine.reset();
        core.clear_commands();
        Self { engine, commands: Vec::with_capacity(MAILBOX_LIMIT + 8), unreported: 0 }
    }

    /// Takes the latest kit and the strokes played in the editor from the core.
    pub fn receive(&mut self, core: &Core) {
        self.engine.set_values(&params::read(&core.params));
        core.take_commands(&mut self.commands);
        for command in self.commands.drain(..) {
            match command {
                Command::NoteOn { key, velocity } => self.engine.note_on(Note { key, channel: 0, id: None }, velocity),
                Command::NoteOff(key) => self.engine.note_off(Who::key(key)),
                Command::AllOff => self.engine.all_off(),
            }
        }
    }

    /// Renders the next frames.
    pub fn render(&mut self, core: &Core, left: &mut [f32], right: &mut [f32], direct: Option<&mut Direct>) {
        if left.is_empty() {
            return;
        }
        self.engine.process_with(left, right, direct);
        self.unreported += left.len();
        if self.unreported as f64 * REPORTS >= self.engine.sample_rate() {
            self.unreported = 0;
            core.store_telemetry(&self.engine.telemetry());
        }
    }

    /// A MIDI message.
    pub fn midi(&mut self, data: [u8; 3]) {
        let (channel, key, value) = (data[0] & 0x0f, data[1] & 0x7f, data[2] & 0x7f);
        match data[0] & 0xf0 {
            0x90 if value > 0 => self.engine.note_on(Note { key, channel, id: None }, f32::from(value) / 127.0),
            0x80 | 0x90 => self.engine.note_off(Who { key: Some(key), channel: Some(channel), id: None }),
            0xb0 if key == 120 => self.engine.all_off(),
            0xb0 if key == 123 => self.engine.note_off(Who::default()),
            _ => {}
        }
    }

    /// Applies a host event.
    fn event(&mut self, core: &Core, event: &UnknownEvent) {
        let small = |m: Match<u16>| m.into_specific().and_then(|v| u8::try_from(v).ok());
        // A key or channel that no note can have is about no note.
        let who = |key: Match<u16>, channel: Match<u16>, id: Match<u32>| {
            let part = |m: Match<u16>| if m.is_all() { Some(None) } else { small(m).map(Some) };
            Some(Who { key: part(key)?, channel: part(channel)?, id: id.into_specific() })
        };
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Some(key) = small(e.key()) {
                    let note = Note { key, channel: small(e.channel()).unwrap_or(0), id: e.note_id().into_specific() };
                    self.engine.note_on(note, e.velocity() as f32);
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => {
                if let Some(who) = who(e.key(), e.channel(), e.note_id()) {
                    self.engine.note_off(who);
                }
            }
            Some(CoreEventSpace::NoteChoke(e)) => match who(e.key(), e.channel(), e.note_id()) {
                // A drum cannot be cut; to stop everything means to stop everything.
                Some(Who { key: None, .. }) => self.engine.all_off(),
                Some(who) => self.engine.note_off(who),
                None => {}
            },
            Some(CoreEventSpace::Midi(e)) => self.midi(e.data()),
            Some(CoreEventSpace::ParamValue(e)) => {
                if let Some(index) = core.params.apply_value(e) {
                    self.engine.set_value(index, core.params.get(index) as f32);
                }
            }
            _ => {}
        }
    }
}

/// The outputs as the host gave them.
struct Outputs<'a> {
    left: &'a mut [f32],
    /// None for a mono main port, which gets the middle.
    right: Option<&'a mut [f32]>,
    /// Empty where the host has no such port, or not a stereo one.
    direct: Direct<'a>,
}

/// Whatever the host passes, ready to write. Channels past the second, ports past the last and what is left out are
/// filled with silence. Like the other plugins here, a main port with only 64-bit buffers is an error.
fn outputs<'a>(audio: &'a mut Audio<'_>) -> Result<Outputs<'a>, PluginError> {
    let (mut main, mut direct): (_, Direct) = (None, std::array::from_fn(|_| [&mut [][..], &mut [][..]]));
    for (index, mut port) in audio.output_ports().enumerate() {
        let channels = match port.channels() {
            Ok(channels) => channels,
            Err(error) if index == 0 => return Err(error.into()),
            Err(_) => continue,
        };
        match channels {
            SampleType::F32(channels) | SampleType::Both(channels, _) => {
                let mut channels = channels.into_iter();
                let (left, right) = (channels.next(), channels.next());
                channels.for_each(|c| c.fill(0.0));
                match (index, left, right) {
                    (0, left, right) => main = Some((left.ok_or(PluginError::Message("output port has no channels"))?, right)),
                    (1..OUTPUTS, Some(left), Some(right)) => direct[index - 1] = [left, right],
                    (_, left, right) => left.into_iter().chain(right).for_each(|c| c.fill(0.0)),
                }
            }
            SampleType::F64(_) if index == 0 => return Err(PluginError::Message("expected 32-bit output")),
            SampleType::F64(channels) => channels.into_iter().for_each(|c| c.fill(0.0)),
        }
    }
    let (left, right) = main.ok_or(PluginError::Message("no audio output"))?;
    Ok(Outputs { left, right, direct })
}

/// The frames `from..until` of each; an empty one stays empty.
fn part<'a>(direct: &'a mut Direct<'_>, from: usize, until: usize) -> Direct<'a> {
    direct.each_mut().map(|sides| sides.each_mut().map(|x| x.get_mut(from..until).unwrap_or(&mut [])))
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
        let Outputs { left, right, mut direct } = outputs(&mut audio)?;
        let mono = right.is_none();
        let right = right.or_else(|| self.spare.get_mut(..frames)).ok_or(PluginError::Message("block larger than announced"))?;
        let mut done = 0;
        for batch in events.input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            let mics = &mut part(&mut direct, done, until);
            self.player.render(self.core, &mut left[done..until], &mut right[done..until], Some(mics));
            done = until;
            for event in batch.events() {
                self.player.event(self.core, event);
            }
        }
        let mics = &mut part(&mut direct, done, frames);
        self.player.render(self.core, &mut left[done..], &mut right[done..], Some(mics));
        if mono {
            left.iter_mut().zip(&*right).for_each(|(l, r)| *l = 0.5 * (*l + *r));
        }
        self.core.edits.drain_into(&self.core.params, events.output, 0);
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.player.engine.reset();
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
