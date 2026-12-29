//! What is heard: sums, gains, bypass, mute, failures. All to the sample.

mod common;

use common::*;
use hum_graph::*;
use plugin_host::{Event, EventKind, Status, Transport};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

#[test]
fn a_source_is_heard_as_it_is_from_the_first_frame_on() {
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, numbers())]);
    let out = rig.play(700);
    assert_eq!(out[0], numbers_from(0, 700, 0));
    assert_eq!(out[1], numbers_from(0, 700, 1));
}

#[test]
fn a_graph_without_a_plan_or_with_an_empty_cable_is_silent() {
    let mut rig = Rig::new();
    assert_eq!(rig.play(300), [vec![0.0; 300], vec![0.0; 300]]);
    rig.apply(&layout(&[1], &[(1, MASTER)]));
    assert_eq!(rig.play(300), [vec![0.0; 300], vec![0.0; 300]], "a node without a device");
}

#[test]
fn a_cable_turns_both_sides_by_its_gain_and_the_far_side_down_by_its_pan() {
    for (pan, left, right) in [(0.0, 0.5, 0.5), (0.25, 0.375, 0.5), (1.0, 0.0, 0.5), (-0.5, 0.5, 0.25), (-7.0, 0.5, 0.0)] {
        let mut song = layout(&[1], &[(1, MASTER)]);
        (song.audio[0].gain, song.audio[0].pan) = (0.5, pan);
        let out = Rig::of(&song, vec![(1, constant(1.0))]).play(20);
        assert_eq!((out[0][10], out[1][10]), (left, right), "pan {pan}");
    }
}

#[test]
fn every_cable_goes_to_its_own_port_and_those_at_one_port_are_summed() {
    let mut song = layout(&[1, 2, 3, 4], &[(1, 4), (2, 4), (3, 4), (4, MASTER), (1, 4)]);
    song.nodes[0].audio_out = 2;
    (song.nodes[3].audio_in, song.nodes[3].audio_out) = (3, 2);
    // 1.0 goes to ports 1 and 2, 0.25 to port 1. Port 0 gets nothing.
    song.audio[0].to_port = 1;
    song.audio[1].to_port = 1;
    song.audio[2].to_port = 0;
    song.audio[4].to_port = 2;
    song.audio[4].from_port = 1;
    song.audio[4].gain = 0.125;
    song.audio[3].from_port = 1;
    let ports = Arc::new(Mutex::new([0.0; 3]));
    let seen = ports.clone();
    let mixer = act(move |block| {
        *seen.lock().unwrap() = [0, 1, 2].map(|port| block.inputs[port][0][3]);
        block.outputs[0][0].fill(7.0);
        block.outputs[1][0].fill(3.0);
        block.outputs[1][1].fill(4.0);
        Status::Continue
    });
    let mut rig = Rig::of(&song, vec![(1, constant(1.0)), (2, constant(0.25)), (4, mixer)]);
    assert_eq!(rig.play(10).map(|side| side[5]), [3.0, 4.0], "of the second output");
    assert_eq!(*ports.lock().unwrap(), [0.0, 1.25, 0.125]);
}

#[test]
fn an_input_whose_cable_goes_silent_is_silent_and_not_full_of_the_past() {
    let mut rig = Rig::of(&layout(&[1, 2], &[(1, 2), (2, MASTER)]), vec![(2, gain(1.0))]);
    let short = act(|block| {
        let level = if block.steady_time < 256 { 1.0 } else { 0.0 };
        block.outputs[0].iter_mut().for_each(|channel| channel.fill(level));
        Status::Continue
    });
    rig.remote.put(NodeId(1), short);
    let [left, _] = rig.play(1024);
    assert_eq!((left[..256].iter().sum::<f32>(), left[256..].iter().sum::<f32>()), (256.0, 0.0));
}

#[test]
fn a_diamond_adds_up_both_of_its_ways() {
    let song = layout(&[4, 3, 2, 1], &[(1, 2), (1, 3), (2, 4), (3, 4), (4, MASTER)]);
    let mut rig = Rig::of(&song, vec![(1, numbers()), (2, gain(2.0)), (3, delay(5)), (4, gain(0.5))]);
    let out = rig.play(600);
    let expected = |i: usize| number(i as u64, 0) + if i < 5 { 0.0 } else { number(i as u64 - 5, 0) * 0.5 };
    (0..600).for_each(|i| assert_eq!(out[0][i], expected(i), "frame {i}"));
}

#[test]
fn a_chain_of_twenty_arrives_within_the_same_block() {
    // From the last node of the layout to the first one, so that the order of the layout would be the wrong one.
    let nodes: Vec<u32> = (0..20).collect();
    let cables: Vec<(u32, u32)> = (1..20).map(|i| (i, i - 1)).chain([(0, MASTER)]).collect();
    let mut devices: Vec<_> = (0..19).map(|i| (i, gain(if i % 2 == 0 { 2.0 } else { 0.5 }))).collect();
    devices.push((19, numbers()));
    let out = Rig::of(&layout(&nodes, &cables), devices).play(300);
    assert_eq!(out[1], numbers_from(0, 300, 1).iter().map(|x| x * 2.0).collect::<Vec<_>>());
}

#[test]
fn a_change_of_gain_takes_its_time_in_a_straight_line() {
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, constant(1.0))]);
    assert_eq!(rig.play(100)[0], [1.0; 100]);
    rig.remote.set_gain(CableKey(0), 0.0);
    let line: Vec<f32> = (1..=RAMP).map(|i| 1.0 - i as f32 / RAMP as f32).chain([0.0; 60]).collect();
    assert_eq!(rig.play(300)[0], line);
    // The same for every other level there is.
    let changes: [(&str, fn(&mut Remote, f32)); 5] = [
        ("cable mute", |remote, on| remote.set_cable_muted(CableKey(0), on == 0.0)),
        ("pan", |remote, on| remote.set_pan(CableKey(0), 1.0 - on)),
        ("node mute", |remote, on| remote.set_muted(NodeId(1), on == 0.0)),
        ("bypass", |remote, on| remote.set_bypassed(NodeId(1), on == 0.0)),
        ("level", |remote, on| remote.set_level(on)),
    ];
    rig.remote.set_gain(CableKey(0), 1.0);
    rig.play(300);
    for (name, change) in changes {
        change(&mut rig.remote, 0.0);
        let down = &rig.play(300)[0];
        assert!(down.iter().zip(&line).all(|(a, b)| (a - b).abs() < 1e-6), "{name} goes down: {down:?}");
        change(&mut rig.remote, 1.0);
        let up = &rig.play(300)[0];
        assert!(up.iter().zip(&line).all(|(a, b)| (a - 1.0 + b).abs() < 1e-6), "{name} comes back");
        assert_eq!(up[299], 1.0, "{name}");
    }
}

#[test]
fn a_change_before_the_first_frame_is_there_at_once() {
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, constant(1.0))]);
    rig.remote.set_gain(CableKey(0), 0.5);
    rig.remote.set_level(0.5);
    assert_eq!(rig.play(1)[0], [0.25]);
}

#[test]
fn bypass_passes_the_first_input_to_the_first_output_untouched() {
    let mut song = layout(&[1, 2, 3], &[(1, 3), (2, 3), (3, MASTER), (3, MASTER)]);
    song.nodes[2] = NodeSpec { bypassed: true, ..NodeSpec::new(3, 2, 2) };
    song.audio[1].to_port = 1;
    song.audio[3].from_port = 1;
    let devices = || vec![(1, numbers()), (2, constant(1.0))];
    let empty = Rig::of(&song, devices()).play(400);
    assert_eq!(empty[1], numbers_from(0, 400, 1), "also without a device");
    let mut rig = Rig::of(&song, devices().into_iter().chain([(3, constant(0.25))]).collect());
    assert_eq!(rig.play(400)[1], numbers_from(0, 400, 1), "and the second output is silent");
    rig.remote.set_bypassed(NodeId(3), false);
    rig.play(RAMP);
    assert_eq!(rig.play(100)[1], [0.5; 100], "both outputs of the device");
}

#[test]
fn a_muted_node_runs_on_and_comes_back_in_time() {
    let mut song = layout(&[1], &[(1, MASTER)]);
    song.nodes[0].muted = true;
    let mut rig = Rig::of(&song, vec![(1, numbers())]);
    assert_eq!(rig.play(500)[0], [0.0; 500]);
    rig.remote.set_muted(NodeId(1), false);
    rig.play(RAMP);
    assert_eq!(rig.play(200)[0], numbers_from(500 + RAMP as u64, 200, 0));
}

#[test]
fn a_device_that_fails_is_silent_for_that_block_and_reported_once() {
    let failing = Arc::new(AtomicBool::new(false));
    let fails = failing.clone();
    let device = act(move |block| {
        block.outputs[0].iter_mut().for_each(|channel| channel.fill(1.0));
        if fails.load(SeqCst) {
            Status::Failed
        } else {
            Status::Continue
        }
    });
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, device)]);
    assert_eq!(rig.play(256)[0], [1.0; 256]);
    assert!(!rig.remote.is_failing(NodeId(1)));
    failing.store(true, SeqCst);
    assert_eq!(rig.play(512)[0], [0.0; 512]);
    assert!(rig.remote.is_failing(NodeId(1)));
    assert!(matches!(rig.messages[..], [Message::Failed { node: NodeId(1), time: 256 }]));
    failing.store(false, SeqCst);
    assert_eq!(rig.play(256)[0], [1.0; 256]);
    assert!(!rig.remote.is_failing(NodeId(1)));
    failing.store(true, SeqCst);
    rig.play(256);
    assert_eq!(rig.messages.len(), 2, "said again after it could play in between");
}

#[test]
fn what_is_not_a_number_goes_no_further() {
    let bad = source(|frame, _| if frame % 7 == 3 { f32::NAN } else { 1.0 });
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, bad)]);
    let expected: Vec<f32> = (0..600).map(|i| if i % 7 == 3 { 0.0 } else { 1.0 }).collect();
    assert_eq!(rig.play(600)[0], expected);
    assert!(matches!(rig.messages[..], [Message::NotFinite { node: NodeId(1), time: 0 }]));
}

#[test]
fn trouble_is_reported_for_each_device_anew_and_gone_with_the_device() {
    let nonsense = || source(|_, _| f32::NAN);
    let mut rig = Rig::of(&layout(&[1, 2], &[]), vec![(1, act(|_| Status::Failed)), (2, nonsense())]);
    rig.play(300);
    assert_eq!(rig.messages.len(), 2);
    rig.remote.put(NodeId(1), act(|_| Status::Failed));
    rig.remote.put(NodeId(2), nonsense());
    rig.play(600);
    assert_eq!(rig.messages.len(), 4);
    assert!(rig.remote.is_failing(NodeId(1)));
    rig.remote.take(NodeId(1));
    rig.play(600);
    assert!(!rig.remote.is_failing(NodeId(1)));
}

#[test]
fn numbers_too_great_for_their_sum_reach_neither_a_device_nor_the_sound_card() {
    let greatest = Arc::new(Mutex::new(0.0f32));
    let seen = greatest.clone();
    let through = act(move |block| {
        let mut seen = seen.lock().unwrap();
        for i in 0..block.frames {
            *seen = seen.max(block.inputs[0][0][i].abs());
            block.outputs[0].iter_mut().for_each(|channel| channel[i] = 1e38);
        }
        Status::Continue
    });
    // Each of them is a number, the two together are none, except in the frames where one of them is quiet.
    let loud = source(|frame, _| if frame % 5 == 0 { 1.0 } else { f32::MAX });
    let song = layout(&[1, 2, 3], &[(1, 3), (2, 3), (3, MASTER)]);
    let mut rig = Rig::of(&song, vec![(1, loud), (2, constant(f32::MAX)), (3, through)]);
    rig.remote.set_level(10.0);
    assert_eq!(rig.play(300)[1], [0.0; 300], "the level alone can also be too much");
    assert_eq!(*greatest.lock().unwrap(), f32::MAX);
}

#[test]
fn the_level_turns_what_arrives_at_the_master() {
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, numbers())]);
    rig.remote.set_level(0.5);
    let half: Vec<f32> = numbers_from(0, 300, 0).iter().map(|x| x * 0.5).collect();
    assert_eq!(rig.play(300)[0], half);
    rig.remote.set_level(f32::NAN);
    rig.play(300);
    assert_eq!(rig.play(1)[0], [0.0], "nonsense is silence");
    rig.remote.set_level(1.0);
    rig.remote.set_gain(CableKey(0), f32::INFINITY);
    rig.play(300);
    assert_eq!(rig.play(1)[0], [0.0], "also on a cable");
}

#[test]
fn a_device_in_the_master_node_comes_before_the_level() {
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, constant(1.0)), (MASTER, gain(3.0))]);
    rig.remote.set_level(0.5);
    assert_eq!(rig.play(10)[0], [1.5; 10]);
    rig.remote.take(NodeId(MASTER));
    let out = &rig.play(600)[0];
    assert_eq!(out[599], 0.5);
    assert!(step(out) < 0.02, "from one to the other without a step: {}", step(out));
}

#[test]
fn tiny_numbers_are_zero_while_a_device_runs_and_not_afterwards() {
    let tiny = std::hint::black_box(f32::MIN_POSITIVE);
    let device = source(move |_, _| if std::hint::black_box(tiny * 0.5) == 0.0 { 1.0 } else { 0.25 });
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, device)]);
    assert_eq!(rig.play(4)[0], [1.0; 4]);
    assert!(std::hint::black_box(tiny * 0.5) > 0.0);
}

#[test]
fn a_long_block_reaches_the_devices_in_pieces_that_know_their_time() {
    let pieces = Arc::new(Mutex::new(Vec::new()));
    let seen = pieces.clone();
    let device = act(move |block| {
        block.silence();
        assert!(block.outputs[0][0].len() >= block.frames);
        let events: Vec<u32> = block.events.iter().map(|event| event.frame).collect();
        seen.lock().unwrap().push((block.frames, block.steady_time, block.transport.position_seconds, events));
        Status::Continue
    });
    let mut rig = Rig::of(&layout(&[1], &[]), vec![(1, device)]);
    rig.play(100);
    pieces.lock().unwrap().clear();
    // The last one is beyond the block.
    for frame in [599, 0, 256, 255, 9999] {
        rig.send(1, Event::note_on(frame, 60, 1.0));
    }
    let song = Transport::at(0.0, 120.0, (4, 4)).playing();
    let (mut left, mut right) = (vec![0.0; 600], vec![0.0; 600]);
    rig.graph.process(600, &song, &mut left, &mut right);
    let time = |frames: f64| frames / RATE;
    let expected = [
        (256, 100, 0.0, vec![0, 255]),
        (256, 356, time(256.0), vec![0]),
        (88, 612, time(512.0), vec![87, 87]),
    ];
    assert_eq!(*pieces.lock().unwrap(), expected);
}

#[test]
fn a_graph_made_for_blocks_of_no_length_plays_all_the_same() {
    let mut rig = Rig::with(Settings { max_frames: 0, ..Settings::new(RATE, 256) });
    rig.apply(&layout(&[1], &[(1, MASTER)]));
    rig.remote.put(NodeId(1), numbers());
    assert_eq!(rig.play(5)[0], numbers_from(0, 5, 0));
}

#[test]
fn a_song_that_moves_within_the_block_is_there_for_the_next_piece() {
    let songs = Arc::new(Mutex::new(Vec::new()));
    let seen = songs.clone();
    let device = act(move |block| {
        block.silence();
        seen.lock().unwrap().push(block.transport.position_beats);
        Status::Continue
    });
    let mut rig = Rig::of(&layout(&[1], &[]), vec![(1, device)]);
    // The last one in time counts, not the last one written.
    for (frame, beat) in [(5, 3.0), (16, 8.0), (7, 2.0)] {
        rig.send(1, Event::new(frame, EventKind::Transport(Transport::at(beat, 60.0, (4, 4)).playing())));
    }
    let (mut left, mut right) = (vec![0.0; 300], vec![0.0; 300]);
    rig.graph.process(300, &Transport::default(), &mut left, &mut right);
    assert_eq!(*songs.lock().unwrap(), [0.0, 8.0 + 240.0 / RATE]);
}

#[test]
fn events_arrive_sorted_with_parameters_before_notes() {
    let (device, seen) = witness();
    let mut rig = Rig::of(&layout(&[1], &[]), vec![(1, device)]);
    rig.play(100);
    let events = [Event::note_on(50, 60, 1.0), Event::note_on(20, 61, 1.0), Event::param(50, 3, 0.5), Event::param(10, 4, 0.5)];
    events.iter().for_each(|event| rig.send(1, *event));
    rig.play(100);
    let expected = [3, 1, 2, 0].map(|i| (100 + u64::from(events[i].frame), events[i].kind));
    assert_eq!(*seen.lock().unwrap(), expected);
    rig.play(100);
    assert_eq!(seen.lock().unwrap().len(), 4, "each event is played once");
}

#[test]
fn what_a_device_says_about_its_parameters_and_voices_reaches_the_main_thread() {
    let note = plugin_host::NoteAddress::key(60);
    let kinds = [
        EventKind::ParamGestureBegin { id: 5 },
        EventKind::ParamValue { id: 5, value: 0.5 },
        EventKind::ParamGestureEnd { id: 5 },
        EventKind::NoteEnd { note },
    ];
    let mut rig = Rig::of(&layout(&[1], &[]), vec![(1, echo())]);
    rig.play(256);
    kinds.iter().for_each(|kind| rig.send(1, Event::new(7, *kind)));
    // For cables only.
    rig.send(1, Event::note_on(7, 60, 1.0));
    rig.play(256);
    let event = |message: &Message| match message {
        Message::Event { node, time, kind } => (*node, *time, *kind),
        _ => panic!("another message"),
    };
    let got: Vec<_> = rig.messages.iter().map(event).collect();
    let expected = kinds.map(|kind| (NodeId(1), 263, kind));
    assert_eq!(got, expected);
    assert_eq!(rig.graph.events_from(NodeId(1)).len(), 5, "all of it can be read on the audio thread");
    rig.play(10);
    assert_eq!(rig.graph.events_from(NodeId(1)).len(), 0);
}

#[test]
fn events_beyond_the_room_there_is_are_counted() {
    let (device, seen) = witness();
    let mut rig = Rig::with(Settings { events: 8, ..Settings::new(RATE, 256) });
    rig.apply(&layout(&[1], &[]));
    rig.remote.put(NodeId(1), device);
    rig.play(1);
    let taken = (0..11).filter(|i| rig.graph.events_for(NodeId(1)).push(Event::note_on(*i, 60, 1.0))).count();
    assert_eq!(taken, 8);
    rig.play(100);
    assert_eq!((seen.lock().unwrap().len(), rig.remote.lost()), (8, Lost { events: 3, messages: 0 }));
}

#[test]
fn names_that_do_not_exist_do_nothing() {
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, constant(1.0))]);
    let (cable, node) = (CableKey(77), NodeId(77));
    let remote = &mut rig.remote;
    remote.set_gain(cable, 0.0);
    remote.set_pan(cable, 1.0);
    remote.set_cable_muted(cable, true);
    remote.set_muted(node, true);
    remote.set_bypassed(node, true);
    remote.take(node);
    assert!(remote.cable_peak(cable).is_none() && remote.output_peak(node, 0).is_none() && remote.load(node).is_none());
    assert!(remote.output_peak(NodeId(1), 1).is_none() && !remote.is_failing(node));
    rig.send(77, Event::note_on(0, 60, 1.0));
    assert!(rig.graph.events_from(node).is_empty());
    assert_eq!(rig.play(300)[0], [1.0; 300]);
}

#[test]
fn a_node_that_is_told_for_itself_where_the_song_is_wakes_when_that_moves_and_not_with_the_others() {
    let songs = Arc::new(Mutex::new(Vec::new()));
    let seen = songs.clone();
    let device = act(move |block| {
        block.silence();
        seen.lock().unwrap().push((block.transport.position_beats, block.events.len()));
        Status::Sleep
    });
    let mut rig = Rig::of(&layout(&[1], &[]), vec![(1, device)]);
    let (mut left, mut right) = (vec![0.0; 240], vec![0.0; 240]);
    let mut play = |general: f64, own: f64| {
        let at = |beat| Transport::at(beat, 60.0, (4, 4)).playing();
        rig.send(1, Event::new(0, EventKind::Transport(at(own))));
        rig.graph.process(240, &at(general), &mut left, &mut right);
    };
    let step = 240.0 / RATE;
    (0..40).for_each(|n| play(10.0 + f64::from(n) * step, f64::from(n) * step));
    let before = songs.lock().unwrap().len();
    assert!(before < 40, "it sleeps while nothing happens");
    assert!(songs.lock().unwrap().iter().all(|(beat, events)| *beat < 1.0 && *events == 0));
    play(70.0, 40.0 * step);
    assert_eq!(songs.lock().unwrap().len(), before);
    play(70.0 + step, 60.0);
    assert_eq!(songs.lock().unwrap()[before..], [(60.0, 0)]);
}
