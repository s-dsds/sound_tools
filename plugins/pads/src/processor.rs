//! The audio thread side of the plugin.
//!
//! [`Player`] is everything the audio thread does apart from CLAP: it takes the kit and the
//! commands from the [`Core`], turns keys into pads, glides Clip and renders the engine in
//! parts. [`Processor`] feeds it the host's events at their frames and copies the
//! engine's sixteen buses to whatever output buffers the host gave.

use crate::core::{Command, Core, MAILBOX_LIMIT};
use crate::doc::pad_at;
use crate::params;
use crate::{MainThread, Shared};
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::Match;
use clack_plugin::prelude::*;
use clack_plugin::process::audio::SampleType;
use pads_engine::{Engine, OUTPUTS};
use plugin_kit::DenormalGuard;

/// Most frames the engine renders at once; longer host blocks are rendered in parts.
pub const MAX_BLOCK: usize = 1024;
/// Time constant of the Clip glide. (The engine glides Volume, Room and the pad trims itself,
/// frame by frame; it takes Clip as it is for each part it renders.)
const CLIP_TIME: f64 = 0.01;
/// Clip moves in steps on a grid of this many frames counted from activation, so that where the
/// host's blocks start makes no difference to the sound.
const GRID: u64 = 32;

/// `value` moved one grid step toward `target`, landing on it when close.
fn glide(value: f32, target: f32, sample_rate: f64) -> f32 {
    let k = 1.0 - (-(GRID as f64) / (CLIP_TIME * sample_rate)).exp();
    let next = f64::from(value) + (f64::from(target) - f64::from(value)) * k;
    if (next - f64::from(target)).abs() < 1e-5 {
        target
    } else {
        next as f32
    }
}

/// The audio thread's work, apart from CLAP. Created on the main thread; after that nothing in it
/// allocates, waits or frees.
pub struct Player {
    pub engine: Engine,
    /// Reused mailbox buffer, so taking commands never allocates.
    commands: Vec<Command>,
    /// The pad each key holds, so its release finds it even if the keys moved since.
    held: [Option<u8>; 128],
    /// Clip as the engine renders with it, from grid line `line` on.
    clip: f32,
    line: u64,
    /// Clip's target during the part rendered last.
    clip_target: f32,
    /// Frames rendered since activation or reset.
    clock: u64,
}

impl Player {
    /// An engine at `sample_rate` for blocks of up to `max_frames` (rendered in parts above
    /// [`MAX_BLOCK`]), playing the core's kit with the current parameters.
    pub fn new(core: &Core, sample_rate: f64, max_frames: usize) -> Self {
        let mut engine = Engine::new(sample_rate, max_frames.clamp(1, MAX_BLOCK));
        // `activate` runs on the main thread: the engine's own starting kit may be freed here.
        drop(engine.set_kit(core.snapshot()));
        engine.controls = params::controls(&core.params);
        // Starts the main bus at the current volume rather than ramping to it.
        engine.reset();
        let clip = engine.controls.clip;
        Self {
            engine,
            commands: Vec::with_capacity(MAILBOX_LIMIT + 8),
            held: [None; 128],
            clip,
            line: 0,
            clip_target: clip,
            clock: 0,
        }
    }

    /// Takes the latest kit and the queued commands from the core.
    pub fn receive(&mut self, core: &Core) {
        if let Some(kit) = core.take_kit() {
            // Never the last reference: every kit the core hands over stays in its `Retire` until
            // nothing else holds it, and the samples in it stay in its registry likewise.
            drop(self.engine.set_kit(kit));
        }
        core.take_commands(&mut self.commands);
        for command in self.commands.drain(..) {
            match command {
                Command::NoteOn { pad, velocity } => self.engine.note_on(pad, velocity),
                Command::NoteOff(pad) => self.engine.note_off(pad),
                Command::AllOff => self.engine.all_off(),
                // Never the last reference: the core keeps every file it auditions (as its current
                // audition, in its sample pool or in its graveyard) until nothing else holds it.
                Command::Audition(sample) => drop(self.engine.audition(sample)),
            }
        }
    }

    /// A key goes down: hits the pad it plays, if it plays one.
    pub fn key_on(&mut self, core: &Core, key: u8, velocity: f32) {
        let Some(slot) = self.held.get_mut(usize::from(key)) else { return };
        let Some(pad) = pad_at(core.base_key(), key) else { return };
        if !(velocity > 0.0) {
            return;
        }
        if let Some(previous) = slot.replace(pad as u8) {
            if usize::from(previous) != pad {
                self.engine.note_off(usize::from(previous));
            }
        }
        self.engine.note_on(pad, velocity.min(1.0));
        core.note_hit(pad, velocity);
    }

    /// A key comes up: releases the pad it hit.
    pub fn key_off(&mut self, key: u8) {
        if let Some(pad) = self.held.get_mut(usize::from(key)).and_then(Option::take) {
            self.engine.note_off(usize::from(pad));
        }
    }

    /// A host choke for one key: the pad it hit (or the pad under it now) stops at once, even a
    /// one-shot or a ringing drum.
    pub fn key_choke(&mut self, core: &Core, key: u8) {
        let held = self.held.get_mut(usize::from(key)).and_then(Option::take).map(usize::from);
        if let Some(pad) = held.or_else(|| pad_at(core.base_key(), key)) {
            self.engine.choke_pad(pad);
        }
    }

    /// Releases every key held.
    pub fn keys_off(&mut self) {
        for key in 0..=127u8 {
            self.key_off(key);
        }
    }

    /// All sound off: every key released and every voice faded out quickly.
    pub fn all_off(&mut self) {
        self.keys_off();
        self.engine.all_off();
    }

    /// A MIDI message: note on and off, all notes off and all sound off, on any channel.
    pub fn midi(&mut self, core: &Core, data: [u8; 3]) {
        let (key, value) = (data[1] & 0x7f, data[2] & 0x7f);
        match data[0] & 0xf0 {
            0x90 if value > 0 => self.key_on(core, key, f32::from(value) / 127.0),
            0x80 | 0x90 => self.key_off(key),
            0xb0 if key == 120 || key == 123 => self.all_off(),
            _ => {}
        }
    }

    /// Renders `frames` frames, in parts; after each, `sink(engine, offset, frames)` reads the
    /// part (frames `offset..offset + frames` of this call) from the engine's buses.
    pub fn render(&mut self, core: &Core, frames: usize, mut sink: impl FnMut(&Engine, usize, usize)) {
        let sample_rate = self.engine.sample_rate();
        let mut done = 0;
        while done < frames {
            let mut controls = params::controls(&core.params);
            self.follow_clip(controls.clip, sample_rate);
            let mut n = (frames - done).min(self.engine.max_block());
            if self.clip != controls.clip {
                // Still gliding: the part must not run past the next grid line.
                n = n.min((GRID - self.clock % GRID) as usize);
            }
            self.clip_target = controls.clip;
            controls.clip = self.clip;
            self.engine.controls = controls;
            self.engine.process(n);
            sink(&self.engine, done, n);
            done += n;
            self.clock += n as u64;
        }
    }

    /// Silences everything at once and forgets the keys held.
    pub fn reset(&mut self, core: &Core) {
        self.engine.controls = params::controls(&core.params);
        self.engine.reset();
        self.held = [None; 128];
        self.clip = self.engine.controls.clip;
        self.clip_target = self.clip;
        self.line = 0;
        self.clock = 0;
    }

    /// Steps Clip at every grid line from the last one handled up to the part starting now: lines
    /// inside the previous part toward that part's target, a line right here toward `target`.
    fn follow_clip(&mut self, target: f32, sample_rate: f64) {
        let line = self.clock / GRID;
        if line == self.line {
            return;
        }
        let here = self.clock % GRID == 0;
        let inside = line - self.line - u64::from(here);
        let mut k = 0;
        while k < inside && self.clip != self.clip_target {
            self.clip = glide(self.clip, self.clip_target, sample_rate);
            k += 1;
        }
        if here {
            self.clip = glide(self.clip, target, sample_rate);
        }
        self.line = line;
    }

    /// Applies a host event that is not audio.
    fn event(&mut self, core: &Core, event: &UnknownEvent) {
        let specific = |k: Match<u16>| k.into_specific().and_then(|k| u8::try_from(k).ok());
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Some(key) = specific(e.key()) {
                    self.key_on(core, key, e.velocity() as f32);
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => match specific(e.key()) {
                Some(key) => self.key_off(key),
                None => self.keys_off(),
            },
            Some(CoreEventSpace::NoteChoke(e)) => match specific(e.key()) {
                Some(key) => self.key_choke(core, key),
                None => self.all_off(),
            },
            Some(CoreEventSpace::Midi(e)) => self.midi(core, e.data()),
            Some(CoreEventSpace::ParamValue(e)) => {
                core.params.apply_value(e);
            }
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
    /// Writes a stereo part at frame `at`; a mono port gets the middle, (left + right) / 2.
    fn put(&mut self, at: usize, l: &[f32], r: &[f32]) {
        let Some(left) = self.left.get_mut(at..) else { return };
        match &mut self.right {
            Some(right) => {
                for (o, x) in left.iter_mut().zip(l) {
                    *o = *x;
                }
                if let Some(right) = right.get_mut(at..) {
                    for (o, x) in right.iter_mut().zip(r) {
                        *o = *x;
                    }
                }
            }
            None => {
                for ((o, a), b) in left.iter_mut().zip(l).zip(r) {
                    *o = 0.5 * (a + b);
                }
            }
        }
    }

    /// Adds a stereo part at frame `at`.
    fn add(&mut self, at: usize, l: &[f32], r: &[f32]) {
        let Some(left) = self.left.get_mut(at..) else { return };
        match &mut self.right {
            Some(right) => {
                for (o, x) in left.iter_mut().zip(l) {
                    *o += *x;
                }
                if let Some(right) = right.get_mut(at..) {
                    for (o, x) in right.iter_mut().zip(r) {
                        *o += *x;
                    }
                }
            }
            None => {
                for ((o, a), b) in left.iter_mut().zip(l).zip(r) {
                    *o += 0.5 * (a + b);
                }
            }
        }
    }
}

/// The output buffers of one block, by engine bus.
struct Outputs<'a> {
    ports: [Option<Port<'a>>; OUTPUTS],
}

impl<'a> Outputs<'a> {
    /// Whatever the host passes, ready to write:
    ///
    /// * port `k` carries bus `k`; ports the host leaves out (or gives no 32-bit channels) are
    ///   missing, and their buses are heard on the main port instead;
    /// * a mono port gets the middle of its bus; channels past the second, ports past the
    ///   sixteenth and 64-bit-only buffers are filled with silence.
    ///
    /// Like the other plugins here, a main port with only 64-bit buffers is an error.
    fn gather(audio: &'a mut Audio<'_>) -> Result<Self, PluginError> {
        let mut ports = [const { None }; OUTPUTS];
        for (index, mut port) in audio.output_ports().enumerate() {
            let Ok(channels) = port.channels() else { continue };
            match channels {
                SampleType::F32(channels) | SampleType::Both(channels, _) => {
                    let mut channels = channels.into_iter();
                    let left = channels.next();
                    let right = channels.next();
                    for extra in channels {
                        extra.fill(0.0);
                    }
                    match (left, ports.get_mut(index)) {
                        (Some(left), Some(slot)) => *slot = Some(Port { left, right }),
                        (Some(left), None) => {
                            left.fill(0.0);
                            if let Some(right) = right {
                                right.fill(0.0);
                            }
                        }
                        (None, _) => {}
                    }
                }
                SampleType::F64(channels) => {
                    if index == 0 {
                        return Err(PluginError::Message("expected 32-bit output"));
                    }
                    for channel in channels {
                        channel.fill(0.0);
                    }
                }
            }
        }
        Ok(Self { ports })
    }

    /// Copies the part just rendered (`n` frames) to frame `at` of the ports.
    fn write(&mut self, engine: &Engine, at: usize, n: usize) {
        // The main bus first: the buses without a port of their own are added to it.
        for bus in 0..OUTPUTS {
            let (l, r) = engine.bus(bus);
            let (l, r) = (&l[..n.min(l.len())], &r[..n.min(r.len())]);
            match (&mut self.ports[bus], bus) {
                (Some(port), _) => port.put(at, l, r),
                (None, 0) => {}
                (None, _) => {
                    if engine.bus_active(bus) {
                        if let Some(main) = &mut self.ports[0] {
                            main.add(at, l, r);
                        }
                    }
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

    fn process(&mut self, _process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        let core = self.core;
        let player = &mut self.player;
        player.receive(core);
        let frames = audio.frames_count() as usize;
        let mut outputs = Outputs::gather(&mut audio)?;
        let mut done = 0;
        for batch in events.input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            player.render(core, until - done, |engine, at, n| outputs.write(engine, done + at, n));
            done = until;
            for event in batch.events() {
                player.event(core, event);
            }
        }
        player.render(core, frames - done, |engine, at, n| outputs.write(engine, done + at, n));
        core.edits.drain_into(&core.params, events.output, 0);
        core.store_telemetry(player.engine.telemetry());
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.player.reset(self.core);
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
