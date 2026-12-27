//! From files to sound: audio files, and any other file.
#![cfg(feature = "decode")]

mod common;

use common::*;
use layers_engine::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A file that is gone after the test.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str, bytes: &[u8]) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("layers-files-{}-{n}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        Self(path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A mono 16-bit WAV file.
fn wav(samples: &[i16], rate: u32) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut b = b"RIFF".to_vec();
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend([1, 0, 1, 0]);
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend([2, 0, 16, 0]);
    b.extend(b"data");
    b.extend(data.to_le_bytes());
    samples.iter().for_each(|s| b.extend(s.to_le_bytes()));
    b
}

#[test]
fn an_audio_file_is_decoded_and_anything_else_is_read_as_bytes() {
    let audio = Temp::new("a.wav", &wav(&[0, 16_384, -16_384, 8192], 22_050));
    let loaded = load::load(&Source::file(&audio.0)).unwrap().unwrap();
    assert!(loaded.raw.is_none() && loaded.data.sample_rate() == 22_050.0);
    assert_eq!(loaded.data.channels()[0], [0.0, 0.5, -0.5, 0.25]);
    // Text, a program and bytes at random, whatever they are called.
    let mut seed = 7u32;
    let noise: Vec<u8> = std::iter::repeat_with(|| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    })
    .take(20_000)
    .collect();
    let program = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    for (name, bytes) in [("b.txt", &b"to be or not to be, that is a sample"[..]), ("c.exe", &program[..100_000]), ("d.wav", &noise), ("e", &noise)] {
        let file = Temp::new(name, bytes);
        let loaded = load::load(&Source::file(&file.0)).unwrap().unwrap();
        assert_eq!(loaded.raw, Some(RawFormat::default()), "{name}");
        assert_eq!(loaded.data.frames(), bytes.len(), "{name}: a frame for every byte");
    }
}

#[test]
fn a_raw_format_is_used_even_for_an_audio_file() {
    let file = Temp::new("a.wav", &wav(&[256, 512], 22_050));
    let raw = RawFormat { sixteen_bit: true, skip: 44, center: false, rate: 11_025, ..RawFormat::default() };
    let loaded = load::load(&Source::File { path: file.0.clone(), raw: Some(raw) }).unwrap().unwrap();
    assert_eq!((loaded.data.channels()[0].as_slice(), loaded.data.sample_rate()), (&[1.0 / 128.0, 1.0 / 64.0][..], 11_025.0));
}

#[test]
fn what_cannot_be_loaded_says_why_and_leaves_the_other_layers_alone() {
    let empty = Temp::new("empty.txt", b"");
    let text = Temp::new("text.txt", &b"some words of noise ".repeat(500));
    let layers = vec![Layer::file("/no/such/file.wav"), Layer::file(&empty.0), Layer::file(&text.0), Layer::default()];
    let state = State::new(Instrument { layers, ..Instrument::default() });
    let (program, failed) = load::build(state.instrument.clone());
    assert_eq!(failed.iter().map(|f| f.0).collect::<Vec<_>>(), [0, 1]);
    assert!(failed[0].1.contains("cannot read file") && failed[1].1.contains("nothing in this file"), "{failed:?}");
    let mut rig = Rig::with(state, program.samples);
    assert!(peak(&rig.left(4800, &[(0, Do::On(60, 1.0))])) > 0.1, "text makes noise");
}

#[test]
fn a_loop_cut_into_sixteen_by_the_helper_plays_its_slices_from_c3_up() {
    let samples: Vec<i16> = (0..16_000).map(|i| (i / 1000) as i16 * 1000 + 1000).collect();
    let file = Temp::new("loop.wav", &wav(&samples, 48_000));
    let frames = load::load(&Source::file(&file.0)).unwrap().unwrap().data.frames();
    let instrument = Instrument::sliced(&file.0, &sample_kit::slice::grid(frames, 16), 36);
    let state = State::from_json(&State::new(instrument).with("new_note_scope", 1.0).to_json()).unwrap();
    let (program, failed) = load::build(state.instrument.clone());
    assert!(failed.is_empty());
    let mut rig = Rig::with(state, program.samples);
    let events: Vec<_> = [36, 51, 40, 43].into_iter().enumerate().map(|(i, key)| (i * 800, Do::On(key, 1.0))).collect();
    let out = rig.left(3200, &events);
    let heard: Vec<i32> = (0..4).map(|i| (out[i * 800 + 500] * 32_768.0 / 1000.0).round() as i32 - 1).collect();
    assert_eq!(heard, [0, 15, 4, 7], "one at a time, each slice on its key");
}
