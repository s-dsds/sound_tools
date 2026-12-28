//! Opening any file at all: as audio, of any length and with its marks, or as raw sound.

use crate::loader::{self, LoadError};
use crate::marks::Marks;
use crate::raw::{self, RawFormat};
use crate::sample::SampleData;
use crate::wav;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// The names audio files that can be decoded go by.
const AUDIO: [&str; 11] = ["wav", "wave", "bwf", "aif", "aiff", "aifc", "flac", "mp3", "ogg", "oga", "mp2"];

/// A file as it was opened.
pub struct Opened {
    pub sample: SampleData,
    /// Loops, markers and root note (of WAV files; the others have none).
    pub marks: Marks,
    /// The file was no audio file and was read as raw bytes.
    pub raw: bool,
}

/// Opens an audio file of any length. `go_on` is asked every few thousand frames, with the frames so
/// far and the sample rate; once it refuses, what has been decoded is the result.
pub fn open_audio(path: &Path, go_on: &dyn Fn(usize, f64) -> bool) -> Result<Opened, LoadError> {
    loader::check_ordinary(path)?;
    let extension = path.extension().and_then(|e| e.to_str());
    let mut file = File::open(path).map_err(LoadError::Io)?;
    let marks = wav::read_marks(&mut file);
    let sample = if starts_with(path, b"fLaC") {
        // Its header may need a correction, which takes the bytes in memory.
        let mut bytes = std::fs::read(path).map_err(LoadError::Io)?;
        loader::repair_flac_stream_info(&mut bytes);
        loader::decode_source(Box::new(std::io::Cursor::new(bytes)), extension, f64::INFINITY, go_on)?
    } else {
        let file = File::open(path).map_err(LoadError::Io)?;
        loader::decode_source(Box::new(file), extension, f64::INFINITY, go_on)?
    };
    Ok(Opened { sample, marks, raw: false })
}

/// Opens any file: as audio if it is that, and otherwise as raw sound in the format `raw`. Fails only
/// if the file cannot be read or holds not even one frame.
pub fn open_any(path: &Path, raw: &RawFormat, go_on: &dyn Fn(usize, f64) -> bool) -> Result<Opened, LoadError> {
    loader::check_ordinary(path)?;
    if looks_like_audio(path) {
        match open_audio(path, go_on) {
            Err(LoadError::Io(e)) => return Err(LoadError::Io(e)),
            Err(_) => {}
            opened => return opened,
        }
    }
    let sample = raw::load(path, raw).map_err(LoadError::Io)?;
    if sample.frames() == 0 {
        return Err(LoadError::Empty);
    }
    Ok(Opened { sample, marks: Marks::default(), raw: true })
}

/// By its name or its first bytes. Asking the decoders alone is not enough: they search a long way
/// for something they know, and find an MP3 in many a program file.
fn looks_like_audio(path: &Path) -> bool {
    let named = path.extension().and_then(|e| e.to_str()).is_some_and(|e| AUDIO.contains(&e.to_ascii_lowercase().as_str()));
    named || [&b"RIFF"[..], b"FORM", b"fLaC", b"OggS", b"ID3"].iter().any(|start| starts_with(path, start))
}

fn starts_with(path: &Path, start: &[u8]) -> bool {
    let mut head = vec![0u8; start.len()];
    File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && head == start
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::{Loop, LoopKind, Marker};
    use crate::wav::WavFormat;

    fn yes(_: usize, _: f64) -> bool {
        true
    }

    fn marks() -> Marks {
        Marks {
            loops: vec![Loop { start: 100, end: 900, kind: LoopKind::PingPong }],
            markers: vec![Marker { frame: 0, name: "one".into() }, Marker { frame: 512, name: "two".into() }],
            root: 45.5,
        }
    }

    #[test]
    fn a_wav_written_and_opened_again_is_the_same_with_its_loop_and_markers() {
        let folder = crate::files::test_folder("open-wav");
        // Whole steps of 16 bit, which every format can hold.
        let wave = |k: i32| -> Vec<f32> { (0..10_001).map(|i| ((i * k) % 65_536 - 32_768) as f32 / 32_768.0).collect() };
        let channels = [wave(7919), wave(104_729 % 65_536)];
        for format in [WavFormat::Int16, WavFormat::Int24, WavFormat::Float32] {
            for (count, rate) in [(1, 8000.0), (2, 44_100.0), (2, 192_000.0)] {
                let path = folder.join(format!("{format:?}-{count}-{rate}.wav"));
                wav::write(&path, &channels[..count], rate, format, &marks(), &|_| true).unwrap();
                let opened = open_any(&path, &RawFormat::default(), &yes).unwrap();
                assert!(!opened.raw);
                assert_eq!(opened.sample.sample_rate(), rate);
                assert!(opened.sample.channels() == &channels[..count], "{format:?}, {count} channels at {rate}");
                assert_eq!(opened.marks, marks());
            }
        }
        // Floats are kept to the last bit, also above full scale.
        let path = folder.join("loud.wav");
        let loud = [vec![3.7f32, -1.0e-9, 0.123_456_79, -12.0]];
        wav::write(&path, &loud, 44_100.0, WavFormat::Float32, &Marks::default(), &|_| true).unwrap();
        assert_eq!(open_audio(&path, &yes).unwrap().sample.channels(), loud);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_wav_of_six_channels_is_read_and_its_first_two_kept() {
        let folder = crate::files::test_folder("open-six");
        for format in [WavFormat::Int16, WavFormat::Int24, WavFormat::Float32] {
            let path = folder.join("six.wav");
            let channels: Vec<Vec<f32>> = (0..6).map(|c| (0..300).map(|i| ((c * 300 + i) as f32) / 4096.0).collect()).collect();
            wav::write(&path, &channels, 48_000.0, format, &Marks::default(), &|_| true).unwrap();
            let opened = open_audio(&path, &yes).unwrap();
            assert_eq!(opened.sample.channels(), &channels[..2], "{format:?}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_device_a_pipe_and_a_folder_are_refused_and_a_link_to_a_file_is_followed() {
        let folder = crate::files::test_folder("open-odd");
        let (pipe, link, file) = (folder.join("pipe.wav"), folder.join("link.wav"), folder.join("file.wav"));
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        wav::write(&file, &[vec![0.5; 100]], 48_000.0, WavFormat::Int16, &Marks::default(), &|_| true).unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        // Beside this thread: whoever opens the pipe would wait for ever.
        let (say, said) = std::sync::mpsc::channel();
        for path in [Path::new("/dev/null").to_owned(), pipe, folder.clone()] {
            let say = say.clone();
            std::thread::spawn(move || {
                let raw = RawFormat::default();
                let all = [open_audio(&path, &yes).err(), open_any(&path, &raw, &yes).err(), loader::load(&path).err()];
                say.send(all.map(|error| error.map(|error| error.to_string()))).unwrap();
            });
        }
        for _ in 0..3 {
            let why = said.recv_timeout(std::time::Duration::from_secs(10)).expect("nothing waits");
            assert!(why.iter().all(|why| why.as_deref() == Some("cannot read file: this is no ordinary file")), "{why:?}");
        }
        assert_eq!(open_audio(&link, &yes).unwrap().sample.frames(), 100);
        let gone = open_audio(&folder.join("gone.wav"), &yes).err().unwrap().to_string();
        assert!(gone.contains("No such file"), "{gone}");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn any_other_file_is_opened_as_raw_sound() {
        let folder = crate::files::test_folder("open-raw");
        let text = folder.join("readme.txt");
        std::fs::write(&text, b"noise with love").unwrap();
        let opened = open_any(&text, &RawFormat::default(), &yes).unwrap();
        assert!(opened.raw);
        assert_eq!(opened.sample.frames(), 15);
        assert_eq!(opened.sample.channels()[0][0], f32::from(b'n') / 128.0);

        // A program with the start of an MP3 frame somewhere inside, and one that only claims to be a WAV.
        let mut program = vec![0x7f, b'E', b'L', b'F'];
        program.extend((0..20_000u32).map(|i| (i * i >> 3) as u8));
        program.splice(5000..5004, [0xff, 0xfb, 0x90, 0x00]);
        let path = folder.join("program");
        std::fs::write(&path, &program).unwrap();
        let opened = open_any(&path, &RawFormat::default(), &yes).unwrap();
        assert!(opened.raw && opened.sample.frames() == program.len());
        let path = folder.join("fake.WAV");
        std::fs::write(&path, &program).unwrap();
        assert!(open_any(&path, &RawFormat::default(), &yes).unwrap().raw);

        let path = folder.join("empty.bin");
        std::fs::write(&path, b"").unwrap();
        assert!(matches!(open_any(&path, &RawFormat::default(), &yes), Err(LoadError::Empty)));
        assert!(matches!(open_any(&folder.join("missing.wav"), &RawFormat::default(), &yes), Err(LoadError::Io(_))));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_recording_longer_than_the_plugins_accept_is_opened() {
        let folder = crate::files::test_folder("open-long");
        let path = folder.join("long.wav");
        // 31 minutes at a rate that keeps the test small.
        let frames = 31 * 60 * 1000;
        wav::write(&path, &[vec![0.25; frames]], 1000.0, WavFormat::Int16, &Marks::default(), &|_| true).unwrap();
        assert!(matches!(loader::load(&path), Err(LoadError::TooLong { .. })));
        assert_eq!(open_audio(&path, &yes).unwrap().sample.frames(), frames);
        let part = open_audio(&path, &|n, _| n < 5000).unwrap().sample.frames();
        assert!((5000..50_000).contains(&part));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
