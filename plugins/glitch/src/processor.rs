//! The audio thread side of the plugin.

use crate::core::{Command, Core, SongPosition, Tape};
use crate::doc::pad_at;
use crate::params;
use crate::{MainThread, Shared};
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::Match;
use clack_plugin::prelude::*;
use glitch_engine::{Engine, Transport};
use plugin_kit::transport::HostTransport;
use plugin_kit::DenormalGuard;

pub struct Processor<'a> {
    /// Right channel when the host gives a mono output.
    spare: Vec<f32>,
    state: State<'a>,
}

/// Everything but the spare channel, so the two can be borrowed apart.
struct State<'a> {
    core: &'a Core,
    engine: Engine,
    /// Reused mailbox buffer, so taking commands never allocates.
    commands: Vec<Command>,
    /// The host's tempo and song position.
    transport: HostTransport,
    /// The pad each key holds, so its release finds it even if the pad keys moved since.
    held: [Option<u8>; 128],
}

impl<'a> PluginAudioProcessor<'a, Shared<'a>, MainThread<'a>> for Processor<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        _main_thread: &MainThread<'a>,
        shared: &'a Shared<'a>,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let core: &Core = &shared.core;
        let mut engine = Engine::new(config.sample_rate);
        engine.set_bank(core.snapshot());
        engine.controls = params::controls(&core.params);
        core.set_tape(Some(Tape { scope: engine.scope(), sample_rate: engine.sample_rate() }));
        core.set_song_position(None);
        Ok(Self {
            spare: plugin_kit::audio::spare_channel(config.max_frames_count),
            state: State { core, engine, commands: Vec::with_capacity(64), transport: HostTransport::default(), held: [None; 128] },
        })
    }

    fn process(&mut self, process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        let s = &mut self.state;
        s.run_commands();
        match process.transport {
            Some(transport) => s.transport.read(transport, 0),
            None => s.transport.forget(),
        }
        s.core.set_live_bpm(s.tempo(), params::host_tempo(&s.core.params, s.transport.host_bpm()).is_some());

        let frames = audio.frames_count() as usize;
        let [left, right] = plugin_kit::audio::stereo_in_place(&mut audio, &mut self.spare)?;
        let mut done = 0;
        for batch in events.input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            s.render(&mut left[done..until], &mut right[done..until], done);
            done = until;
            for event in batch.events() {
                s.handle_event(event, done);
            }
        }
        s.render(&mut left[done..], &mut right[done..], done);

        s.core.edits.drain_into(&s.core.params, events.output, 0);
        let telemetry = s.engine.telemetry();
        s.core.telemetry.store(telemetry);
        let beat = frames.checked_sub(1).and_then(|last| s.beat_at(last));
        s.core.set_song_position(beat.map(|beat| SongPosition { head: telemetry.tape.head, beat }));
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.state.engine.reset();
        self.state.held = [None; 128];
    }
}

impl State<'_> {
    fn run_commands(&mut self) {
        self.core.take_commands(&mut self.commands);
        for command in self.commands.drain(..) {
            match command {
                Command::Bank(bank) => self.engine.set_bank(bank),
                Command::Pad(index, pad) => self.engine.set_pad(index, pad),
                Command::PadOn(index) => self.engine.pad_on(index),
                Command::PadOff(index) => self.engine.pad_off(index),
                Command::AllOff => self.engine.all_off(),
            }
        }
    }

    fn tempo(&self) -> f64 {
        params::tempo(&self.core.params, self.transport.host_bpm())
    }

    /// Song position at frame `frame` of the current block. Only while the tricks follow the
    /// host's tempo: against a manual tempo the host's grid would land in the wrong places.
    fn beat_at(&self, frame: usize) -> Option<f64> {
        let bpm = params::host_tempo(&self.core.params, self.transport.host_bpm())?;
        self.transport.beat_at(frame, bpm, self.engine.sample_rate())
    }

    /// Processes `left` and `right`, which start at frame `start` of the block, in place.
    fn render(&mut self, left: &mut [f32], right: &mut [f32], start: usize) {
        if left.is_empty() {
            return;
        }
        self.engine.controls = params::controls(&self.core.params);
        let transport = Transport { bpm: self.tempo(), beat: self.beat_at(start) };
        self.engine.process(left, right, transport);
    }

    fn handle_event(&mut self, event: &UnknownEvent, at: usize) {
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Some(k) = e.key().into_specific().and_then(|k| u8::try_from(k).ok()) {
                    self.key_on(k);
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => self.release(e.key()),
            Some(CoreEventSpace::NoteChoke(e)) => self.release(e.key()),
            Some(CoreEventSpace::Midi(e)) => self.midi(e.data()),
            Some(CoreEventSpace::ParamValue(e)) => {
                self.core.params.apply_value(e);
            }
            Some(CoreEventSpace::Transport(e)) => self.transport.read(e, at),
            _ => {}
        }
    }

    /// Holds the pad `key` plays, if it is a pad key.
    fn key_on(&mut self, key: u8) {
        let Some(slot) = self.held.get_mut(usize::from(key)) else { return };
        let Some(pad) = pad_at(self.core.pad_base(), key) else { return };
        if let Some(previous) = slot.replace(pad as u8) {
            if usize::from(previous) != pad {
                self.engine.pad_off(usize::from(previous));
            }
        }
        self.engine.pad_on(pad);
    }

    fn key_off(&mut self, key: u8) {
        if let Some(pad) = self.held.get_mut(usize::from(key)).and_then(Option::take) {
            self.engine.pad_off(usize::from(pad));
        }
    }

    fn all_off(&mut self) {
        self.held = [None; 128];
        self.engine.all_off();
    }

    /// Releases `key`, or every key for a wildcard.
    fn release(&mut self, key: Match<u16>) {
        match key {
            Match::Specific(k) => {
                if let Ok(k) = u8::try_from(k) {
                    self.key_off(k);
                }
            }
            Match::All => self.all_off(),
        }
    }

    fn midi(&mut self, data: [u8; 3]) {
        let (key, value) = (data[1] & 0x7f, data[2] & 0x7f);
        match data[0] & 0xf0 {
            0x90 if value > 0 => self.key_on(key),
            0x80 | 0x90 => self.key_off(key),
            // All sound off, all notes off.
            0xb0 if key == 120 || key == 123 => self.all_off(),
            _ => {}
        }
    }
}

impl PluginAudioProcessorParams for Processor<'_> {
    fn flush(&mut self, input: &InputEvents, output: &mut OutputEvents) {
        for event in input {
            self.state.handle_event(event, 0);
        }
        self.state.core.edits.drain_into(&self.state.core.params, output, 0);
    }
}
