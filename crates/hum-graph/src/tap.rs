//! Taps: what passes at one place, for a scope, a recorder or a note monitor.

use crate::ring::{ring, Reader, Writer};
use crate::{CableKey, NodeId};
use plugin_host::{Event, EventKind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Where to listen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapPoint {
    /// Behind the cable's gain, pan and mute: what the other end gets.
    Cable(CableKey),
    /// Behind bypass and mute; at the master also behind its level.
    Output { node: NodeId, port: u16 },
}

const NOT_YET: u64 = u64::MAX;

/// The reading end of a tap on sound, for any one thread. Dropping it takes the tap away.
///
/// From its first frame on, a tap gets one frame for every frame the graph makes. Where nothing sounds, or while its
/// place does not exist, these are zeros. So a recording stays in time as long as nothing is [`lost`](Self::lost).
pub struct Tap {
    frames: Reader<[f32; 2]>,
    start: Arc<AtomicU64>,
}

impl Tap {
    /// Fills `into` with the oldest frames as far as there are any, and returns how many that were.
    pub fn read(&mut self, into: &mut [[f32; 2]]) -> usize {
        self.frames.read(into)
    }

    /// Frames that wait to be read.
    pub fn available(&self) -> usize {
        self.frames.len()
    }

    /// Frames that were left out because the tap was full. What was in it already stayed.
    pub fn lost(&self) -> u64 {
        self.frames.lost()
    }

    /// [`Block::steady_time`](plugin_host::Block::steady_time) of the first frame, once there is one.
    pub fn start(&self) -> Option<u64> {
        Some(self.start.load(Ordering::Acquire)).filter(|start| *start != NOT_YET)
    }
}

/// An event that went through a note cable, after the cable's rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassedNote {
    /// As [`Block::steady_time`](plugin_host::Block::steady_time).
    pub time: u64,
    pub kind: EventKind,
}

/// The reading end of a tap on a note cable. Dropping it takes the tap away.
pub struct NoteTap {
    events: Reader<PassedNote>,
}

impl NoteTap {
    pub fn read(&mut self) -> Option<PassedNote> {
        self.events.pop()
    }

    /// Events that were left out because the tap was full.
    pub fn lost(&self) -> u64 {
        self.events.lost()
    }
}

/// The place of a tap in the present stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Nowhere,
    Wire(usize),
    NoteWire(usize),
    Output(usize, usize),
}

enum Feed {
    Sound(Writer<[f32; 2]>, Arc<AtomicU64>),
    Notes(Writer<PassedNote>),
}

/// The audio thread's end.
pub(crate) struct TapWriter {
    pub point: TapPoint,
    pub place: Place,
    feed: Feed,
    /// It got something in the present piece.
    fed: bool,
}

impl TapWriter {
    pub fn sound(point: TapPoint, frames: usize) -> (Self, Tap) {
        let (writer, reader) = ring(frames);
        let start = Arc::new(AtomicU64::new(NOT_YET));
        let feed = Feed::Sound(writer, start.clone());
        (Self { point, place: Place::Nowhere, feed, fed: false }, Tap { frames: reader, start })
    }

    pub fn notes(key: CableKey, events: usize) -> (Self, NoteTap) {
        let (writer, reader) = ring(events);
        let feed = Feed::Notes(writer);
        (Self { point: TapPoint::Cable(key), place: Place::Nowhere, feed, fed: false }, NoteTap { events: reader })
    }

    pub fn is_closed(&self) -> bool {
        match &self.feed {
            Feed::Sound(writer, _) => writer.is_closed(),
            Feed::Notes(writer) => writer.is_closed(),
        }
    }

    fn put(&mut self, now: u64, frames: impl ExactSizeIterator<Item = [f32; 2]>) {
        let Feed::Sound(writer, start) = &mut self.feed else { return };
        // Before the frames, so that whoever sees a frame also finds this.
        if start.load(Ordering::Relaxed) == NOT_YET {
            start.store(now, Ordering::Release);
        }
        writer.push_all(frames);
        self.fed = true;
    }

    /// The end of a piece: the time also passes where nothing sounded.
    pub fn close_piece(&mut self, now: u64, frames: usize) {
        if !self.fed {
            self.put(now, (0..frames).map(|_| [0.0; 2]));
        }
        self.fed = false;
    }
}

/// Gives all taps at this place what sounded there.
pub(crate) fn feed(taps: &mut [Box<TapWriter>], place: Place, now: u64, left: &[f32], right: &[f32]) {
    for tap in taps.iter_mut().filter(|tap| tap.place == place) {
        tap.put(now, left.iter().zip(right).map(|(left, right)| [*left, *right]));
    }
}

pub(crate) fn feed_note(taps: &mut [Box<TapWriter>], place: Place, now: u64, event: &Event) {
    for tap in taps.iter_mut().filter(|tap| tap.place == place) {
        if let Feed::Notes(writer) = &mut tap.feed {
            writer.push_all(std::iter::once(PassedNote { time: now + u64::from(event.frame), kind: event.kind }));
        }
    }
}
