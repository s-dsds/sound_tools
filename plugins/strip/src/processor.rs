//! The audio thread's side.

use crate::core::Core;
use crate::{params, MainThread, Shared};
use clack_extensions::latency::HostLatency;
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use plugin_kit::audio::{spare_channel, stereo_in_place};
use plugin_kit::DenormalGuard;
use strip_engine::Strip;

pub struct Processor<'a> {
    core: &'a Core,
    strip: Strip,
    /// Right channel when the host gives a mono output.
    spare: Vec<f32>,
    /// The second input, copied: the first one is then free to be worked on in place.
    key: [Vec<f32>; 2],
}

impl<'a> PluginAudioProcessor<'a, Shared<'a>, MainThread<'a>> for Processor<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        main_thread: &MainThread<'a>,
        shared: &'a Shared<'a>,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let core: &Core = &shared.core;
        let mut strip = Strip::new(config.sample_rate);
        strip.set(&core.settings());
        if core.activated(&strip) {
            if let Some(latency) = shared.host.get_extension::<HostLatency>() {
                latency.changed(&main_thread.host);
            }
        }
        let room = || spare_channel(config.max_frames_count);
        Ok(Self { core, strip, spare: room(), key: [room(), room()] })
    }

    fn process(&mut self, _process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        let frames = audio.frames_count() as usize;
        let heard = self.take_key(&audio, frames);
        let [left, right] = stereo_in_place(&mut audio, &mut self.spare)?;
        let [key_left, key_right] = &self.key;
        let core = self.core;
        let strip = &mut self.strip;
        let mut play = |from: usize, to: usize| {
            if from < to {
                strip.set(&params::settings(&core.params));
                let key = (heard > 0).then(|| [key_left, key_right].map(|k| &k[from.min(heard)..to.min(heard)]));
                strip.process(&mut left[from..to], &mut right[from..to], key);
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
        core.telemetry.store(self.strip.telemetry());
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.strip.reset();
    }
}

impl Processor<'_> {
    /// Copies the Key input; returns how many frames of it there are. One channel feeds both sides, and no
    /// cable is silence.
    fn take_key(&mut self, audio: &Audio, frames: usize) -> usize {
        let Some(port) = audio.input_port(1) else { return 0 };
        let Some(channels) = port.channels().ok().and_then(|c| c.into_f32()) else { return 0 };
        let Some(left) = channels.channel(0) else { return 0 };
        let right = channels.channel(1).unwrap_or(left);
        let n = frames.min(self.key[0].len()).min(left.len()).min(right.len());
        self.key[0][..n].copy_from_slice(&left[..n]);
        self.key[1][..n].copy_from_slice(&right[..n]);
        n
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
