//! Taps: what passes at one place, for a scope, a recorder or a note monitor.

use crate::ring::{ring, Reader, Writer};
use crate::{CableKey, NodeId};
use plugin_host::{Event, EventKind};
use std::cell::UnsafeCell;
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
///
/// While nodes run, several threads look through the list of taps for those at their place. `point` and `place`
/// stay as they are then, and what is in `end` belongs to the one thread that runs the node of `place`.
pub(crate) struct TapWriter {
    pub point: TapPoint,
    pub place: Place,
    end: UnsafeCell<End>,
}

struct End {
    feed: Feed,
    /// It got something in the present piece.
    fed: bool,
}

// SAFETY: `end` is only reached through `&mut self`, or through `feed` and `feed_note`, whose callers promise to be
// the only one at this tap's place. The rest is plain data that nobody changes through `&self`.
unsafe impl Sync for TapWriter {}

impl TapWriter {
    pub fn sound(point: TapPoint, frames: usize) -> (Self, Tap) {
        let (writer, reader) = ring(frames);
        let start = Arc::new(AtomicU64::new(NOT_YET));
        let end = End { feed: Feed::Sound(writer, start.clone()), fed: false };
        (Self { point, place: Place::Nowhere, end: UnsafeCell::new(end) }, Tap { frames: reader, start })
    }

    pub fn notes(key: CableKey, events: usize) -> (Self, NoteTap) {
        let (writer, reader) = ring(events);
        let end = End { feed: Feed::Notes(writer), fed: false };
        (Self { point: TapPoint::Cable(key), place: Place::Nowhere, end: UnsafeCell::new(end) }, NoteTap { events: reader })
    }

    pub fn is_closed(&mut self) -> bool {
        match &self.end.get_mut().feed {
            Feed::Sound(writer, _) => writer.is_closed(),
            Feed::Notes(writer) => writer.is_closed(),
        }
    }

    /// The end of a piece: the time also passes where nothing sounded.
    pub fn close_piece(&mut self, now: u64, frames: usize) {
        let end = self.end.get_mut();
        if !end.fed {
            end.put(now, (0..frames).map(|_| [0.0; 2]));
        }
        end.fed = false;
    }
}

impl End {
    fn put(&mut self, now: u64, frames: impl ExactSizeIterator<Item = [f32; 2]>) {
        let Feed::Sound(writer, start) = &mut self.feed else { return };
        // Before the frames, so that whoever sees a frame also finds this.
        if start.load(Ordering::Relaxed) == NOT_YET {
            start.store(now, Ordering::Release);
        }
        writer.push_all(frames);
        self.fed = true;
    }
}

/// Gives all taps at this place what sounded there.
///
/// # Safety
/// The caller runs the node that `place` belongs to: the node of that output, or the one at which that cable ends.
/// A node is run by one thread at a time, so nobody else is at the taps of this place.
pub(crate) unsafe fn feed(taps: &[Box<TapWriter>], place: Place, now: u64, left: &[f32], right: &[f32]) {
    for tap in taps.iter().filter(|tap| tap.place == place) {
        // SAFETY: a tap has one place, and by the caller's promise this thread is alone there.
        let end = unsafe { &mut *tap.end.get() };
        end.put(now, left.iter().zip(right).map(|(left, right)| [*left, *right]));
    }
}

/// The same for an event on a note cable.
///
/// # Safety
/// As for [`feed`].
pub(crate) unsafe fn feed_note(taps: &[Box<TapWriter>], place: Place, now: u64, event: &Event) {
    for tap in taps.iter().filter(|tap| tap.place == place) {
        // SAFETY: as in `feed`.
        let end = unsafe { &mut *tap.end.get() };
        if let Feed::Notes(writer) = &mut end.feed {
            writer.push_all(std::iter::once(PassedNote { time: now + u64::from(event.frame), kind: event.kind }));
        }
    }
}
