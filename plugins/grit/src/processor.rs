//! The audio thread side of the plugin.

use crate::core::Core;
use crate::params;
use crate::{MainThread, Shared};
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::Match;
use clack_plugin::prelude::*;
use grit_engine::Engine;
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
    transport: HostTransport,
    /// Number of the last picture shown.
    shown: u32,
}

impl<'a> PluginAudioProcessor<'a, Shared<'a>, MainThread<'a>> for Processor<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        _main_thread: &MainThread<'a>,
        shared: &'a Shared<'a>,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let core: &Core = &shared.core;
        let engine = Engine::new(config.sample_rate);
        core.set_sample_rate(engine.sample_rate());
        Ok(Self {
            spare: plugin_kit::audio::spare_channel(config.max_frames_count),
            state: State { core, shown: engine.picture().number, engine, transport: HostTransport::default() },
        })
    }

    fn process(&mut self, process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        let s = &mut self.state;
        match process.transport {
            Some(transport) => s.transport.read(transport, 0),
            None => s.transport.forget(),
        }
        let from_host = params::host_tempo(&s.core.params, s.transport.host_bpm()).is_some();
        s.core.transport.set_bpm(s.tempo(), from_host);

        let frames = audio.frames_count() as usize;
        let [left, right] = plugin_kit::audio::stereo_in_place(&mut audio, &mut self.spare)?;
        let mut done = 0;
        for batch in events.input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            s.render(&mut left[done..until], &mut right[done..until]);
            done = until;
            for event in batch.events() {
                s.handle_event(event, done);
            }
        }
        s.render(&mut left[done..], &mut right[done..]);

        s.core.edits.drain_into(&s.core.params, events.output, 0);
        s.core.telemetry.store(s.engine.telemetry());
        let picture = s.engine.picture();
        if picture.number != s.shown {
            s.shown = picture.number;
            s.core.show(picture);
        }
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.state.engine.reset();
    }
}

impl State<'_> {
    fn tempo(&self) -> f64 {
        params::tempo(&self.core.params, self.transport.host_bpm())
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        if left.is_empty() {
            return;
        }
        self.engine.settings = params::settings(&self.core.params);
        let bpm = self.tempo();
        self.engine.process(left, right, bpm);
    }

    fn handle_event(&mut self, event: &UnknownEvent, at: usize) {
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Some(key) = e.key().into_specific().and_then(|k| u8::try_from(k).ok()) {
                    self.engine.note_on(key);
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

    /// Releases `key`, or every key for a wildcard.
    fn release(&mut self, key: Match<u16>) {
        match key {
            Match::Specific(k) => {
                if let Ok(k) = u8::try_from(k) {
                    self.engine.note_off(k);
                }
            }
            Match::All => self.engine.all_notes_off(),
        }
    }

    fn midi(&mut self, data: [u8; 3]) {
        let (key, value) = (data[1] & 0x7f, data[2] & 0x7f);
        match data[0] & 0xf0 {
            0x90 if value > 0 => self.engine.note_on(key),
            0x80 | 0x90 => self.engine.note_off(key),
            // All sound off, all notes off.
            0xb0 if key == 120 || key == 123 => self.engine.all_notes_off(),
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
