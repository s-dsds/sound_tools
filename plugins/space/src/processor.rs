//! The audio thread's side.

use crate::core::Core;
use crate::{params, MainThread, Shared};
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use plugin_kit::audio::{spare_channel, stereo_in_place};
use plugin_kit::transport::HostTransport;
use plugin_kit::DenormalGuard;
use space_engine::Space;

pub struct Processor<'a> {
    core: &'a Core,
    space: Space,
    /// Right channel when the host gives a mono output.
    spare: Vec<f32>,
    transport: HostTransport,
}

impl<'a> PluginAudioProcessor<'a, Shared<'a>, MainThread<'a>> for Processor<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        _main_thread: &MainThread<'a>,
        shared: &'a Shared<'a>,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let core: &Core = &shared.core;
        let mut space = Space::new(config.sample_rate);
        space.set(&core.settings());
        Ok(Self { core, space, spare: spare_channel(config.max_frames_count), transport: HostTransport::default() })
    }

    fn process(&mut self, process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        let frames = audio.frames_count() as usize;
        let Self { core, space, spare, transport } = self;
        match process.transport {
            Some(news) => transport.read(news, 0),
            None => transport.forget(),
        }
        follow_tempo(core, space, transport);
        let [left, right] = stereo_in_place(&mut audio, spare)?;
        let play = |space: &mut Space, from: usize, to: usize, left: &mut [f32], right: &mut [f32]| {
            if from < to {
                space.set(&params::settings(&core.params));
                space.process(&mut left[from..to], &mut right[from..to]);
            }
        };
        let mut done = 0;
        for batch in events.input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            play(space, done, until, left, right);
            done = until;
            for event in batch.events() {
                match event.as_core_event() {
                    Some(CoreEventSpace::ParamValue(e)) => _ = core.params.apply_value(e),
                    Some(CoreEventSpace::Transport(e)) => {
                        transport.read(e, done);
                        follow_tempo(core, space, transport);
                    }
                    _ => {}
                }
            }
        }
        play(space, done, frames, left, right);
        core.edits.drain_into(&core.params, events.output, 0);
        core.telemetry.store(space.telemetry());
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.space.reset();
    }
}

/// A pre-delay in notes keeps the last tempo that made sense.
fn follow_tempo(core: &Core, space: &mut Space, transport: &HostTransport) {
    if let Some(bpm) = transport.host_bpm().filter(|bpm| bpm.is_finite() && *bpm > 0.0) {
        space.set_tempo(bpm);
        core.transport.set_bpm(bpm, true);
    }
}

impl PluginAudioProcessorParams for Processor<'_> {
    fn flush(&mut self, input: &InputEvents, output: &mut OutputEvents) {
        for event in input {
            self.core.params.apply_event(event);
        }
        self.core.edits.drain_into(&self.core.params, output, 0);
    }
}
