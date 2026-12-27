//! The audio thread side of the plugin.
//!
//! [`Player`] is everything the audio thread does apart from CLAP: it turns notes, expressions,
//! controllers and the sustain pedal into engine calls and renders. [`Processor`] feeds it the
//! host's events at their frames.

use crate::core::{Command, Core, MAILBOX_LIMIT};
use crate::{MainThread, Shared};
use bubble_engine::params::{ROTARY_SPEED, SWELL};
use bubble_engine::Engine;
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::event_types::{NoteExpressionType, ParamValueEvent};
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::{Match, Pckn};
use clack_plugin::prelude::*;
use clack_plugin::process::audio::SampleType;
use plugin_kit::DenormalGuard;

/// Telemetry is reported this often per second, whatever the host's block size.
const REPORTS: f64 = 60.0;
/// The parameters controllers move, which the host has to be told about.
const BY_HAND: [usize; 2] = [ROTARY_SPEED, SWELL];

/// The audio thread's work, apart from CLAP. After `new` nothing in it allocates, waits or frees.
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
    /// The modulation wheel is in its upper half.
    wheel_up: bool,
    /// Which of [`BY_HAND`] moved since the host was last told.
    moved: [bool; 2],
    /// Frames since telemetry was last reported.
    unreported: usize,
}

impl Player {
    pub fn new(core: &Core, sample_rate: f64) -> Self {
        let mut engine = Engine::new(sample_rate);
        crate::params::read(&core.params, &mut engine.values);
        core.clear_commands();
        Self {
            engine,
            commands: Vec::with_capacity(MAILBOX_LIMIT + 8),
            held: [false; 128],
            pedalled: [false; 128],
            ids: [None; 128],
            pedal: false,
            wheel_up: false,
            moved: [false; 2],
            unreported: 0,
        }
    }

    /// Takes the latest values and the notes played in the editor from the core.
    pub fn receive(&mut self, core: &Core) {
        core.read_values(&mut self.engine.values);
        core.take_commands(&mut self.commands);
        // Taken out for the loop; an empty Vec does not allocate.
        let mut commands = std::mem::take(&mut self.commands);
        for command in commands.drain(..) {
            match command {
                Command::NoteOn(key, velocity) => self.key_on(key, velocity, None),
                Command::NoteOff(key) => self.key_off(key),
                Command::AllOff => self.all_off(),
            }
        }
        self.commands = commands;
    }

    pub fn key_on(&mut self, key: u8, velocity: f32, id: Option<u32>) {
        let at = usize::from(key);
        if at < 128 {
            self.held[at] = true;
            self.pedalled[at] = false;
            self.ids[at] = id;
            self.engine.note_on(key, velocity);
        }
    }

    /// A key comes up: its note goes on while the pedal is down.
    pub fn key_off(&mut self, key: u8) {
        let at = usize::from(key);
        if at < 128 && std::mem::take(&mut self.held[at]) {
            if self.pedal {
                self.pedalled[at] = true;
            } else {
                self.engine.note_off(key);
            }
        }
    }

    fn choke(&mut self, key: u8) {
        let at = usize::from(key) & 127;
        (self.held[at], self.pedalled[at]) = (false, false);
        self.engine.choke(key);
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
    fn keys_off(&mut self) {
        self.held = [false; 128];
        self.pedalled = [false; 128];
        self.engine.all_notes_off();
    }

    /// Silence within a few milliseconds.
    fn all_off(&mut self) {
        self.keys_off();
        self.engine.all_off();
    }

    /// A controller moves a parameter, for everyone to see.
    fn turn(&mut self, core: &Core, index: usize, value: f32) {
        core.params.set(index, f64::from(value));
        self.engine.values[index] = core.params.get(index) as f32;
        if let Some(i) = BY_HAND.iter().position(|p| *p == index) {
            self.moved[i] = true;
        }
    }

    /// A MIDI message, on any channel.
    pub fn midi(&mut self, core: &Core, data: [u8; 3]) {
        let (key, value) = (data[1] & 0x7f, data[2] & 0x7f);
        match data[0] & 0xf0 {
            0x90 if value > 0 => self.key_on(key, f32::from(value) / 127.0, None),
            0x80 | 0x90 => self.key_off(key),
            0xb0 => match key {
                // Only as the wheel passes its middle: a tracker column may have set another speed.
                1 if (value >= 64) != self.wheel_up => {
                    self.wheel_up = value >= 64;
                    self.turn(core, ROTARY_SPEED, if self.wheel_up { 2.0 } else { 1.0 });
                }
                11 => self.turn(core, SWELL, f32::from(value) / 127.0),
                64 => self.set_pedal(value >= 64),
                120 => self.all_off(),
                121 => {
                    self.engine.pitch_bend(0.0);
                    self.set_pedal(false);
                }
                123 => self.keys_off(),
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

    /// Silences everything at once and forgets keys and pedal.
    pub fn reset(&mut self) {
        (self.held, self.pedalled, self.pedal) = ([false; 128], [false; 128], false);
        self.engine.reset();
    }

    /// The keys an event is about: by key, by note id, or by both. The engine has one note a key; if a
    /// host overlaps two there, the end of the first must not cut the second.
    fn each(&mut self, key: Match<u16>, id: Match<u32>, mut work: impl FnMut(&mut Self, u8)) {
        let id = id.into_specific();
        for k in 0..128u8 {
            let latest = self.ids[usize::from(k)];
            let same_key = key.into_specific().is_none_or(|key| key == u16::from(k));
            let same_id = id.is_none_or(|id| latest.map_or(key.into_specific().is_some(), |latest| latest == id));
            if same_key && same_id {
                work(self, k);
            }
        }
    }

    fn event(&mut self, core: &Core, event: &UnknownEvent) {
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Some(key) = e.key().into_specific().and_then(|k| u8::try_from(k).ok()) {
                    self.key_on(key, e.velocity() as f32, e.note_id().into_specific());
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => self.each(e.key(), e.note_id(), |me, key| me.key_off(key)),
            Some(CoreEventSpace::NoteChoke(e)) => self.each(e.key(), e.note_id(), |me, key| me.choke(key)),
            Some(CoreEventSpace::NoteExpression(e)) => {
                let (key, id, value) = (e.key(), e.note_id(), e.value() as f32);
                match e.expression_type() {
                    Some(NoteExpressionType::Tuning) => self.each(key, id, |me, k| me.engine.note_tuning(k, value)),
                    Some(NoteExpressionType::Volume) => self.each(key, id, |me, k| me.engine.note_volume(k, value)),
                    _ => {}
                }
            }
            Some(CoreEventSpace::Midi(e)) => self.midi(core, e.data()),
            Some(CoreEventSpace::ParamValue(e)) => {
                if let Some(index) = core.params.apply_value(e) {
                    self.engine.values[index] = core.params.get(index) as f32;
                }
            }
            _ => {}
        }
    }

    /// Tells the host what the controllers moved.
    fn tell(&mut self, core: &Core, out: &mut OutputEvents) {
        for (index, moved) in BY_HAND.iter().zip(&mut self.moved).filter(|(_, moved)| **moved) {
            let id = ClapId::new(core.params.def(*index).id);
            *moved = out.try_push(ParamValueEvent::new(0, id, Pckn::match_all(), core.params.get(*index))).is_err();
        }
    }
}

/// The main output as the host gave it: `right` is None for a mono port. Further channels and ports
/// are filled with silence.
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
        let right = right.or_else(|| self.spare.get_mut(..frames)).ok_or(PluginError::Message("block larger than announced"))?;
        let mut done = 0;
        for batch in events.input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            self.player.render(self.core, &mut left[done..until], &mut right[done..until]);
            done = until;
            for event in batch.events() {
                self.player.event(self.core, event);
            }
        }
        self.player.render(self.core, &mut left[done..frames], &mut right[done..frames]);
        if mono {
            for (l, r) in left.iter_mut().zip(&*right) {
                *l = 0.5 * (*l + *r);
            }
        }
        self.player.tell(self.core, events.output);
        self.core.edits.drain_into(&self.core.params, events.output, 0);
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.player.reset();
    }
}

impl PluginAudioProcessorParams for Processor<'_> {
    fn flush(&mut self, input: &InputEvents, output: &mut OutputEvents) {
        for event in input {
            self.player.event(self.core, event);
        }
        self.player.tell(self.core, output);
        self.core.edits.drain_into(&self.core.params, output, 0);
    }
}
