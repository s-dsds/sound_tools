//! The MIDI input against a second client of the ALSA sequencer, which each test makes itself.
//!
//! Whatever else runs on the machine may listen to these clients too, so what goes out to
//! everybody is a controller that means nothing (119). Notes are sent to our own port alone.

use super::ffi::{self, kind, Address, Event};
use super::seq::Seq;
use crate::clock::now_ns;
use crate::error::Error;
use crate::midi::{MidiEvent, MidiReceiver, Source, SourceId};
use crate::midi_input::{MidiInput, MidiInputConfig, Stamping};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const NEEDED: &str = "these tests need the ALSA sequencer (/dev/snd/seq, module snd-seq)";

/// A device that somebody plugs in: a client with one port to read from.
struct Device {
    seq: Seq,
    port: u8,
    name: String,
}

/// A name no other test uses, not even one of another run at the same time.
fn fresh_name() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!("audio-io test {}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// One test at a time: with all of them plugging and unplugging within the same millisecond, ALSA's
/// client numbers change hands faster than anybody can follow.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Device {
    fn plug_in(name: &str) -> Self {
        let seq = Seq::open(name).expect(NEEDED);
        let port = seq.create_port("out", ffi::capability::READ | ffi::capability::SUBSCRIBE_READ, None).expect(NEEDED);
        Self { seq, port, name: name.into() }
    }

    fn send(&self, kind: u8, data: [u8; 12], dest: Address) {
        self.try_send(kind, data, dest).expect(NEEDED);
    }

    fn try_send(&self, kind: u8, data: [u8; 12], dest: Address) -> Result<(), Error> {
        let source = Address { client: self.seq.client(), port: self.port };
        self.seq.send(Event { kind, data, source, dest, queue: 253, ..Event::default() })
    }

    /// Controller 119 to whoever listens.
    fn turn(&self, value: u8) {
        // An error may be about any of the listeners: one of another test that has just gone, say.
        let _ = self.try_send(kind::CONTROLLER, control(0, 119, i32::from(value)), Address { client: 254, port: 253 });
    }
}

fn control(channel: u8, number: u32, value: i32) -> [u8; 12] {
    let mut data = [0; 12];
    data[0] = channel;
    data[4..8].copy_from_slice(&number.to_ne_bytes());
    data[8..].copy_from_slice(&value.to_ne_bytes());
    data
}

fn note(channel: u8, key: u8, velocity: u8) -> [u8; 12] {
    let mut data = [0; 12];
    data[..3].copy_from_slice(&[channel, key, velocity]);
    data
}

fn open() -> (MidiInput, MidiReceiver, Receiver<Vec<Source>>) {
    let (sender, changes) = mpsc::channel();
    let config = MidiInputConfig { name: fresh_name(), ..MidiInputConfig::default() };
    let (input, receiver) = MidiInput::open(config, move |list| drop(sender.send(list.to_vec()))).expect(NEEDED);
    (input, receiver, changes)
}

fn wait_for<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < end, "still waiting: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn find(list: &[Source], name: &str) -> Option<Source> {
    list.iter().find(|s| s.name.contains(name)).cloned()
}

fn listed(input: &MidiInput, name: &str) -> Source {
    wait_for("the device in the list", || find(&input.sources(), name))
}

/// The next event of one source; other tests and other programs are talking as well.
fn next(receiver: &mut MidiReceiver, source: SourceId) -> MidiEvent {
    wait_for("an event", || std::iter::from_fn(|| receiver.next_event()).find(|e| e.source == source))
}

#[test]
fn a_device_that_is_there_already_is_heard_in_order() {
    let _alone = alone();
    let device = Device::plug_in(&fresh_name());
    let (input, mut receiver, _) = open();
    let source = find(&input.sources(), &device.name).expect("listed at once");
    assert!(source.connected);
    (0..100).for_each(|value| device.turn(value));
    for value in 0..100 {
        assert_eq!(next(&mut receiver, source.id).bytes, [0xb0, 119, value]);
    }
    assert!(input.is_listening());
}

#[test]
fn every_kind_of_channel_message_arrives_as_its_bytes() {
    let _alone = alone();
    let device = Device::plug_in(&fresh_name());
    let (input, mut receiver, _) = open();
    let source = listed(&input, &device.name);
    let ours = input.address();
    let messages = [
        (kind::NOTE_ON, note(1, 60, 100), [0x91, 60, 100]),
        (kind::NOTE_OFF, note(1, 60, 7), [0x81, 60, 7]),
        (kind::KEY_PRESSURE, note(2, 61, 33), [0xa2, 61, 33]),
        (kind::CONTROLLER, control(3, 64, 127), [0xb3, 64, 127]),
        (kind::PROGRAM, control(4, 0, 12), [0xc4, 12, 0]),
        (kind::CHANNEL_PRESSURE, control(5, 0, 90), [0xd5, 90, 0]),
        (kind::PITCH_BEND, control(6, 0, 0), [0xe6, 0, 64]),
        (kind::PITCH_BEND, control(6, 0, -8192), [0xe6, 0, 0]),
        (kind::PITCH_BEND, control(15, 0, 8191), [0xef, 127, 127]),
    ];
    for (kind, data, expected) in messages {
        // In between, a clock tick (36), which is not a channel message and must not show up.
        device.send(36, [0; 12], ours);
        device.send(kind, data, ours);
        assert_eq!(next(&mut receiver, source.id).bytes, expected);
    }
}

#[test]
fn events_carry_the_time_they_were_sent_not_the_time_they_were_read() {
    let _alone = alone();
    let device = Device::plug_in(&fresh_name());
    let (input, mut receiver, _) = open();
    assert_eq!(input.stamping(), Stamping::Kernel, "the sequencer has a queue to stamp with");
    let source = listed(&input, &device.name);
    // Nothing is read while the list is held, so only the kernel can know the times.
    let sent: Vec<(u64, u64)> = input.while_held(|| {
        (0..12u8).map(|i| {
            std::thread::sleep(Duration::from_millis(2 + 3 * u64::from(i % 3)));
            let before = now_ns();
            device.turn(i);
            (before, now_ns())
        }).collect()
    });
    let mut errors: Vec<u64> = Vec::new();
    for (i, (before, after)) in sent.into_iter().enumerate() {
        let event = next(&mut receiver, source.id);
        assert_eq!(usize::from(event.bytes[2]), i);
        errors.push(before.saturating_sub(event.time_ns).max(event.time_ns.saturating_sub(after)));
    }
    // On a busy machine the kernel's own stamp may now and then be too early by a millisecond or
    // two (see `stamps`). The others are right to within microseconds, or a tenth of a millisecond
    // on a bad day; stamped by us they would be wrong by up to fifty.
    errors.sort_unstable();
    assert!(errors[8] < 300_000 && errors[11] < 5_000_000, "wrong by {errors:?} ns");
}

#[test]
fn without_a_queue_events_are_stamped_on_arrival() {
    let _alone = alone();
    let device = Device::plug_in(&fresh_name());
    let config = MidiInputConfig { name: fresh_name(), ..MidiInputConfig::default() };
    let (input, mut receiver) = MidiInput::open_with(config, |_| (), false).expect(NEEDED);
    assert_eq!(input.stamping(), Stamping::Arrival);
    let source = listed(&input, &device.name);
    let before = now_ns();
    device.turn(5);
    let event = next(&mut receiver, source.id);
    assert!((before..=now_ns()).contains(&event.time_ns));
}

#[test]
fn a_device_plugged_in_later_is_picked_up_and_leaves_the_list_when_it_goes() {
    let _alone = alone();
    let (input, mut receiver, changes) = open();
    let name = fresh_name();
    let told = |there: bool| {
        wait_for("the notification", || changes.try_iter().find(|list| find(list, &name).is_some() == there))
    };
    let device = Device::plug_in(&name);
    let source = find(&told(true), &name).unwrap();
    assert!(source.connected);
    device.turn(1);
    assert_eq!(next(&mut receiver, source.id).bytes[2], 1);
    drop(device);
    told(false);
    assert_eq!(find(&input.sources(), &name), None);

    let device = Device::plug_in(&name);
    assert_eq!(find(&told(true), &name).unwrap(), source, "the same device has the same id again");
    device.turn(2);
    assert_eq!(next(&mut receiver, source.id).bytes[2], 2);
}

#[test]
fn a_source_can_be_disconnected_and_connected_again() {
    let _alone = alone();
    let device = Device::plug_in(&fresh_name());
    let (input, mut receiver, _) = open();
    let source = listed(&input, &device.name);
    input.disconnect(source.id).unwrap();
    assert!(!listed(&input, &device.name).connected);
    device.turn(1);
    // Neither when it is sent to us past the connection.
    device.send(kind::CONTROLLER, control(0, 119, 2), input.address());
    // Once this one has come through, that one has been read and thrown away.
    let other = Device::plug_in(&fresh_name());
    let other_id = listed(&input, &other.name).id;
    other.turn(9);
    next(&mut receiver, other_id);
    input.connect(source.id).unwrap();
    assert!(listed(&input, &device.name).connected);
    device.turn(3);
    assert_eq!(next(&mut receiver, source.id).bytes[2], 3, "what came while disconnected is gone");
    // Doing it twice is no mistake.
    input.connect(source.id).unwrap();
    input.disconnect(source.id).unwrap();
    input.disconnect(source.id).unwrap();
    assert!(input.disconnect(SourceId(1)).is_err(), "there is no such source");
}

#[test]
fn a_disconnected_device_stays_so_when_it_is_plugged_in_again() {
    let _alone = alone();
    let (input, _receiver, _) = open();
    let name = fresh_name();
    let device = Device::plug_in(&name);
    let source = listed(&input, &name);
    input.disconnect(source.id).unwrap();
    drop(device);
    wait_for("the device to go", || find(&input.sources(), &name).is_none().then_some(()));
    let _device = Device::plug_in(&name);
    assert_eq!(listed(&input, &name), Source { connected: false, ..source });
}

#[test]
fn a_device_whose_name_is_left_out_is_not_heard_for_a_moment_until_it_is_connected() {
    let _alone = alone();
    let (name, other) = (fresh_name(), fresh_name());
    let (sender, changes) = mpsc::channel();
    let config = MidiInputConfig { name: fresh_name(), left_out: vec![format!("{name}: out")], ..MidiInputConfig::default() };
    let (input, _receiver) = MidiInput::open(config, move |list| drop(sender.send(list.to_vec()))).expect(NEEDED);
    let (device, _other) = (Device::plug_in(&name), Device::plug_in(&other));
    assert!(listed(&input, &other).connected);
    // As it was in the first list that had it.
    let first = wait_for("the first list", || changes.try_iter().find_map(|list| find(&list, &name)));
    assert!(!first.connected && !listed(&input, &name).connected);
    input.connect(first.id).unwrap();
    drop(device);
    wait_for("the device to go", || find(&input.sources(), &name).is_none().then_some(()));
    let _device = Device::plug_in(&name);
    assert!(listed(&input, &name).connected, "switched on once, it stays so");
}

#[test]
fn two_devices_of_the_same_name_are_told_apart() {
    let _alone = alone();
    let name = fresh_name();
    let (one, two) = (Device::plug_in(&name), Device::plug_in(&name));
    let (input, mut receiver, _) = open();
    let twins: Vec<Source> = input.sources().into_iter().filter(|s| s.name.contains(&name)).collect();
    assert_eq!(twins.len(), 2);
    assert_ne!(twins[0].id, twins[1].id);
    // Which one is listed first is up to the numbers ALSA gave them.
    let clients: Vec<u8> = input.source_addresses().iter().map(|a| a.client).collect();
    let place = |device: &Device| clients.iter().position(|c| *c == device.seq.client());
    let (first, second) = if place(&one) < place(&two) { (one, two) } else { (two, one) };
    first.turn(1);
    assert_eq!(next(&mut receiver, twins[0].id).bytes[2], 1);
    second.turn(2);
    assert_eq!(next(&mut receiver, twins[1].id).bytes[2], 2);
}

#[test]
fn a_device_that_takes_the_number_of_one_that_left_is_not_confused_with_it() {
    let _alone = alone();
    let (input, mut receiver, _) = open();
    let ours = input.address();
    for _ in 0..20 {
        let old = Device::plug_in(&fresh_name());
        let old_id = listed(&input, &old.name).id;
        // All of this is waiting when we come to read it.
        let new = input.while_held(|| {
            old.turn(1);
            drop(old);
            // ALSA gives out the lowest number that is free, so most likely the same one.
            let new = Device::plug_in(&fresh_name());
            new.send(kind::CONTROLLER, control(0, 119, 2), ours);
            new
        });
        assert_eq!(next(&mut receiver, old_id).bytes[2], 1);
        assert_eq!(next(&mut receiver, listed(&input, &new.name).id).bytes[2], 2);
    }
}

#[test]
fn when_the_kernel_runs_out_of_room_it_is_counted_and_listening_goes_on() {
    let _alone = alone();
    let device = Device::plug_in(&fresh_name());
    let (input, mut receiver, _) = open();
    let source = listed(&input, &device.name);
    // More than the kernel keeps for a client.
    input.while_held(|| (0..3_000).for_each(|_| device.turn(1)));
    wait_for("the loss to be noticed", || (receiver.dropped() > 0).then_some(()));
    assert_eq!(listed(&input, &device.name), source);
    receiver.clear();
    device.turn(2);
    wait_for("an event after the loss", || (next(&mut receiver, source.id).bytes[2] == 2).then_some(()));
}

#[test]
fn neither_the_system_nor_an_input_is_a_source() {
    let _alone = alone();
    let (input, _receiver, _) = open();
    let (other, _other_receiver, _) = open();
    let names: Vec<String> = input.sources().into_iter().map(|s| s.name).collect();
    assert!(names.iter().all(|n| !n.starts_with("System") && !n.contains("Announce")), "{names:?}");
    let clients: Vec<u8> = input.source_addresses().iter().map(|a| a.client).collect();
    assert!(!clients.contains(&input.address().client) && !clients.contains(&other.address().client));
}

#[test]
fn closing_ends_the_thread_and_leaves_what_was_received() {
    let _alone = alone();
    let device = Device::plug_in(&fresh_name());
    let (input, mut receiver, changes) = open();
    let source = listed(&input, &device.name);
    device.turn(9);
    let event = next(&mut receiver, source.id);
    drop(input);
    assert_eq!(event.bytes, [0xb0, 119, 9]);
    // The callback is gone, so the thread is.
    while changes.try_recv().is_ok() {}
    assert_eq!(changes.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    device.turn(10);
    assert!(std::iter::from_fn(|| receiver.next_event()).all(|e| e.source != source.id));
}
