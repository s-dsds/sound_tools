//! The audio thread's side.

use crate::core::Core;
use crate::{params, MainThread, Shared};
use clack_extensions::latency::HostLatency;
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use plugin_kit::audio::{spare_channel, stereo_in_place};
use plugin_kit::transport::HostTransport;
use plugin_kit::DenormalGuard;
use duck_engine::{Duck, Song};

pub struct Processor<'a> {
    core: &'a Core,
    duck: Duck,
    /// Right channel when the host gives a mono output.
    spare: Vec<f32>,
    /// The second input, copied: the first one is then free to be worked on in place.
    key: [Vec<f32>; 2],
    transport: HostTransport,
    sample_rate: f64,
}

impl<'a> PluginAudioProcessor<'a, Shared<'a>, MainThread<'a>> for Processor<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        main_thread: &MainThread<'a>,
        shared: &'a Shared<'a>,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let core: &Core = &shared.core;
        let mut duck = Duck::new(config.sample_rate);
        duck.set(&core.settings());
        if core.activated(&duck) {
            if let Some(latency) = shared.host.get_extension::<HostLatency>() {
                latency.changed(&main_thread.host);
            }
        }
        let room = || spare_channel(config.max_frames_count);
        Ok(Self { core, duck, spare: room(), key: [room(), room()], transport: HostTransport::default(), sample_rate: config.sample_rate })
    }

    fn process(&mut self, process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        match process.transport {
            Some(transport) => self.transport.read(transport, 0),
            None => self.transport.forget(),
        }
        let frames = audio.frames_count() as usize;
        let heard = self.take_key(&audio, frames);
        let [left, right] = stereo_in_place(&mut audio, &mut self.spare)?;
        let [key_left, key_right] = &self.key;
        let core = self.core;
        let sample_rate = self.sample_rate;
        let mut play = |duck: &mut Duck, from: usize, to: usize, transport: &HostTransport| {
            if from < to {
                duck.set(&params::settings(&core.params));
                let key = (heard > 0).then(|| [key_left, key_right].map(|k| &k[from.min(heard)..to.min(heard)]));
                let tempo = transport.host_bpm().unwrap_or(Song::default().tempo);
                let song = Song { beat: transport.beat_at(from, tempo, sample_rate), tempo };
                duck.process(&mut left[from..to], &mut right[from..to], key, &song);
            }
        };
        let mut done = 0;
        for batch in events.input.batch() {
            let until = batch.first_sample().clamp(done, frames);
            play(&mut self.duck, done, until, &self.transport);
            done = until;
            for event in batch.events() {
                match event.as_core_event() {
                    Some(CoreEventSpace::ParamValue(e)) => {
                        core.params.apply_value(e);
                    }
                    // Any key, and only its beginning: a duck has its own length.
                    Some(CoreEventSpace::NoteOn(e)) => self.duck.note(e.velocity()),
                    Some(CoreEventSpace::Midi(e)) => {
                        let [status, _, velocity] = e.data();
                        if status & 0xf0 == 0x90 && velocity > 0 {
                            self.duck.note(f64::from(velocity & 0x7f) / 127.0);
                        }
                    }
                    Some(CoreEventSpace::Transport(e)) => self.transport.read(e, until),
                    _ => {}
                }
            }
        }
        play(&mut self.duck, done, frames, &self.transport);
        core.edits.drain_into(&core.params, events.output, 0);
        core.telemetry.store(self.duck.telemetry());
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.duck.reset();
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
