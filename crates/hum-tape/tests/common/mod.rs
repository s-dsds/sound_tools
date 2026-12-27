//! Plays a tape as an engine would: positions are worked out from the last change, never added up.

#![allow(dead_code)]

use hum_tape::{tape, Clip, MemorySound, Reading, Sound, Tape, TapeHandle};
use plugin_host::{AudioBuffers, Block, Device, Event, EventKind, EventList, LoopRange, Transport};
use sample_kit::SampleData;
use std::sync::Arc;

pub const SR: f64 = 48_000.0;

#[derive(Clone, Copy, Debug)]
pub enum Change {
    Play(f64),
    Stop,
    Tempo(f64),
}

pub struct Player {
    pub handle: TapeHandle,
    pub tape: Tape,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    buffers: AudioBuffers,
    events: EventList,
    events_out: EventList,
    frame: usize,
    /// Where the song was at `since`.
    beats: f64,
    since: usize,
    tempo: f64,
    playing: bool,
    /// In beats, for the transport to say. The player does not jump by itself.
    pub loop_range: Option<(f64, f64)>,
}

impl Player {
    pub fn new(reading: Reading) -> Self {
        let (handle, tape) = tape(SR, reading);
        Self {
            handle,
            tape,
            left: Vec::with_capacity(2_000_000),
            right: Vec::with_capacity(2_000_000),
            buffers: AudioBuffers::new(&[2], 4096),
            events: EventList::with_capacity(16),
            events_out: EventList::with_capacity(16),
            frame: 0,
            beats: 0.0,
            since: 0,
            tempo: 120.0,
            playing: false,
            loop_range: None,
        }
    }

    /// Playing from the first beat, in memory.
    pub fn playing(clips: Vec<Clip>, tempo: f64) -> Self {
        let mut player = Self::new(Reading::Live);
        player.handle.set_clips(clips);
        player.change(Change::Tempo(tempo));
        player.change(Change::Play(0.0));
        player
    }

    fn position(&self) -> f64 {
        let gone = if self.playing { (self.frame - self.since) as f64 / SR * self.tempo / 60.0 } else { 0.0 };
        self.beats + gone
    }

    pub fn change(&mut self, change: Change) {
        (self.beats, self.since) = (self.position(), self.frame);
        match change {
            Change::Play(beats) => (self.beats, self.playing) = (beats, true),
            Change::Stop => self.playing = false,
            Change::Tempo(tempo) => self.tempo = tempo,
        }
    }

    fn transport(&self) -> Transport {
        let range = |(start_beats, end_beats)| LoopRange { start_beats, end_beats, ..Default::default() };
        let loop_range = self.loop_range.map(range);
        Transport { playing: self.playing, loop_range, ..Transport::at(self.position(), self.tempo, (4, 4)) }
    }

    pub fn block(&mut self, frames: usize, changes: &[(usize, Change)]) {
        self.events.clear();
        let begin = self.frame;
        let mut changes = changes.iter().filter(|(at, _)| (begin..begin + frames).contains(at)).peekable();
        while let Some((_, change)) = changes.next_if(|(at, _)| *at == begin) {
            self.change(*change);
        }
        let transport = self.transport();
        for (at, change) in changes {
            self.frame = *at;
            self.change(*change);
            self.events.push(Event::new((at - begin) as u32, EventKind::Transport(self.transport())));
        }
        self.buffers.channel_mut(0, 0).fill(f32::NAN);
        self.tape.process(&mut Block {
            frames,
            steady_time: begin as u64,
            transport: &transport,
            inputs: &[],
            outputs: self.buffers.ports_mut(),
            events: &self.events,
            events_out: &mut self.events_out,
        });
        self.left.extend_from_slice(&self.buffers.channel(0, 0)[..frames]);
        self.right.extend_from_slice(&self.buffers.channel(0, 1)[..frames]);
        self.frame = begin + frames;
    }

    /// Plays until `frames` have been played in all.
    pub fn until(&mut self, frames: usize, block: usize, changes: &[(usize, Change)]) -> &mut Self {
        while self.frame < frames {
            self.block(block.min(frames - self.frame), changes);
        }
        self
    }
}

pub fn sound(rate: f64, channels: Vec<Vec<f32>>) -> Arc<dyn Sound> {
    Arc::new(MemorySound::new(Arc::new(SampleData::new(channels, rate))))
}

/// Mono, where each frame has its number, counted from 1.
pub fn numbers(frames: usize) -> Arc<dyn Sound> {
    sound(SR, vec![(1..=frames).map(|i| i as f32).collect()])
}

pub fn ones(frames: usize) -> Arc<dyn Sound> {
    sound(SR, vec![vec![1.0; frames]])
}

pub fn sine(hz: f64, rate: f64, frames: usize) -> Vec<f32> {
    (0..frames).map(|i| (std::f64::consts::TAU * hz * i as f64 / rate).sin() as f32).collect()
}

/// The largest step from one frame to the next.
pub fn steepest(samples: &[f32]) -> f32 {
    samples.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max)
}

pub fn largest_difference(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

/// The bytes of a WAV file. `tag` is 1 for whole numbers, 3 for floats.
pub fn wav(tag: u16, bits: u16, channels: u16, rate: u32, data: &[u8]) -> Vec<u8> {
    let frame = channels * bits / 8;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + 12 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(tag.to_le_bytes());
    out.extend(channels.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * u32::from(frame)).to_le_bytes());
    out.extend(frame.to_le_bytes());
    out.extend(bits.to_le_bytes());
    // Something to skip on the way to the data, of an odd length.
    out.extend(b"note\x03\0\0\0abc\0");
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out
}

/// Writes a file into the folder that cargo has for this.
pub fn file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

/// Noise that is the same each time.
pub struct Noise(pub u32);

impl Noise {
    pub fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    pub fn sample(&mut self) -> f32 {
        self.next() as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}
