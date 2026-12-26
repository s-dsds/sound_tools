//! The audio thread side of the plugin.
//!
//! [`Player`] is everything the audio thread does apart from CLAP: it keeps the engine up to date
//! with the [`Core`], turns notes, controllers and the sustain pedal into engine calls and
//! renders. [`Processor`] feeds it the host's events at their frames.

use crate::core::{Command, Core, Holder, News, Sheet, DEFAULT_BPM, MAILBOX_LIMIT};
use crate::params;
use crate::sound::Sound;
use crate::{MainThread, Shared, LATENCY};
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::event_types::NoteExpressionType;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::Match;
use clack_plugin::prelude::*;
use clack_extensions::tail::{HostTail, PluginTailImpl, TailLength};
use clack_plugin::process::audio::SampleType;
use plugin_kit::transport::HostTransport;
use plugin_kit::DenormalGuard;
use string_engine::params::boxed;
use string_engine::Engine;

/// Most frames the engine renders at once; longer host blocks are rendered in parts.
pub const MAX_BLOCK: usize = 1024;
/// Telemetry is reported this often per second, whatever the host's block size.
const REPORTS: f64 = 90.0;
/// How hard "Listen" plays.
const LISTEN: f32 = 0.75;
/// The widest bend an engine knows, in semitones.
const WIDEST_BEND: f32 = 24.0;

/// The audio thread's work, apart from CLAP. Created on the main thread; after that nothing in it
/// allocates, waits or frees.
pub struct Player<S: Sound = Engine> {
    pub engine: S,
    /// The host's tempo and song position.
    pub transport: HostTransport,
    sample_rate: f64,
    max_block: usize,
    /// The sound as last taken from the core.
    sheet: Sheet,
    /// The engine has not heard the latest values yet.
    unheard: bool,
    /// Reused mailbox buffer, so taking commands never allocates.
    commands: Vec<Command>,
    /// Who holds each key down (the bits of [`Holder`]), and keys let go of while the pedal is
    /// down.
    held: [u8; 128],
    pedalled: [bool; 128],
    /// What each key was when it was pressed: a note, or a sign to the player (a style, the right hand).
    notes: [bool; 128],
    /// Which "Listen" holds keys: see [`Core::listen_ended`].
    turn: u32,
    /// The host's id of the latest note on each key, if it gave one.
    ids: [Option<u32>; 128],
    pedal: bool,
    /// The key pressed last, which note expressions are about.
    newest: Option<u8>,
    /// Pressure of the channel and of the newest note: the harder one counts.
    channel_pressure: f32,
    note_pressure: f32,
    /// The pitch wheel, -1..=1, and the semitones the host's note expression adds to it.
    wheel: f32,
    tuning: f32,
    /// Frames since telemetry was last reported.
    unreported: usize,
}

impl Player {
    /// An engine at `sample_rate` for blocks of up to `max_frames` (rendered in parts above
    /// [`MAX_BLOCK`]), playing the core's sound.
    pub fn new(core: &Core, sample_rate: f64, max_frames: usize) -> Self {
        let max_block = max_frames.clamp(1, MAX_BLOCK);
        let engine = Engine::new(core.kind(), sample_rate, max_block);
        let sample_rate = engine.sample_rate();
        Self::with_engine(core, engine, sample_rate, max_block)
    }
}

impl<S: Sound> Player<S> {
    /// The same for any [`Sound`]. Runs on the main thread, so it may wait for the core.
    pub fn with_engine(core: &Core, mut engine: S, sample_rate: f64, max_block: usize) -> Self {
        core.attach(sample_rate, |patch| engine.load(patch));
        let mut sheet = Sheet::new();
        while core.refresh(&mut sheet, &mut engine) == News::Later {
            std::thread::yield_now();
        }
        let mut player = Self {
            engine,
            transport: HostTransport::default(),
            sample_rate,
            max_block: max_block.max(1),
            sheet,
            unheard: true,
            commands: Vec::with_capacity(MAILBOX_LIMIT + 8),
            held: [0; 128],
            pedalled: [false; 128],
            notes: [false; 128],
            turn: 0,
            ids: [None; 128],
            pedal: false,
            newest: None,
            channel_pressure: 0.0,
            note_pressure: 0.0,
            wheel: 0.0,
            tuning: 0.0,
            unreported: 0,
        };
        player.engine.set_grooves(&player.sheet.grooves);
        player.tell_values();
        // Nothing glides from the engine's own start to this sound.
        player.engine.reset();
        core.clear_commands();
        player
    }

    /// Takes the latest sound and the notes played in the editor from the core. True: there are old
    /// devices to be dropped, so somebody is to call [`Core::sweep`] on another thread.
    pub fn receive(&mut self, core: &Core) -> bool {
        match core.refresh(&mut self.sheet, &mut self.engine) {
            News::Later => {}
            News::Values => self.unheard = true,
            News::Grooves => {
                self.unheard = true;
                self.engine.set_grooves(&self.sheet.grooves);
            }
        }
        // A key pressed in the same moment is to be played with the new sound.
        self.tell_values();
        core.take_commands(&mut self.commands);
        // Taken out for the loop; an empty Vec does not allocate.
        let mut commands = std::mem::take(&mut self.commands);
        for command in commands.drain(..) {
            match command {
                Command::NoteOn { key, velocity, string } => self.press(key, velocity, string, Holder::Mouse),
                Command::NoteOff(key) => self.release(key, Holder::Mouse),
                Command::Listen { keys, turn } => {
                    self.let_ring();
                    self.turn = turn;
                    for key in (0..128u8).filter(|key| keys >> key & 1 == 1) {
                        self.press(key, LISTEN, None, Holder::Listen);
                    }
                }
                Command::LetRing => self.let_ring(),
                Command::Bend(bend) => self.set_wheel(unit(bend, -1.0)),
                Command::Wheel(value) => self.engine.mod_wheel(unit(value, 0.0)),
                Command::Kick { place, strength } => self.engine.kick(place, unit(strength, 0.0)),
                Command::AllOff => self.all_off(core),
            }
        }
        self.commands = commands;
        std::mem::take(&mut self.sheet.litter)
    }

    /// Gives the engine the parameter values if there are new ones.
    fn tell_values(&mut self) {
        if std::mem::take(&mut self.unheard) {
            // The wheel and the host's note tuning are one bend to the engine. Where they go past
            // the range of the wheel, the engine gets a wider one and bends less of it.
            let range = self.sheet.values[params::BEND];
            let (span, bend) = self.bend(range);
            self.sheet.values[params::BEND] = span;
            self.engine.set_values(&self.sheet.values);
            self.sheet.values[params::BEND] = range;
            self.engine.pitch_bend(bend);
        }
    }

    /// The range the engine is to bend in, and how far, when the wheel's own is `range`.
    fn bend(&self, range: f32) -> (f32, f32) {
        let semitones = self.wheel * range + self.tuning;
        let span = if semitones.abs() > range { WIDEST_BEND } else { range.max(1.0) };
        (span, (semitones / span).clamp(-1.0, 1.0))
    }

    fn set_wheel(&mut self, wheel: f32) {
        self.wheel = wheel;
        self.unheard = true;
    }

    fn set_tuning(&mut self, semitones: f32) {
        if self.tuning != semitones {
            self.tuning = semitones;
            self.unheard = true;
        }
    }

    fn set_note_pressure(&mut self, value: f32) {
        self.note_pressure = value;
        self.engine.pressure(self.note_pressure.max(self.channel_pressure));
    }

    /// The host presses a key. However softly: that velocity 0 is a release is only true of MIDI.
    pub fn key_on(&mut self, key: u8, velocity: f32) {
        self.press(key, velocity, None, Holder::Host);
    }

    /// The host lets go of a key.
    pub fn key_off(&mut self, key: u8) {
        self.release(key, Holder::Host);
    }

    /// A key goes down, for a note on a string of the picture if somebody pointed at one. If the key is
    /// held already it sounds anew.
    fn press(&mut self, key: u8, velocity: f32, string: Option<u8>, by: Holder) {
        let Some(held) = self.held.get_mut(usize::from(key)) else { return };
        *held |= by as u8;
        if by == Holder::Host {
            self.ids[usize::from(key)] = None;
        }
        self.pedalled[usize::from(key)] = false;
        // A style automated in the same frame counts for this note.
        self.tell_values();
        // Only the player knows: a key of the right hand is a note when it is the top of a high chord.
        let note = self.engine.is_note(key);
        self.notes[usize::from(key)] = note;
        if note {
            // A new note starts without expressions; the host sends them after it.
            self.newest = Some(key);
            self.set_tuning(0.0);
            self.set_note_pressure(0.0);
            self.tell_values();
        }
        let velocity = unit(velocity, 0.0);
        match string {
            Some(string) => self.engine.note_on_string(key, velocity, string),
            None => self.engine.note_on(key, velocity),
        }
    }

    /// A key is let go of. Its note goes on while somebody else holds it, or the pedal is down.
    fn release(&mut self, key: u8, by: Holder) {
        let Some(held) = self.held.get_mut(usize::from(key)) else { return };
        let by = by as u8;
        if *held & by == 0 {
            return;
        }
        *held &= !by;
        if *held != 0 {
            return;
        }
        // The pedal holds notes, not the hand on the style keys.
        if self.pedal && self.notes[usize::from(key)] {
            self.pedalled[usize::from(key)] = true;
        } else {
            self.engine.note_off(key);
        }
    }

    /// Lets go of what "Listen" holds.
    fn let_ring(&mut self) {
        for key in 0..128 {
            self.release(key, Holder::Listen);
        }
        self.turn = 0;
    }

    /// "Listen" is over once none of its keys is left.
    fn check_listen(&mut self, core: &Core) {
        if self.turn != 0 && self.held.iter().all(|held| held & Holder::Listen as u8 == 0) {
            core.listen_ended(std::mem::take(&mut self.turn));
        }
    }

    /// Cuts a key's note at once, whoever holds it.
    pub fn key_choke(&mut self, core: &Core, key: u8) {
        if let Some(held) = self.held.get_mut(usize::from(key)) {
            *held = 0;
            self.pedalled[usize::from(key)] = false;
            self.engine.choke(key);
            self.check_listen(core);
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

    /// Lets go of every key, whoever holds it and whatever the pedal says.
    pub fn keys_off(&mut self, core: &Core) {
        self.held = [0; 128];
        self.pedalled = [false; 128];
        self.engine.all_notes_off();
        self.check_listen(core);
    }

    /// Silence at once, echoes too.
    pub fn all_off(&mut self, core: &Core) {
        self.keys_off(core);
        self.engine.all_off();
    }

    /// Whether the end of note `id` (None: any note) on `key` is about the latest note there. The
    /// engine has one note per key; when a host overlaps two, the end of the first must not cut
    /// the second.
    fn is_latest(&self, key: u8, id: Option<u32>) -> bool {
        let latest = self.ids.get(usize::from(key)).copied().flatten();
        id.is_none() || latest.is_none() || id == latest
    }

    /// Whether an expression for `key` (None: any key) is about the newest note. A player has one
    /// left hand: its bend and its pressure are those of the note played last.
    fn is_newest(&self, key: Option<u8>) -> bool {
        key.is_none() || key == self.newest
    }

    /// A MIDI message, on any channel.
    pub fn midi(&mut self, core: &Core, data: [u8; 3]) {
        let (key, value) = (data[1] & 0x7f, data[2] & 0x7f);
        let amount = |v: u8| f32::from(v) / 127.0;
        match data[0] & 0xf0 {
            0x90 if value > 0 => self.key_on(key, amount(value)),
            0x80 | 0x90 => self.key_off(key),
            0xa0 if self.is_newest(Some(key)) => self.set_note_pressure(amount(value)),
            0xb0 => match key {
                1 => self.engine.mod_wheel(amount(value)),
                64 => self.set_pedal(value >= 64),
                120 => self.all_off(core),
                121 => {
                    self.engine.mod_wheel(0.0);
                    self.set_wheel(0.0);
                    self.set_pedal(false);
                    self.channel_pressure = 0.0;
                    self.set_note_pressure(0.0);
                }
                123 => self.keys_off(core),
                _ => {}
            },
            0xd0 => {
                self.channel_pressure = amount(key);
                self.set_note_pressure(self.note_pressure);
            }
            0xe0 => {
                let wheel = f32::from(u16::from(value) << 7 | u16::from(key)) - 8192.0;
                // One step fewer upwards than downwards; both ends reach the full bend.
                self.set_wheel(wheel / if wheel > 0.0 { 8191.0 } else { 8192.0 });
            }
            _ => {}
        }
    }

    /// Renders the next frames, which start at frame `start` of the host's block, over what
    /// `left` and `right` hold.
    pub fn render(&mut self, core: &Core, left: &mut [f32], right: &mut [f32], start: usize) {
        self.tell_values();
        let host = self.transport.host_bpm().filter(|bpm| bpm.is_finite() && *bpm > 0.0);
        let bpm = host.unwrap_or(DEFAULT_BPM);
        core.transport.set_bpm(bpm, host.is_some());
        let mut at = start;
        for (l, r) in left.chunks_mut(self.max_block).zip(right.chunks_mut(self.max_block)) {
            self.engine.transport(bpm, self.transport.beat_at(at, bpm, self.sample_rate));
            self.engine.process(l, r);
            at += l.len();
        }
        self.unreported += left.len();
        if self.unreported as f64 * REPORTS >= self.sample_rate {
            self.unreported = 0;
            core.store_telemetry(&self.engine.telemetry());
        }
    }

    /// Silences everything at once and forgets keys, pedal and expressions.
    pub fn reset(&mut self, core: &Core) {
        self.held = [0; 128];
        self.pedalled = [false; 128];
        self.check_listen(core);
        self.pedal = false;
        self.newest = None;
        self.channel_pressure = 0.0;
        self.note_pressure = 0.0;
        self.tuning = 0.0;
        self.wheel = 0.0;
        self.unheard = true;
        self.tell_values();
        self.engine.reset();
        self.engine.pitch_bend(0.0);
        self.engine.mod_wheel(0.0);
        self.engine.pressure(0.0);
    }

    /// Applies a host event at frame `at` of the block. Returns the parameter it changed.
    pub fn event(&mut self, core: &Core, event: &UnknownEvent, at: usize) -> Option<usize> {
        let specific = |k: Match<u16>| k.into_specific().and_then(|k| u8::try_from(k).ok());
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Some(key) = specific(e.key()) {
                    self.key_on(key, e.velocity() as f32);
                    if let Some(id) = self.ids.get_mut(usize::from(key)) {
                        *id = e.note_id().into_specific();
                    }
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => match (e.key(), e.note_id().into_specific()) {
                (Match::Specific(_), id) => {
                    if let Some(key) = specific(e.key()).filter(|key| self.is_latest(*key, id)) {
                        self.key_off(key);
                    }
                }
                (Match::All, Some(id)) => {
                    for key in 0..128 {
                        if self.ids[usize::from(key)] == Some(id) {
                            self.key_off(key);
                        }
                    }
                }
                (Match::All, None) => self.keys_off(core),
            },
            Some(CoreEventSpace::NoteChoke(e)) => match (e.key(), e.note_id().into_specific()) {
                (Match::Specific(_), id) => {
                    if let Some(key) = specific(e.key()).filter(|key| self.is_latest(*key, id)) {
                        self.key_choke(core, key);
                    }
                }
                (Match::All, Some(id)) => {
                    for key in 0..128 {
                        if self.ids[usize::from(key)] == Some(id) {
                            self.key_choke(core, key);
                        }
                    }
                }
                (Match::All, None) => self.all_off(core),
            },
            Some(CoreEventSpace::NoteExpression(e)) => {
                if e.value().is_finite() && self.is_newest(specific(e.key())) {
                    let value = e.value() as f32;
                    match e.expression_type() {
                        Some(NoteExpressionType::Tuning) => self.set_tuning(value.clamp(-WIDEST_BEND, WIDEST_BEND)),
                        Some(NoteExpressionType::Pressure) => self.set_note_pressure(value.clamp(0.0, 1.0)),
                        _ => {}
                    }
                }
            }
            Some(CoreEventSpace::Midi(e)) => self.midi(core, e.data()),
            Some(CoreEventSpace::ParamValue(e)) => {
                let index = apply(core, e)?;
                // The knob of a box may be one of a rig the engine does not have yet: it comes with it.
                if !(self.sheet.behind && boxed(index).is_some()) {
                    self.sheet.values[index] = core.params.get(index) as f32;
                    self.unheard = true;
                }
                return Some(index);
            }
            Some(CoreEventSpace::Transport(e)) => self.transport.read(e, at),
            _ => {}
        }
        None
    }
}

/// Sets the parameter a host event is about, if it is of any use now: a host may well automate the
/// knob of a box that is gone, or that is not there yet.
pub(crate) fn apply(core: &Core, event: &clack_plugin::events::event_types::ParamValueEvent) -> Option<usize> {
    let index = core.params.index_of_id(event.param_id()?.get()).filter(|i| core.in_use(*i))?;
    core.params.set(index, event.value());
    Some(index)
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
    /// How long an effect rings on, as the host knows it, and whom to tell when that changes.
    tail: TailLength,
    listener: Option<HostTail>,
    audio_host: HostAudioProcessorHandle<'a>,
}

impl Processor<'_> {
    /// What the engine says about its tail, in frames, with the ones it is late.
    fn tail(&self) -> TailLength {
        let frames = |seconds: f64| (seconds * self.player.engine.sample_rate()).ceil() as u32 + LATENCY;
        self.player.engine.tail().map_or(TailLength::Infinite, |seconds| TailLength::Finite(frames(seconds)))
    }

    /// Applies a host event, and has the host come back for the key names if they changed.
    fn event(&mut self, event: &UnknownEvent, at: usize) {
        if self.player.event(self.core, event, at) == Some(params::RIGHT_KEYS) {
            self.host.request_callback();
        }
    }

    /// The block of an effect: what is in the buffers is worked on where it is.
    fn effect(&mut self, audio: &mut Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let mut spare = std::mem::take(&mut self.spare);
        let result = plugin_kit::audio::stereo_in_place(audio, &mut spare).map(|[left, right]| {
            self.play(left, right, events.input);
            ProcessStatus::Continue
        });
        self.spare = spare;
        let tail = self.tail();
        if tail != std::mem::replace(&mut self.tail, tail) {
            if let Some(listener) = self.listener {
                listener.changed(&mut self.audio_host);
            }
        }
        self.core.edits.drain_into(&self.core.params, events.output, 0);
        result
    }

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

impl<'a> PluginAudioProcessor<'a, Shared<'a>, MainThread<'a>> for Processor<'a> {
    fn activate(
        host: HostAudioProcessorHandle<'a>,
        _main_thread: &MainThread<'a>,
        shared: &'a Shared<'a>,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let core: &Core = &shared.core;
        let mut it = Self {
            host: shared.host,
            core,
            player: Player::new(core, config.sample_rate, config.max_frames_count as usize),
            spare: plugin_kit::audio::spare_channel(config.max_frames_count),
            tail: TailLength::Infinite,
            listener: shared.host.get_extension(),
            audio_host: host,
        };
        it.tail = it.tail();
        Ok(it)
    }

    fn deactivate(self, _: &MainThread<'a>) {
        self.core.detach();
    }

    fn process(&mut self, process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        if self.player.receive(self.core) {
            self.host.request_callback();
        }
        match process.transport {
            Some(transport) => self.player.transport.read(transport, 0),
            None => self.player.transport.forget(),
        }
        if self.core.kind().is_effect() {
            return self.effect(&mut audio, events);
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

impl PluginTailImpl for Processor<'_> {
    fn get(&self) -> TailLength {
        self.tail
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

#[cfg(test)]
mod tests;
