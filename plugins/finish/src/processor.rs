//! The audio thread's side.

use crate::core::Core;
use crate::{params, MainThread, Shared};
use clack_extensions::latency::HostLatency;
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::event_types::TransportFlags;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use finish_engine::Finish;
use plugin_kit::audio::{spare_channel, stereo_in_place};
use plugin_kit::DenormalGuard;

pub struct Processor<'a> {
    core: &'a Core,
    finish: Finish,
    /// Right channel when the host gives a mono output.
    spare: Vec<f32>,
    /// The song ran in the last block.
    playing: bool,
}

impl<'a> PluginAudioProcessor<'a, Shared<'a>, MainThread<'a>> for Processor<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        main_thread: &MainThread<'a>,
        shared: &'a Shared<'a>,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let core: &Core = &shared.core;
        let mut finish = Finish::new(config.sample_rate);
        finish.set(&core.settings());
        if core.activated(&finish) {
            if let Some(latency) = shared.host.get_extension::<HostLatency>() {
                latency.changed(&main_thread.host);
            }
        }
        Ok(Self { core, finish, spare: spare_channel(config.max_frames_count), playing: false })
    }

    fn process(&mut self, process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        let core = self.core;
        // Loudness and the highest peak are those since the song was started.
        let playing = process.transport.is_some_and(|t| t.flags.contains(TransportFlags::IS_PLAYING));
        if core.take_forget() || playing && !self.playing {
            self.finish.forget();
        }
        self.playing = playing;
        let frames = audio.frames_count() as usize;
        let [left, right] = stereo_in_place(&mut audio, &mut self.spare)?;
        let finish = &mut self.finish;
        let mut play = |from: usize, to: usize| {
            if from < to {
                finish.set(&params::settings(&core.params));
                finish.process(&mut left[from..to], &mut right[from..to]);
            }
        };
        let mut done = 0;
        for batch in events.input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            play(done, until);
            done = until;
            for event in batch.events() {
                if let Some(CoreEventSpace::ParamValue(e)) = event.as_core_event() {
                    core.params.apply_value(e);
                }
            }
        }
        play(done, frames);
        core.edits.drain_into(&core.params, events.output, 0);
        core.telemetry.store(self.finish.telemetry());
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.finish.reset();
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
