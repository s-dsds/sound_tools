//! The audio thread side of the plugin.
//!
//! [`Player`] is everything the audio thread does apart from CLAP: it keeps the engine up to date
//! with the [`Core`], turns notes, controllers and the sustain pedal into engine calls and
//! renders. [`Processor`] feeds it the host's events at their frames.

use crate::core::{Command, Core, DEFAULT_BPM, MAILBOX_LIMIT, RATE_KEY, RATE_KEY_NAMES};
use crate::params;
use crate::{MainThread, Shared};
use bass_engine::Engine;
use clack_extensions::latency::HostLatency;
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::event_types::NoteExpressionType;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::Match;
use clack_plugin::prelude::*;
use clack_plugin::process::audio::SampleType;
use plugin_kit::transport::HostTransport;
use plugin_kit::DenormalGuard;
use std::sync::atomic::Ordering;

/// Most frames the engine renders at once; longer host blocks are rendered in parts.
pub const MAX_BLOCK: usize = 1024;
/// Telemetry is reported this often per second, whatever the host's block size.
const REPORTS: f64 = 90.0;

/// The audio thread's work, apart from CLAP. Created on the main thread; after that nothing in it
/// allocates, waits or frees.
pub struct Player {
    pub engine: Engine,
    /// The host's tempo and song position.
    pub transport: HostTransport,
    /// Reused mailbox buffer, so taking commands never allocates.
    commands: Vec<Command>,
    /// Keys down, and keys let go of while the pedal is down.
    held: [bool; 128],
    pedalled: [bool; 128],
    /// The host's id of the latest note on each key, if it gave one.
    ids: [Option<u32>; 128],
    pedal: bool,
    /// The key pressed last, which note expressions are about.
    newest: Option<u8>,
    /// Pressure of the channel and of the newest note: the harder one counts.
    channel_pressure: f32,
    note_pressure: f32,
    /// Semitones the host's note expression adds to the newest note.
    tuning: f32,
    /// The values belong to the program playing. While a new program is being made they do not,
    /// and the engine keeps the old ones.
    in_step: bool,
    /// Frames since telemetry was last reported.
    unreported: usize,
}

impl Player {
    /// An engine at `sample_rate` for blocks of up to `max_frames` (rendered in parts above
    /// [`MAX_BLOCK`]), playing the core's sound.
    pub fn new(core: &Core, sample_rate: f64, max_frames: usize) -> Self {
        // This runs on the main thread, so it may wait for wavetables, and the engine's own
        // starting program may be freed here.
        core.settle();
        let mut engine = Engine::new(sample_rate, max_frames.clamp(1, MAX_BLOCK));
        drop(engine.set_program(core.program()));
        params::read(&core.params, &mut engine.values);
        engine.reset();
        core.clear_commands();
        Self {
            engine,
            transport: HostTransport::default(),
            commands: Vec::with_capacity(MAILBOX_LIMIT + 8),
            held: [false; 128],
            pedalled: [false; 128],
            ids: [None; 128],
            pedal: false,
            newest: None,
            channel_pressure: 0.0,
            note_pressure: 0.0,
            tuning: 0.0,
            in_step: true,
            unreported: 0,
        }
    }

    /// Takes the latest sound and the notes played in the editor from the core.
    pub fn receive(&mut self, core: &Core) {
        self.in_step = core.refresh(&mut self.engine);
        if self.in_step {
            self.retune(core);
        }
        core.take_commands(&mut self.commands);
        // Taken out for the loop; an empty Vec does not allocate.
        let mut commands = std::mem::take(&mut self.commands);
        for command in commands.drain(..) {
            match command {
                Command::NoteOn { key, velocity } => self.key_on(core, key, velocity),
                Command::NoteOff(key) => self.key_off(core, key),
                Command::Bend(bend) => self.engine.pitch_bend(unit(bend, -1.0)),
                Command::Wheel(value) => self.engine.mod_wheel(unit(value, 0.0)),
                Command::AllOff => self.all_off(),
            }
        }
        self.commands = commands;
    }

    /// Puts the host's note tuning on top of the Tune parameter.
    fn retune(&mut self, core: &Core) {
        // The engine clamps values where it reads them.
        self.engine.values[params::TUNE] = core.params.get(params::TUNE) as f32 + self.tuning;
    }

    fn set_tuning(&mut self, core: &Core, semitones: f32) {
        self.tuning = semitones;
        if self.in_step {
            self.retune(core);
        }
    }

    fn set_note_pressure(&mut self, value: f32) {
        self.note_pressure = value;
        self.engine.pressure(self.note_pressure.max(self.channel_pressure));
    }

    /// Whether `key` plays the wobble's speed rather than a note.
    fn is_rate_key(core: &Core, key: u8) -> bool {
        core.rate_keys() && usize::from(key.wrapping_sub(RATE_KEY)) < RATE_KEY_NAMES.len()
    }

    /// A key goes down. However softly: that velocity 0 is a release is only true of MIDI.
    pub fn key_on(&mut self, core: &Core, key: u8, velocity: f32) {
        let Some(held) = self.held.get_mut(usize::from(key)) else { return };
        *held = true;
        self.ids[usize::from(key)] = None;
        self.pedalled[usize::from(key)] = false;
        if !Self::is_rate_key(core, key) {
            // A new note starts without expressions; the host sends them after it.
            self.newest = Some(key);
            self.set_tuning(core, 0.0);
            self.set_note_pressure(0.0);
        }
        self.engine.note_on(key, unit(velocity, 0.0));
    }

    /// A key comes up: its note goes on while the pedal is down.
    pub fn key_off(&mut self, core: &Core, key: u8) {
        let Some(held) = self.held.get_mut(usize::from(key)) else { return };
        if !std::mem::take(held) {
            return;
        }
        // The pedal holds notes, not the hand on the rate keys.
        if self.pedal && !Self::is_rate_key(core, key) {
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

    /// Whether the end of note `id` (None: any note) on `key` is about the latest note there. The
    /// engine has one note per key; when a host overlaps two, the end of the first must not cut
    /// the second.
    fn is_latest(&self, key: u8, id: Option<u32>) -> bool {
        let latest = self.ids.get(usize::from(key)).copied().flatten();
        id.is_none() || latest.is_none() || id == latest
    }

    /// Whether an expression for `key` (None: any key) is about the newest note. The engine has
    /// one tuning and one pressure; in a mono bass that is the note there is.
    fn is_newest(&self, key: Option<u8>) -> bool {
        key.is_none() || key == self.newest
    }

    /// A MIDI message, on any channel.
    pub fn midi(&mut self, core: &Core, data: [u8; 3]) {
        let (key, value) = (data[1] & 0x7f, data[2] & 0x7f);
        let amount = |v: u8| f32::from(v) / 127.0;
        match data[0] & 0xf0 {
            0x90 if value > 0 => self.key_on(core, key, amount(value)),
            0x80 | 0x90 => self.key_off(core, key),
            0xa0 if self.is_newest(Some(key)) => self.set_note_pressure(amount(value)),
            0xb0 => match key {
                1 => self.engine.mod_wheel(amount(value)),
                64 => self.set_pedal(value >= 64),
                120 => self.all_off(),
                121 => {
                    self.engine.mod_wheel(0.0);
                    self.engine.pitch_bend(0.0);
                    self.set_pedal(false);
                    self.channel_pressure = 0.0;
                    self.set_note_pressure(0.0);
                }
                123 => self.keys_off(),
                _ => {}
            },
            0xd0 => {
                self.channel_pressure = amount(key);
                self.set_note_pressure(self.note_pressure);
            }
            0xe0 => {
                let wheel = f32::from(u16::from(value) << 7 | u16::from(key)) - 8192.0;
                // One step fewer upwards than downwards; both ends reach the full bend.
                self.engine.pitch_bend(wheel / if wheel > 0.0 { 8191.0 } else { 8192.0 });
            }
            _ => {}
        }
    }

    /// Renders the next frames, which start at frame `start` of the host's block, over what
    /// `left` and `right` hold.
    pub fn render(&mut self, core: &Core, left: &mut [f32], right: &mut [f32], start: usize) {
        let host = self.transport.host_bpm().filter(|bpm| bpm.is_finite() && *bpm > 0.0);
        let bpm = host.unwrap_or(DEFAULT_BPM);
        core.transport.set_bpm(bpm, host.is_some());
        let part = self.engine.max_block();
        let mut at = start;
        for (l, r) in left.chunks_mut(part).zip(right.chunks_mut(part)) {
            self.engine.transport(bpm, self.transport.beat_at(at, bpm, self.engine.sample_rate()));
            self.engine.process(l, r);
            at += l.len();
        }
        self.unreported += left.len();
        if self.unreported as f64 * REPORTS >= self.engine.sample_rate() {
            self.unreported = 0;
            core.store_telemetry(&self.engine.telemetry());
        }
    }

    /// Silences everything at once and forgets keys, pedal and expressions.
    pub fn reset(&mut self, core: &Core) {
        self.held = [false; 128];
        self.pedalled = [false; 128];
        self.pedal = false;
        self.newest = None;
        self.channel_pressure = 0.0;
        self.note_pressure = 0.0;
        self.set_tuning(core, 0.0);
        self.engine.reset();
        self.engine.pitch_bend(0.0);
        self.engine.mod_wheel(0.0);
        self.engine.pressure(0.0);
    }

    /// Applies a host event at frame `at` of the block. Returns the parameter it changed.
    fn event(&mut self, core: &Core, event: &UnknownEvent, at: usize) -> Option<usize> {
        let specific = |k: Match<u16>| k.into_specific().and_then(|k| u8::try_from(k).ok());
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Some(key) = specific(e.key()) {
                    self.key_on(core, key, e.velocity() as f32);
                    if let Some(id) = self.ids.get_mut(usize::from(key)) {
                        *id = e.note_id().into_specific();
                    }
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => match (e.key(), e.note_id().into_specific()) {
                (Match::Specific(_), id) => {
                    if let Some(key) = specific(e.key()).filter(|key| self.is_latest(*key, id)) {
                        self.key_off(core, key);
                    }
                }
                (Match::All, Some(id)) => {
                    for key in 0..128 {
                        if self.ids[usize::from(key)] == Some(id) {
                            self.key_off(core, key);
                        }
                    }
                }
                (Match::All, None) => self.keys_off(),
            },
            Some(CoreEventSpace::NoteChoke(e)) => match (e.key(), e.note_id().into_specific()) {
                (Match::Specific(_), id) => {
                    if let Some(key) = specific(e.key()).filter(|key| self.is_latest(*key, id)) {
                        self.key_choke(key);
                    }
                }
                (Match::All, Some(id)) => {
                    for key in 0..128 {
                        if self.ids[usize::from(key)] == Some(id) {
                            self.key_choke(key);
                        }
                    }
                }
                (Match::All, None) => self.all_off(),
            },
            Some(CoreEventSpace::NoteExpression(e)) => {
                if e.value().is_finite() && self.is_newest(specific(e.key())) {
                    let value = e.value() as f32;
                    match e.expression_type() {
                        Some(NoteExpressionType::Tuning) => self.set_tuning(core, value.clamp(-120.0, 120.0)),
                        Some(NoteExpressionType::Pressure) => self.set_note_pressure(value.clamp(0.0, 1.0)),
                        _ => {}
                    }
                }
            }
            Some(CoreEventSpace::Midi(e)) => self.midi(core, e.data()),
            Some(CoreEventSpace::ParamValue(e)) => {
                let index = core.params.apply_value(e)?;
                if self.in_step {
                    self.engine.values[index] = core.params.get(index) as f32;
                    if index == params::TUNE {
                        self.retune(core);
                    }
                }
                return Some(index);
            }
            Some(CoreEventSpace::Transport(e)) => self.transport.read(e, at),
            _ => {}
        }
        None
    }
}

/// `v` within `min`..=1; 0 if it is not a number.
fn unit(v: f32, min: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, 1.0)
    } else {
        0.0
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

    /// Applies a host event, and has the host come back for the key names if they changed.
    fn event(&mut self, event: &UnknownEvent, at: usize) {
        if self.player.event(self.core, event, at) == Some(params::RATE_KEYS) {
            self.host.request_callback();
        }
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
        let player = Player::new(core, config.sample_rate, config.max_frames_count as usize);
        let latency = player.engine.latency();
        if core.latency.swap(latency as u32, Ordering::Relaxed) != latency as u32 {
            if let Some(host) = shared.host.get_extension::<HostLatency>() {
                host.changed(&main_thread.host);
            }
        }
        Ok(Self {
            host: shared.host,
            core,
            player,
            latency,
            asked: false,
            spare: plugin_kit::audio::spare_channel(config.max_frames_count),
        })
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
        self.player.reset(self.core);
    }
}

impl Processor<'_> {
    /// Renders the block with the host's events at their frames.
    fn play(&mut self, left: &mut [f32], right: &mut [f32], input: &InputEvents) {
        let frames = left.len().min(right.len());
        let mut done = 0;
        for batch in input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            self.player.render(self.core, &mut left[done..until], &mut right[done..until], done);
            done = until;
            for event in batch.events() {
                self.event(event, done);
            }
        }
        self.player.render(self.core, &mut left[done..frames], &mut right[done..frames], done);
    }
}

impl PluginAudioProcessorParams for Processor<'_> {
    fn flush(&mut self, input: &InputEvents, output: &mut OutputEvents) {
        for event in input {
            self.event(event, 0);
        }
        self.core.edits.drain_into(&self.core.params, output, 0);
    }
}
