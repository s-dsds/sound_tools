//! Offline audition: plays a scripted demo of the Repeater over a file and writes the result as
//! a WAV, at the file's sample rate. The file loops if the demo is longer.
//!
//! cargo run --release -p repeater-engine --example repeater-render -- in.flac out.wav [bpm]

use repeater_engine::{Controls, Engine, Transport};
use scratch_engine::loader;
use std::io::Write;
use std::time::{Duration, Instant};

/// Default layout keys.
const QUARTER: u8 = 39;
const EIGHTH: u8 = 41;
const SIXTEENTH: u8 = 43;
const THIRTY_SECOND: u8 = 45;
const SIXTY_FOURTH: u8 = 47;
const HALF_TRIPLET: u8 = 38;
const C3: u8 = 48;
const DOUBLE: u8 = 24 + 2;
const BRAKE: u8 = 24 + 5;

enum Event {
    On(u8),
    Off(u8),
    /// Releases every key.
    Release,
    Set(fn(&mut Controls)),
}

struct Section {
    name: &'static str,
    bars: f64,
    setup: fn(&mut Controls),
    /// (beat within the section, event)
    events: Vec<(f64, Event)>,
}

fn sections() -> Vec<Section> {
    use Event::*;
    vec![
        Section { name: "dry", bars: 1.0, setup: |_| {}, events: vec![] },
        Section {
            name: "straight rates: 1/4, 1/8, 1/16, 1/32, 1/64, 1/2T",
            bars: 2.0,
            setup: |_| {},
            events: vec![
                (0.0, On(QUARTER)),
                (1.0, Off(QUARTER)),
                (1.5, On(EIGHTH)),
                (2.5, Off(EIGHTH)),
                (3.0, On(SIXTEENTH)),
                (4.0, Off(SIXTEENTH)),
                (4.5, On(THIRTY_SECOND)),
                (5.5, Off(THIRTY_SECOND)),
                (6.0, On(SIXTY_FOURTH)),
                (6.5, Off(SIXTY_FOURTH)),
                (6.5, On(HALF_TRIPLET)),
                (8.0, Off(HALF_TRIPLET)),
            ],
        },
        Section {
            name: "legato climb through the rates into tone keys",
            bars: 2.0,
            setup: |c| c.glide_ms = 80.0,
            events: vec![
                (0.0, On(QUARTER)),
                (1.0, On(EIGHTH)),
                (2.0, On(SIXTEENTH)),
                (3.0, On(THIRTY_SECOND)),
                (4.0, On(SIXTY_FOURTH)),
                (4.5, On(C3)),
                (5.0, On(C3 + 4)),
                (5.5, On(C3 + 7)),
                (6.0, On(C3 + 12)),
                (6.5, On(C3 + 19)),
                (7.5, Release),
            ],
        },
        Section {
            name: "half time (refresh 1, speed 0.5)",
            bars: 2.0,
            setup: |c| {
                c.refresh = 1;
                c.speed = 0.5;
                c.rate = 6;
            },
            events: vec![(0.0, Set(|c| c.hold = true)), (8.0, Set(|c| c.hold = false))],
        },
        Section {
            name: "reverse chunks (refresh 1, reverse, 1/4)",
            bars: 2.0,
            setup: |c| {
                c.refresh = 1;
                c.reverse = true;
                c.rate = 6;
            },
            events: vec![(0.0, Set(|c| c.hold = true)), (8.0, Set(|c| c.hold = false))],
        },
        Section {
            name: "bouncing ball (ramp 0.6, decay 0.12)",
            bars: 2.0,
            setup: |c| {
                c.ramp = 0.6;
                c.decay = 0.12;
                c.smooth = 0.5;
            },
            events: vec![(0.0, On(QUARTER)), (3.5, Off(QUARTER)), (4.0, On(QUARTER)), (7.5, Off(QUARTER))],
        },
        Section {
            name: "stretch (scan 0.5 at 1/16: twice as long, same pitch)",
            bars: 2.0,
            setup: |c| {
                c.scan = 0.5;
                c.smooth = 1.0;
                c.rate = 12;
            },
            events: vec![(0.0, Set(|c| c.hold = true)), (8.0, Set(|c| c.hold = false))],
        },
        Section {
            name: "falling repeats (refresh 4, climb -3, 1/8)",
            bars: 2.0,
            setup: |c| {
                c.refresh = 4;
                c.climb = -3.0;
                c.decay = 0.1;
            },
            events: vec![(0.0, On(EIGHTH)), (8.0, Off(EIGHTH))],
        },
        Section {
            name: "gated double speed, then a brake",
            bars: 2.0,
            setup: |c| {
                c.gate = 0.6;
                c.weight = 0.2;
            },
            events: vec![
                (0.0, On(SIXTEENTH)),
                (0.0, On(DOUBLE)),
                (2.0, Off(DOUBLE)),
                (4.0, On(BRAKE)),
                (7.5, Release),
            ],
        },
        Section { name: "dry", bars: 1.0, setup: |_| {}, events: vec![] },
    ]
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: repeater-render <input> <output.wav> [bpm]");
        std::process::exit(2);
    }
    let bpm: f64 = args.get(3).map_or(Ok(120.0), |s| s.parse())?;
    let sample = loader::load(std::path::Path::new(&args[1]))?;
    let sr = sample.sample_rate();
    eprintln!("loaded {:.1} s, {} ch, {} Hz", sample.duration(), sample.channels().len(), sr);
    let channels = sample.channels();
    let (left_in, right_in) = (&channels[0], channels.get(1).unwrap_or(&channels[0]));
    let frames_in = left_in.len();

    let mut engine = Engine::new(sr);
    let beat_frames = 60.0 / bpm * sr;
    let mut out: Vec<[f32; 2]> = Vec::new();
    let mut busy = Duration::ZERO;
    let (mut left, mut right) = ([0.0f32; 256], [0.0f32; 256]);
    let mut render = |engine: &mut Engine, until: usize| {
        while out.len() < until {
            let n = left.len().min(until - out.len());
            for k in 0..n {
                let i = (out.len() + k) % frames_in;
                left[k] = left_in[i];
                right[k] = right_in[i];
            }
            let beat = out.len() as f64 / beat_frames;
            let started = Instant::now();
            engine.process(&mut left[..n], &mut right[..n], Transport { bpm, beat: Some(beat) });
            busy += started.elapsed();
            out.extend(left[..n].iter().zip(&right[..n]).map(|(l, r)| [*l, *r]));
        }
    };

    let mut section_start = 0.0;
    for section in sections() {
        eprintln!("{:>6.1} s  {}", section_start * 60.0 / bpm, section.name);
        engine.controls = Controls { snap_beats: 0.25, ..Controls::default() };
        (section.setup)(&mut engine.controls);
        for (beat, event) in &section.events {
            render(&mut engine, ((section_start + beat) * beat_frames).round() as usize);
            match event {
                Event::On(key) => engine.note_on(*key),
                Event::Off(key) => engine.note_off(*key),
                Event::Release => engine.all_notes_off(),
                Event::Set(change) => change(&mut engine.controls),
            }
        }
        section_start += section.bars * 4.0;
        render(&mut engine, (section_start * beat_frames).round() as usize);
        engine.all_notes_off();
        engine.controls.hold = false;
        // Half a bar to let the release finish and the ear reset.
        section_start += 2.0;
        render(&mut engine, (section_start * beat_frames).round() as usize);
    }
    let seconds = out.len() as f64 / sr;
    eprintln!(
        "processed {seconds:.1} s in {:.1} ms: {:.2}% of one core in real time",
        busy.as_secs_f64() * 1e3,
        100.0 * busy.as_secs_f64() / seconds,
    );

    let mut file = std::io::BufWriter::new(std::fs::File::create(&args[2])?);
    let data_len = (out.len() * 4) as u32;
    let rate = sr.round() as u32;
    file.write_all(b"RIFF")?;
    file.write_all(&(36 + data_len).to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?; // PCM
    file.write_all(&2u16.to_le_bytes())?;
    file.write_all(&rate.to_le_bytes())?;
    file.write_all(&(rate * 4).to_le_bytes())?;
    file.write_all(&4u16.to_le_bytes())?;
    file.write_all(&16u16.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&data_len.to_le_bytes())?;
    for frame in out {
        for v in frame {
            file.write_all(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
        }
    }
    eprintln!("wrote {}", args[2]);
    Ok(())
}
