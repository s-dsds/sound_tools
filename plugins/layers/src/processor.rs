//! The audio thread side of the plugin.
//!
//! [`Player`] is everything the audio thread does apart from CLAP's buffers: it takes programs and
//! commands from the [`Core`], turns the host's events into the engine's at their frames, and renders
//! in parts. [`Processor`] copies the engine's outputs to whatever buffers the host gave.

use crate::core::{Command, Core, MAILBOX_LIMIT};
use crate::params;
use crate::{MainThread, Shared};
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::event_types::NoteExpressionType;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::Match;
use clack_plugin::prelude::*;
use clack_plugin::process::audio::SampleType;
use layers_engine::{Engine, Expression, Note, Target, OUTPUTS};
use plugin_kit::transport::HostTransport;
use plugin_kit::DenormalGuard;

/// Most frames the engine renders at once; longer host blocks are rendered in parts.
pub const MAX_BLOCK: usize = 1024;
/// The tempo for envelopes in beats where the host has none.
const DEFAULT_BPM: f64 = 120.0;
/// How far the pitch wheel goes, in semitones.
const BEND: f32 = 2.0;
/// The channel of notes from the editor, which no host uses.
const EDITOR: i16 = 100;

/// The audio thread's work. Created on the main thread; after that nothing in it allocates, waits or
/// frees.
pub struct Player {
    pub engine: Engine,
    /// Reused mailbox buffer, so taking commands never allocates.
    commands: Vec<Command>,
    transport: HostTransport,
}

/// The notes an event of the host is for: a part it leaves open means all.
fn target(key: Match<u16>, channel: Match<u16>, id: Match<u32>) -> Target {
    Target {
        key: key.into_specific().map(|k| k.min(127) as u8),
        channel: channel.into_specific().map(|c| c as i16),
        id: id.into_specific().map(|i| i as i32),
    }
}

impl Player {
    pub fn new(core: &Core, sample_rate: f64, max_frames: usize) -> Self {
        let mut engine = Engine::new(sample_rate, max_frames.clamp(1, MAX_BLOCK));
        // `activate` runs on the main thread: the engine's own starting program may be freed here.
        drop(engine.set_program(core.snapshot()));
        engine.set_controls(&params::controls(&core.params));
        // Starts at the current volume rather than ramping to it.
        engine.reset();
        Self { engine, commands: Vec::with_capacity(MAILBOX_LIMIT + 8), transport: HostTransport::default() }
    }

    /// Takes the latest program, parameters and queued commands from the core.
    pub fn receive(&mut self, core: &Core) {
        if let Some(program) = core.take_program() {
            // Never the last reference: the core keeps every program until nothing else holds it.
            drop(self.engine.set_program(program));
        }
        self.engine.set_controls(&params::controls(&core.params));
        core.take_commands(&mut self.commands);
        for command in self.commands.drain(..) {
            let editor = |key| Target { key: Some(key), channel: Some(EDITOR), id: None };
            match command {
                Command::NoteOn(key, velocity) => self.engine.note_on(Note { key, channel: EDITOR, id: -1 }, velocity),
                Command::NoteOff(key) => self.engine.note_off(editor(key)),
                Command::AllOff => self.engine.all_off(),
                // Likewise kept by the core.
                Command::Preview(sound) => self.engine.audition(sound),
            }
        }
    }

    /// Renders `frames` frames, in parts; after each, `sink(engine, offset, frames)` reads the part from
    /// the engine's outputs.
    pub fn render(&mut self, frames: usize, mut sink: impl FnMut(&Engine, usize, usize)) {
        let bpm = self.transport.host_bpm().filter(|bpm| bpm.is_finite() && *bpm > 0.0).unwrap_or(DEFAULT_BPM);
        self.engine.set_tempo(bpm);
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(self.engine.max_block());
            self.engine.process(n);
            sink(&self.engine, done, n);
            done += n;
        }
    }

    pub fn reset(&mut self, core: &Core) {
        self.engine.set_controls(&params::controls(&core.params));
        self.engine.reset();
    }

    fn midi(&mut self, data: [u8; 3]) {
        let (key, value) = (data[1] & 0x7f, data[2] & 0x7f);
        let channel = i16::from(data[0] & 0x0f);
        let this = Target { key: Some(key), channel: Some(channel), id: None };
        match data[0] & 0xf0 {
            0x90 if value > 0 => self.engine.note_on(Note { key, channel, id: -1 }, f32::from(value) / 127.0),
            0x80 | 0x90 => self.engine.note_off(this),
            0xb0 if key == 64 => self.engine.pedal(value >= 64),
            0xb0 if key == 120 => self.engine.all_off(),
            0xb0 if key == 123 => self.engine.note_off(Target { channel: Some(channel), ..Target::ALL }),
            0xe0 => {
                let wheel = f32::from(u16::from(value) << 7 | u16::from(key)) - 8192.0;
                // One step fewer upwards than downwards; both ends reach the full bend.
                self.engine.bend(BEND * wheel / if wheel > 0.0 { 8191.0 } else { 8192.0 });
            }
            _ => {}
        }
    }

    /// Applies a host event at frame `at` of the block.
    fn event(&mut self, core: &Core, event: &UnknownEvent, at: usize) {
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                let t = target(e.key(), e.channel(), e.note_id());
                if let Some(key) = t.key {
                    let note = Note { key, channel: t.channel.unwrap_or(-1), id: t.id.unwrap_or(-1) };
                    self.engine.note_on(note, e.velocity() as f32);
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => self.engine.note_off(target(e.key(), e.channel(), e.note_id())),
            Some(CoreEventSpace::NoteChoke(e)) => self.engine.choke(target(e.key(), e.channel(), e.note_id())),
            Some(CoreEventSpace::NoteExpression(e)) => {
                let value = e.value() as f32;
                let expression = match e.expression_type() {
                    Some(NoteExpressionType::Volume) => Expression::Volume(value),
                    // CLAP's pan runs from 0 to 1.
                    Some(NoteExpressionType::Pan) => Expression::Pan(2.0 * value - 1.0),
                    Some(NoteExpressionType::Tuning) => Expression::Tuning(value),
                    _ => return,
                };
                if value.is_finite() {
                    self.engine.express(target(e.key(), e.channel(), e.note_id()), expression);
                }
            }
            Some(CoreEventSpace::Midi(e)) => self.midi(e.data()),
            Some(CoreEventSpace::ParamValue(e)) => {
                // At once: a note at this very frame starts with it.
                if core.params.apply_value(e).is_some() {
                    self.engine.set_controls(&params::controls(&core.params));
                }
            }
            Some(CoreEventSpace::Transport(e)) => self.transport.read(e, at),
            _ => {}
        }
    }
}

/// One output port as the host gave it: stereo, or mono (just `left`).
struct Port<'a> {
    left: &'a mut [f32],
    right: Option<&'a mut [f32]>,
}

impl Port<'_> {
    /// Writes a stereo part at frame `at`, or adds it to what is there; a mono port gets the middle.
    fn put(&mut self, at: usize, l: &[f32], r: &[f32], add: bool) {
        let write = |out: &mut f32, x: f32| *out = if add { *out + x } else { x };
        let Some(left) = self.left.get_mut(at..) else { return };
        match &mut self.right {
            Some(right) => {
                left.iter_mut().zip(l).for_each(|(o, x)| write(o, *x));
                if let Some(right) = right.get_mut(at..) {
                    right.iter_mut().zip(r).for_each(|(o, x)| write(o, *x));
                }
            }
            None => left.iter_mut().zip(l).zip(r).for_each(|((o, a), b)| write(o, 0.5 * (a + b))),
        }
    }
}

/// The output buffers of one block.
struct Outputs<'a> {
    ports: [Option<Port<'a>>; OUTPUTS],
}

impl<'a> Outputs<'a> {
    /// Whatever the host passes, ready to write. Ports the host leaves out are missing, and what goes to
    /// them is heard on the main port instead; channels past the second, ports past the eighth and
    /// 64-bit-only buffers are filled with silence. A main port with only 64-bit buffers is an error, as
    /// in the other plugins here.
    fn gather(audio: &'a mut Audio<'_>) -> Result<Self, PluginError> {
        let mut ports = [const { None }; OUTPUTS];
        for (index, mut port) in audio.output_ports().enumerate() {
            let Ok(channels) = port.channels() else { continue };
            match channels {
                SampleType::F32(channels) | SampleType::Both(channels, _) => {
                    let mut channels = channels.into_iter();
                    let (left, right) = (channels.next(), channels.next());
                    channels.for_each(|c| c.fill(0.0));
                    let Some(left) = left else { continue };
                    match ports.get_mut(index) {
                        Some(slot) => *slot = Some(Port { left, right }),
                        None => {
                            left.fill(0.0);
                            if let Some(right) = right {
                                right.fill(0.0);
                            }
                        }
                    }
                }
                SampleType::F64(_) if index == 0 => return Err(PluginError::Message("expected 32-bit output")),
                SampleType::F64(channels) => channels.into_iter().for_each(|c| c.fill(0.0)),
            }
        }
        Ok(Self { ports })
    }

    /// Copies the part just rendered (`n` frames) to frame `at` of the ports.
    fn write(&mut self, engine: &Engine, at: usize, n: usize) {
        // The main output first: those without a port of their own are added to it.
        for index in 0..OUTPUTS {
            let (l, r) = engine.output(index);
            let (l, r) = (&l[..n.min(l.len())], &r[..n.min(r.len())]);
            if let Some(port) = &mut self.ports[index] {
                port.put(at, l, r, false);
            } else if engine.is_written(index) {
                if let Some(main) = self.ports[0].as_mut().filter(|_| index > 0) {
                    main.put(at, l, r, true);
                }
            }
        }
    }
}

pub struct Processor<'a> {
    core: &'a Core,
    player: Player,
}

impl<'a> PluginAudioProcessor<'a, Shared<'a>, MainThread<'a>> for Processor<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        _main_thread: &MainThread<'a>,
        shared: &'a Shared<'a>,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let core: &Core = &shared.core;
        Ok(Self { core, player: Player::new(core, config.sample_rate, config.max_frames_count as usize) })
    }

    fn process(&mut self, process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        let core = self.core;
        let player = &mut self.player;
        player.receive(core);
        match process.transport {
            Some(transport) => player.transport.read(transport, 0),
            None => player.transport.forget(),
        }
        let frames = audio.frames_count() as usize;
        let mut outputs = Outputs::gather(&mut audio)?;
        let mut done = 0;
        for batch in events.input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            player.render(until - done, |engine, at, n| outputs.write(engine, done + at, n));
            done = until;
            for event in batch.events() {
                player.event(core, event, done);
            }
        }
        player.render(frames - done, |engine, at, n| outputs.write(engine, done + at, n));
        core.edits.drain_into(&core.params, events.output, 0);
        core.telemetry.store(*player.engine.telemetry());
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.player.reset(self.core);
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
