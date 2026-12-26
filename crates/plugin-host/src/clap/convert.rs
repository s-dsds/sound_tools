//! Events and the transport between the plain types and CLAP's.

use super::poll::ParamChange;
use super::shared::Shared;
use crate::{Event, EventKind, EventList, Expression, NoteAddress, Transport};
use clack_host::events::io::{InputEventBuffer, OutputEventBuffer, TryPushError};
use clack_host::events::UnknownEvent;
use clap_sys::events::*;
use clap_sys::fixedpoint::CLAP_BEATTIME_FACTOR;
use std::mem::size_of;

/// Room for any event this crate sends.
#[derive(Clone, Copy)]
#[repr(C)]
pub(super) union RawEvent {
    header: clap_event_header,
    note: clap_event_note,
    expression: clap_event_note_expression,
    value: clap_event_param_value,
    gesture: clap_event_param_gesture,
    midi: clap_event_midi,
    transport: clap_event_transport,
}

fn header<T>(kind: clap_event_type, frame: u32, live: bool) -> clap_event_header {
    clap_event_header {
        size: size_of::<T>() as u32,
        time: frame,
        space_id: CLAP_CORE_EVENT_SPACE_ID,
        type_: kind,
        flags: if live { CLAP_EVENT_IS_LIVE } else { 0 },
    }
}

const EXPRESSIONS: [(Expression, clap_note_expression); 7] = [
    (Expression::Volume, CLAP_NOTE_EXPRESSION_VOLUME),
    (Expression::Pan, CLAP_NOTE_EXPRESSION_PAN),
    (Expression::Tuning, CLAP_NOTE_EXPRESSION_TUNING),
    (Expression::Vibrato, CLAP_NOTE_EXPRESSION_VIBRATO),
    (Expression::Expression, CLAP_NOTE_EXPRESSION_EXPRESSION),
    (Expression::Brightness, CLAP_NOTE_EXPRESSION_BRIGHTNESS),
    (Expression::Pressure, CLAP_NOTE_EXPRESSION_PRESSURE),
];

/// `midi_only` tells for each note port whether it knows nothing but MIDI. None for what cannot be said there.
pub(super) fn to_clap(event: &Event, frame: u32, midi_only: &[bool]) -> Option<RawEvent> {
    let live = event.live;
    let note = |kind, note: NoteAddress, velocity: f64| {
        if midi_only.get(note.port.max(0) as usize) == Some(&true) {
            return Some(midi(frame, live, note.port.max(0) as u16, note_as_midi(kind, note, velocity)?));
        }
        let header = header::<clap_event_note>(kind, frame, live);
        let NoteAddress { port, channel, key, id } = note;
        Some(RawEvent { note: clap_event_note { header, note_id: id, port_index: port, channel, key, velocity } })
    };
    let gesture = |kind, id| {
        let header = header::<clap_event_param_gesture>(kind, frame, live);
        Some(RawEvent { gesture: clap_event_param_gesture { header, param_id: id } })
    };
    match event.kind {
        EventKind::NoteOn { note: address, velocity } => note(CLAP_EVENT_NOTE_ON, address, velocity),
        EventKind::NoteOff { note: address, velocity } => note(CLAP_EVENT_NOTE_OFF, address, velocity),
        EventKind::NoteChoke { note: address } => note(CLAP_EVENT_NOTE_CHOKE, address, 0.0),
        // Only plugins say this.
        EventKind::NoteEnd { .. } => None,
        EventKind::NoteExpression { note, expression, value } => {
            if midi_only.get(note.port.max(0) as usize) == Some(&true) {
                return None;
            }
            let (_, expression_id) = EXPRESSIONS.into_iter().find(|(plain, _)| *plain == expression)?;
            let header = header::<clap_event_note_expression>(CLAP_EVENT_NOTE_EXPRESSION, frame, live);
            let NoteAddress { port, channel, key, id } = note;
            let raw =
                clap_event_note_expression { header, expression_id, note_id: id, port_index: port, channel, key, value };
            Some(RawEvent { expression: raw })
        }
        EventKind::ParamValue { id, value } => Some(param_value(frame, live, id, value)),
        EventKind::ParamGestureBegin { id } => gesture(CLAP_EVENT_PARAM_GESTURE_BEGIN, id),
        EventKind::ParamGestureEnd { id } => gesture(CLAP_EVENT_PARAM_GESTURE_END, id),
        EventKind::Midi { port, data } => Some(midi(frame, live, port, data)),
        EventKind::Transport(transport) => Some(RawEvent { transport: transport_to_clap(&transport, frame) }),
    }
}

fn midi(frame: u32, live: bool, port_index: u16, data: [u8; 3]) -> RawEvent {
    RawEvent { midi: clap_event_midi { header: header::<clap_event_midi>(CLAP_EVENT_MIDI, frame, live), port_index, data } }
}

fn note_as_midi(kind: clap_event_type, note: NoteAddress, velocity: f64) -> Option<[u8; 3]> {
    let channel = note.channel.clamp(0, 15) as u8;
    let velocity = (velocity * 127.0).round().clamp(0.0, 127.0) as u8;
    match (kind, note.key) {
        // Velocity 0 would be a note off.
        (CLAP_EVENT_NOTE_ON, key @ 0..=127) => Some([0x90 | channel, key as u8, velocity.max(1)]),
        (CLAP_EVENT_NOTE_OFF | CLAP_EVENT_NOTE_CHOKE, key @ 0..=127) => Some([0x80 | channel, key as u8, velocity]),
        // All notes off, all sound off.
        (CLAP_EVENT_NOTE_OFF, -1) => Some([0xB0 | channel, 123, 0]),
        (CLAP_EVENT_NOTE_CHOKE, -1) => Some([0xB0 | channel, 120, 0]),
        _ => None,
    }
}

pub(super) fn param_value(frame: u32, live: bool, id: u32, value: f64) -> RawEvent {
    let header = header::<clap_event_param_value>(CLAP_EVENT_PARAM_VALUE, frame, live);
    // Without the cookie, which plugins have to accept: it is only valid until the next rescan.
    let cookie = std::ptr::null_mut();
    let raw = clap_event_param_value {
        header, param_id: id, cookie, note_id: -1, port_index: -1, channel: -1, key: -1, value,
    };
    RawEvent { value: raw }
}

pub(super) fn transport_to_clap(transport: &Transport, frame: u32) -> clap_event_transport {
    // Beats and seconds have the same factor.
    let fixed = |value: f64| (value * CLAP_BEATTIME_FACTOR as f64).round() as i64;
    let mut flags = CLAP_TRANSPORT_HAS_TEMPO
        | CLAP_TRANSPORT_HAS_BEATS_TIMELINE
        | CLAP_TRANSPORT_HAS_SECONDS_TIMELINE
        | CLAP_TRANSPORT_HAS_TIME_SIGNATURE;
    for (on, flag) in [
        (transport.playing, CLAP_TRANSPORT_IS_PLAYING),
        (transport.recording, CLAP_TRANSPORT_IS_RECORDING),
        (transport.loop_range.is_some(), CLAP_TRANSPORT_IS_LOOP_ACTIVE),
    ] {
        flags |= if on { flag } else { 0 };
    }
    let range = transport.loop_range.unwrap_or_default();
    clap_event_transport {
        header: header::<clap_event_transport>(CLAP_EVENT_TRANSPORT, frame, false),
        flags,
        song_pos_beats: fixed(transport.position_beats),
        song_pos_seconds: fixed(transport.position_seconds),
        tempo: transport.tempo,
        tempo_inc: 0.0,
        loop_start_beats: fixed(range.start_beats),
        loop_end_beats: fixed(range.end_beats),
        loop_start_seconds: fixed(range.start_seconds),
        loop_end_seconds: fixed(range.end_seconds),
        bar_start: fixed(transport.bar_start_beats),
        bar_number: transport.bar_number,
        tsig_num: transport.time_signature.0,
        tsig_denom: transport.time_signature.1,
    }
}

/// The events of one call, in memory that was allocated before.
pub(super) struct EventsIn {
    events: Vec<RawEvent>,
    room: usize,
}

// SAFETY: the only pointer in an event is the cookie, which is always null here.
unsafe impl Send for EventsIn {}

impl EventsIn {
    pub fn with_capacity(room: usize) -> Self {
        Self { events: Vec::with_capacity(room), room }
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }

    pub fn truncate(&mut self, len: usize) {
        self.events.truncate(len);
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_full(&self) -> bool {
        self.events.len() >= self.room
    }

    /// Only while there is room.
    pub fn push(&mut self, event: RawEvent) {
        debug_assert!(!self.is_full());
        self.events.push(event);
    }
}

impl InputEventBuffer for EventsIn {
    fn len(&self) -> u32 {
        self.events.len() as u32
    }

    fn get(&self, index: u32) -> Option<&UnknownEvent> {
        let event: *const RawEvent = self.events.get(index as usize)?;
        // SAFETY: every event begins with its header, whose size is that of the event.
        Some(unsafe { UnknownEvent::from_raw(event.cast()) })
    }
}

/// Takes what the plugin sends: all of it for the engine, if there is a list, and parameters for the main thread.
pub(super) struct EventsOut<'a> {
    pub shared: &'a Shared,
    pub list: Option<&'a mut EventList>,
    /// Added to the frame of each event.
    pub offset: u32,
    /// The last frame there is.
    pub last: u32,
}

impl OutputEventBuffer for EventsOut<'_> {
    fn try_push(&mut self, event: &UnknownEvent) -> Result<(), TryPushError> {
        let Some(mut event) = from_clap(event) else { return Err(TryPushError::new()) };
        event.frame = event.frame.saturating_add(self.offset).min(self.last);
        match event.kind {
            EventKind::ParamValue { id, value } => self.shared.report(id, ParamChange::Value(value)),
            EventKind::ParamGestureBegin { id } => self.shared.report(id, ParamChange::Begin),
            EventKind::ParamGestureEnd { id } => self.shared.report(id, ParamChange::End),
            _ => {}
        }
        let fits = self.list.as_mut().is_none_or(|list| list.push(event));
        fits.then_some(()).ok_or(TryPushError::new())
    }
}

/// None for what this crate has no word for.
fn from_clap(event: &UnknownEvent) -> Option<Event> {
    let raw = event.as_raw();
    // SAFETY: an event is at least a header.
    let header = unsafe { raw.read_unaligned() };
    if header.space_id != CLAP_CORE_EVENT_SPACE_ID {
        return None;
    }
    /// Reads the event as what its header says it is, if it is long enough.
    fn read<T: Copy>(raw: *const clap_event_header, size: u32) -> Option<T> {
        // SAFETY: the size covers the type, and all types here are plain numbers.
        (size as usize >= size_of::<T>()).then(|| unsafe { raw.cast::<T>().read_unaligned() })
    }
    let kind = match header.type_ {
        CLAP_EVENT_NOTE_ON | CLAP_EVENT_NOTE_OFF | CLAP_EVENT_NOTE_CHOKE | CLAP_EVENT_NOTE_END => {
            let raw: clap_event_note = read(raw, header.size)?;
            let note = NoteAddress { port: raw.port_index, channel: raw.channel, key: raw.key, id: raw.note_id };
            let velocity = raw.velocity;
            match header.type_ {
                CLAP_EVENT_NOTE_ON => EventKind::NoteOn { note, velocity },
                CLAP_EVENT_NOTE_OFF => EventKind::NoteOff { note, velocity },
                CLAP_EVENT_NOTE_CHOKE => EventKind::NoteChoke { note },
                _ => EventKind::NoteEnd { note },
            }
        }
        CLAP_EVENT_NOTE_EXPRESSION => {
            let raw: clap_event_note_expression = read(raw, header.size)?;
            let note = NoteAddress { port: raw.port_index, channel: raw.channel, key: raw.key, id: raw.note_id };
            let (expression, _) = EXPRESSIONS.into_iter().find(|(_, id)| *id == raw.expression_id)?;
            EventKind::NoteExpression { note, expression, value: raw.value }
        }
        CLAP_EVENT_PARAM_VALUE => {
            let raw: clap_event_param_value = read(raw, header.size)?;
            // A value for a single note is not where the parameter stands.
            if raw.note_id != -1 || [raw.port_index, raw.channel, raw.key] != [-1; 3] {
                return None;
            }
            EventKind::ParamValue { id: raw.param_id, value: raw.value }
        }
        CLAP_EVENT_PARAM_GESTURE_BEGIN | CLAP_EVENT_PARAM_GESTURE_END => {
            let raw: clap_event_param_gesture = read(raw, header.size)?;
            match header.type_ {
                CLAP_EVENT_PARAM_GESTURE_BEGIN => EventKind::ParamGestureBegin { id: raw.param_id },
                _ => EventKind::ParamGestureEnd { id: raw.param_id },
            }
        }
        CLAP_EVENT_MIDI => {
            let raw: clap_event_midi = read(raw, header.size)?;
            EventKind::Midi { port: raw.port_index, data: raw.data }
        }
        _ => return None,
    };
    Some(Event { frame: header.time, live: header.flags & CLAP_EVENT_IS_LIVE != 0, kind })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unknown(event: &RawEvent) -> &UnknownEvent {
        // SAFETY: made by `to_clap` or `param_value`, so the header is right.
        unsafe { UnknownEvent::from_raw((event as *const RawEvent).cast()) }
    }

    #[test]
    fn every_event_comes_back_as_it_went_out() {
        let note = NoteAddress { port: 0, channel: 3, key: 60, id: 9 };
        let kinds = [
            EventKind::NoteOn { note, velocity: 0.7 },
            EventKind::NoteOff { note, velocity: 0.1 },
            EventKind::NoteChoke { note: NoteAddress::ALL },
            EventKind::NoteExpression { note, expression: Expression::Pressure, value: 0.4 },
            EventKind::ParamValue { id: 5, value: -3.0 },
            EventKind::ParamGestureBegin { id: 5 },
            EventKind::ParamGestureEnd { id: 5 },
            EventKind::Midi { port: 1, data: [0xB2, 64, 127] },
        ];
        for (kind, live) in kinds.into_iter().zip([true, false].into_iter().cycle()) {
            let event = Event { frame: 77, live, kind };
            assert_eq!(from_clap(unknown(&to_clap(&event, 77, &[false]).unwrap())), Some(event));
        }
    }

    #[test]
    fn what_the_plugin_sends_beyond_the_block_is_moved_to_its_last_frame() {
        let (shared, mut list) = (Shared::new(), EventList::with_capacity(4));
        let mut out = EventsOut { shared: &shared, list: Some(&mut list), offset: 512, last: 599 };
        for frame in [10, 500, u32::MAX] {
            out.try_push(unknown(&param_value(frame, false, 1, 0.0))).unwrap();
        }
        assert_eq!(list.iter().map(|event| event.frame).collect::<Vec<_>>(), [522, 599, 599]);
    }

    #[test]
    fn a_value_for_one_note_or_an_event_from_elsewhere_is_not_taken_for_a_parameter() {
        let mut one = param_value(0, false, 1, 0.5);
        one.value.key = 60;
        assert_eq!(from_clap(unknown(&one)), None);
        let mut other = param_value(0, false, 1, 0.5);
        other.header.space_id = 7;
        assert_eq!(from_clap(unknown(&other)), None);
        let mut short = param_value(0, false, 1, 0.5);
        short.header.size = size_of::<clap_event_header>() as u32;
        assert_eq!(from_clap(unknown(&short)), None);
    }
}
