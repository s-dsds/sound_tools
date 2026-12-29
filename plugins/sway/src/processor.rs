//! The audio thread's side.

use crate::core::Core;
use crate::{params, MainThread, Shared};
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use plugin_kit::audio::{spare_channel, stereo_in_place};
use plugin_kit::transport::HostTransport;
use plugin_kit::DenormalGuard;
use sway_engine::Sway;

pub struct Processor<'a> {
    core: &'a Core,
    sway: Sway,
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
        let mut sway = Sway::new(config.sample_rate);
        sway.set(&core.settings());
        Ok(Self { core, sway, spare: spare_channel(config.max_frames_count), transport: HostTransport::default() })
    }

    fn process(&mut self, process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        let frames = audio.frames_count() as usize;
        let Self { core, sway, spare, transport } = self;
        match process.transport {
            Some(news) => transport.read(news, 0),
            None => transport.forget(),
        }
        follow_tempo(core, sway, transport);
        let [left, right] = stereo_in_place(&mut audio, spare)?;
        let play = |sway: &mut Sway, from: usize, to: usize, left: &mut [f32], right: &mut [f32]| {
            if from < to {
                sway.set(&params::settings(&core.params));
                sway.process(&mut left[from..to], &mut right[from..to]);
            }
        };
        let mut done = 0;
        for batch in events.input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            play(sway, done, until, left, right);
            done = until;
            for event in batch.events() {
                match event.as_core_event() {
                    Some(CoreEventSpace::ParamValue(e)) => _ = core.params.apply_value(e),
                    Some(CoreEventSpace::Transport(e)) => {
                        transport.read(e, done);
                        follow_tempo(core, sway, transport);
                    }
                    _ => {}
                }
            }
        }
        play(sway, done, frames, left, right);
        core.edits.drain_into(&core.params, events.output, 0);
        core.telemetry.store(sway.telemetry());
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.sway.reset();
    }
}

/// A rate in notes keeps the last tempo that made sense.
fn follow_tempo(core: &Core, sway: &mut Sway, transport: &HostTransport) {
    if let Some(bpm) = transport.host_bpm().filter(|bpm| bpm.is_finite() && *bpm > 0.0) {
        sway.set_tempo(bpm);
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
