//! The audio thread side of the plugin.
//!
//! [`Player`] is everything the audio thread does apart from CLAP's buffers: it keeps the engine up
//! to date with the [`Core`], turns events into engine calls and renders. [`Processor`] feeds it
//! the host's events at their frames.

use crate::core::{Command, Core, DEFAULT_BPM, MAILBOX_LIMIT};
use crate::params;
use crate::{MainThread, Shared};
use clack_extensions::latency::HostLatency;
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::event_types::NoteExpressionType;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::Match;
use clack_plugin::prelude::*;
use clack_plugin::process::audio::SampleType;
use plugin_kit::transport::HostTransport;
use plugin_kit::DenormalGuard;
use raver_engine::{Engine, Expression, Note, Who};
use std::sync::atomic::Ordering;

/// Telemetry is reported this often per second, whatever the host's block size.
const REPORTS: f64 = 60.0;

/// The audio thread's work, apart from CLAP's buffers. Created on the main thread; after that
/// nothing in it allocates, waits or frees.
pub struct Player {
    pub engine: Engine,
    /// The host's tempo and song position.
    pub transport: HostTransport,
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
        Self { engine, transport: HostTransport::default(), commands: Vec::with_capacity(MAILBOX_LIMIT + 8), unreported: 0 }
    }

    /// Takes the latest sound and the notes played in the editor from the core.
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

    /// Renders the next frames, which start at frame `start` of the host's block.
    pub fn render(&mut self, core: &Core, left: &mut [f32], right: &mut [f32], start: usize) {
        if left.is_empty() {
            return;
        }
        let host = self.transport.host_bpm().filter(|bpm| bpm.is_finite() && *bpm > 0.0);
        let bpm = host.unwrap_or(DEFAULT_BPM);
        core.transport.set_bpm(bpm, host.is_some());
        self.engine.transport(bpm, self.transport.beat_at(start, bpm, self.engine.sample_rate()));
        self.engine.process(left, right);
        self.unreported += left.len();
        if self.unreported as f64 * REPORTS >= self.engine.sample_rate() {
            self.unreported = 0;
            core.store_telemetry(&self.engine.telemetry());
        }
    }

    /// A MIDI message.
    pub fn midi(&mut self, data: [u8; 3]) {
        let (channel, key, value) = (data[0] & 0x0f, data[1] & 0x7f, data[2] & 0x7f);
        let amount = |v: u8| f32::from(v) / 127.0;
        let who = Who { key: Some(key), channel: Some(channel), id: None };
        match data[0] & 0xf0 {
            0x90 if value > 0 => self.engine.note_on(Note { key, channel, id: None }, amount(value)),
            0x80 | 0x90 => self.engine.note_off(who),
            0xa0 => self.engine.express(who, Expression::Pressure(amount(value))),
            0xb0 => match key {
                1 => self.engine.mod_wheel(amount(value)),
                64 => self.engine.pedal(value >= 64),
                120 => self.engine.all_off(),
                121 => {
                    self.engine.mod_wheel(0.0);
                    self.engine.pitch_bend(0.0);
                    self.engine.pressure(0.0);
                    self.engine.pedal(false);
                }
                123 => self.engine.all_notes_off(),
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

    /// Applies a host event at frame `at` of the block.
    fn event(&mut self, core: &Core, event: &UnknownEvent, at: usize) {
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
            Some(CoreEventSpace::NoteChoke(e)) => {
                if let Some(who) = who(e.key(), e.channel(), e.note_id()) {
                    self.engine.choke(who);
                }
            }
            Some(CoreEventSpace::NoteExpression(e)) => {
                let value = e.value() as f32;
                let what = match e.expression_type() {
                    Some(NoteExpressionType::Volume) => Expression::Volume(value),
                    Some(NoteExpressionType::Pan) => Expression::Pan(2.0 * value - 1.0),
                    Some(NoteExpressionType::Tuning) => Expression::Tuning(value),
                    Some(NoteExpressionType::Pressure) => Expression::Pressure(value),
                    Some(NoteExpressionType::Brightness) => Expression::Brightness(value),
                    _ => return,
                };
                if let Some(who) = who(e.key(), e.channel(), e.note_id()) {
                    self.engine.express(who, what);
                }
            }
            Some(CoreEventSpace::Midi(e)) => self.midi(e.data()),
            Some(CoreEventSpace::ParamValue(e)) => {
                if let Some(index) = core.params.apply_value(e) {
                    self.engine.set_value(index, core.params.get(index) as f32);
                }
            }
            Some(CoreEventSpace::Transport(e)) => self.transport.read(e, at),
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
    host: HostSharedHandle<'a>,
    core: &'a Core,
    player: Player,
    /// Right channel when the host gives a mono output.
    spare: Vec<f32>,
    /// What the host was told, and whether it was asked to start over because that is not true
    /// any more: only then may a plugin have another latency.
    latency: usize,
    asked: bool,
}

impl Processor<'_> {
    fn check_latency(&mut self) {
        let wrong = self.player.engine.latency() != self.latency;
        if wrong && !self.asked {
            self.host.request_restart();
        }
        self.asked = wrong;
    }
}

impl<'a> PluginAudioProcessor<'a, Shared<'a>, MainThread<'a>> for Processor<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        main_thread: &MainThread<'a>,
        shared: &'a Shared<'a>,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let core: &Core = &shared.core;
        let spare = plugin_kit::audio::spare_channel(config.max_frames_count);
        let player = Player::new(core, config.sample_rate);
        let latency = player.engine.latency();
        if core.latency.swap(latency as u32, Ordering::Relaxed) != latency as u32 {
            if let Some(host) = shared.host.get_extension::<HostLatency>() {
                host.changed(&main_thread.host);
            }
        }
        Ok(Self { host: shared.host, core, player, spare, latency, asked: false })
    }

    fn process(&mut self, process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        self.player.receive(self.core);
        self.check_latency();
        match process.transport {
            Some(transport) => self.player.transport.read(transport, 0),
            None => self.player.transport.forget(),
        }
        let frames = audio.frames_count() as usize;
        let (left, right) = output(&mut audio)?;
        let mono = right.is_none();
        let right = right.or_else(|| self.spare.get_mut(..frames)).ok_or(PluginError::Message("block larger than announced"))?;
        let mut done = 0;
        for batch in events.input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            self.player.render(self.core, &mut left[done..until], &mut right[done..until], done);
            done = until;
            for event in batch.events() {
                self.player.event(self.core, event, done);
            }
        }
        self.player.render(self.core, &mut left[done..], &mut right[done..], done);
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
            self.player.event(self.core, event, 0);
        }
        self.core.edits.drain_into(&self.core.params, output, 0);
    }
}
