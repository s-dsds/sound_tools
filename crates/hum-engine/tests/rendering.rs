//! Songs with plugins of ours, played into memory and files.

mod common;

use common::*;
use hum_link::{Link, Point, Render};
use hum_song::{Builder, Song, TrackSpec};
use std::sync::Arc;

/// Two instruments of ours, one of them through an echo.
fn small_song(engine: &mut hum_engine::Engine) -> Arc<Song> {
    let mut b = Builder::new("Small", 140.0);
    let growl = add(engine, &mut b, "com.dsds.growl", "Growl");
    let roots = add(engine, &mut b, "com.dsds.roots", "Roots");
    let echo = add(engine, &mut b, "com.dsds.dubwise", "Dubwise");
    b.through(growl, echo);
    let (first, second) = (b.instrument(growl), b.instrument(roots));
    let tracks = [TrackSpec::notes("Growl", first, 1), TrackSpec::notes("Roots", second, 1)];
    let pattern = b.pattern("A", 16, &tracks, "00: C-3 .. 7F | C-2 .. 60 \n 04: === | .. \n 08: G-3 | === \n 0C: === | G-2");
    b.play(pattern, 0.0);
    Arc::new(b.build())
}

#[test]
fn a_song_of_real_plugins_is_heard_and_sounds_the_same_twice() {
    let mut engine = engine();
    let song = small_song(&mut engine);
    let what = Render { tail: 0.5, ..everything(&song) };
    let first = render(&mut engine, &what);
    assert_eq!(first.frames, (4.0f64 * 60.0 / 140.0 * 48_000.0).ceil() as u64 + 24_000);
    assert!(first.peak > 0.01, "peak {}", first.peak);
    assert!((-60.0..0.0).contains(&first.loudness), "loudness {}", first.loudness);
    assert_eq!(news(&mut engine), []);
    let again = hear(&mut engine, &what);
    let sound = first.sound.unwrap();
    assert_same(&[sound.channels()[0].clone(), sound.channels()[1].clone()], &again);
}

#[test]
fn real_plugins_sound_the_same_live_in_blocks_of_any_length_as_in_a_render() {
    let mut engine = engine();
    let song = small_song(&mut engine);
    let rendered = hear(&mut engine, &everything(&song));
    let frames = rendered[0].len();
    for blocks in [&[512][..], &[64], &[1, 300, 77, 2048]] {
        // Another engine each time: an echo remembers what it heard.
        let mut live = common::engine();
        live.set_song(&song);
        live.play(hum_link::Play::Song { from: 0.0 });
        let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
        let (mut at, mut blocks) = (0, blocks.iter().cycle());
        while at < frames {
            let end = (at + blocks.next().unwrap()).min(frames);
            live.pull(&mut left[at..end], &mut right[at..end]);
            at = end;
        }
        assert_same(&[left, right], &rendered);
    }
}

#[test]
fn a_rendered_file_holds_what_was_heard() {
    let folder = Folder::new();
    let mut engine = engine();
    let song = small_song(&mut engine);
    for bits in [16, 24, 32] {
        let file = folder.file(&format!("song-{bits}.wav"));
        let rendered = render(&mut engine, &Render { file: Some(file.clone()), bits, ..everything(&song) });
        let read = sample_kit::loader::load(&file).unwrap();
        let sound = rendered.sound.unwrap();
        assert_eq!((read.frames() as u64, read.sample_rate(), read.channels().len()), (rendered.frames, 48_000.0, 2));
        let exact = 0.5f32.powi(i32::from(bits.min(25)) - 1) * 1.01;
        for (read, heard) in read.channels().iter().flatten().zip(sound.channels().iter().flatten()) {
            assert!((read - heard.clamp(-1.0, 1.0)).abs() <= exact, "{bits} bits: {read} instead of {heard}");
        }
    }
}

#[test]
fn a_render_that_is_given_up_leaves_no_file() {
    let folder = Folder::new();
    let mut engine = engine();
    let song = small_song(&mut engine);
    let what = Render { file: Some(folder.file("no.wav")), ..everything(&song) };
    assert!(engine.render(&what, &mut |_| false).is_err());
    let mut calls = 0;
    let after_some = &mut |share: f32| {
        calls += 1;
        assert!((0.0..=1.0).contains(&share));
        calls < 3
    };
    assert!(engine.render(&Render { to: 400.0, ..what.clone() }, after_some).is_err());
    assert_eq!(calls, 3);
    assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 0);
}

#[test]
fn a_render_of_nothing_is_refused_with_a_reason() {
    let mut engine = engine();
    let song = small_song(&mut engine);
    let all = everything(&song);
    let refused = [
        Render { to: 0.0, ..all.clone() },
        Render { from: f64::NAN, ..all.clone() },
        Render { bits: 12, ..all.clone() },
        Render { sample_rate: 0, ..all.clone() },
        Render { pattern: Some(hum_song::PatternId(999)), ..all.clone() },
        Render { point: Point::Cable(hum_song::CableId(999)), ..all.clone() },
        Render { point: Point::Machine { machine: hum_song::MachineId(999), port: 0 }, ..all.clone() },
        Render { point: Point::Machine { machine: hum_song::MachineId(1), port: 9 }, ..all.clone() },
    ];
    for what in refused {
        let why = engine.render(&what, &mut |_| true).err().unwrap();
        assert!(why.len() > 10, "{why}");
    }
}
