//! Recorded sound on the timeline.

mod common;

use common::*;
use hum_link::{Happened, Link, Render};
use hum_song::{Builder, ClipContent};
use std::sync::Arc;

/// Frame n of the file is n / 48000, so that every sample says where it comes from.
fn ramp() -> Vec<Vec<f32>> {
    let ramp: Vec<f32> = (0..48_000).map(|n| n as f32 / 48_000.0).collect();
    vec![ramp.clone(), ramp]
}

#[test]
fn an_audio_clip_plays_its_file_from_its_beat_on_and_the_name_counts_from_the_songs_folder() {
    let folder = Folder::new();
    write_wav(&folder.file("ramp.wav"), &ramp(), 48_000.0);
    let mut b = Builder::new("Tape", 120.0);
    let lane = b.lane("Tape");
    let sample = b.sample("Ramp", "ramp.wav", 48_000);
    let clip = b.audio(lane, sample, 1.0);
    let song = Arc::new(b.song.clone());
    let mut engine = engine();
    engine.set_song_folder(Some(&folder.0));
    let [left, _] = hear(&mut engine, &everything(&song));
    // The clip fades in and out for a few milliseconds if the song says so; in the middle it is the file.
    assert_eq!(left[..24_000], [0.0; 24_000]);
    for frame in [2_000, 24_000, 40_000] {
        assert!((left[24_000 + frame] - frame as f32 / 48_000.0).abs() < 1e-4, "{} at {frame}", left[24_000 + frame]);
    }
    // From the middle of the clip.
    let [late, _] = hear(&mut engine, &Render { from: 2.0, ..everything(&song) });
    assert!((late[10_000] - left[58_000]).abs() < 1e-4, "{} instead of {}", late[10_000], left[58_000]);
    // A pattern alone is without the tapes.
    let pattern = b.pattern("A", 16, &[], "");
    let [alone, _] = hear(&mut engine, &of_pattern(&Arc::new(b.song.clone()), pattern));
    assert_eq!(peak(&alone), 0.0);
    // Edited: another gain.
    if let ClipContent::Audio(audio) = &mut b.song.clip_mut(clip).unwrap().content {
        audio.gain = 0.5;
    }
    let [quiet, _] = hear(&mut engine, &everything(&Arc::new(b.build())));
    assert!((quiet[48_000] - 0.5 * left[48_000]).abs() < 1e-4);
    assert_eq!(news(&mut engine), []);
}

#[test]
fn files_are_found_once_the_songs_folder_is_known_and_the_report_that_they_were_not_is_taken_back() {
    let folder = Folder::new();
    write_wav(&folder.file("ramp.wav"), &ramp(), 48_000.0);
    let mut b = Builder::new("Tape", 120.0);
    let lane = b.lane("Tape");
    let samples = ["ramp.wav", "gone.wav"].map(|file| b.sample(file, file, 48_000));
    samples.iter().for_each(|sample| _ = b.audio(lane, *sample, 0.0));
    let mut engine = engine();
    engine.set_song(&Arc::new(b.build()));
    engine.set_song_folder(Some(&folder.0));
    assert!(matches!(&news(&mut engine)[..], [Happened::SampleFailed { sample, .. }] if *sample == samples[1]));
    engine.play(hum_link::Play::Song { from: 0.0 });
    let (mut left, mut right) = (vec![0.0; 25_000], vec![0.0; 25_000]);
    engine.pull(&mut left, &mut right);
    assert!((left[24_000] - 0.5).abs() < 1e-3, "{}", left[24_000]);
}

#[test]
fn a_missing_file_is_silence_and_a_report_and_the_rest_plays() {
    let folder = Folder::new();
    write_wav(&folder.file("ramp.wav"), &ramp(), 48_000.0);
    std::fs::write(folder.file("broken.wav"), "no sound").unwrap();
    let mut b = Builder::new("Missing", 120.0);
    let lane = b.lane("Tape");
    let samples = ["gone.wav", "broken.wav", "ramp.wav"].map(|file| b.sample(file, folder.file(file).to_str().unwrap(), 48_000));
    samples.iter().for_each(|sample| _ = b.audio(lane, *sample, 0.0));
    let song = Arc::new(b.build());
    let mut engine = engine();
    let [left, _] = hear(&mut engine, &everything(&song));
    assert!((left[24_000] - 0.5).abs() < 1e-3);
    let failed: Vec<_> = news(&mut engine)
        .into_iter()
        .map(|happened| match happened {
            Happened::SampleFailed { sample, why } => (sample, why.contains(".wav")),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(failed, [(samples[0], true), (samples[1], true)]);
    engine.set_song(&song);
    assert_eq!(news(&mut engine).len(), 2);
    let mut kept = (*song).clone();
    engine.capture(&mut kept);
    assert_eq!(kept, *song);
    assert!(engine.sound(samples[0]).is_none() && engine.peaks(samples[1]).is_none());
    assert_eq!(engine.sound(samples[2]).unwrap().frames(), 48_000);
}

#[test]
fn a_sampler_has_its_files_when_a_render_begins() {
    let folder = Folder::new();
    // So long that it is not read in the time that a render takes to start.
    let file = folder.file("long.wav");
    let long: Vec<f32> = (0..4_000_000).map(|n| if n % 100 < 50 { 0.5 } else { -0.5 }).collect();
    write_wav(&file, &[long.clone(), long], 48_000.0);
    let mut doc = pads::doc::Document::empty();
    doc.pads[0].layers[0] = Some(pads::doc::LayerDoc::file(&file));
    let state = pads::core::Core::with_document(doc).save_state();
    let mut engine = engine();
    let mut b = Builder::new("Pads", 120.0);
    let pads = add(&mut engine, &mut b, "com.dsds.pads", "Pads");
    b.song.machine_mut(pads).unwrap().state = Some(hum_song::Blob::from_bytes(state));
    let number = b.instrument(pads);
    let pattern = b.pattern("A", 4, &[hum_song::TrackSpec::notes("Pads", number, 1)], "00: C-3 .. 7F");
    b.play(pattern, 0.0);
    let [left, _] = hear(&mut engine, &everything(&Arc::new(b.build())));
    assert!(peak(&left[..4_800]) > 0.01, "nothing is heard at the start");
    assert_eq!(news(&mut engine), []);
}
