//! What is sent to and comes from a device within a block.

use crate::Transport;

/// Which notes an event is about. -1 in a field stands for every one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteAddress {
    /// Index of the note port, not its id.
    pub port: i16,
    pub channel: i16,
    pub key: i16,
    pub id: i32,
}

impl NoteAddress {
    pub const ALL: Self = Self { port: -1, channel: -1, key: -1, id: -1 };

    /// A key on the first channel of the first port, without a note id.
    pub const fn key(key: i16) -> Self {
        Self { port: 0, channel: 0, key, id: -1 }
    }
}

/// What a note expression changes, with the unit of its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expression {
    /// 0 to 4, 1 is unchanged.
    Volume,
    /// 0 left, 0.5 middle, 1 right.
    Pan,
    /// Semitones, -120 to 120.
    Tuning,
    Vibrato,
    Expression,
    Brightness,
    Pressure,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EventKind {
    NoteOn { note: NoteAddress, velocity: f64 },
    NoteOff { note: NoteAddress, velocity: f64 },
    /// Stops the sound at once.
    NoteChoke { note: NoteAddress },
    /// Only from a device: the voice of this note has died away.
    NoteEnd { note: NoteAddress },
    NoteExpression { note: NoteAddress, expression: Expression, value: f64 },
    /// A plain value, between the minimum and maximum of the parameter.
    ParamValue { id: u32, value: f64 },
    ParamGestureBegin { id: u32 },
    ParamGestureEnd { id: u32 },
    /// Any MIDI 1 message of up to three bytes.
    Midi { port: u16, data: [u8; 3] },
    /// The song starts, stops or jumps in the middle of a block.
    Transport(Transport),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    /// Offset from the start of the block.
    pub frame: u32,
    /// Played by the user right now, not read from the song.
    pub live: bool,
    pub kind: EventKind,
}

impl Event {
    pub const fn new(frame: u32, kind: EventKind) -> Self {
        Self { frame, live: false, kind }
    }

    pub const fn note_on(frame: u32, key: i16, velocity: f64) -> Self {
        Self::new(frame, EventKind::NoteOn { note: NoteAddress::key(key), velocity })
    }

    pub const fn note_off(frame: u32, key: i16) -> Self {
        Self::new(frame, EventKind::NoteOff { note: NoteAddress::key(key), velocity: 0.0 })
    }

    pub const fn param(frame: u32, id: u32, value: f64) -> Self {
        Self::new(frame, EventKind::ParamValue { id, value })
    }

    pub const fn midi(frame: u32, data: [u8; 3]) -> Self {
        Self::new(frame, EventKind::Midi { port: 0, data })
    }

    /// At the same frame: where the song is, then parameters, then the notes they are meant for.
    const fn rank(&self) -> (u32, u8) {
        let rank = match self.kind {
            EventKind::Transport(_) => 0,
            EventKind::ParamValue { .. } | EventKind::ParamGestureBegin { .. } | EventKind::ParamGestureEnd { .. } => 1,
            _ => 2,
        };
        (self.frame, rank)
    }
}

/// A list of events that never grows, for the audio thread.
#[derive(Clone, Debug)]
pub struct EventList {
    events: Vec<Event>,
    room: usize,
    lost: usize,
}

impl EventList {
    pub fn with_capacity(room: usize) -> Self {
        Self { events: Vec::with_capacity(room), room, lost: 0 }
    }

    /// False if the list is full: the event is then left out, and counted in [`lost`](Self::lost).
    pub fn push(&mut self, event: Event) -> bool {
        let fits = self.events.len() < self.room;
        if fits {
            self.events.push(event);
        } else {
            self.lost += 1;
        }
        fits
    }

    /// Events that found no room since the last [`clear`](Self::clear).
    pub fn lost(&self) -> usize {
        self.lost
    }

    pub fn clear(&mut self) {
        self.events.clear();
        self.lost = 0;
    }

    /// Sorts by frame; at the same frame parameters come before notes, and else the order stays.
    /// Quick for lists that are nearly sorted, such as a few sorted ones behind each other.
    pub fn sort(&mut self) {
        // By insertion: the stable sort of the standard library allocates.
        for i in 1..self.events.len() {
            let event = self.events[i];
            let mut at = i;
            while at > 0 && self.events[at - 1].rank() > event.rank() {
                self.events[at] = self.events[at - 1];
                at -= 1;
            }
            self.events[at] = event;
        }
    }
}

impl std::ops::Deref for EventList {
    type Target = [Event];

    fn deref(&self) -> &[Event] {
        &self.events
    }
}
