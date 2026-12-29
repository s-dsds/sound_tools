//! Sounds beside the song, sounds for the views, and recording.

mod common;

use common::*;
use hum_engine::Engine;
use hum_link::{Happened, Link, Play, Point};
use hum_song::{Builder, ParamTarget, SampleId, TrackSpec};
use sample_kit::sample::SampleData;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn go_on(engine: &mut Engine, frames: usize) -> [Vec<f32>; 2] {
    let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
    for (left, right) in left.chunks_mut(300).zip(right.chunks_mut(300)) {
        assert!(engine.pull(left, right));
    }
    [left, right]
}

/// Calls [`Link::happened`] as a program does until this much has been heard.
#[track_caller]
fn wait_for(engine: &mut Engine, count: usize) -> Vec<Happened> {
    let end = Instant::now() + Duration::from_secs(60);
    let mut heard = Vec::new();
    while heard.len() < count {
        assert!(Instant::now() < end, "only this happened: {heard:?}");
        std::thread::sleep(Duration::from_millis(1));
        engine.happened(&mut heard);
    }
    heard
}

#[test]
fn a_sound_is_heard_beside_the_song_and_another_one_or_a_stop_ends_it_without_a_click() {
    let mut engine = engine();
    let ramp: Vec<f32> = (0..2_000).map(|n| n as f32 / 2_000.0).collect();
    let sound = Arc::new(SampleData::new(vec![ramp.clone(), vec![0.25; 2_000]], f64::from(RATE)));
    engine.audition(sound.clone(), 100..600, false);
    let [left, right] = go_on(&mut engine, 1_000);
    assert_eq!((&left[..500], &left[500..]), (&ramp[100..600], &[0.0; 500][..]));
    assert_eq!((&right[..500], &right[500..]), (&[0.25; 500][..], &[0.0; 500][..]));
    engine.audition(sound.clone(), 0..700, true);
    assert_eq!(go_on(&mut engine, 1_400)[0][700..], ramp[..700]);
    engine.audition_stop();
    let [_, right] = go_on(&mut engine, 600);
    assert!(right.windows(2).all(|pair| (pair[0] - pair[1]).abs() < 0.01) && right[599] == 0.0 && right[10] > 0.2);
    // Nothing to hear is a stop.
    engine.audition(sound.clone(), 0..700, true);
    engine.audition(sound, 5_000..6_000, true);
    assert_eq!(go_on(&mut engine, 1_000)[1][500..], [0.0; 500]);
    assert_eq!(news(&mut engine), []);
}

#[test]
fn with_a_card_files_are_read_in_the_background_and_the_tape_plays_them_once_they_are_there() {
    let folder = Folder::new();
    write_wav(&folder.file("tone.wav"), &[vec![0.5; 96_000], vec![0.5; 96_000]], 48_000.0);
    let mut b = Builder::new("Sounds", 120.0);
    let lane = b.lane("Tape");
    let [tone, gone] = ["tone.wav", "gone.wav"].map(|file| b.sample(file, folder.file(file).to_str().unwrap(), 96_000));
    [tone, gone].iter().for_each(|sample| _ = b.audio(lane, *sample, 0.0));
    let song = Arc::new(b.build());
    let mut engine = engine();
    engine.open_output("null", RATE, 256).unwrap();
    engine.set_song(&song);
    assert!(engine.sound(tone).is_none() && engine.peaks(tone).is_none() && engine.sound(SampleId(999)).is_none());
    let heard = wait_for(&mut engine, 2);
    assert_eq!(heard[0], Happened::SampleReady(tone));
    assert!(matches!(&heard[1], Happened::SampleFailed { sample, why } if *sample == gone && why.contains("gone.wav")), "{heard:?}");
    let sound = engine.sound(tone).unwrap();
    assert_eq!((sound.frames(), engine.peaks(tone).unwrap().frames()), (96_000, 96_000));
    assert!(Arc::ptr_eq(&sound, &engine.sound(tone).unwrap()) && engine.sound(gone).is_none());
    let end = Instant::now() + Duration::from_secs(60);
    while engine.level(Point::Master).0 < 0.4 {
        assert!(Instant::now() < end, "the tape is silent");
        engine.play(Play::Song { from: 1.0 });
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(news(&mut engine), []);
    }
    // A song that has the sound no more lets go of it.
    engine.set_song(&Arc::new(Builder::new("Empty", 120.0).build()));
    assert!(engine.sound(tone).is_none());
}

#[test]
fn a_render_does_not_go_without_a_file_that_is_still_being_read() {
    let folder = Folder::new();
    write_wav(&folder.file("long.wav"), &[vec![0.5; 2_000_000]], 48_000.0);
    let mut b = Builder::new("Sounds", 120.0);
    let lane = b.lane("Tape");
    let sample = b.sample("Long", folder.file("long.wav").to_str().unwrap(), 2_000_000);
    b.audio(lane, sample, 0.0);
    let song = Arc::new(b.build());
    let mut engine = engine();
    engine.open_output("null", RATE, 256).unwrap();
    engine.set_song(&song);
    let what = hum_link::Render { to: 1.0, ..everything(&song) };
    assert!(peak(&hear(&mut engine, &what)[0]) > 0.3);
    assert_eq!(wait_for(&mut engine, 1), [Happened::SampleReady(sample)]);
}

#[test]
fn a_recording_holds_what_passed_the_point_from_the_beat_on_that_is_told() {
    let folder = Folder::new();
    let mut engine = engine();
    let mut b = Builder::new("Recorded", 120.0);
    let gate = add_gate(&mut engine, &mut b, "Gate");
    let number = b.instrument(gate);
    let pattern = b.pattern("A", 16, &[TrackSpec::notes("Gate", number, 1)], "00: C-4 .. 7F\n05: ===\n06: C-4 .. 40");
    b.play(pattern, 0.0);
    let song = b.build();
    let cable = song.cables_out_of(gate).next().unwrap().id;
    engine.set_song(&Arc::new(song));
    assert!(engine.record_stop().is_err());
    assert!(engine.record_start(Point::Machine { machine: gate, port: 9 }, &folder.file("no.wav")).is_err());
    assert!(engine.record_start(Point::Master, &folder.file("no/such/folder.wav")).is_err());
    engine.play(Play::Song { from: 0.5 });
    go_on(&mut engine, 6_000);
    let file = folder.file("take.wav");
    engine.record_start(cable.into(), &file).unwrap();
    assert!(engine.record_start(Point::Master, &file).is_err());
    let [left, right] = go_on(&mut engine, 30_000);
    assert!(engine.status().recording.is_some_and(|(point, _)| point == cable.into()));
    let recorded = engine.record_stop().unwrap();
    assert_eq!(engine.status().recording, None);
    // It begins as late as the sound is, which is then that of the beat.
    let late = engine.latency() as usize;
    assert_eq!((recorded.frames, recorded.sample_rate, recorded.started_at), (30_000 - late as u64, RATE, Some(0.75)));
    assert_eq!(recorded.file, file);
    let read = sample_kit::loader::load(&file).unwrap();
    assert_eq!((read.sample_rate(), read.frames()), (f64::from(RATE), 30_000 - late));
    assert_same(&[read.channels()[0].clone(), read.channels()[1].clone()], &[left[late..].to_vec(), right[late..].to_vec()]);
    // The first note is still held where the file begins. The sixth row is three rows after that.
    assert_eq!(onsets(&read.channels()[0]), [0, 3 * 6_000]);
    // By hand, while the song stands still.
    engine.stop();
    let level = ParamTarget { machine: gate, param: GAIN };
    engine.set_param(level, 1.0);
    engine.record_start(Point::Master, &file).unwrap();
    engine.note_on(number, 60, 1.0);
    go_on(&mut engine, 2_000);
    let recorded = engine.record_stop().unwrap();
    assert_eq!(recorded.started_at, None);
    assert!(peak(&sample_kit::loader::load(&file).unwrap().channels()[0]) > 0.05);
    assert_eq!(news(&mut engine).len(), 0);
}

#[test]
fn a_disk_that_is_full_ends_the_recording_and_that_is_said_once() {
    let mut engine = engine();
    engine.record_start(Point::Master, std::path::Path::new("/dev/full")).unwrap();
    go_on(&mut engine, 48_000);
    let heard = wait_for(&mut engine, 1);
    assert!(matches!(&heard[..], [Happened::Message(why)] if why.contains("/dev/full")), "{heard:?}");
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(news(&mut engine), []);
    assert!(engine.record_stop().is_err());
    assert_eq!(engine.status().recording, None);
}
