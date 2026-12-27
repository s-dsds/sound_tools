//! Notes and controllers from MIDI devices, whose place the test takes: it puts into the queue what would come out of one.

mod common;

use audio_io::{midi_queue, Block, BlockTime, MidiEvent, MidiSender, SourceId};
use common::*;
use hum_engine::{Engine, Playback};
use hum_link::{Happened, Link, Play};
use hum_song::{Builder, MachineKind, MidiSource, NoteRule};
use std::sync::Arc;

const KEYS: SourceId = SourceId(7);

/// The callback of a sound card, called by hand.
struct Card {
    playback: Playback,
    keys: MidiSender,
    position: u64,
}

impl Card {
    fn new(engine: &mut Engine) -> Self {
        let (keys, receiver) = midi_queue(64);
        engine.listen(receiver);
        Self { playback: engine.hand_out().unwrap(), keys, position: 0 }
    }

    /// The left side of the next block, for which these messages came in at these frames.
    fn block(&mut self, frames: u32, messages: &[(u32, [u8; 3])]) -> Vec<f32> {
        let nanos = |frame: u64| 50_000_000_000 + frame * 1_000_000_000 / u64::from(RATE);
        for (frame, bytes) in messages {
            // What is played in a block came in while the one before was.
            let time_ns = nanos(self.position + 10_000 + u64::from(*frame) - u64::from(frames)) + 5;
            assert!(self.keys.send(MidiEvent { time_ns, source: KEYS, bytes: *bytes }));
        }
        let start_ns = nanos(self.position + 10_000);
        let time = BlockTime { position: self.position, start_ns, observed_ns: start_ns, frames, sample_rate: RATE };
        self.position += u64::from(frames);
        let mut samples = vec![0.0; 2 * frames as usize];
        self.playback.fill(&mut Block::new(&mut samples, time));
        samples.truncate(frames as usize);
        samples
    }
}

#[track_caller]
fn wait_for_sound(engine: &mut Engine) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while engine.level(hum_link::Point::Master).0 < 0.05 {
        assert!(std::time::Instant::now() < end, "nothing is heard");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[test]
fn a_key_sounds_at_its_frame_on_the_followed_instrument_and_is_reported_with_its_beat() {
    let mut engine = engine();
    let mut b = Builder::new("Keys", 120.0);
    let gates = [add_gate(&mut engine, &mut b, "One"), add_gate(&mut engine, &mut b, "Two")];
    let numbers = gates.map(|gate| b.instrument(gate));
    engine.set_song(&Arc::new(b.build()));
    let mut card = Card::new(&mut engine);
    assert_eq!(card.block(1_000, &[(10, [0x90, 60, 127])]), [0.0; 1_000], "nothing is followed yet");
    engine.follow(numbers[1]);
    engine.play(Play::Song { from: 1.0 });
    let sound = card.block(1_000, &[(100, [0x93, 60, 127]), (600, [0x83, 60, 0]), (700, [0x93, 62, 64])]);
    assert_eq!(onsets(&sound), [100 + LATE, 700 + LATE]);
    assert!(sound[599 + LATE] > 0.0 && sound[600 + LATE] == 0.0);
    // The end goes where the note went, whatever is followed by then.
    engine.follow(numbers[0]);
    let sound = card.block(1_000, &[(500, [0x93, 62, 0]), (800, [0xB0, 1, 99])]);
    assert!(sound[499 + LATE] > 0.0 && sound[500 + LATE..] == [0.0; 500 - LATE]);
    let heard = news(&mut engine);
    let beat = |frame: u32| 1.0 + f64::from(frame) / 24_000.0;
    let (one, two) = (60, 62);
    let expected = [
        (Some(1.0), one, beat(100)),
        (None, one, beat(600)),
        (Some(64.0 / 127.0), two, beat(700)),
        (None, two, beat(1_500)),
    ];
    assert_eq!(heard.len(), 5, "{heard:?}");
    for (heard, (loud, wanted, at)) in heard.iter().zip(expected) {
        let (instrument, key, velocity, beat) = match *heard {
            Happened::NotePlayed { instrument, key, velocity, beat } => (instrument, key, Some(velocity), beat),
            Happened::NoteReleased { instrument, key, beat } => (instrument, key, None, beat),
            ref other => panic!("{other:?}"),
        };
        assert_eq!((instrument, key, velocity), (numbers[1], wanted, loud));
        assert!((beat - at).abs() < 1e-9, "{beat} instead of {at}");
    }
    assert_eq!(heard[4], Happened::Controller { source: KEYS.0, channel: 0, number: 1, value: 99 });
    engine.take_back(card.playback);
}

#[test]
fn a_key_is_also_reported_while_the_song_stands_still() {
    let mut engine = engine();
    let mut b = Builder::new("Keys", 120.0);
    let gate = add_gate(&mut engine, &mut b, "Gate");
    let instrument = b.instrument(gate);
    engine.set_song(&Arc::new(b.build()));
    engine.follow(instrument);
    engine.seek(2.5);
    let mut card = Card::new(&mut engine);
    card.block(1_000, &[(100, [0x90, 60, 127]), (600, [0x80, 60, 0])]);
    let expected = [
        Happened::NotePlayed { instrument, key: 60, velocity: 1.0, beat: 2.5 },
        Happened::NoteReleased { instrument, key: 60, beat: 2.5 },
    ];
    assert_eq!(news(&mut engine), expected);
    engine.take_back(card.playback);
}

#[test]
fn a_midi_machine_with_a_cable_takes_the_notes_and_one_for_a_device_that_is_not_there_does_not() {
    for (source, sounds) in [(MidiSource::All, [true, false]), (MidiSource::Device("Elsewhere".to_owned()), [false, true])] {
        let mut engine = engine();
        let mut b = Builder::new("Keys", 120.0);
        let gates = [add_gate(&mut engine, &mut b, "One"), add_gate(&mut engine, &mut b, "Two")];
        let numbers = gates.map(|gate| b.instrument(gate));
        // The second one is heard on the right side only.
        let cables = gates.map(|gate| b.song.cables_out_of(gate).next().unwrap().id);
        b.song.set_cable_gain(cables[1], 0.5).unwrap();
        let keys = b.song.add_machine("Keys", MachineKind::MidiIn(source), (0, 0)).unwrap();
        b.song.connect_notes(keys, gates[0], NoteRule { transpose: 12, ..NoteRule::default() }).unwrap();
        engine.set_song(&Arc::new(b.build()));
        engine.follow(numbers[1]);
        let mut card = Card::new(&mut engine);
        engine.play(Play::Song { from: 0.0 });
        let sound = card.block(1_000, &[(100, [0x90, 60, 127])]);
        assert_eq!(onsets(&sound), [100 + LATE]);
        let level = 0.1 * f32::from(u8::from(sounds[0])) + 0.05 * f32::from(u8::from(sounds[1]));
        assert!((sound[900] - level).abs() < 1e-5, "{} instead of {level}", sound[900]);
        // For the pattern it is the key that sounds the same there.
        let heard = news(&mut engine);
        let expected = if sounds[0] { (numbers[0], 72) } else { (numbers[1], 60) };
        assert!(matches!(heard[..], [Happened::NotePlayed { instrument, key, .. }] if (instrument, key) == expected), "{heard:?}");
        engine.hush();
        card.block(1_000, &[]);
        assert!(matches!(news(&mut engine)[..], [Happened::NoteReleased { .. }]));
        engine.take_back(card.playback);
    }
}

#[test]
fn what_came_while_no_card_was_open_is_not_played_when_one_opens() {
    let mut engine = engine();
    let mut b = Builder::new("Keys", 120.0);
    let gate = add_gate(&mut engine, &mut b, "Gate");
    let number = b.instrument(gate);
    engine.set_song(&Arc::new(b.build()));
    engine.follow(number);
    let (mut keys, receiver) = midi_queue(64);
    engine.listen(receiver);
    keys.send(MidiEvent { time_ns: 1, source: KEYS, bytes: [0x90, 60, 127] });
    engine.open_output("null", RATE, 256).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(engine.level(hum_link::Point::Master), (0.0, 0.0));
    // And now it is.
    keys.send(MidiEvent { time_ns: 1, source: KEYS, bytes: [0x90, 60, 127] });
    wait_for_sound(&mut engine);
}

#[test]
fn a_key_that_is_held_while_the_card_is_opened_anew_does_not_sound_for_ever() {
    // Straight from one block length to another, and with a while in between in which there is no card.
    for closed_first in [false, true] {
        let mut engine = engine();
        let mut b = Builder::new("Keys", 120.0);
        let gate = add_gate(&mut engine, &mut b, "Gate");
        let number = b.instrument(gate);
        engine.set_song(&Arc::new(b.build()));
        engine.follow(number);
        let (mut keys, receiver) = midi_queue(64);
        engine.listen(receiver);
        let mut send = |bytes| assert!(keys.send(MidiEvent { time_ns: 1, source: KEYS, bytes }));
        engine.open_output("null", RATE, 256).unwrap();
        send([0x90, 60, 127]);
        wait_for_sound(&mut engine);
        if closed_first {
            engine.open_output("", RATE, 256).unwrap();
            send([0x80, 60, 0]);
            send([0x90, 62, 127]);
        }
        engine.open_output("null", RATE, 512).unwrap();
        if !closed_first {
            send([0x80, 60, 0]);
        }
        // Once the song has got on, the machines have been through blocks of the new card.
        engine.play(Play::Song { from: 0.0 });
        let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while engine.status().beat < 1.0 {
            assert!(std::time::Instant::now() < end, "the card does not play");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        engine.level(hum_link::Point::Master);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let level = engine.level(hum_link::Point::Master);
        assert_eq!(level, (0.0, 0.0), "the old note, or what was pressed while there was no card");
    }
}

/// With whatever is there on this computer: mostly at least the system's own way through.
#[test]
fn the_devices_are_listed_once_they_are_listened_to_and_each_can_be_left_out() {
    let mut engine = engine();
    engine.set_song(&Arc::new(Builder::new("Devices", 120.0).build()));
    assert_eq!(engine.sources(), []);
    if let Err(why) = engine.open_midi(&[]) {
        eprintln!("skipped: this system has no MIDI: {why}");
        return;
    }
    engine.open_midi(&[]).unwrap();
    assert!(news(&mut engine).contains(&Happened::SourcesChanged));
    let sources = engine.sources();
    assert!(sources.iter().all(|source| source.connected && !source.name.is_empty()), "{sources:?}");
    let Some(first) = sources.first() else { return };
    for on in [false, true] {
        engine.connect_source(first.id, on);
        assert!(news(&mut engine).contains(&Happened::SourcesChanged));
        assert!(engine.sources().iter().filter(|source| source.id == first.id).all(|source| source.connected == on));
    }
    // One that is not there.
    engine.connect_source(1, false);
}
