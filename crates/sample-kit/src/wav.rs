//! WAV files: writing them, with loops and markers, and reading the loops and markers back.
//! The sound itself is read by the loader (feature `decode`).

use crate::marks::{Loop, LoopKind, Marker, Marks};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// How the samples are stored. 16 and 24 bit are clipped at full scale and rounded to the nearest
/// step; reduce the depth with a dither first if that is wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WavFormat {
    Int16,
    Int24,
    Float32,
}

impl WavFormat {
    pub fn bits(self) -> u16 {
        match self {
            Self::Int16 => 16,
            Self::Int24 => 24,
            Self::Float32 => 32,
        }
    }
}

const FRAMES_AT_ONCE: usize = 1 << 14;
/// Most marks read from a file: a broken count must not eat the memory.
const MAX_MARKS: usize = 1 << 16;
/// Largest `smpl`, `cue ` or `LIST` chunk looked at.
const MAX_CHUNK: u64 = 1 << 24;

/// Writes a WAV file. The file appears under its name only once it is complete, so an error or a
/// cancel leaves what was there. `go_on` is told the frames written so far; when it answers no,
/// the error is of kind `Interrupted`.
pub fn write(
    path: &Path,
    channels: &[Vec<f32>],
    sample_rate: f64,
    format: WavFormat,
    marks: &Marks,
    go_on: &dyn Fn(usize) -> bool,
) -> io::Result<()> {
    crate::files::replace(path, |file| {
        let mut out = BufWriter::with_capacity(1 << 18, file);
        write_to(&mut out, channels, sample_rate, format, marks, go_on)?;
        out.flush()
    })
}

/// The same into anything that takes bytes. All channels are written as long as the shortest.
pub fn write_to(
    out: &mut dyn Write,
    channels: &[Vec<f32>],
    sample_rate: f64,
    format: WavFormat,
    marks: &Marks,
    go_on: &dyn Fn(usize) -> bool,
) -> io::Result<()> {
    let invalid = |what: &str| io::Error::new(io::ErrorKind::InvalidInput, what.to_string());
    let count = u16::try_from(channels.len()).ok().filter(|&c| c > 0).ok_or_else(|| invalid("no channels, or too many"))?;
    let rate = sample_rate.round();
    if !(1.0..=f64::from(u32::MAX)).contains(&rate) {
        return Err(invalid("not a sample rate a WAV file can hold"));
    }
    let frames = channels.iter().map(Vec::len).min().unwrap_or(0);
    let bytes_each = usize::from(format.bits() / 8);
    let block = u16::try_from(usize::from(count) * bytes_each).map_err(|_| invalid("too many channels"))?;
    let data_len = frames as u64 * u64::from(block);

    let head = format_chunks(count, rate as u32, block, format, frames);
    let tail = mark_chunks(marks);
    let total = 4 + head.len() as u64 + 8 + data_len + (data_len & 1) + tail.len() as u64;
    let riff = u32::try_from(total).map_err(|_| invalid("the sound is too long for a WAV file (4 GB)"))?;

    out.write_all(b"RIFF")?;
    out.write_all(&riff.to_le_bytes())?;
    out.write_all(b"WAVE")?;
    out.write_all(&head)?;
    out.write_all(b"data")?;
    out.write_all(&(data_len as u32).to_le_bytes())?;
    let mut bytes = Vec::with_capacity(FRAMES_AT_ONCE.min(frames) * usize::from(block));
    let mut at = 0;
    while at < frames {
        let end = (at + FRAMES_AT_ONCE).min(frames);
        bytes.clear();
        for i in at..end {
            for channel in channels {
                push_sample(&mut bytes, channel[i], format);
            }
        }
        out.write_all(&bytes)?;
        at = end;
        if !go_on(at) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
    }
    if data_len & 1 == 1 {
        out.write_all(&[0])?;
    }
    out.write_all(&tail)
}

fn push_sample(bytes: &mut Vec<u8>, value: f32, format: WavFormat) {
    match format {
        WavFormat::Int16 => {
            let v = (f64::from(value) * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16;
            bytes.extend(v.to_le_bytes());
        }
        WavFormat::Int24 => {
            let v = (f64::from(value) * 8_388_608.0).round().clamp(-8_388_608.0, 8_388_607.0) as i32;
            bytes.extend(&v.to_le_bytes()[..3]);
        }
        WavFormat::Float32 => bytes.extend(value.to_le_bytes()),
    }
}

/// The `fmt ` chunk, and the `fact` chunk that goes with anything but integers.
fn format_chunks(count: u16, rate: u32, block: u16, format: WavFormat, frames: usize) -> Vec<u8> {
    let float = format == WavFormat::Float32;
    let tag: u16 = if float { 3 } else { 1 };
    // More than two channels need the extended header, which says which speakers they are.
    let extended = count > 2;
    let mut body = Vec::new();
    body.extend((if extended { 0xfffe } else { tag }).to_le_bytes());
    body.extend(count.to_le_bytes());
    body.extend(rate.to_le_bytes());
    body.extend(rate.wrapping_mul(u32::from(block)).to_le_bytes());
    body.extend(block.to_le_bytes());
    body.extend(format.bits().to_le_bytes());
    if extended {
        let speakers: u32 = if count <= 18 { (1 << count) - 1 } else { 0 };
        body.extend(22u16.to_le_bytes());
        body.extend(format.bits().to_le_bytes());
        body.extend(speakers.to_le_bytes());
        // The format tag again, as the first bytes of a fixed identifier.
        body.extend(tag.to_le_bytes());
        body.extend([0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]);
    } else if float {
        body.extend(0u16.to_le_bytes());
    }
    let mut out = chunk(b"fmt ", &body);
    if float {
        out.extend(chunk(b"fact", &(frames as u32).to_le_bytes()));
    }
    out
}

fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
    out
}

/// Loops and root note in a `smpl` chunk, markers in a `cue ` chunk with their names in a list.
fn mark_chunks(marks: &Marks) -> Vec<u8> {
    let mut out = Vec::new();
    let words = |v: &[u32]| v.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
    if !marks.loops.is_empty() || marks.root != 60.0 {
        let root = marks.root.clamp(0.0, 127.0);
        let fraction = (root.fract() * 4_294_967_296.0) as u32;
        let mut body = words(&[0, 0, 0, root as u32, fraction, 0, 0, marks.loops.len() as u32, 0]);
        for (i, l) in marks.loops.iter().enumerate() {
            let kind = match l.kind {
                LoopKind::Forward => 0,
                LoopKind::PingPong => 1,
                LoopKind::Backward => 2,
            };
            // The file names the last frame of the loop, not the one after it.
            body.extend(words(&[i as u32, kind, l.start as u32, l.end.saturating_sub(1) as u32, 0, 0]));
        }
        out.extend(chunk(b"smpl", &body));
    }
    if !marks.markers.is_empty() {
        let mut body = words(&[marks.markers.len() as u32]);
        let mut names = b"adtl".to_vec();
        for (i, m) in marks.markers.iter().enumerate() {
            let (id, frame) = (i as u32 + 1, m.frame as u32);
            body.extend(words(&[id, frame]));
            body.extend(b"data");
            body.extend(words(&[0, 0, frame]));
            if !m.name.is_empty() {
                let mut label = id.to_le_bytes().to_vec();
                label.extend(m.name.bytes().filter(|&b| b != 0));
                label.push(0);
                names.extend(chunk(b"labl", &label));
            }
        }
        out.extend(chunk(b"cue ", &body));
        if names.len() > 4 {
            out.extend(chunk(b"LIST", &names));
        }
    }
    out
}

/// The loops, markers and root note of a WAV file, wherever its chunks are. Anything that is not a
/// WAV file, or a broken one, just has fewer of them.
pub fn read_marks(source: &mut (impl Read + Seek)) -> Marks {
    let mut marks = Marks::default();
    let mut names: Vec<(u32, String)> = Vec::new();
    let mut cues: Vec<(u32, usize)> = Vec::new();
    let mut head = [0u8; 12];
    if source.seek(SeekFrom::Start(0)).is_err() || source.read_exact(&mut head).is_err() {
        return marks;
    }
    if &head[..4] != b"RIFF" || &head[8..] != b"WAVE" {
        return marks;
    }
    let mut at = 12u64;
    let mut head = [0u8; 8];
    while source.seek(SeekFrom::Start(at)).is_ok() && source.read_exact(&mut head).is_ok() {
        let len = u64::from(word(&head, 4).unwrap_or(0));
        let id = [head[0], head[1], head[2], head[3]];
        if matches!(&id, b"smpl" | b"cue " | b"LIST") && len <= MAX_CHUNK {
            let mut body = Vec::new();
            if source.by_ref().take(len).read_to_end(&mut body).is_err() {
                break;
            }
            match &id {
                b"smpl" => read_loops(&body, &mut marks),
                b"cue " => read_cues(&body, &mut cues),
                _ => read_names(&body, &mut names),
            }
        }
        at += 8 + len + (len & 1);
    }
    marks.markers = cues
        .into_iter()
        .map(|(id, frame)| {
            let name = names.iter().find(|n| n.0 == id).map(|n| n.1.clone()).unwrap_or_default();
            Marker { frame, name }
        })
        .collect();
    marks.markers.sort_by_key(|m| m.frame);
    marks
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn read_loops(body: &[u8], marks: &mut Marks) {
    if let (Some(note @ 0..=127), Some(fraction)) = (word(body, 12), word(body, 16)) {
        marks.root = f64::from(note) + f64::from(fraction) / 4_294_967_296.0;
    }
    let count = word(body, 28).unwrap_or(0) as usize;
    for i in 0..count.min(MAX_MARKS) {
        let at = 36 + 24 * i;
        let (Some(kind), Some(start), Some(last)) = (word(body, at + 4), word(body, at + 8), word(body, at + 12)) else {
            break;
        };
        let kind = match kind {
            1 => LoopKind::PingPong,
            2 => LoopKind::Backward,
            _ => LoopKind::Forward,
        };
        if last >= start {
            marks.loops.push(Loop { start: start as usize, end: last as usize + 1, kind });
        }
    }
}

fn read_cues(body: &[u8], cues: &mut Vec<(u32, usize)>) {
    let count = word(body, 0).unwrap_or(0) as usize;
    for i in 0..count.min(MAX_MARKS) {
        let at = 4 + 24 * i;
        let (Some(id), Some(frame)) = (word(body, at), word(body, at + 20)) else { break };
        cues.push((id, frame as usize));
    }
}

fn read_names(body: &[u8], names: &mut Vec<(u32, String)>) {
    if body.get(..4) != Some(b"adtl") {
        return;
    }
    let mut at = 4;
    while let (Some(id), Some(len)) = (body.get(at..at + 4), word(body, at + 4)) {
        let len = len as usize;
        let Some(label) = body.get(at + 8..at + 8 + len) else { break };
        if id == b"labl" && len > 4 && names.len() < MAX_MARKS {
            let text = label[4..].split(|&b| b == 0).next().unwrap_or_default();
            names.push((word(label, 0).unwrap_or(0), String::from_utf8_lossy(text).into_owned()));
        }
        at += 8 + len + (len & 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn bytes(channels: &[Vec<f32>], rate: f64, format: WavFormat, marks: &Marks) -> Vec<u8> {
        let mut out = Vec::new();
        write_to(&mut out, channels, rate, format, marks, &|_| true).unwrap();
        out
    }

    fn some_marks() -> Marks {
        Marks {
            loops: vec![
                Loop { start: 0, end: 1, kind: LoopKind::Forward },
                Loop { start: 10, end: 100, kind: LoopKind::PingPong },
                Loop { start: 20, end: 90, kind: LoopKind::Backward },
            ],
            markers: vec![
                Marker { frame: 0, name: "kick".into() },
                Marker { frame: 7, name: String::new() },
                Marker { frame: 50, name: "caisse claire é".into() },
            ],
            root: 57.25,
        }
    }

    #[test]
    fn the_header_of_a_small_file_is_the_one_in_the_books() {
        let got = bytes(&[vec![0.5, -1.0], vec![2.0, -0.25]], 44_100.0, WavFormat::Int16, &Marks::default());
        let mut want = b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0\x44\xac\0\0\x10\xb1\x02\0\x04\0\x10\0data\x08\0\0\0".to_vec();
        want.extend([0x00, 0x40, 0xff, 0x7f, 0x00, 0x80, 0x00, 0xe0]);
        assert_eq!(got, want);
    }

    #[test]
    fn loops_and_markers_come_back_as_they_were_written() {
        // An odd number of bytes of sound: the chunks after it are padded into place.
        for format in [WavFormat::Int16, WavFormat::Int24, WavFormat::Float32] {
            let file = bytes(&[vec![0.1; 101]], 48_000.0, format, &some_marks());
            assert_eq!(read_marks(&mut Cursor::new(&file)), some_marks(), "{format:?}");
            assert_eq!(word(&file, 4), Some(file.len() as u32 - 8));
        }
        let plain = bytes(&[vec![0.1; 101]], 48_000.0, WavFormat::Int24, &Marks::default());
        assert_eq!(read_marks(&mut Cursor::new(plain)), Marks::default());
    }

    #[test]
    fn broken_and_foreign_files_give_no_marks_and_no_panic() {
        let whole = bytes(&[vec![0.1; 11]], 48_000.0, WavFormat::Int24, &some_marks());
        for len in 0..whole.len() {
            read_marks(&mut Cursor::new(&whole[..len]));
        }
        for at in 12..whole.len() {
            let mut bad = whole.clone();
            bad[at] = 0xff;
            read_marks(&mut Cursor::new(bad));
        }
        assert_eq!(read_marks(&mut Cursor::new(b"just some text, long enough to look at")), Marks::default());
    }

    #[test]
    fn what_a_wav_file_cannot_hold_is_refused() {
        let write = |channels: &[Vec<f32>], rate| {
            write_to(&mut Vec::new(), channels, rate, WavFormat::Int16, &Marks::default(), &|_| true)
        };
        assert!(write(&[], 44_100.0).is_err());
        assert!(write(&[vec![0.0]], 0.0).is_err());
        assert!(write(&[vec![0.0]], f64::NAN).is_err());
        assert!(write(&vec![Vec::new(); 40_000], 44_100.0).is_err());
        assert!(write(&[vec![]], 44_100.0).is_ok());
    }

    #[test]
    fn a_cancelled_write_leaves_the_file_that_was_there() {
        let folder = crate::files::test_folder("wav-cancel");
        let path = folder.join("a.wav");
        let long = [vec![0.5; 40_000]];
        write(&path, &long, 44_100.0, WavFormat::Int16, &Marks::default(), &|_| true).unwrap();
        let before = std::fs::read(&path).unwrap();
        let err = write(&path, &[vec![0.1; 40_000]], 44_100.0, WavFormat::Int16, &Marks::default(), &|n| n < 20_000);
        assert_eq!(err.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "nothing left lying around");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
