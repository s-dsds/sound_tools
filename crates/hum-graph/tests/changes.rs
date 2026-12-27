//! Changes while it plays: other plans, other devices. Nothing clicks and nothing gets lost.

mod common;

use common::*;
use hum_graph::*;
use plugin_host::{Block, Device, Event, EventKind, Status, Transport};
use std::sync::{Arc, Mutex};

/// The greatest step of a full sine of 440 Hz, and of something that moves by all of its level in the time of a ramp.
const SMOOTH: f32 = 0.0577 + 1.0 / RAMP as f32 + 0.0001;

fn sine_at(frame: usize) -> f32 {
    (std::f64::consts::TAU * 440.0 * frame as f64 / RATE).sin() as f32
}

type Log = Arc<Mutex<Vec<(u32, &'static str)>>>;

/// Plays a level and writes down what is done with it.
struct Marked {
    number: u32,
    level: f32,
    log: Log,
    plays: bool,
}

impl Marked {
    fn new(number: u32, level: f32, log: &Log) -> Box<dyn NodeDevice> {
        Box::new(Self { number, level, log: log.clone(), plays: false })
    }
}

impl Device for Marked {
    fn process(&mut self, block: &mut Block) -> Status {
        block.outputs.iter_mut().flat_map(|port| port.iter_mut()).for_each(|channel| channel.fill(self.level));
        if !self.plays {
            self.log.lock().unwrap().push((self.number, "plays"));
        }
        self.plays = true;
        Status::Continue
    }

    fn reset(&mut self) {
        self.log.lock().unwrap().push((self.number, "reset"));
    }
}

impl NodeDevice for Marked {
    fn stop(&mut self) {
        self.plays = false;
        self.log.lock().unwrap().push((self.number, "stops"));
    }
}

fn address(device: &dyn NodeDevice) -> *const () {
    (device as *const dyn NodeDevice).cast()
}

#[test]
fn a_sine_plays_through_every_change_of_the_plan_without_a_step() {
    let straight = layout(&[1], &[(1, MASTER)]);
    let mut effect = layout(&[2, 1], &[(1, 2), (2, MASTER)]);
    // Key 0 now ends somewhere else, and the direct cable is gone.
    effect.audio[1].key = CableKey(5);
    let mut both = effect.clone();
    both.audio.push(AudioCable { gain: 0.5, ..AudioCable::new(6, 1, MASTER) });
    both.audio[1].gain = 0.5;
    let mut other_master = straight.clone();
    other_master.nodes.push(NodeSpec::new(50, 0, 0));
    other_master.audio = vec![AudioCable::new(0, 1, 50)];
    other_master.master = NodeId(50);
    let mut wide = straight.clone();
    wide.nodes[0].audio_out = 3;

    let mut rig = Rig::of(&straight, vec![(1, sine(440.0))]);
    rig.block = 100;
    let mut out = rig.play(1000)[0].clone();
    for (i, plan) in [&effect, &both, &straight, &both, &other_master, &wide, &effect, &straight].into_iter().enumerate() {
        rig.apply(plan);
        rig.remote.put(NodeId(2), gain(1.0));
        // Each time at another place in the wave.
        out.extend(&rig.play(1000 + 13 * i)[0]);
        let last = out.len() - 1;
        assert!((out[last] - sine_at(last)).abs() < 1e-6, "after change {i} the sine goes on where it would have been");
    }
    assert!(step(&out) < SMOOTH, "{}", step(&out));
    // A plan that does not touch the sine does not touch it by a single bit.
    let mut more = straight.clone();
    more.nodes.insert(0, NodeSpec::new(7, 1, 1));
    more.nodes.push(NodeSpec::new(8, 0, 1));
    more.audio.insert(0, AudioCable::new(9, 8, 7));
    for plan in [&more, &straight] {
        rig.apply(plan);
        let from = out.len();
        out.extend(&rig.play(500)[0]);
        (from..out.len()).for_each(|i| assert_eq!(out[i], sine_at(i)));
    }
}

#[test]
fn a_cable_that_comes_or_goes_is_faded_and_the_rest_stays_as_it_is() {
    let one = layout(&[1, 2], &[(1, MASTER)]);
    let two = layout(&[1, 2], &[(1, MASTER), (2, MASTER)]);
    let mut rig = Rig::of(&one, vec![(1, constant(0.5)), (2, constant(1.0))]);
    rig.play(100);
    let up: Vec<f32> = (1..=300).map(|i| 0.5 + (i as f32 / RAMP as f32).min(1.0)).collect();
    rig.apply(&two);
    assert_eq!(rig.play(300)[0], up);
    rig.apply(&one);
    let down: Vec<f32> = (1..=300).map(|i| 0.5 + (1.0 - i as f32 / RAMP as f32).max(0.0)).collect();
    assert_eq!(rig.play(300)[0], down);
}

#[test]
fn a_node_with_other_ports_keeps_its_device() {
    let log = Log::default();
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, Marked::new(1, 1.0, &log))]);
    rig.play(100);
    let mut song = layout(&[1], &[(1, MASTER)]);
    (song.nodes[0].audio_in, song.nodes[0].audio_out) = (0, 2);
    rig.apply(&song);
    assert_eq!(rig.play(300)[0], [1.0; 300]);
    assert_eq!(*log.lock().unwrap(), [(1, "plays")]);
    assert_eq!(rig.remote.output_peak(NodeId(1), 1), Some([1.0, 1.0]), "the new port has a meter");
}

#[test]
fn a_node_that_gets_other_ports_and_another_switch_at_once_is_still_faded() {
    for (bypassed, muted, end) in [(true, false, 1.0), (false, true, 0.0)] {
        let mut song = layout(&[1, 2], &[(1, 2), (2, MASTER)]);
        let mut rig = Rig::of(&song, vec![(1, constant(1.0)), (2, gain(0.25))]);
        assert_eq!(rig.play(300)[0], [0.25; 300]);
        song.nodes[1] = NodeSpec { bypassed, muted, ..NodeSpec::new(2, 1, 2) };
        rig.apply(&song);
        let mut out = vec![0.25];
        out.extend(&rig.play(600)[0]);
        assert!(step(&out) < 0.0043 && out[600] == end, "{}", step(&out));
    }
}

#[test]
fn a_device_on_its_way_out_is_faded_to_the_end_when_its_node_gets_other_ports() {
    let mut song = layout(&[1], &[(1, MASTER)]);
    let mut rig = Rig::of(&song, vec![(1, constant(1.0))]);
    rig.play(100);
    rig.remote.put(NodeId(1), constant(-1.0));
    let mut out = rig.play(50)[0].clone();
    song.nodes[0].audio_out = 2;
    rig.apply(&song);
    out.extend(&rig.play(600)[0]);
    assert!(step(&out) < 0.0043 && out[649] == -1.0, "{}", step(&out));
}

#[test]
fn events_are_played_once_when_their_node_gets_other_ports_within_the_block() {
    let (device, seen) = witness();
    let mut song = layout(&[1, 2], &[(1, MASTER)]);
    let mut rig = Rig::of(&song, vec![(1, constant(1.0)), (2, device)]);
    rig.play(100);
    // The cable goes, so that all of it changes 240 frames later.
    song.audio.clear();
    song.nodes[1].audio_out = 2;
    rig.apply(&song);
    rig.send(2, Event::note_on(10, 60, 1.0));
    rig.send(2, Event::note_on(250, 61, 1.0));
    rig.block = 512;
    rig.play(512);
    let times: Vec<u64> = seen.lock().unwrap().iter().map(|(time, _)| *time).collect();
    assert_eq!(times, [110, 350]);
}

#[test]
fn a_master_that_only_moves_on_is_still_faded() {
    // No cable goes, so nothing but the change of the master asks for a fade.
    let mut song = layout(&[1], &[(1, MASTER)]);
    let mut rig = Rig::of(&song, vec![(1, constant(1.0)), (MASTER, gain(1.0))]);
    rig.play(300);
    song.nodes.push(NodeSpec::new(50, 1, 1));
    song.audio.push(AudioCable::new(1, MASTER, 50));
    song.master = NodeId(50);
    rig.apply(&song);
    let mut out = vec![1.0];
    out.extend(&rig.play(600)[0]);
    // The level, the new cable and the new master come up together.
    assert!(step(&out) < 3.1 / RAMP as f32 && out[600] == 1.0, "{}", step(&out));
}

#[test]
fn a_device_that_fails_is_still_known_to_fail_when_its_node_gets_other_ports() {
    let mut song = layout(&[1], &[]);
    let mut rig = Rig::of(&song, vec![(1, act(|_| Status::Failed))]);
    rig.play(100);
    song.nodes[0].audio_out = 2;
    rig.apply(&song);
    rig.play(100);
    assert!(rig.remote.is_failing(NodeId(1)));
    assert_eq!(rig.messages.len(), 1, "it was said before");
}

#[test]
fn a_device_comes_back_as_itself_after_one_last_call() {
    let (log, mut addresses) = (Log::default(), Vec::new());
    let mut rig = Rig::of(&layout(&[1, 2, 3], &[(1, MASTER)]), vec![]);
    // 1 is taken out, 2 is replaced by 3, the node of 4 goes away, the node of 5 does not exist.
    for (number, node) in [(1, 1), (2, 2), (4, 3)] {
        let device = Marked::new(number, 1.0, &log);
        addresses.push((number, address(&*device)));
        rig.remote.put(NodeId(node), device);
    }
    rig.play(300);
    log.lock().unwrap().clear();
    rig.remote.take(NodeId(1));
    rig.remote.take(NodeId(1));
    for (number, node) in [(3, 2), (5, 77)] {
        let device = Marked::new(number, 1.0, &log);
        addresses.push((number, address(&*device)));
        rig.remote.put(NodeId(node), device);
    }
    rig.apply(&layout(&[1, 2], &[(1, MASTER)]));
    rig.play(600);
    let mut back = Vec::new();
    for (node, device) in rig.back.drain(..) {
        let at = address(&*device);
        let marked = device.downcast::<Marked>().ok().expect("it is a marked one");
        assert!(addresses.contains(&(marked.number, at)), "the same box");
        back.push((marked.number, node.0));
    }
    back.sort();
    assert_eq!(back, [(1, 1), (2, 2), (4, 3), (5, 77)]);
    let mut log = log.lock().unwrap();
    log.sort();
    assert_eq!(*log, [(1, "stops"), (2, "stops"), (3, "plays"), (4, "stops"), (5, "stops")]);
}

#[test]
fn a_box_is_not_taken_for_another_type() {
    let log = Log::default();
    let device = constant(1.0).downcast::<Marked>().err().expect("it is something else");
    assert!(device.downcast::<Marked>().is_err());
    assert_eq!(Marked::new(8, 1.0, &log).downcast::<Marked>().ok().unwrap().number, 8);
}

#[test]
fn a_device_that_goes_is_turned_down_first_and_one_that_comes_is_turned_up() {
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, constant(1.0))]);
    rig.play(50);
    rig.remote.put(NodeId(1), constant(-1.0));
    let expected: Vec<f32> =
        (1..=2 * RAMP).map(|i| 1.0 - i as f32 / RAMP as f32).chain([-1.0; 20]).collect();
    let out = &rig.play(500)[0];
    assert!(out.iter().zip(&expected).all(|(a, b)| (a - b).abs() < 1e-6), "{out:?}");
    rig.remote.take(NodeId(1));
    let out = &rig.play(500)[0];
    assert!(step(out) < 0.0043 && out[RAMP..] == [0.0; 260]);
    rig.remote.put(NodeId(1), constant(1.0));
    let out = &rig.play(500)[0];
    assert!(step(out) < 0.0043 && out[0] < 0.0043 && out[499] == 1.0);
}

#[test]
fn a_device_sent_before_the_first_frame_is_there_from_the_first_frame_on() {
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, constant(0.25)), (1, numbers())]);
    let (device, seen) = witness();
    rig.apply(&layout(&[1, 2], &[(1, MASTER)]));
    rig.remote.put(NodeId(2), device);
    // Its node has been sent, but no block has been played yet.
    rig.send(2, Event::note_on(0, 60, 1.0));
    assert_eq!(rig.play(300)[0], numbers_from(0, 300, 0));
    assert_eq!((rig.back.len(), seen.lock().unwrap().len()), (1, 1));
}

#[test]
fn what_is_sent_behind_a_change_that_takes_time_waits_for_it() {
    let log = Log::default();
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, constant(1.0))]);
    rig.play(100);
    // Fades 1 out, and only then has a node 2.
    rig.apply(&layout(&[2], &[]));
    rig.remote.put(NodeId(2), Marked::new(2, 0.5, &log));
    let mut last = layout(&[2], &[(2, MASTER)]);
    last.audio[0].key = CableKey(4);
    rig.apply(&last);
    rig.remote.set_gain(CableKey(4), 0.5);
    rig.remote.put(NodeId(2), Marked::new(3, 1.0, &log));
    let out = &rig.play(1000)[0];
    assert_eq!(out[999], 0.5);
    assert!(step(out) < 0.0043, "{}", step(out));
    assert_eq!(*log.lock().unwrap(), [(2, "plays"), (2, "stops"), (3, "plays")]);
    assert_eq!(rig.back.len(), 2);
}

#[test]
fn events_for_a_node_that_is_still_to_come_are_played_with_its_first_frame() {
    // Plays 1 until it has faded out, and gives 2 a note and more long before 2 is there.
    let heard = |block: usize, ports: u16| {
        let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, constant(1.0))]);
        rig.play(256);
        let (device, seen) = witness();
        let mut next = layout(&[2], &[]);
        rig.apply(&next);
        // A second plan right behind, in which the node may need other buffers.
        next.nodes[0].audio_out = ports;
        rig.apply(&next);
        rig.remote.put(NodeId(2), device);
        rig.block = block;
        // One in the first block, one shortly before the change, one behind it. The song's place is old news by then.
        let kinds = [Event::note_on(0, 60, 1.0).kind, EventKind::Transport(Transport::default()), Event::param(0, 1, 0.5).kind];
        let later = [Event::note_off(0, 60).kind, Event::note_on(0, 61, 1.0).kind];
        let events = [(3, kinds[0]), (3, kinds[1]), (200, kinds[2]), (250, later[0]), (500, later[1])];
        for at in (0..512).step_by(block) {
            for (frame, kind) in events.iter().filter(|(frame, _)| (at..at + block).contains(frame)) {
                rig.send(2, Event::new((frame - at) as u32, *kind));
            }
            rig.play(block);
        }
        assert_eq!(rig.remote.lost(), Lost::default());
        let seen = seen.lock().unwrap().clone();
        let expected = [(256 + 240, kinds[2]), (256 + 240, kinds[0]), (256 + 250, later[0]), (256 + 500, later[1])];
        assert_eq!(seen, expected, "in blocks of {block}");
    };
    for block in [512, 256, 64, 16] {
        heard(block, 1);
        heard(block, 2);
    }
}

#[test]
fn more_changes_than_the_queue_holds_wait_in_order_and_levels_only_once() {
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, constant(1.0))]);
    for i in 0..5000 {
        rig.remote.set_gain(CableKey(0), i as f32);
        rig.remote.set_pan(CableKey(0), 1.0);
        rig.remote.set_muted(NodeId(1), i % 2 == 0);
    }
    let pending = rig.remote.pending();
    assert!(pending > 1024 && pending < 1030, "{pending}");
    rig.apply(&layout(&[1], &[(1, MASTER)]));
    rig.remote.set_gain(CableKey(0), 0.25);
    rig.play(1);
    assert!(rig.remote.pending() < pending);
    rig.play(600);
    assert_eq!(rig.remote.pending(), 0);
    assert_eq!(rig.play(1), [[0.25], [0.25]], "the plan and what came after it");
}

#[test]
fn nothing_gets_lost_when_nobody_picks_up_what_comes_back() {
    let log = Log::default();
    let mut rig = Rig::of(&layout(&[1], &[]), vec![]);
    (0..3000).for_each(|number| rig.remote.put(NodeId(1), Marked::new(number, 1.0, &log)));
    let (mut left, mut right) = ([0.0; 64], [0.0; 64]);
    let mut back = Vec::new();
    for _ in 0..50 {
        rig.graph.process(0, &Transport::default(), &mut left, &mut right);
        rig.graph.process(0, &Transport::default(), &mut left, &mut right);
        rig.listen();
        back.extend(rig.back.drain(..).map(|(_, device)| device.downcast::<Marked>().ok().unwrap().number));
    }
    assert_eq!(back, (0..2999).collect::<Vec<_>>(), "all but the last one, which is still there");
}

#[test]
fn a_change_is_only_begun_when_there_is_room_for_what_will_come_back() {
    let nodes = [1, 2, 3];
    let mut rig = Rig::of(&layout(&nodes, &[]), nodes.map(|node| (node, constant(1.0))).into());
    rig.play(1);
    let process = |rig: &mut Rig| rig.graph.process(256, &Transport::default(), &mut [0.0; 256], &mut [0.0; 256]);
    // Fills the way back but for one place, and nobody listens.
    (0..1023).for_each(|_| rig.remote.put(NodeId(77), constant(0.0)));
    process(&mut rig);
    nodes.iter().for_each(|node| rig.remote.put(NodeId(*node), constant(0.5)));
    (0..5).for_each(|_| process(&mut rig));
    assert_eq!(rig.remote.pending(), 2, "one of them took the last place");
    rig.listen();
    rig.play(1000);
    assert_eq!((rig.remote.pending(), rig.back.len()), (0, 1023 + 3));
}

#[test]
fn a_node_that_goes_while_its_device_changes_leaves_nothing_behind() {
    let mut rig = Rig::new();
    rig.play(1);
    // More often than there are places on the way back: one that stayed taken each time would stop everything.
    for _ in 0..1100 {
        rig.apply(&layout(&[1], &[]));
        rig.remote.put(NodeId(1), constant(1.0));
        rig.remote.put(NodeId(1), constant(1.0));
        rig.apply(&layout(&[], &[]));
        rig.play(1);
    }
    assert_eq!((rig.remote.pending(), rig.back.len()), (0, 2200));
}

#[test]
fn the_level_of_the_master_stays_when_the_plan_changes() {
    let song = layout(&[1], &[(1, MASTER)]);
    let mut rig = Rig::of(&song, vec![(1, constant(1.0))]);
    rig.remote.set_level(0.5);
    rig.play(10);
    rig.apply(&song);
    assert_eq!(rig.play(500)[0], [0.5; 500]);
}

#[test]
fn a_plan_sets_the_levels_and_switches_of_what_was_there_before() {
    let mut song = layout(&[1, 2], &[(1, MASTER), (2, MASTER)]);
    let mut rig = Rig::of(&song, vec![(1, constant(1.0)), (2, constant(4.0))]);
    rig.play(10);
    song.audio[0].gain = 0.5;
    song.nodes[1].muted = true;
    rig.apply(&song);
    let out = &rig.play(500)[0];
    assert!(step(out) < 0.02, "on a ramp: {}", step(out));
    assert_eq!(out[499], 0.5);
}

#[test]
fn a_reset_reaches_every_device() {
    let log = Log::default();
    let devices = vec![(1, Marked::new(1, 1.0, &log)), (2, Marked::new(2, 1.0, &log))];
    let mut rig = Rig::of(&layout(&[1, 2], &[]), devices);
    rig.play(10);
    log.lock().unwrap().clear();
    rig.graph.reset();
    assert_eq!(*log.lock().unwrap(), [(1, "reset"), (2, "reset")]);
}

#[test]
fn a_graph_that_is_taken_apart_gives_all_its_devices_back_stopped() {
    let log = Log::default();
    let mut rig = Rig::of(&layout(&[1, 2], &[]), vec![(1, Marked::new(1, 1.0, &log)), (2, Marked::new(2, 1.0, &log))]);
    rig.play(10);
    // One on its way out for another one, one in the queue.
    rig.remote.put(NodeId(1), Marked::new(3, 1.0, &log));
    rig.play(10);
    rig.remote.put(NodeId(2), Marked::new(4, 1.0, &log));
    log.lock().unwrap().clear();
    let mut numbers = Vec::new();
    for (node, device) in rig.graph.dismantle() {
        numbers.push((device.downcast::<Marked>().ok().unwrap().number, node.0));
    }
    numbers.sort();
    assert_eq!(numbers, [(1, 1), (2, 2), (3, 1), (4, 2)]);
    assert_eq!(log.lock().unwrap().iter().filter(|(_, what)| *what == "stops").count(), 4);
}

#[test]
fn devices_that_never_left_the_remote_come_back_when_the_graph_is_gone() {
    let log = Log::default();
    let mut rig = Rig::of(&layout(&[1], &[]), vec![]);
    // More than the queue holds, so that some of them wait in the remote.
    (0..2000).for_each(|number| rig.remote.put(NodeId(1), Marked::new(number, 1.0, &log)));
    let number = |device: Box<dyn NodeDevice>| device.downcast::<Marked>().ok().unwrap().number;
    let mut numbers: Vec<u32> = rig.graph.dismantle().into_iter().map(|(_, device)| number(device)).collect();
    // And one that is sent when it is too late.
    rig.remote.put(NodeId(1), Marked::new(2000, 1.0, &log));
    while let Some(Message::Device { device, .. }) = rig.remote.receive() {
        numbers.push(number(device));
    }
    // Also when nothing else waits any more.
    rig.remote.put(NodeId(1), Marked::new(2001, 1.0, &log));
    while let Some(Message::Device { device, .. }) = rig.remote.receive() {
        numbers.push(number(device));
    }
    assert_eq!(numbers, (0..2002).collect::<Vec<_>>());
    assert_eq!(log.lock().unwrap().len(), 2002, "all of them stopped");
    assert_eq!(rig.remote.pending(), 0);
}
