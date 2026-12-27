//! The engine with a sound card. No other than ALSA's `null` is ever opened here: it plays nothing, and takes blocks as fast
//! as they come.

mod common;

use common::*;
use hum_engine::Engine;
use hum_link::{Happened, Link, Output, Play, Point, Status};
use hum_song::{Builder, MachineId, ParamTarget, PatternId, TrackSpec, MASTER_TEMPO};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Calls [`Link::happened`] as a program does until the status is as it should be.
#[track_caller]
fn wait(engine: &mut Engine, what: &str, done: impl Fn(&Status) -> bool) -> Vec<Happened> {
    let end = Instant::now() + Duration::from_secs(60);
    let mut heard = Vec::new();
    while !done(&engine.status()) {
        assert!(Instant::now() < end, "still waiting for {what}: {:?}", engine.status());
        std::thread::sleep(Duration::from_millis(1));
        engine.happened(&mut heard);
    }
    heard
}

fn open(engine: &mut Engine, rate: u32) {
    engine.open_output("null", rate, 256).expect("the ALSA device `null` is needed for this test and did not open");
}

/// A gate that holds a note for the whole of a pattern of four beats, eight times.
fn gate_song(engine: &mut Engine) -> (Builder, MachineId, PatternId) {
    let mut b = Builder::new("Card", 120.0);
    let gate = add_gate(engine, &mut b, "Gate");
    let number = b.instrument(gate);
    let pattern = b.pattern("A", 16, &[TrackSpec::notes("Gate", number, 1)], "00: C-4 .. 7F");
    (0..8).for_each(|n| _ = b.play(pattern, 4.0 * f64::from(n)));
    (b, gate, pattern)
}

#[test]
fn the_transport_does_what_it_is_told_and_the_status_says_so_at_once() {
    let mut engine = engine();
    assert!(engine.outputs().iter().any(|(name, _)| name == "null"), "{:?}", engine.outputs());
    let (b, _, pattern) = gate_song(&mut engine);
    engine.set_song(&Arc::new(b.build()));
    let before = engine.status();
    assert_eq!((before.running, before.playing, before.beat, before.tempo), (false, false, 0.0, 120.0));
    open(&mut engine, RATE);
    assert!(engine.status().running && !engine.status().playing);
    engine.play(Play::Song { from: 4.0 });
    let status = engine.status();
    assert!(status.playing && status.beat >= 4.0, "{status:?}");
    wait(&mut engine, "the song to go on", |status| status.beat > 6.0);
    assert!(engine.level(Point::Master).0 > 0.05);
    engine.stop();
    assert!(!engine.status().playing);
    engine.seek(2.5);
    assert_eq!(engine.status().beat, 2.5);
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!((engine.status().playing, engine.status().beat), (false, 2.5));
    engine.play(Play::Pattern { pattern, from_row: 4, looped: true });
    assert!(engine.status().playing && engine.status().pattern.is_some_and(|(id, _)| id == pattern));
    wait(&mut engine, "the pattern to come round", |status| status.pattern.is_some_and(|(_, row)| row < 4.0));
    wait(&mut engine, "the pattern to go on", |status| status.pattern.is_some_and(|(_, row)| row > 8.0));
    engine.stop();
    let status = engine.status();
    assert_eq!((status.playing, status.beat, status.pattern), (false, 2.5, None));
    // Once: it stops by itself, and the song is where it was.
    engine.play(Play::Pattern { pattern, from_row: 0, looped: false });
    wait(&mut engine, "the pattern's end", |status| !status.playing);
    assert_eq!((engine.status().beat, engine.status().pattern), (2.5, None));
    assert!(engine.status().load > 0.0);
    engine.open_output("", RATE, 256).unwrap();
    assert!(!engine.status().running && engine.status().beat == 2.5);
}

#[test]
fn a_card_with_another_rate_gets_the_song_with_all_that_the_plugins_hold() {
    let mut engine = engine();
    let (b, gate, _) = gate_song(&mut engine);
    let mut song = b.build();
    engine.set_song(&Arc::new(song.clone()));
    // None of these is in the song yet: the program was not told, or did not ask.
    engine.load_sound(gate, 1).unwrap();
    let voice = ParamTarget { machine: gate, param: VOICE };
    engine.set_param(voice, 1.0);
    engine.watch(0, Some(Point::Master));
    engine.play(Play::Song { from: 3.0 });
    open(&mut engine, 44_100);
    assert_eq!(engine.status().sample_rate, 44_100);
    wait(&mut engine, "the song to go on", |status| status.playing && status.beat > 5.0);
    assert_eq!([engine.param_now(ParamTarget { machine: gate, param: GAIN }), engine.param_now(voice)], [Some(2.0), Some(1.0)]);
    let mut seen = Vec::new();
    engine.scope(0, &mut seen);
    assert!(!seen.is_empty());
    // An edit of something else leaves alone what the song does not know.
    song.set_param(ParamTarget { machine: song.master_id(), param: MASTER_TEMPO }, 121.0).unwrap();
    engine.set_song(&Arc::new(song.clone()));
    assert_eq!(engine.param_now(ParamTarget { machine: gate, param: GAIN }), Some(2.0));
    engine.capture(&mut song);
    assert_eq!(song.machine(gate).unwrap().param(GAIN).unwrap().value, 2.0);
    // And back, with the song playing on.
    open(&mut engine, RATE);
    let status = engine.status();
    assert!(status.running && status.playing && status.beat > 5.0 && status.sample_rate == RATE, "{status:?}");
    assert_eq!(engine.param_now(voice), Some(1.0));
}

#[test]
fn a_card_that_does_not_open_is_said_and_everything_else_works() {
    let mut engine = engine();
    let (b, gate, _) = gate_song(&mut engine);
    let song = Arc::new(b.build());
    engine.set_song(&song);
    open(&mut engine, RATE);
    engine.play(Play::Song { from: 0.0 });
    let why = engine.open_output("no-such-device", RATE, 256).unwrap_err();
    assert!(why.len() > 10, "{why}");
    assert_eq!(engine.output(), Output { trouble: Some(why), ..Output::default() });
    let status = engine.status();
    assert!(!status.running && !status.playing, "{status:?}");
    engine.set_param(ParamTarget { machine: gate, param: GAIN }, 0.25);
    assert_eq!(engine.param_now(ParamTarget { machine: gate, param: GAIN }), Some(0.25));
    assert!(peak(&hear(&mut engine, &everything(&song))[0]) > 0.05);
    open(&mut engine, RATE);
    assert!(engine.status().running);
    assert_eq!(engine.output(), Output { device: "null".into(), sample_rate: RATE, period_frames: 256, trouble: None });
}

#[test]
fn a_block_of_a_card_is_what_the_song_plays_and_a_single_channel_gets_the_middle() {
    let time = |frames| audio_io::BlockTime { position: 0, start_ns: 0, observed_ns: 0, frames, sample_rate: RATE };
    let mut sounds = [2, 1].map(|channels| {
        let mut engine = engine();
        let (mut b, gate, _) = gate_song(&mut engine);
        let cable = b.song.cables_out_of(gate).next().unwrap().id;
        b.song.set_cable_pan(cable, 0.5).unwrap();
        engine.set_song(&Arc::new(b.build()));
        engine.play(Play::Song { from: 0.0 });
        let mut playback = engine.hand_out().unwrap();
        let mut samples = vec![9.0; 1_000 * channels];
        playback.fill(&mut audio_io::Block::new(&mut samples, time(1_000)));
        engine.take_back(playback);
        samples
    });
    let both = std::mem::take(&mut sounds[0]);
    let (left, right) = both.split_at(1_000);
    assert!(peak(left) != peak(right) && peak(right) > 0.05, "{} {}", peak(left), peak(right));
    let middle: Vec<f32> = left.iter().zip(right).map(|(left, right)| 0.5 * (left + right)).collect();
    assert_eq!(sounds[1], middle);
}

#[test]
fn a_note_by_hand_sounds_at_the_next_block_and_is_reported_with_its_beat_while_the_song_plays() {
    let mut engine = engine();
    let mut b = Builder::new("Hand", 120.0);
    let gate = add_gate(&mut engine, &mut b, "Gate");
    let number = b.instrument(gate);
    engine.set_song(&Arc::new(b.build()));
    let go_on = |engine: &mut Engine, frames: usize| {
        let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
        assert!(engine.pull(&mut left, &mut right));
        left
    };
    // Heard, but not reported: there is nothing to record into.
    engine.note_on(number, 60, 0.5);
    assert_eq!(onsets(&go_on(&mut engine, 1_000)), [LATE]);
    engine.note_off(number, 60);
    go_on(&mut engine, 1_000);
    assert_eq!(news(&mut engine), []);
    engine.play(Play::Song { from: 1.0 });
    go_on(&mut engine, 6_000);
    engine.note_on(number, 64, 0.5);
    assert_eq!(onsets(&go_on(&mut engine, 12_000)), [LATE]);
    engine.note_off(number, 64);
    engine.note_on(9, 64, 1.0);
    go_on(&mut engine, 100);
    // A beat is 24000 frames.
    let expected = [
        Happened::NotePlayed { instrument: number, key: 64, velocity: 0.5, beat: 1.25 },
        Happened::NoteReleased { instrument: number, key: 64, beat: 1.75 },
    ];
    assert_eq!(news(&mut engine), expected);
    engine.note_on(number, 64, 0.5);
    go_on(&mut engine, 1_000);
    engine.hush();
    assert_eq!(go_on(&mut engine, 100)[LATE..], [0.0; 100 - LATE]);
    assert_eq!(news(&mut engine).len(), 2);
}

#[test]
fn the_status_says_how_far_the_song_is_ahead_of_what_is_heard() {
    let mut engine = engine();
    let (b, ..) = gate_song(&mut engine);
    engine.set_song(&Arc::new(b.build()));
    open(&mut engine, RATE);
    assert_eq!(engine.status().ahead, 0.0, "it stands still");
    engine.play(Play::Song { from: 4.0 });
    assert!(engine.status().ahead < 0.01, "nothing was heard yet: {:?}", engine.status());
    std::thread::sleep(Duration::from_millis(600));
    // Three blocks, and what the plugins hold back. A beat is 24000 frames.
    let frames = f64::from(3 * 256 + engine.latency());
    let ahead = engine.status().ahead;
    assert!((ahead - frames / 24_000.0).abs() < 1e-9, "{ahead}");
}

#[test]
fn an_engine_that_goes_while_it_plays_takes_its_thread_along() {
    for _ in 0..3 {
        let mut engine = engine();
        let (b, ..) = gate_song(&mut engine);
        engine.set_song(&Arc::new(b.build()));
        open(&mut engine, RATE);
        engine.play(Play::Song { from: 0.0 });
        wait(&mut engine, "the song to go on", |status| status.beat > 1.0);
        engine.note_on(1, 60, 1.0);
        drop(engine);
    }
}
