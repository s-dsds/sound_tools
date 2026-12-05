//! The audio thread side of the plugin.

use crate::core::{Command, Core, AUDITION_KEY};
use crate::params::{self, CUE};
use crate::{MainThread, Shared};
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::event_types::TransportFlags;
use clack_plugin::prelude::*;
use plugin_kit::DenormalGuard;
use scratch_engine::Engine;

pub struct Processor<'a> {
    core: &'a Core,
    engine: Engine,
    /// Reused mailbox buffer, so taking commands never allocates.
    commands: Vec<Command>,
    /// Second channel when the host gives a mono output.
    spare: Vec<f32>,
    host_bpm: Option<f64>,
    /// Whether the host transport is rolling; `None` when the host reports no transport.
    host_playing: Option<bool>,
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
        let (program, sample) = core.snapshot();
        engine.set_program(program);
        engine.set_sample(sample);
        engine.controls = params::controls(&core.params);
        engine.select_cue(core.params.get(CUE) as usize);
        engine.reset();
        Ok(Self {
            core,
            engine,
            commands: Vec::with_capacity(1024),
            spare: plugin_kit::audio::spare_channel(config.max_frames_count),
            host_bpm: None,
            host_playing: None,
        })
    }

    fn process(&mut self, process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        self.run_commands();
        // A transport block with no flags at all comes from a host that does not report its
        // state; that is "unknown", not "stopped", or the motor would never run there.
        self.host_playing =
            process.transport.filter(|t| !t.flags.is_empty()).map(|t| t.flags.contains(TransportFlags::IS_PLAYING));
        // No transport for this block means no host tempo either: back to the manual one.
        self.host_bpm = process.transport.filter(|t| t.flags.contains(TransportFlags::HAS_TEMPO)).map(|t| t.tempo);

        self.core.set_live_bpm(params::tempo(&self.core.params, self.host_bpm));

        let frames = audio.frames_count() as usize;
        let mut port = audio.output_port(0).ok_or(PluginError::Message("no output port"))?;
        let mut channels = port.channels()?.into_f32().ok_or(PluginError::Message("expected 32-bit output"))?;
        let mut iter = channels.iter_mut();
        let left = iter.next().ok_or(PluginError::Message("output port has no channels"))?;
        let right = match iter.next() {
            Some(right) => right,
            None => {
                if self.spare.len() < frames {
                    return Err(PluginError::Message("block larger than announced"));
                }
                &mut self.spare[..frames]
            }
        };
        for extra in iter {
            extra.fill(0.0);
        }

        let mut done = 0;
        for batch in events.input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            Self::render(&mut self.engine, self.core, self.host_bpm, self.host_playing, &mut left[done..until], &mut right[done..until]);
            done = until;
            for event in batch.events() {
                Self::handle_event(&mut self.engine, self.core, event);
            }
        }
        Self::render(&mut self.engine, self.core, self.host_bpm, self.host_playing, &mut left[done..], &mut right[done..]);

        self.core.edits.drain_into(&self.core.params, events.output, 0);
        self.core.telemetry.store(&self.engine.telemetry());
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.engine.reset();
    }
}

impl<'a> Processor<'a> {
    fn run_commands(&mut self) {
        self.core.take_commands(&mut self.commands);
        for command in self.commands.drain(..) {
            // The values replaced here are kept alive by `Core`, so dropping them frees nothing.
            match command {
                Command::Sample(sample) => drop(self.engine.set_sample(sample)),
                Command::Program(program) => drop(self.engine.set_program(program)),
                Command::NoteOn(key) => self.engine.note_on(key),
                Command::NoteOff(key) => self.engine.note_off(key),
                Command::StartMove(index) => self.engine.start_move(index, AUDITION_KEY),
                Command::StopMove => self.engine.stop_move(),
                Command::SelectCue(index) => self.engine.select_cue(index),
                Command::Seek(seconds) => self.engine.seek(seconds),
                Command::PlayHere { index, seconds } => {
                    self.engine.seek(seconds);
                    self.engine.start_move_here(index, AUDITION_KEY);
                }
            }
        }
    }

    fn render(
        engine: &mut Engine,
        core: &Core,
        host_bpm: Option<f64>,
        host_playing: Option<bool>,
        left: &mut [f32],
        right: &mut [f32],
    ) {
        if left.is_empty() {
            return;
        }
        engine.controls = params::controls(&core.params);
        if host_playing == Some(false) && !core.motor_when_stopped() {
            engine.controls.motor = false;
        }
        if engine.is_idle() {
            left.fill(0.0);
            right.fill(0.0);
        } else {
            engine.process(left, right, params::tempo(&core.params, host_bpm));
        }
    }

    fn handle_event(engine: &mut Engine, core: &Core, event: &UnknownEvent) {
        let key = |k: clack_plugin::events::Match<u16>| k.into_specific().and_then(|k| u8::try_from(k).ok());
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Some(k) = key(e.key()) {
                    engine.note_on(k);
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => match key(e.key()) {
                Some(k) => engine.note_off(k),
                None => engine.stop_move(),
            },
            Some(CoreEventSpace::NoteChoke(_)) => engine.stop_move(),
            Some(CoreEventSpace::Midi(e)) => engine.midi(e.data()),
            Some(CoreEventSpace::ParamValue(e)) => {
                if core.params.apply_value(e) == Some(CUE) {
                    engine.select_cue(core.params.get(CUE) as usize);
                }
            }
            _ => {}
        }
    }
}

impl PluginAudioProcessorParams for Processor<'_> {
    fn flush(&mut self, input: &InputEvents, output: &mut OutputEvents) {
        for event in input {
            Self::handle_event(&mut self.engine, self.core, event);
        }
        self.core.edits.drain_into(&self.core.params, output, 0);
    }
}
