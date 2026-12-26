//! What goes through a processor: sound, events, transport.

mod common;

use common::fixture::{command, COMMAND, GAIN, VOICE};
use common::{active, load, logs, Rig, RATE};
use plugin_host::*;

/// Notes, curves and wheels at awkward frames, for `FRAMES` frames.
fn song() -> Vec<Event> {
    let mut events = Vec::new();
    for i in 0..60u32 {
        let (frame, key) = (i * 331, 40 + (i * 7 % 40) as i16);
        events.push(Event::param(frame, GAIN, f64::from(i % 9) / 5.0));
        events.push(Event::note_on(frame, key, 0.3 + f64::from(i % 7) / 10.0));
        events.push(Event::note_off(frame + 1000, key));
        events.push(Event::midi(frame + 17, [0xE0, (i % 128) as u8, (i * 2 % 128) as u8]));
        events.push(Event::param(frame + 100, VOICE, f64::from(i % 4)));
    }
    let mut list = EventList::with_capacity(events.len());
    events.into_iter().for_each(|event| assert!(list.push(event)));
    list.sort();
    list.to_vec()
}

const FRAMES: usize = 24_000;

/// All outputs behind each other, and what the plugin said, with the frames counted from the start.
fn render(sizes: &[usize]) -> (Vec<Vec<f32>>, Vec<Event>) {
    let (_plugin, mut rig) = active();
    let (song, mut said) = (song(), Vec::new());
    let mut heard = vec![Vec::new(); 5];
    let (mut at, mut sizes) = (0, sizes.iter().cycle());
    while at < FRAMES {
        let frames = (*sizes.next().unwrap()).min(FRAMES - at);
        for (n, sample) in rig.inputs.channel_mut(0, 0)[..frames].iter_mut().enumerate() {
            *sample = ((at + n) as f32 * 0.01).sin() * 0.1;
        }
        let inside = song.iter().filter(|event| (at..at + frames).contains(&(event.frame as usize)));
        let events: Vec<_> = inside.map(|event| Event { frame: event.frame - at as u32, ..*event }).collect();
        assert_ne!(rig.block(frames, &events), Status::Failed);
        for (heard, (port, channel)) in heard.iter_mut().zip([(0, 0), (0, 1), (1, 0), (1, 1), (2, 0)]) {
            heard.extend_from_slice(&rig.outputs.channel(port, channel)[..frames]);
        }
        said.extend(rig.said.iter().map(|event| Event { frame: event.frame + at as u32, ..*event }));
        at += frames;
    }
    (heard, said)
}

#[test]
fn the_sound_and_the_events_do_not_depend_on_the_block_size() {
    let expected = render(&[512]);
    assert!(expected.0.iter().all(|channel| channel.iter().any(|sample| sample.abs() > 0.05)));
    assert_eq!(expected.1.len(), 180);
    // The last ones are longer than the plugin was activated for.
    for sizes in [&[64][..], &[1, 7, 500, 33], &[480], &[4096], &[513, 2000]] {
        assert!(render(sizes) == expected, "blocks of {sizes:?}");
    }
}

#[test]
fn a_note_begins_at_its_frame() {
    let (_plugin, mut rig) = active();
    rig.block(256, &[Event::note_on(100, 60, 1.0), Event::note_off(200, 60)]);
    let second = &rig.outputs.channel(1, 0)[..256];
    assert_eq!(second.iter().position(|sample| *sample != 0.0), Some(100));
    assert_eq!(second.iter().rposition(|sample| *sample != 0.0), Some(199));
}

#[test]
fn every_output_port_gets_its_own_sound() {
    let (_plugin, mut rig) = active();
    rig.block(64, &[Event::note_on(0, 60, 1.0), Event::midi(0, [0xE0, 0, 96])]);
    assert_eq!(rig.outputs.channel(1, 0)[..64], [0.1; 64]);
    assert_eq!(rig.outputs.channel(1, 1)[..64], [-0.1; 64]);
    assert_eq!(rig.outputs.channel(2, 0)[..64], [0.5; 64]);
}

#[test]
fn ports_that_are_missing_too_many_or_too_short_do_no_harm() {
    let mut plugin = load();
    let mut processor = plugin.activate(RATE, 512).unwrap();
    let on = [Event::note_on(0, 60, 1.0)];
    // No input, one channel of the main output, nothing of the others.
    let mut rig = Rig::with(processor, &[], &[1], 512);
    assert_eq!(rig.block(512, &on), Status::Continue);
    assert!(rig.main(512).iter().any(|sample| *sample != 0.0));
    // Channels and ports the plugin does not know.
    processor = rig.processor;
    let mut rig = Rig::with(processor, &[4, 2], &[3, 2, 1, 2], 512);
    rig.outputs.ports_mut().iter_mut().flat_map(|port| port.iter_mut()).for_each(|channel| channel.fill(9.0));
    rig.block(512, &[]);
    assert_eq!(rig.outputs.channel(0, 2), [0.0; 512]);
    assert_eq!((rig.outputs.channel(3, 0), rig.outputs.channel(3, 1)), (&[0.0; 512][..], &[0.0; 512][..]));
    // Shorter than the block.
    let mut rig = Rig::with(rig.processor, &[2], &[2, 2, 1], 100);
    rig.outputs.ports_mut().iter_mut().flat_map(|port| port.iter_mut()).for_each(|channel| channel.fill(9.0));
    rig.block(512, &[]);
    assert_eq!(rig.outputs.channel(0, 0), [0.0; 100]);
}

#[test]
fn events_out_of_order_or_beyond_the_block_are_put_right() {
    let (_plugin, mut rig) = active();
    // The fixture checks what it gets.
    let events = [Event::note_on(50, 60, 1.0), Event::note_on(20, 62, 1.0), Event::note_off(9999, 60)];
    assert_eq!(rig.block(64, &events), Status::Continue);
    assert_eq!(rig.outputs.channel(1, 0)[49..52], [0.0, 0.2, 0.2]);
}

#[test]
fn a_block_with_thousands_of_events_reaches_the_plugin_whole() {
    let (_plugin, mut rig) = active();
    let mut events: Vec<_> = (0..4000).map(|i| Event::param(i, GAIN, f64::from(i % 100) / 100.0)).collect();
    // More than fit in one go, all at the same frame.
    let many = (0..1500).map(|i| Event::param(4000, GAIN, f64::from(i) / 1500.0));
    events.extend(many);
    events.push(Event::param(4000, GAIN, 0.5));
    rig.inputs.channel_mut(0, 0).fill(1.0);
    assert_eq!(rig.block(4096, &events), Status::Continue);
    for i in 0..4000 {
        assert_eq!(rig.main(4096)[i], (i % 100) as f32 / 100.0, "frame {i}");
    }
    assert_eq!(rig.main(4096)[4001..], [0.5; 95]);
}

#[test]
fn a_block_is_never_cut_between_events_of_the_same_frame() {
    // With so many for each frame, the plugin's list is full somewhere within a frame, or just before one.
    for each in [3, 4, 7] {
        let (_plugin, mut rig) = active();
        let value = |frame: u32, n: u32| f64::from((frame + n) % 50) / 50.0;
        let events: Vec<_> = (0..512).flat_map(|f| (0..each).map(move |n| Event::param(f, GAIN, value(f, n)))).collect();
        rig.inputs.channel_mut(0, 0).fill(1.0);
        rig.block(512, &events);
        let expected: Vec<_> = (0..512).map(|frame| value(frame, each - 1) as f32).collect();
        assert_eq!(rig.main(512), expected, "{each} events for each frame");
    }
}

#[test]
fn notes_and_parameters_from_the_plugin_come_out_with_their_frame() {
    let (_plugin, mut rig) = active();
    rig.block(256, &[Event::note_on(100, 60, 0.5), Event::note_off(200, 60)]);
    let note = NoteAddress { port: 0, channel: 0, key: 72, id: 7 };
    let expected = [
        Event::new(100, EventKind::NoteOn { note, velocity: 0.5 }),
        Event::new(200, EventKind::NoteOff { note, velocity: 0.0 }),
        Event::new(200, EventKind::NoteEnd { note: NoteAddress::key(60) }),
    ];
    assert_eq!(rig.said[..], expected);
    rig.command(command::TURN);
    let kinds: Vec<_> = rig.said.iter().map(|event| event.kind).collect();
    let id = GAIN;
    let turned = [EventKind::ParamGestureBegin { id }, EventKind::ParamValue { id, value: 0.25 }, EventKind::ParamGestureEnd { id }];
    assert_eq!(kinds, turned);
}

#[test]
fn a_full_list_counts_what_it_could_not_take() {
    let (_plugin, mut rig) = active();
    rig.said = EventList::with_capacity(2);
    rig.block(256, &[Event::note_on(100, 60, 0.5), Event::note_off(200, 60)]);
    assert_eq!((rig.said.len(), rig.said.lost()), (2, 1));
    rig.said.clear();
    assert_eq!((rig.said.len(), rig.said.lost()), (0, 0));
}

#[test]
fn a_note_port_that_only_knows_midi_gets_midi() {
    let (_plugin, mut rig) = active();
    // The fixture says a note number back only to a note event, not to a MIDI message.
    let note = NoteAddress { port: 1, ..NoteAddress::key(60) };
    let velocity = 100.0 / 127.0;
    let all = NoteAddress { port: 1, ..NoteAddress::ALL };
    rig.block(64, &[
        Event::new(0, EventKind::NoteOn { note, velocity }),
        Event::new(16, EventKind::NoteOff { note, velocity: 0.0 }),
        Event::new(32, EventKind::NoteOn { note, velocity }),
        Event::new(48, EventKind::NoteOff { note: all, velocity: 0.0 }),
    ]);
    assert!(rig.said.is_empty());
    let second = &rig.outputs.channel(1, 0)[..64];
    let sounds = |range: std::ops::Range<usize>| second[range].iter().map(|v| (*v - 0.1 * velocity as f32).abs() < 1e-6).collect::<Vec<_>>();
    assert_eq!([sounds(0..16), sounds(16..32), sounds(32..48), sounds(48..64)], [true, false, true, false].map(|on| vec![on; 16]));
}

#[test]
fn the_plugin_hears_everything_about_the_song() {
    let (mut plugin, mut rig) = active();
    rig.transport = Transport {
        recording: true,
        loop_range: Some(LoopRange { start_beats: 6.0, end_beats: 12.0, start_seconds: 4.0, end_seconds: 8.0 }),
        ..Transport::at(10.5, 90.0, (6, 8)).playing()
    };
    rig.time = 1 << 40;
    rig.command(command::TELL_TRANSPORT);
    assert_eq!(logs(&plugin.poll()), [
        "steady Some(1099511627776)",
        "@0 header 104 9 flags 01111111 beats 10.5 seconds 7 tempo 90 bar 3 from 9",
        "loop 6 to 12 beats, 4 to 8 seconds, signature 6/8",
    ]);
    rig.transport = Transport::at(4.0, 120.0, (4, 4));
    rig.command(command::TELL_TRANSPORT);
    assert_eq!(logs(&plugin.poll())[1], "@0 header 104 9 flags 00001111 beats 4 seconds 2 tempo 120 bar 1 from 4");
    assert_eq!(rig.transport.position_beats, 4.0, "it stands still while the song is stopped");
}

#[test]
fn a_song_that_starts_within_a_block_is_at_the_right_place_in_the_pieces_after_it() {
    let (mut plugin, mut rig) = active();
    rig.transport = Transport::default();
    let start = Transport::at(8.0, 120.0, (4, 4)).playing();
    // 2400 frames are a tenth of a beat at this tempo, as exactly as CLAP can say it. The plugin takes 512 frames
    // at a time, so the last question is at the start of a piece.
    let tell = |frame| Event::param(frame, COMMAND, command::TELL_TRANSPORT.into());
    rig.block(4096, &[tell(0), Event::new(160, EventKind::Transport(start)), tell(2560)]);
    let notices = plugin.poll();
    let said: Vec<_> = logs(&notices).into_iter().filter(|line| line.contains("header")).collect();
    assert_eq!(said, [
        "@0 header 104 9 flags 00001111 beats 0 seconds 0 tempo 120 bar 0 from 0",
        "@160 header 104 9 flags 00011111 beats 8 seconds 4 tempo 120 bar 2 from 8",
        "@0 header 104 9 flags 00011111 beats 8.100000000093132 seconds 4.0499999998137355 tempo 120 bar 2 from 8",
    ]);
}

#[test]
fn the_song_counts_its_bars_also_after_a_change_of_the_signature() {
    let mut transport = Transport::at(0.0, 120.0, (4, 4)).playing();
    transport = transport.after(4 * 24_000, RATE);
    assert_eq!((transport.position_beats, transport.bar_number, transport.bar_start_beats), (4.0, 1, 4.0));
    transport.time_signature = (3, 4);
    transport = transport.after(7 * 24_000, RATE);
    assert_eq!((transport.position_beats, transport.bar_number, transport.bar_start_beats), (11.0, 3, 10.0));
    let before = Transport::at(-1.0, 120.0, (4, 4));
    assert_eq!((before.bar_number, before.bar_start_beats), (-1, -4.0));
}

#[test]
fn a_plugin_with_nothing_to_do_says_so_and_can_ask_to_be_called_again() {
    let (_plugin, mut rig) = active();
    assert_eq!(rig.block(64, &[Event::note_on(0, 60, 1.0)]), Status::Continue);
    assert_eq!(rig.block(64, &[Event::note_off(0, 60)]), Status::Sleep);
    assert!(!rig.processor.wants_process());
    rig.command(command::WANT_PROCESS);
    assert!(rig.processor.wants_process());
    rig.block(64, &[]);
    assert!(!rig.processor.wants_process());
}

#[test]
fn a_reset_ends_all_notes_and_a_stop_is_undone_by_the_next_block() {
    let (_plugin, mut rig) = active();
    rig.block(64, &[Event::note_on(0, 60, 1.0)]);
    rig.processor.stop();
    assert_eq!(rig.block(64, &[]), Status::Continue);
    rig.processor.reset();
    assert_eq!(rig.block(64, &[]), Status::Sleep);
    assert_eq!(rig.main(64), [0.0; 64]);
}

#[test]
fn a_block_that_fails_is_silent_and_the_next_one_is_tried() {
    let (_plugin, mut rig) = active();
    rig.block(64, &[Event::note_on(0, 60, 1.0)]);
    assert_eq!(rig.command(command::FAIL), Status::Failed);
    assert!(rig.outputs.ports().iter().flat_map(|port| port.iter()).all(|channel| channel[..64] == [0.0; 64]));
    assert_eq!(rig.block(64, &[]), Status::Continue);
}

#[test]
fn an_empty_block_changes_nothing() {
    let (_plugin, mut rig) = active();
    assert_eq!(rig.block(0, &[]), Status::Continue);
}

#[test]
fn something_built_in_fits_where_a_plugin_does() {
    struct Half;
    impl Device for Half {
        fn process(&mut self, block: &mut Block) -> Status {
            for (output, input) in block.outputs[0].iter_mut().zip(block.inputs[0]) {
                output.iter_mut().zip(*input).take(block.frames).for_each(|(o, i)| *o = 0.5 * i);
            }
            Status::Continue
        }
        fn reset(&mut self) {}
    }
    let (_plugin, rig) = active();
    let mut chain: [Box<dyn Device + Send>; 2] = [Box::new(Half), Box::new(rig.processor)];
    let mut buffers = [AudioBuffers::new(&[2], 64), AudioBuffers::new(&[2], 64), AudioBuffers::new(&[2], 64)];
    buffers[0].channel_mut(0, 1).fill(0.8);
    let (transport, mut said) = (Transport::default(), EventList::with_capacity(8));
    for (at, device) in chain.iter_mut().enumerate() {
        let [from, to] = buffers.get_disjoint_mut([at, at + 1]).unwrap();
        let (inputs, outputs) = (from.ports(), to.ports_mut());
        device.process(&mut Block {
            frames: 64, steady_time: 0, transport: &transport, inputs, outputs, events: &[], events_out: &mut said,
        });
    }
    assert_eq!(buffers[2].channel(0, 1), [0.4; 64]);
}

#[test]
fn a_list_is_sorted_by_frame_with_parameters_before_notes_and_else_as_it_was() {
    let mut list = EventList::with_capacity(6);
    let song = Event::new(5, EventKind::Transport(Transport::default()));
    let events = [
        Event::note_off(5, 60), Event::note_on(5, 60, 1.0), Event::param(5, 1, 0.0), song, Event::param(5, 1, 1.0), Event::note_on(0, 1, 1.0),
    ];
    events.into_iter().for_each(|event| assert!(list.push(event)));
    list.sort();
    assert_eq!(list[..], [events[5], events[3], events[2], events[4], events[0], events[1]]);
}
