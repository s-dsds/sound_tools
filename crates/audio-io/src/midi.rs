//! MIDI events with their time, and where in a block they belong.

use crate::clock::{BlockTime, SECOND};
use crate::queue::{queue, Reader, Writer};

/// Names a source for as long as it has the same names: across blocks, across unplugging and
/// plugging in again, and across runs of the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceId(pub u32);

impl SourceId {
    /// For events that somebody sent to us without having a port that can be listed.
    pub const UNLISTED: SourceId = SourceId(0);
}

/// Something that MIDI can come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: SourceId,
    pub name: String,
    /// Whether we listen to it. True for everything that appears, until told otherwise.
    pub connected: bool,
}

/// One channel message as it is on the wire. A message of two bytes has a zero at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiEvent {
    /// When it arrived, on `CLOCK_MONOTONIC` in nanoseconds.
    pub time_ns: u64,
    pub source: SourceId,
    pub bytes: [u8; 3],
}

/// The end that MIDI goes into. The MIDI input has its own; a keyboard on the screen needs one.
pub struct MidiSender {
    writer: Writer<MidiEvent>,
}

/// The end for the audio thread: never waits, never allocates.
///
/// The queue has a fixed size. When it is full (nobody has read it for a while) new events are
/// dropped and counted. A dropped note-off leaves a note hanging, so whoever sees
/// [`MidiReceiver::dropped`] rise should let all notes go.
pub struct MidiReceiver {
    reader: Reader<MidiEvent>,
}

/// A queue of MIDI events, with room for at least `capacity` of them.
pub fn midi_queue(capacity: usize) -> (MidiSender, MidiReceiver) {
    let (writer, reader) = queue(capacity);
    (MidiSender { writer }, MidiReceiver { reader })
}

impl MidiSender {
    /// False if the queue was full and the event is lost.
    pub fn send(&mut self, event: MidiEvent) -> bool {
        self.writer.push(event)
    }

    /// Counts events that were lost before they got here.
    pub fn count_lost(&mut self, events: u64) {
        self.writer.count_lost(events);
    }
}

/// The frame of `block` at which an event that arrived at `event_ns` is played; `None` if it
/// belongs to a later block.
///
/// Everything is played exactly one block length after it arrived: what came in during the
/// previous block lands at the same relative place in this one. The delay is the price for
/// keeping the spacing; played "as soon as possible", all events of a block would be squeezed
/// onto its first frame. What should have been played already lands on frame 0.
pub fn frame_offset(event_ns: u64, block: &BlockTime) -> Option<u32> {
    // The difference in whole numbers: as floats, times of a machine up for months lose nanoseconds.
    let since = (i128::from(event_ns) - i128::from(block.start_ns)) as f64 + block.duration_ns();
    let frame = (since * f64::from(block.sample_rate) / SECOND).round();
    if frame <= 0.0 {
        Some(0)
    } else if frame < f64::from(block.frames) {
        Some(frame as u32)
    } else {
        None
    }
}

impl MidiReceiver {
    /// Hands out the events that belong in this block, in order, each with its frame. The others
    /// stay for the blocks to come.
    pub fn for_block(&mut self, block: &BlockTime, mut give: impl FnMut(u32, MidiEvent)) {
        let mut last = 0;
        while let Some(event) = self.reader.peek() {
            let Some(offset) = frame_offset(event.time_ns, block) else { break };
            self.reader.pop();
            // Two sources may disagree by a hair about the time; the order of arrival wins.
            last = offset.max(last);
            give(last, event);
        }
    }

    /// The next event as soon as it is there, for a program that does not play.
    pub fn next_event(&mut self) -> Option<MidiEvent> {
        self.reader.pop()
    }

    /// Throws away what is waiting, as before starting the output again after a pause.
    pub fn clear(&mut self) {
        while self.reader.pop().is_some() {}
    }

    /// Events lost so far, because the queue was full or before they reached it.
    pub fn dropped(&self) -> u64 {
        self.reader.dropped()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 50_000_000_000;
    const FRAME: f64 = SECOND / 48_000.0;

    /// Block `n` of 256 frames at 48 kHz.
    fn block(n: u32) -> BlockTime {
        let start_ns = START + (f64::from(256 * n) * FRAME) as u64;
        BlockTime { position: u64::from(256 * n), start_ns, observed_ns: start_ns, frames: 256, sample_rate: 48_000 }
    }

    /// The time `frames` after the start of block 0.
    fn at(frames: f64) -> u64 {
        (START as f64 + frames * FRAME) as u64
    }

    fn event(time_ns: u64, number: u8) -> MidiEvent {
        MidiEvent { time_ns, source: SourceId(1), bytes: [0x90, number, 1] }
    }

    fn played(receiver: &mut MidiReceiver, block: &BlockTime) -> Vec<(u32, u8)> {
        let mut out = Vec::new();
        receiver.for_block(block, |offset, event| out.push((offset, event.bytes[1])));
        out
    }

    #[test]
    fn an_event_lands_at_the_same_place_one_block_later() {
        assert_eq!(frame_offset(at(0.0), &block(1)), Some(0));
        assert_eq!(frame_offset(at(100.0), &block(1)), Some(100));
        assert_eq!(frame_offset(at(255.0), &block(1)), Some(255));
    }

    #[test]
    fn an_event_of_this_block_waits_for_the_next() {
        assert_eq!(frame_offset(at(256.0), &block(1)), None);
        assert_eq!(frame_offset(at(400.0), &block(1)), None);
        assert_eq!(frame_offset(at(400.0), &block(2)), Some(144));
    }

    #[test]
    fn a_late_event_lands_on_the_first_frame() {
        assert_eq!(frame_offset(at(-1.0), &block(1)), Some(0));
        assert_eq!(frame_offset(0, &block(1)), Some(0));
        assert_eq!(frame_offset(at(0.0), &block(500)), Some(0));
    }

    #[test]
    fn extreme_times_do_not_upset_it() {
        assert_eq!(frame_offset(u64::MAX, &block(1)), None);
        let empty = BlockTime { frames: 0, sample_rate: 0, ..block(1) };
        assert_eq!(frame_offset(at(-9.0), &empty), Some(0));
    }

    #[test]
    fn the_spacing_between_events_is_kept_across_blocks() {
        let (mut sender, mut receiver) = midi_queue(64);
        for i in 0..40u8 {
            sender.send(event(at(37.0 * f64::from(i)), i));
        }
        let mut all = Vec::new();
        for n in 1..8 {
            all.extend(played(&mut receiver, &block(n)).into_iter().map(|(offset, i)| (256 * (n - 1) + offset, i)));
        }
        let expected: Vec<(u32, u8)> = (0..40).map(|i| (37 * u32::from(i), i)).collect();
        assert_eq!(all, expected);
    }

    #[test]
    fn events_that_are_not_due_stay_in_the_queue() {
        let (mut sender, mut receiver) = midi_queue(8);
        sender.send(event(at(-400.0), 1));
        sender.send(event(at(10.0), 2));
        sender.send(event(at(300.0), 3));
        assert_eq!(played(&mut receiver, &block(1)), [(0, 1), (10, 2)]);
        assert_eq!(played(&mut receiver, &block(2)), [(44, 3)]);
        assert_eq!(played(&mut receiver, &block(3)), []);
    }

    #[test]
    fn a_block_never_goes_back_to_an_earlier_frame() {
        let (mut sender, mut receiver) = midi_queue(8);
        sender.send(event(at(80.0), 1));
        sender.send(event(at(79.0), 2));
        assert_eq!(played(&mut receiver, &block(1)), [(80, 1), (80, 2)]);
    }

    #[test]
    fn clearing_forgets_what_was_waiting_and_drops_are_counted() {
        let (mut sender, mut receiver) = midi_queue(2);
        assert!(sender.send(event(1, 1)) && sender.send(event(2, 2)));
        assert!(!sender.send(event(3, 3)));
        sender.count_lost(4);
        assert_eq!(receiver.dropped(), 5);
        receiver.clear();
        assert_eq!(receiver.next_event(), None);
    }
}
