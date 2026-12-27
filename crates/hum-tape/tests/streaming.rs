//! Files read from disk while they play.

mod common;

use common::*;
use hum_tape::{open, open_raw, streams, Clip, Encoding, MemorySound, PcmLayout, Reading, Sound, Streamer, STREAM_FROM_SECONDS};
use sample_kit::loader;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FRAMES: usize = 300_000;

/// A file of noise with whole numbers of 16 bits in two channels.
fn noise_file(name: &str, frames: usize) -> PathBuf {
    let mut noise = Noise(5);
    let data: Vec<u8> = (0..frames * 4).map(|_| noise.next() as u8).collect();
    file(name, &wav(1, 16, 2, 48_000, &data))
}

fn in_memory(path: &std::path::Path) -> Arc<dyn Sound> {
    Arc::new(MemorySound::new(Arc::new(loader::load(path).unwrap())))
}

/// Waits until the reader has done all it was asked for.
fn settle(streamer: &Streamer) {
    let start = Instant::now();
    while streamer.pending() > 0 {
        assert!(start.elapsed() < Duration::from_secs(20), "the reader is stuck");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn clips(sound: &Arc<dyn Sound>) -> Vec<Clip> {
    vec![
        Clip { offset: 1.0, ..Clip::new(0.5, 6.0, sound.clone()) },
        Clip { reverse: true, pitch: 3.0, gain: 0.5, ..Clip::new(1.0, 4.0, sound.clone()) },
        Clip { offset: 3.0, pitch: -5.0, fade_in: 0.2, fade_out: 0.3, ..Clip::new(3.3, 4.0, sound.clone()) },
        // Its sound is over before it is.
        Clip { offset: 5.0, ..Clip::new(2.0, 4.0, sound.clone()) },
    ]
}

#[test]
fn a_streamed_file_reads_the_same_as_a_decoded_one_in_every_format() {
    let streamer = Streamer::new(1 << 20).unwrap();
    let mut noise = Noise(11);
    for (tag, bits, channels) in [(1, 8, 1), (1, 16, 2), (1, 24, 2), (1, 24, 1), (1, 32, 2), (3, 32, 2)] {
        let samples = 20_000 * usize::from(channels);
        let data: Vec<u8> = match tag {
            3 => (0..samples).flat_map(|_| noise.sample().to_le_bytes()).collect(),
            _ => (0..samples * usize::from(bits) / 8).map(|_| noise.next() as u8).collect(),
        };
        let path = file(&format!("format-{tag}-{bits}-{channels}.wav"), &wav(tag, bits, channels, 44_100, &data));
        let streamed = streamer.open_wav(&path).unwrap().unwrap();
        let decoded = loader::load(&path).unwrap();
        assert_eq!((streamed.frames(), streamed.sample_rate()), (20_000, 44_100.0));
        assert_eq!(streamed.channels(), decoded.channels().len());
        let mut out = vec![vec![9.0; 20_000]; streamed.channels()];
        let mut slices: Vec<&mut [f32]> = out.iter_mut().map(Vec::as_mut_slice).collect();
        assert_eq!(streamed.read(0, &mut slices, Reading::Waiting), 0);
        assert!(out == decoded.channels(), "{bits} bits, {channels} channels");
    }
}

#[test]
fn a_render_that_waits_is_exact_and_misses_nothing() {
    let path = noise_file("waiting.wav", FRAMES);
    let streamer = Streamer::new(1 << 20).unwrap();
    let render = |sound: Arc<dyn Sound>, reading, block| {
        let mut player = Player::new(reading);
        player.handle.set_clips(clips(&sound));
        player.change(Change::Play(0.0));
        player.until(200_000, block, &[(50_000, Change::Play(4.0))]);
        assert_eq!(player.handle.missed_frames(), 0);
        (std::mem::take(&mut player.left), std::mem::take(&mut player.right))
    };
    let expected = render(in_memory(&path), Reading::Live, 512);
    assert!(expected.0.iter().any(|x| x.abs() > 0.5));
    let streamed: Arc<dyn Sound> = Arc::new(streamer.open_wav(&path).unwrap().unwrap());
    assert!(render(streamed.clone(), Reading::Waiting, 512) == expected);
    assert!(render(streamed, Reading::Waiting, 777) == expected);
}

#[test]
fn a_file_played_live_is_exact_when_the_reader_has_time() {
    let path = noise_file("live.wav", FRAMES);
    // The file does not fit into the memory of the streamer: blocks have to be used again.
    let streamer = Streamer::new(2 << 20).unwrap();
    let play = |sound: Arc<dyn Sound>| {
        let mut player = Player::new(Reading::Live);
        player.handle.set_clips(clips(&sound));
        // While the song stands, what lies ahead is read.
        for _ in 0..3 {
            player.until(player.left.len() + 1000, 500, &[]);
            settle(&streamer);
        }
        player.change(Change::Play(0.0));
        while player.left.len() < 250_000 {
            player.block(500, &[]);
            settle(&streamer);
            // Blocks can be used again once they have been of no use for a while.
            std::thread::sleep(Duration::from_millis(1));
        }
        (player.handle.missed_frames(), std::mem::take(&mut player.left), std::mem::take(&mut player.right))
    };
    let expected = play(in_memory(&path));
    let streamed = play(Arc::new(streamer.open_wav(&path).unwrap().unwrap()));
    assert_eq!(streamed.0, 0, "frames were missed");
    assert!(streamed == expected);
}

#[test]
fn what_is_late_is_silent_and_counted_and_comes_in_softly() {
    let data: Vec<u8> = sine(100.0, SR, FRAMES).iter().flat_map(|x| x.to_le_bytes()).collect();
    let path = file("late.wav", &wav(3, 32, 1, 48_000, &data));
    let streamer = Streamer::new(4 << 20).unwrap();
    let sound: Arc<dyn Sound> = Arc::new(streamer.open_wav(&path).unwrap().unwrap());
    let mut player = Player::new(Reading::Live);
    player.handle.set_clips(vec![Clip::new(0.0, 100.0, sound)]);
    player.change(Change::Play(0.0));
    player.block(1000, &[]);
    // Nobody could know that this was coming.
    assert!(player.left.iter().all(|x| *x == 0.0));
    assert_eq!(player.handle.missed_frames(), 1000);
    settle(&streamer);
    // No settling here: at this speed the reader falls behind now and then, and must not be heard doing so.
    player.until(20_000, 500, &[]);
    settle(&streamer);
    while player.left.len() < 60_000 {
        player.block(500, &[]);
        settle(&streamer);
    }
    assert!(steepest(&player.left) < 0.0132 + 1.0 / 230.0, "{}", steepest(&player.left));
    let expected = sine(100.0, SR, 60_000);
    assert_eq!(player.left[50_000..], expected[50_000..], "in the end it is where it would have been");
}

#[test]
fn a_sound_that_runs_dry_fades_out_before() {
    let data: Vec<u8> = (0..FRAMES).flat_map(|_| 1.0f32.to_le_bytes()).collect();
    let path = file("dry.wav", &wav(3, 32, 1, 48_000, &data));
    let streamer = Streamer::new(4 << 20).unwrap();
    let sound = streamer.open_wav(&path).unwrap().unwrap();
    sound.want(0..8192, true);
    settle(&streamer);
    assert!(sound.ready(-100..8192) && !sound.ready(8191..8193));
    /// Passes reads on but no wishes: what is there is all there will be.
    struct Dry(hum_tape::StreamedSound);
    impl Sound for Dry {
        fn channels(&self) -> usize {
            self.0.channels()
        }
        fn frames(&self) -> i64 {
            self.0.frames()
        }
        fn sample_rate(&self) -> f64 {
            self.0.sample_rate()
        }
        fn read(&self, from: i64, out: &mut [&mut [f32]], reading: Reading) -> usize {
            self.0.read(from, out, reading)
        }
        fn ready(&self, frames: Range<i64>) -> bool {
            self.0.ready(frames)
        }
    }
    let mut player = Player::playing(vec![Clip::new(0.0, 100.0, Arc::new(Dry(sound)))], 120.0);
    player.until(12_000, 512, &[]);
    assert!(player.left[..7800].iter().all(|x| *x == 1.0));
    assert!(player.left[8192..].iter().all(|x| *x == 0.0));
    assert!(steepest(&player.left) < 1.0 / 230.0, "{}", steepest(&player.left));
    let missed = player.handle.missed_frames() as usize;
    assert!((12_000 - 8192..12_000 - 7800).contains(&missed), "{missed}");
}

/// Has no sound, but remembers which frames were wanted: urgently, and in all.
#[derive(Default)]
struct Spy(Mutex<[Vec<Range<i64>>; 2]>);

impl Spy {
    fn wanted(&self, frame: i64) -> (bool, bool) {
        let [urgent, all] = &*self.0.lock().unwrap();
        let in_any = |ranges: &[Range<i64>]| ranges.iter().any(|range| range.contains(&frame));
        (in_any(urgent), in_any(all))
    }
}

impl Sound for Spy {
    fn channels(&self) -> usize {
        1
    }
    fn frames(&self) -> i64 {
        10_000_000
    }
    fn sample_rate(&self) -> f64 {
        SR
    }
    fn read(&self, _: i64, out: &mut [&mut [f32]], _: Reading) -> usize {
        out[0].fill(0.0);
        0
    }
    fn want(&self, frames: Range<i64>, urgent: bool) {
        let mut wanted = self.0.lock().unwrap();
        if urgent {
            wanted[0].push(frames.clone());
        }
        wanted[1].push(frames);
    }
}

#[test]
fn what_is_near_is_wanted_first_and_what_is_far_not_yet() {
    let (now, soon, never) = ((true, true), (false, true), (false, false));
    let watch = |stand: f64, playing: bool, loop_range| {
        let spy = Arc::new(Spy::default());
        let mut player = Player::new(Reading::Live);
        // A beat is 24000 frames. The second clip plays from another place.
        let second = Clip { offset: 100.0, ..Clip::new(42.0, 10.0, spy.clone()) };
        player.handle.set_clips(vec![Clip::new(0.0, 40.0, spy.clone()), second]);
        player.loop_range = loop_range;
        player.change(Change::Play(stand));
        if !playing {
            player.change(Change::Stop);
        }
        player.until(5000, 500, &[]);
        spy
    };
    for playing in [false, true] {
        let spy = watch(10.0, playing, None);
        assert_eq!([241_000, 250_000, 320_000, 400_000, 0].map(|frame| spy.wanted(frame)), [now, now, soon, never, never]);
        // The first clip ends in half a beat, the second begins two and a half beats from here.
        let spy = watch(39.5, playing, None);
        assert_eq!([950_000, 980_000, 4_800_000, 4_900_000].map(|frame| spy.wanted(frame)), [now, never, soon, never]);
    }
    // While a loop plays, its start is kept ready.
    let spy = watch(30.0, true, Some((2.0, 31.0)));
    assert_eq!([47_990, 48_000, 721_000].map(|frame| spy.wanted(frame)), [never, now, now]);
}

#[test]
fn files_that_are_missing_or_cut_short_are_silent_there() {
    let streamer = Streamer::new(1 << 20).unwrap();
    assert!(open(std::path::Path::new("/nowhere/at-all.wav"), &streamer).is_err());

    // The header promises more than there is, and then the file is cut while it is open.
    let mut bytes = std::fs::read(noise_file("short.wav", 50_000)).unwrap();
    bytes.truncate(bytes.len() / 2);
    let path = file("short.wav", &bytes);
    let sound = streamer.open_wav(&path).unwrap().unwrap();
    assert!((24_000..=25_000).contains(&sound.frames()));
    std::fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(40_000).unwrap();
    let sound: Arc<dyn Sound> = Arc::new(sound);
    for reading in [Reading::Waiting, Reading::Live] {
        let mut player = Player::new(reading);
        let clip = Clip::new(0.0, 4.0, sound.clone());
        player.handle.set_clips(vec![clip.clone(), Clip { pitch: 1.0, ..clip }]);
        for _ in 0..5 {
            player.block(500, &[]);
            settle(&streamer);
        }
        player.change(Change::Play(0.0));
        player.until(40_000, 512, &[]);
        assert!(player.left[3000..12_000].iter().any(|x| *x != 0.0));
        assert!(player.left[15_000..].iter().all(|x| *x == 0.0));
        assert!(player.handle.missed_frames() > 10_000);
    }
}

#[test]
fn headers_that_make_no_sense_are_refused_without_a_panic() {
    let streamer = Streamer::new(1 << 20).unwrap();
    let good = wav(1, 16, 2, 48_000, &[1; 400]);
    let opened = |bytes: &[u8]| streamer.open_wav(&file("odd.wav", bytes)).unwrap();
    assert_eq!(opened(&good).unwrap().frames(), 100);
    for cut in 0..good.len() {
        let _ = opened(&good[..cut]);
    }
    let mut noise = Noise(3);
    for _ in 0..2000 {
        let mut bytes = good.clone();
        for _ in 0..3 {
            let at = noise.next() as usize % 60;
            bytes[at] = noise.next() as u8;
        }
        if let Some(sound) = opened(&bytes) {
            assert!(sound.frames() <= 400);
        }
    }
    assert!(opened(b"no sound, just words").is_none());
}

#[test]
fn a_recording_longer_than_the_old_header_can_say_is_read_to_its_end() {
    let data = [7u8; 4000];
    let plain = wav(1, 16, 2, 48_000, &data);
    let mut long = b"RF64\xff\xff\xff\xffWAVEds64\x1c\0\0\0".to_vec();
    long.extend(0u64.to_le_bytes());
    long.extend(4000u64.to_le_bytes());
    long.extend([0; 12]);
    let data_at = plain.len() - 4000;
    long.extend(&plain[12..data_at - 4]);
    long.extend([0xff; 4]);
    long.extend(data);
    long.extend(b"LIST\x04\0\0\0rest");
    let streamer = Streamer::new(1 << 20).unwrap();
    assert_eq!(streamer.open_wav(&file("long.wav", &long)).unwrap().unwrap().frames(), 1000);
}

#[test]
fn the_length_decides_how_a_file_is_held() {
    assert!(!streams(STREAM_FROM_SECONDS - 0.01) && streams(STREAM_FROM_SECONDS));
    let streamer = Streamer::new(1 << 20).unwrap();
    // Only a streamed sound has frames that are not ready.
    for (seconds, streamed) in [(29, false), (31, true)] {
        let bytes: Vec<u8> = (0..seconds * 1000).map(|i| i as u8).collect();
        let path = file(&format!("length-{seconds}.wav"), &wav(1, 8, 1, 1000, &bytes));
        let sound = open(&path, &streamer).unwrap();
        assert_eq!((sound.frames(), sound.ready(0..10)), (seconds * 1000, !streamed));
        // Any file at all can be taken for a sound.
        let layout = PcmLayout { encoding: Encoding::S8, channels: 1, sample_rate: 1000.0, start: 0, frames: u64::MAX };
        let raw = open_raw(&path, layout, &streamer).unwrap();
        assert_eq!((raw.frames() > seconds * 1000, raw.ready(0..10)), (true, !streamed));
        let mut out = [0.0; 4];
        assert_eq!(raw.read(0, &mut [&mut out], Reading::Waiting), 0);
        assert_eq!(out, [b'R', b'I', b'F', b'F'].map(|byte| f32::from(byte) / 128.0));
    }
}
