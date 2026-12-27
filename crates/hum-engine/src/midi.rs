//! What comes from MIDI devices, on the audio thread: where it goes, and at which frame.

use crate::orders::{Played, Said};
use audio_io::{BlockTime, MidiEvent, MidiReceiver, SourceId};
use hum_song::{CableKind, Instrument, MachineId, MachineKind, MidiSource, Song};
use plugin_host::{Event, EventKind, Expression, NoteAddress, Transport};

/// Events that are played in one block of the sound card, and notes that are held at one time.
const ROOM: usize = 1024;
const HELD: usize = 256;
/// Ids of notes from MIDI devices, above those of notes that the program plays.
const FIRST_NOTE: i32 = (1 << 30) + (1 << 20);

const SUSTAIN: u8 = 64;
const SOUND_OFF: u8 = 120;
const NOTES_OFF: u8 = 123;

/// Where the notes of some devices go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Route {
    /// None for every device.
    pub source: Option<SourceId>,
    pub machine: MachineId,
    /// A machine that passes notes on can tell the channels apart; for an instrument they are all the same.
    pub channels: bool,
    pub transpose: i8,
    /// What the notes are reported as, and by how much their keys then differ from those that were pressed.
    pub instrument: Option<u8>,
    pub shift: i16,
}

/// Made on the main thread whenever the song, the devices or the followed instrument change.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Routes(Vec<Route>);

impl Routes {
    /// Notes go where cables lead them from the song's MIDI machines, and else to the `followed` instrument. `devices`
    /// are those that are there, by name.
    pub fn of(song: &Song, followed: Option<u8>, devices: &[(SourceId, String)]) -> Self {
        let mut routes = Vec::new();
        let mut taken = Vec::new();
        for machine in &song.machines {
            let MachineKind::MidiIn(source) = &machine.kind else { continue };
            let mut ways = song.cables_out_of(machine.id).filter_map(|cable| match &cable.kind {
                CableKind::Notes { rule, .. } if !cable.muted => Some((cable.to, rule.transpose)),
                _ => None,
            });
            // Without a cable it is as if it were not there.
            let Some((to, transpose)) = ways.next() else { continue };
            let sources: Vec<Option<SourceId>> = match source {
                MidiSource::All => vec![None],
                MidiSource::Device(name) => {
                    devices.iter().filter(|(_, known)| known == name).map(|(source, _)| Some(*source)).collect()
                }
            };
            let played = song.instruments.iter().find(|instrument| instrument.machine == to);
            for source in sources {
                taken.push(source);
                routes.push(Route {
                    source,
                    machine: machine.id,
                    channels: true,
                    transpose: 0,
                    instrument: played.map(|instrument| instrument.number),
                    shift: played.map_or(0, |instrument| i16::from(transpose) - i16::from(instrument.transpose)),
                });
            }
        }
        if let Some(&Instrument { number, machine, transpose, .. }) = followed.and_then(|number| song.instrument(number)) {
            let route = |source| Route { source, machine, channels: false, transpose, instrument: Some(number), shift: 0 };
            if taken.is_empty() {
                routes.push(route(None));
            } else if !taken.contains(&None) {
                let others = devices.iter().map(|(source, _)| Some(*source)).chain([Some(SourceId::UNLISTED)]);
                routes.extend(others.filter(|source| !taken.contains(source)).map(route));
            }
        }
        Self(routes)
    }
}

/// A note that is held, and what it was sent on as: it ends there, whatever has become of the routes.
struct Held {
    source: SourceId,
    channel: u8,
    key: u8,
    machine: MachineId,
    note: NoteAddress,
    played: Option<Played>,
}

/// Where the song is while events are played.
pub(crate) struct Now<'a> {
    pub song: &'a Transport,
    pub sample_rate: f64,
    pub send: &'a mut dyn FnMut(MachineId, Event),
    pub say: &'a mut dyn FnMut(Said),
}

impl Now<'_> {
    fn send(&mut self, machine: MachineId, frame: u32, kind: EventKind) {
        (self.send)(machine, Event { frame, live: true, kind });
    }

    fn report(&mut self, frame: u32, played: Option<Played>, velocity: Option<f32>) {
        if let Some(played) = played {
            let into = if self.song.playing { f64::from(frame) * self.song.tempo / 60.0 / self.sample_rate } else { 0.0 };
            let beat = self.song.position_beats + into;
            (self.say)(Said::Note { played, velocity, beat });
        }
    }
}

/// Nothing in it allocates or frees after it was made.
pub(crate) struct Midi {
    pub receiver: Option<MidiReceiver>,
    pub routes: Box<Routes>,
    /// The events of the present block of the sound card, with their frames in it.
    incoming: Vec<(u32, MidiEvent)>,
    /// How far they were played, in events and in frames.
    next: usize,
    at: u32,
    held: Vec<Held>,
    notes: i32,
    /// Events lost in the queue, as far as they were seen to.
    lost: u64,
}

impl Midi {
    pub fn new() -> Self {
        let (incoming, held) = (Vec::with_capacity(ROOM), Vec::with_capacity(HELD));
        Self { receiver: None, routes: Box::default(), incoming, next: 0, at: 0, held, notes: 0, lost: 0 }
    }

    /// Takes what belongs in this block. To be followed by [`play`](Self::play) for all of its frames.
    pub fn take_in(&mut self, block: &BlockTime) {
        self.incoming.clear();
        (self.next, self.at) = (0, 0);
        let Some(receiver) = &mut self.receiver else { return };
        let incoming = &mut self.incoming;
        let mut full = false;
        receiver.for_block(block, |frame, event| {
            if incoming.len() < ROOM {
                incoming.push((frame, event));
            } else {
                full = true;
            }
        });
        if full {
            // The end of a note may be among those that are missing.
            self.lost = u64::MAX;
        }
    }

    /// Plays the events of the next frames.
    pub fn play(&mut self, frames: usize, now: &mut Now) {
        let lost = self.receiver.as_ref().map_or(0, MidiReceiver::dropped);
        if lost != self.lost {
            self.lost = lost;
            self.release(now, |_| true);
        }
        if self.next == self.incoming.len() {
            return;
        }
        let (start, end) = (self.at, self.at + frames as u32);
        while let Some((frame, event)) = self.incoming.get(self.next).copied().filter(|(frame, _)| *frame < end) {
            self.next += 1;
            self.event(frame.saturating_sub(start), event, now);
        }
        self.at = end;
    }

    fn event(&mut self, frame: u32, event: MidiEvent, now: &mut Now) {
        let [status, first, second] = event.bytes.map(|byte| byte & 0x7F);
        let (kind, channel) = (event.bytes[0] & 0xF0, status & 0x0F);
        match kind {
            0x90 if second > 0 => {
                self.end(event.source, channel, first, frame, now);
                self.begin(event.source, channel, first, second, frame, now);
            }
            0x80 | 0x90 => self.end(event.source, channel, first, frame, now),
            0xA0 => {
                let value = f64::from(second) / 127.0;
                for held in self.held.iter().filter(|held| (held.source, held.channel, held.key) == (event.source, channel, first)) {
                    now.send(held.machine, frame, EventKind::NoteExpression { note: held.note, expression: Expression::Pressure, value });
                }
            }
            0xB0 | 0xD0 | 0xE0 => {
                if kind == 0xB0 {
                    if first == SOUND_OFF || first == NOTES_OFF {
                        self.let_go(frame, now, |held| (held.source, held.channel) == (event.source, channel));
                    }
                    (now.say)(Said::Controller { source: event.source, channel, number: first, value: second });
                }
                self.pass_on(event.source, kind, channel, [first, second], frame, now);
            }
            // Which program is which is up to every plugin, and the rest is about clocks.
            _ => {}
        }
    }

    fn pass_on(&self, source: SourceId, kind: u8, channel: u8, [first, second]: [u8; 2], frame: u32, now: &mut Now) {
        for route in self.routes.0.iter().filter(|route| route.source.is_none_or(|only| only == source)) {
            let channel = if route.channels { channel } else { 0 };
            now.send(route.machine, frame, EventKind::Midi { port: 0, data: [kind | channel, first, second] });
        }
    }

    fn begin(&mut self, source: SourceId, channel: u8, key: u8, velocity: u8, frame: u32, now: &mut Now) {
        let velocity = f32::from(velocity) / 127.0;
        for route in self.routes.0.iter().filter(|route| route.source.is_none_or(|only| only == source)) {
            let sounding = i16::from(key) + i16::from(route.transpose);
            if !(0..=127).contains(&sounding) {
                continue;
            }
            if self.held.len() == HELD {
                let oldest = self.held.remove(0);
                now.send(oldest.machine, frame, EventKind::NoteOff { note: oldest.note, velocity: 0.0 });
                now.report(frame, oldest.played, None);
            }
            self.notes = (self.notes + 1) % (1 << 20);
            let note = NoteAddress { channel: if route.channels { channel.into() } else { 0 }, id: FIRST_NOTE + self.notes, ..NoteAddress::key(sounding) };
            let written = u8::try_from(i16::from(key) + route.shift).ok().filter(|key| *key < 128);
            let played = route.instrument.zip(written).map(|(instrument, key)| Played { instrument, key });
            self.held.push(Held { source, channel, key, machine: route.machine, note, played });
            now.send(route.machine, frame, EventKind::NoteOn { note, velocity: velocity.into() });
            now.report(frame, played, Some(velocity));
        }
    }

    fn end(&mut self, source: SourceId, channel: u8, key: u8, frame: u32, now: &mut Now) {
        self.let_go(frame, now, |held| (held.source, held.channel, held.key) == (source, channel, key));
    }

    fn let_go(&mut self, frame: u32, now: &mut Now, which: impl Fn(&Held) -> bool) {
        self.held.retain(|held| {
            let ends = which(held);
            if ends {
                now.send(held.machine, frame, EventKind::NoteOff { note: held.note, velocity: 0.0 });
                now.report(frame, held.played, None);
            }
            !ends
        });
    }

    fn release(&mut self, now: &mut Now, which: impl Fn(&Held) -> bool) {
        self.let_go(0, now, which);
    }

    /// A device is gone, or is not listened to any more: it will not say that its keys, pedal and wheel were let go.
    pub fn unplugged(&mut self, source: SourceId, now: &mut Now) {
        self.release(now, |held| held.source == source);
        self.let_controls_go(|route| route.source.is_none_or(|only| only == source), now);
    }

    /// The same for all devices at once, before a pause in which nobody hears what they say.
    pub fn let_all_go(&mut self, now: &mut Now) {
        self.release(now, |_| true);
        self.let_controls_go(|_| true, now);
    }

    fn let_controls_go(&self, which: impl Fn(&Route) -> bool, now: &mut Now) {
        for route in self.routes.0.iter().filter(|route| which(route)) {
            // Where channels are told apart, nobody noted on which of them the pedal was pressed.
            for channel in 0..if route.channels { 16 } else { 1 } {
                now.send(route.machine, 0, EventKind::Midi { port: 0, data: [0xB0 | channel, SUSTAIN, 0] });
                now.send(route.machine, 0, EventKind::Midi { port: 0, data: [0xE0 | channel, 0, 0x40] });
            }
        }
    }

    /// Everything is made quiet.
    pub fn hush(&mut self, now: &mut Now) {
        self.release(now, |_| true);
    }

    /// For machines at which nothing sounds: they are new, or [`let_all_go`](Self::let_all_go) went before. What came
    /// while nobody played is not played late.
    pub fn start_over(&mut self) {
        self.held.clear();
        self.incoming.clear();
        self.next = 0;
        if let Some(receiver) = &mut self.receiver {
            receiver.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::{Builder, NoteRule};

    const KEYS: SourceId = SourceId(1);
    const PADS: SourceId = SourceId(2);

    /// What is sent and said while this is done to it, as text.
    fn heard(midi: &mut Midi, work: impl FnOnce(&mut Midi, &mut Now)) -> Vec<String> {
        let heard = std::cell::RefCell::new(Vec::new());
        let song = Transport { playing: true, ..Transport::default() };
        work(midi, &mut Now {
            song: &song,
            sample_rate: 48_000.0,
            send: &mut |machine, event| {
                assert!(event.live);
                heard.borrow_mut().push(match event.kind {
                    EventKind::NoteOn { note, .. } => format!("{}: on {}/{}", machine.0, note.channel, note.key),
                    EventKind::NoteOff { note, .. } => format!("{}: off {}/{}", machine.0, note.channel, note.key),
                    EventKind::NoteExpression { note, value, .. } => format!("{}: pressure {} {value:.1}", machine.0, note.key),
                    EventKind::Midi { data, .. } => format!("{}: {data:x?}", machine.0),
                    other => format!("{other:?}"),
                });
            },
            say: &mut |said| {
                if let Said::Controller { number, value, .. } = said {
                    heard.borrow_mut().push(format!("controller {number} {value}"));
                }
            },
        });
        heard.into_inner()
    }

    fn event(source: SourceId, bytes: [u8; 3]) -> MidiEvent {
        MidiEvent { time_ns: 0, source, bytes }
    }

    /// Notes of `KEYS` go to the machine 5, on channels of their own; all go to 6, an octave higher and on one.
    fn midi() -> Midi {
        let route = |source, machine, channels, transpose| {
            Route { source, machine: MachineId(machine), channels, transpose, instrument: None, shift: 0 }
        };
        let mut midi = Midi::new();
        *midi.routes = Routes(vec![route(Some(KEYS), 5, true, 0), route(None, 6, false, 12)]);
        midi
    }

    #[test]
    fn messages_go_to_every_machine_that_wants_the_device() {
        let mut midi = midi();
        let mut send = |source, bytes| heard(&mut midi, |midi, now| midi.event(0, event(source, bytes), now));
        assert_eq!(send(KEYS, [0x92, 60, 100]), ["5: on 2/60", "6: on 0/72"]);
        assert_eq!(send(PADS, [0x92, 60, 100]), ["6: on 0/72"]);
        assert_eq!(send(KEYS, [0xA2, 60, 127]), ["5: pressure 60 1.0", "6: pressure 72 1.0"]);
        assert_eq!(send(KEYS, [0xE2, 1, 2]), ["5: [e2, 1, 2]", "6: [e0, 1, 2]"]);
        assert_eq!(send(PADS, [0xB2, 64, 127]), ["controller 64 127", "6: [b0, 40, 7f]"]);
        // Another channel, and a key that was never pressed.
        assert_eq!(send(KEYS, [0x81, 60, 0]), [""; 0]);
        assert_eq!(send(KEYS, [0x92, 60, 0]), ["5: off 2/60", "6: off 0/72"]);
        // The other device still holds its own. Too high for one of them.
        assert_eq!(send(PADS, [0xB2, 123, 0]), ["6: off 0/72", "controller 123 0", "6: [b0, 7b, 0]"]);
        assert_eq!(send(KEYS, [0x90, 120, 1]), ["5: on 0/120"]);
        assert_eq!(send(KEYS, [0xF8, 0, 0]), [""; 0]);
    }

    #[test]
    fn all_notes_off_ends_a_note_at_its_own_frame_and_not_before_the_note_began() {
        for number in [NOTES_OFF, SOUND_OFF] {
            let mut midi = midi();
            let mut frames = Vec::new();
            let song = Transport::default();
            let mut now = Now {
                song: &song,
                sample_rate: 48_000.0,
                send: &mut |_, event| frames.push((event.frame, matches!(event.kind, EventKind::NoteOff { .. }))),
                say: &mut |_| (),
            };
            midi.event(300, event(PADS, [0x90, 60, 100]), &mut now);
            midi.event(400, event(PADS, [0xB0, number, 0]), &mut now);
            assert_eq!(frames, [(300, false), (400, true), (400, false)], "on, off, and the controller itself");
        }
    }

    #[test]
    fn a_device_that_is_pulled_out_leaves_no_note_no_pedal_and_no_bend_behind() {
        let mut midi = midi();
        heard(&mut midi, |midi, now| midi.event(0, event(KEYS, [0x90, 60, 100]), now));
        heard(&mut midi, |midi, now| midi.event(0, event(PADS, [0x90, 61, 100]), now));
        let gone = heard(&mut midi, |midi, now| midi.unplugged(PADS, now));
        assert_eq!(gone, ["6: off 0/73", "6: [b0, 40, 0]", "6: [e0, 0, 40]"]);
        assert_eq!(heard(&mut midi, |midi, now| midi.hush(now)), ["5: off 0/60", "6: off 0/72"]);
    }

    #[test]
    fn before_a_pause_the_notes_and_controls_of_all_devices_are_let_go_on_every_channel() {
        let mut midi = midi();
        heard(&mut midi, |midi, now| midi.event(0, event(KEYS, [0x92, 60, 100]), now));
        heard(&mut midi, |midi, now| midi.event(0, event(KEYS, [0xB2, 64, 127]), now));
        heard(&mut midi, |midi, now| midi.event(0, event(PADS, [0x90, 61, 100]), now));
        let mut expected = ["5: off 2/60", "6: off 0/72", "6: off 0/73"].map(String::from).to_vec();
        let controls = |channel| [format!("5: [{:x}, 40, 0]", 0xB0 + channel), format!("5: [{:x}, 0, 40]", 0xE0 + channel)];
        expected.extend((0..16).flat_map(controls));
        expected.extend(["6: [b0, 40, 0]", "6: [e0, 0, 40]"].map(String::from));
        assert_eq!(heard(&mut midi, |midi, now| midi.let_all_go(now)), expected);
        assert!(midi.held.is_empty());
    }

    #[test]
    fn when_the_queue_lost_something_all_notes_end_and_too_many_end_the_oldest() {
        let mut midi = midi();
        let (mut sender, receiver) = audio_io::midi_queue(4);
        midi.receiver = Some(receiver);
        heard(&mut midi, |midi, now| (0..127).for_each(|key| midi.event(0, event(KEYS, [0x90, key, 100]), now)));
        // 127 for one machine and 116 for the other, which leaves room for 13.
        assert_eq!(midi.held.len(), 243);
        heard(&mut midi, |midi, now| (0..6).chain([126]).for_each(|key| midi.event(0, event(KEYS, [0x91, key, 100]), now)));
        let more = heard(&mut midi, |midi, now| midi.event(0, event(KEYS, [0x91, 127, 100]), now));
        assert_eq!(more, ["5: off 0/0", "5: on 1/127"]);
        assert_eq!(heard(&mut midi, |midi, now| midi.play(64, now)), [""; 0]);
        while sender.send(event(KEYS, [0x90, 1, 1])) {}
        assert_eq!(heard(&mut midi, |midi, now| midi.play(64, now)).len(), 256);
        assert_eq!(heard(&mut midi, |midi, now| midi.play(64, now)), [""; 0]);
    }

    #[test]
    fn cables_lead_first_and_the_followed_instrument_gets_what_is_left() {
        let mut b = Builder::new("Routes", 120.0);
        let (one, two) = (b.synth("One", &[]), b.synth("Two", &[]));
        let numbers = [b.instrument(one), b.instrument(two)];
        b.song.instruments[1].transpose = -12;
        let devices = [(KEYS, "Keys".to_owned()), (PADS, "Pads".to_owned())];
        let short = |routes: &Routes| routes.0.iter().map(|route| (route.source, route.machine, route.shift)).collect::<Vec<_>>();
        assert_eq!(Routes::of(&b.song, None, &devices), Routes::default());
        assert_eq!(short(&Routes::of(&b.song, Some(numbers[1]), &devices)), [(None, two, 0)]);
        // Without a cable the machine does not count.
        let keys = b.song.add_machine("Keys", MachineKind::MidiIn(MidiSource::Device("Keys".to_owned())), (0, 0)).unwrap();
        assert_eq!(short(&Routes::of(&b.song, Some(numbers[1]), &devices)), [(None, two, 0)]);
        let cable = b.song.connect_notes(keys, two, NoteRule { transpose: 5, ..NoteRule::default() }).unwrap();
        let others = [(Some(KEYS), keys, 17), (Some(PADS), one, 0), (Some(SourceId::UNLISTED), one, 0)];
        assert_eq!(short(&Routes::of(&b.song, Some(numbers[0]), &devices)), others);
        assert_eq!(short(&Routes::of(&b.song, Some(numbers[0]), &devices[1..])), [(None, one, 0)]);
        b.song.mute_cable(cable, true).unwrap();
        assert_eq!(short(&Routes::of(&b.song, Some(numbers[0]), &devices)), [(None, one, 0)]);
        b.song.mute_cable(cable, false).unwrap();
        b.song.machine_mut(keys).unwrap().kind = MachineKind::MidiIn(MidiSource::All);
        assert_eq!(short(&Routes::of(&b.song, Some(numbers[0]), &devices)), [(None, keys, 17)]);
    }
}
