//! The audio thread's side of a plugin.

use super::convert::{param_value, to_clap, transport_to_clap, EventsIn, EventsOut};
use super::host::ClapHost;
use super::shared::{AudioWork, Shared};
use crate::{Block, Device, EventKind, EventList, Status, Transport};
use clack_extensions::params::PluginParams;
use clack_extensions::tail::PluginTail;
use clack_host::events::event_types::TransportEvent;
use clack_host::events::io::{InputEvents, OutputEvents};
use clack_host::prelude::*;
use clap_sys::audio_buffer::clap_audio_buffer;
use std::ptr::null_mut;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

/// Events the plugin gets in one call. A block with more is given to it in pieces.
const EVENTS: usize = 1024;
/// How many of these may be values set by the main thread. More of them wait for the next block.
const SETS: usize = EVENTS / 2;

/// Plays an activated plugin. Made by [`Plugin::activate`](crate::Plugin::activate), to be sent to the audio thread
/// and in the end back to [`Plugin::deactivate`](crate::Plugin::deactivate): dropping it frees memory.
///
/// Nothing here allocates, frees, locks or panics; the plugin itself and the application's waker have to see to that
/// for their part. Blocks may be of any length: longer ones than agreed on are given to the plugin in pieces.
pub struct Processor {
    plugin: PluginAudioProcessor<ClapHost>,
    shared: Arc<Shared>,
    params: Option<PluginParams>,
    tail: Option<PluginTail>,
    sample_rate: f64,
    max_frames: usize,
    inputs: Ports,
    outputs: Ports,
    events: EventsIn,
    /// For each note port.
    midi_only: Box<[bool]>,
    /// It did not want to start. Tried again after a reset.
    failed: bool,
}

/// What a plugin is activated with.
pub(super) struct Setup {
    pub params: Option<PluginParams>,
    pub tail: Option<PluginTail>,
    pub sample_rate: f64,
    pub max_frames: usize,
    /// Channels of each port.
    pub inputs: Vec<usize>,
    pub outputs: Vec<usize>,
    pub midi_only: Vec<bool>,
}

impl Processor {
    pub(super) fn new(plugin: PluginAudioProcessor<ClapHost>, shared: Arc<Shared>, setup: Setup) -> Self {
        Self {
            plugin,
            shared,
            params: setup.params,
            tail: setup.tail,
            sample_rate: setup.sample_rate,
            max_frames: setup.max_frames,
            inputs: Ports::new(&setup.inputs, setup.max_frames),
            outputs: Ports::new(&setup.outputs, setup.max_frames),
            events: EventsIn::with_capacity(EVENTS),
            midi_only: setup.midi_only.into(),
            failed: false,
        }
    }

    pub(super) fn into_plugin(self) -> PluginAudioProcessor<ClapHost> {
        self.plugin
    }

    pub(super) fn belongs_to(&self, plugin: &PluginInstance<ClapHost>) -> bool {
        self.plugin.matches(plugin)
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// Exchanges parameter values without playing, for a plugin that an engine leaves out for a while.
    pub fn flush(&mut self) {
        let _audio = AudioWork::begin();
        self.shared.flush.store(false, SeqCst);
        let Some(params) = self.params else { return };
        self.events.clear();
        self.take_sets();
        let mut out = EventsOut { shared: &self.shared, list: None, offset: 0, last: 0 };
        let mut plugin = self.plugin.plugin_handle();
        params.flush_active(&mut plugin, &InputEvents::from_buffer(&self.events), &mut OutputEvents::from_buffer(&mut out));
        self.read_tail();
    }

    /// Tells the plugin that no more blocks come for now, for a plugin that is switched off or about to be given
    /// back. The next block starts it again.
    pub fn stop(&mut self) {
        let _audio = AudioWork::begin();
        self.plugin.ensure_processing_stopped();
    }

    /// Values set by the main thread, for the first frame.
    fn take_sets(&mut self) {
        while self.events.len() < SETS {
            let Some((id, value)) = self.shared.sets.pop() else { break };
            self.events.push(param_value(0, false, id, value));
        }
        // It keeps what found no room in the queue; now there is some.
        if self.shared.sets_waiting.swap(false, SeqCst) {
            self.shared.wake();
        }
    }

    fn read_tail(&mut self) {
        let Some(tail) = self.tail else { return };
        let length = tail.get(&self.plugin.plugin_handle()).to_raw();
        self.shared.tail.store(length, SeqCst);
        if self.shared.tail_changed.load(SeqCst) {
            self.shared.wake();
        }
    }

    /// Gives the plugin a part of the block, with the events that were gathered for it.
    fn play(&mut self, block: &mut Block, from: usize, to: usize, transport: &TransportEvent) -> Option<ProcessStatus> {
        let frames = (to - from) as u32;
        self.inputs.point(from, block.frames, |port, channel| {
            block.inputs.get(port)?.get(channel).map(|samples| (samples.as_ptr().cast_mut(), samples.len()))
        });
        self.outputs.point(from, block.frames, |port, channel| {
            block.outputs.get_mut(port)?.get_mut(channel).map(|samples| (samples.as_mut_ptr(), samples.len()))
        });
        // SAFETY: `point` made sure that each channel the plugin knows of leads to at least `frames` samples.
        let inputs = unsafe { InputAudioBuffers::from_raw_buffers(&self.inputs.ports, frames) };
        // SAFETY: as above.
        let mut outputs = unsafe { OutputAudioBuffers::from_raw_buffers(&mut self.outputs.ports, frames) };
        let list: Option<&mut EventList> = Some(&mut *block.events_out);
        let last = block.frames.saturating_sub(1) as u32;
        let mut out = EventsOut { shared: &self.shared, list, offset: from as u32, last };
        let plugin = self.plugin.as_started_mut().ok()?;
        let time = block.steady_time.wrapping_add(from as u64);
        let events = InputEvents::from_buffer(&self.events);
        plugin
            .process(&inputs, &mut outputs, &events, &mut OutputEvents::from_buffer(&mut out), Some(time), Some(transport))
            .ok()
    }

    fn play_all(&mut self, block: &mut Block) -> Option<ProcessStatus> {
        self.shared.process.store(false, SeqCst);
        self.shared.flush.store(false, SeqCst);
        self.outputs.silence_others(block);
        let mut from = 0;
        let mut song = Song { next: 0, frame: 0, transport: *block.transport, since: 0 };
        let mut status = ProcessStatus::Continue;
        while from < block.frames {
            let now = song.transport.after(from - song.since, self.sample_rate);
            self.events.clear();
            if from == 0 {
                self.take_sets();
            }
            let to = self.gather(block, from, &mut song);
            status = self.play(block, from, to, &TransportEvent::from_raw(&transport_to_clap(&now, 0)))?;
            from = to;
        }
        Some(status)
    }

    /// Collects the events for the piece that begins at `from`, and returns where it ends.
    fn gather(&mut self, block: &Block, from: usize, song: &mut Song) -> usize {
        let to = block.frames.min(from + self.max_frames);
        // What there was before the first event of the current frame.
        let mut mark = (self.events.len(), *song);
        while let Some(event) = block.events.get(song.next) {
            // Plugins may rely on the order and on the frame being in the block, whatever the caller did.
            let frame = (event.frame as usize).min(block.frames - 1).max(song.frame).max(from);
            if frame >= to {
                break;
            }
            if frame > song.frame {
                mark = (self.events.len(), *song);
            }
            if self.events.is_full() {
                if frame == from {
                    // Too many for a single frame: the rest is late by one.
                    return from + 1;
                }
                // The next piece begins with this frame and has all of its events.
                self.events.truncate(mark.0);
                *song = mark.1;
                return frame;
            }
            if let Some(event) = to_clap(event, (frame - from) as u32, &self.midi_only) {
                self.events.push(event);
            }
            if let EventKind::Transport(new) = event.kind {
                (song.transport, song.since) = (new, frame);
            }
            (song.frame, song.next) = (frame, song.next + 1);
        }
        to
    }
}

/// How far a block has been dealt with.
#[derive(Clone, Copy)]
struct Song {
    /// The event that comes next, and the frame of the one before it.
    next: usize,
    frame: usize,
    /// Where the song was at frame `since`.
    transport: Transport,
    since: usize,
}

impl Device for Processor {
    fn process(&mut self, block: &mut Block) -> Status {
        let _audio = AudioWork::begin();
        self.failed = self.failed || self.plugin.ensure_processing_started().is_err();
        let status = if self.failed { None } else { self.play_all(block) };
        let Some(status) = status else {
            block.silence();
            return Status::Failed;
        };
        self.read_tail();
        match status {
            ProcessStatus::Continue => Status::Continue,
            ProcessStatus::ContinueIfNotQuiet => Status::ContinueIfNotQuiet,
            ProcessStatus::Tail => Status::Tail,
            ProcessStatus::Sleep => Status::Sleep,
        }
    }

    fn reset(&mut self) {
        let _audio = AudioWork::begin();
        self.failed = false;
        self.plugin.reset();
    }

    fn wants_process(&self) -> bool {
        self.shared.process.load(SeqCst) || self.shared.flush.load(SeqCst) || !self.shared.sets.is_empty()
    }
}

/// The buffers of all ports of one direction, as CLAP wants them.
struct Ports {
    ports: Vec<clap_audio_buffer>,
    channels: Vec<*mut f32>,
    /// For channels the caller did not bring: a plugin counts on every channel it has announced.
    spare: Vec<f32>,
    max_frames: usize,
}

// SAFETY: the pointers are only used within a call, which sets them first.
unsafe impl Send for Ports {}

impl Ports {
    fn new(shape: &[usize], max_frames: usize) -> Self {
        let port = |&channels: &usize| clap_audio_buffer {
            data32: null_mut(),
            data64: null_mut(),
            channel_count: channels as u32,
            latency: 0,
            constant_mask: 0,
        };
        let total: usize = shape.iter().sum();
        Self {
            ports: shape.iter().map(port).collect(),
            channels: vec![null_mut(); total],
            spare: vec![0.0; total * max_frames],
            max_frames,
        }
    }

    /// Points each channel at frame `from` of the samples that `find` gives for a port and a channel, if there are
    /// enough for the whole block, and else at zeros.
    fn point(&mut self, from: usize, block: usize, mut find: impl FnMut(usize, usize) -> Option<(*mut f32, usize)>) {
        let mut first = 0;
        for (index, port) in self.ports.iter_mut().enumerate() {
            let count = port.channel_count as usize;
            port.constant_mask = 0;
            for channel in 0..count {
                let at = first + channel;
                self.channels[at] = match find(index, channel) {
                    // SAFETY: `from` is a frame of the block, and there are samples for all of it.
                    Some((samples, len)) if len >= block => unsafe { samples.add(from) },
                    _ => {
                        let spare = &mut self.spare[at * self.max_frames..][..self.max_frames];
                        spare.fill(0.0);
                        spare.as_mut_ptr()
                    }
                };
            }
            port.data32 = self.channels[first..].as_mut_ptr();
            first += count;
        }
    }

    /// Outputs the plugin does not have, or that are too short to be given to it.
    fn silence_others(&self, block: &mut Block) {
        for (index, port) in block.outputs.iter_mut().enumerate() {
            let known = self.ports.get(index).map_or(0, |port| port.channel_count as usize);
            for (channel, samples) in port.iter_mut().enumerate() {
                if channel >= known || samples.len() < block.frames {
                    samples.iter_mut().take(block.frames).for_each(|sample| *sample = 0.0);
                }
            }
        }
    }
}
