//! The audio thread side of the plugin.

use crate::core::{Command, Core, SongPosition, Tape};
use crate::params;
use crate::{MainThread, Shared};
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::event_types::{TransportEvent, TransportFlags};
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::Match;
use clack_plugin::prelude::*;
use plugin_kit::DenormalGuard;
use repeater_engine::{Engine, Transport};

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
    /// The host's tempo, as of its last transport report.
    host_bpm: Option<f64>,
    /// Song position in beats at a frame of the current block, while the host plays.
    position: Option<(usize, f64)>,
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
        engine.set_layout(core.snapshot());
        engine.controls = params::controls(&core.params);
        core.set_tape(Some(Tape { scope: engine.scope(), sample_rate: engine.sample_rate() }));
        core.set_song_position(None);
        Ok(Self {
            spare: vec![0.0; config.max_frames_count as usize],
            state: State { core, engine, commands: Vec::with_capacity(1024), host_bpm: None, position: None },
        })
    }

    fn process(&mut self, process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let _guard = DenormalGuard::new();
        let s = &mut self.state;
        s.run_commands();
        match process.transport {
            Some(transport) => s.read_transport(transport, 0),
            None => s.position = None,
        }
        s.core.set_live_bpm(s.tempo(), params::host_tempo(&s.core.params, s.host_bpm).is_some());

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
        s.core.telemetry.store(&telemetry);
        let beat = frames.checked_sub(1).and_then(|last| s.beat_at(last));
        s.core.set_song_position(beat.map(|beat| SongPosition { head: telemetry.head, beat }));
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.state.engine.reset();
    }
}

impl State<'_> {
    fn run_commands(&mut self) {
        self.core.take_commands(&mut self.commands);
        for command in self.commands.drain(..) {
            match command {
                Command::Layout(layout) => self.engine.set_layout(layout),
                Command::NoteOn(key) => self.engine.note_on(key),
                Command::NoteOff(key) => self.engine.note_off(key),
                Command::AllNotesOff => self.engine.all_notes_off(),
            }
        }
    }

    /// Takes the tempo and song position from a transport report that applies from frame `at`.
    fn read_transport(&mut self, transport: &TransportEvent, at: usize) {
        let flags = transport.flags;
        self.host_bpm = flags.contains(TransportFlags::HAS_TEMPO).then_some(transport.tempo);
        let rolling = flags.contains(TransportFlags::IS_PLAYING | TransportFlags::HAS_BEATS_TIMELINE);
        self.position = rolling.then(|| (at, transport.song_pos_beats.to_float())).filter(|(_, beat)| beat.is_finite());
    }

    fn tempo(&self) -> f64 {
        params::tempo(&self.core.params, self.host_bpm)
    }

    /// Song position at frame `frame` of the current block. Only while the repeat lengths follow
    /// the host's tempo: against a manual tempo the host's grid would land in the wrong places.
    fn beat_at(&self, frame: usize) -> Option<f64> {
        let bpm = params::host_tempo(&self.core.params, self.host_bpm)?;
        let (at, beat) = self.position?;
        Some(beat + (frame as f64 - at as f64) * bpm / 60.0 / self.engine.sample_rate())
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
        let key = |k: Match<u16>| k.into_specific().and_then(|k| u8::try_from(k).ok());
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Some(k) = key(e.key()) {
                    self.engine.note_on(k);
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => self.release(e.key()),
            Some(CoreEventSpace::NoteChoke(e)) => self.release(e.key()),
            Some(CoreEventSpace::Midi(e)) => self.midi(e.data()),
            Some(CoreEventSpace::ParamValue(e)) => {
                self.core.params.apply_value(e);
            }
            Some(CoreEventSpace::Transport(e)) => self.read_transport(e, at),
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
