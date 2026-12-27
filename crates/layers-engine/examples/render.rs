//! Offline demo: a loop of drums made here, chopped, over a hard kick, a bass and a stab, each a preset
//! or an instrument built as another program would build it. Writes a 16-bit WAV at 48 kHz, prints the
//! level of each part and how long rendering took.
//!
//! cargo run --release -p layers-engine --example layers-render -- out.wav [loop.wav] [bpm]
//!
//! With a file, that loop is cut into sixteen and played; without one a loop is rendered from the
//! presets' own drums first.

use layers_engine::*;
use sample_kit::{slice, SampleData};
use std::io::Write;
use std::sync::Arc;
use std::time::Instant;

const SR: f64 = 48_000.0;

/// A step of the pattern (a sixteenth), a key, a velocity and how many steps it lasts.
type Row = (usize, u8, f32, f64);

fn render(state: &State, sounds: Vec<Option<Arc<SampleData>>>, rows: &[Row], offsets: &[(usize, f32)], step: f64, frames: usize) -> [Vec<f32>; 2] {
    let mut engine = Engine::new(SR, 256);
    engine.set_tempo(60.0 * SR / (step * 4.0));
    drop(engine.set_program(Arc::new(Program::new(state.instrument.clone(), sounds))));
    let mut events: Vec<(usize, usize, bool)> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        events.push(((row.0 as f64 * step) as usize, i, true));
        events.push((((row.0 as f64 + row.3) * step) as usize, i, false));
    }
    // Keys come up before the next ones go down.
    events.sort_by_key(|e| (e.0, e.2));
    let mut out = [Vec::with_capacity(frames), Vec::with_capacity(frames)];
    let (mut at, mut next) = (0, 0);
    while at < frames {
        while next < events.len() && events[next].0 <= at {
            let (_, i, on) = events[next];
            let id = i as i32;
            if on {
                let offset = offsets.iter().find(|o| o.0 == rows[i].0).map_or(0.0, |o| o.1);
                engine.set_controls(&Controls { offset, ..state.controls() });
                engine.note_on(Note { key: rows[i].1, channel: 0, id }, rows[i].2);
            } else {
                engine.note_off(Target { id: Some(id), ..Target::ALL });
            }
            next += 1;
        }
        let until = events.get(next).map_or(frames, |e| e.0.min(frames));
        let n = (until - at).min(256);
        engine.process(n);
        let (l, r) = engine.output(0);
        out[0].extend(&l[..n]);
        out[1].extend(&r[..n]);
        at += n;
    }
    out
}

fn preset(name: &str) -> (State, Vec<Option<Arc<SampleData>>>) {
    let state = presets::named(name).unwrap_or_else(|| panic!("no preset {name}")).state;
    let (program, failed) = load::build(state.instrument.clone());
    assert!(failed.is_empty(), "{failed:?}");
    (state, program.samples)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("where to write the WAV file");
    let file = args.next();
    let bpm: f64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(168.0);
    let step = SR * 60.0 / bpm / 4.0;
    let bars = 16;
    let frames = (step * 16.0 * bars as f64) as usize + 48_000;
    let mut mix = [vec![0.0f32; frames], vec![0.0f32; frames]];
    let mut add = |name: &str, part: &[Vec<f32>; 2], gain: f32, from: usize| {
        let peak = part.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs()));
        println!("{name}: peak {peak:.2}");
        for (mix, part) in mix.iter_mut().zip(part) {
            mix[from.min(frames)..].iter_mut().zip(part).for_each(|(m, p)| *m += p * gain);
        }
    };
    let bar = (step * 16.0) as usize;
    let started = Instant::now();

    // One bar of drums at two thirds of the speed, to be chopped and played faster.
    let slow = step * 1.3;
    let drums = match &file {
        Some(file) => load::load(&Source::file(file)).expect("the loop").expect("a sound").data,
        None => {
            let length = (slow * 16.0) as usize;
            let mut sum = [vec![0.0f32; length], vec![0.0f32; length]];
            for (name, rows) in [
                ("Soft Kick", vec![(0, 36, 1.0, 1.0), (2, 36, 0.9, 1.0), (10, 36, 1.0, 1.0), (11, 36, 0.8, 1.0)]),
                ("Noise Snare", vec![(4, 36, 1.0, 1.0), (7, 36, 0.3, 1.0), (9, 36, 0.35, 1.0), (12, 36, 1.0, 1.0), (15, 36, 0.4, 1.0)]),
                ("Noise Hats", (0..8).map(|i| (i * 2, if i == 5 { 46 } else { 42 }, 0.5 + 0.2 * (i % 2) as f32, 1.0)).collect()),
            ] {
                let (state, sounds) = preset(name);
                let part = render(&state, sounds, &rows, &[], slow, length);
                sum.iter_mut().zip(&part).for_each(|(s, p)| s.iter_mut().zip(p).for_each(|(s, p)| *s += p * 0.6));
            }
            SampleData::new(sum.to_vec(), SR)
        }
    };
    let cuts = slice::grid(drums.frames(), 16);
    let mut chopped = Instrument::sliced(file.as_deref().unwrap_or("/made/here"), &cuts, 36);
    chopped.layers[0].gain = 7.0;
    chopped.layers[0].clip = Clip::Soft;
    chopped.layers[0].tune = 1.0;
    let state = State::new(chopped).with("new_note_scope", 1.0);
    let sound = Arc::new(drums);
    let orders: [[u8; 16]; 4] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        [0, 1, 2, 3, 4, 5, 2, 3, 4, 5, 10, 11, 12, 13, 10, 11],
        [0, 1, 10, 11, 4, 5, 0, 7, 0, 9, 4, 5, 12, 4, 14, 15],
        [0, 1, 2, 3, 12, 12, 4, 4, 0, 1, 12, 13, 4, 12, 4, 12],
    ];
    let rows: Vec<Row> = (0..bars * 16).map(|i| (i, 36 + orders[i / 16 % 4][i % 16], 1.0, 1.0)).collect();
    add("chopped loop", &render(&state, vec![Some(sound)], &rows, &[], step, frames), 0.75, 0);

    let (state, sounds) = preset("Sub Bass");
    let notes = [(0, 33, 6.0), (6, 33, 3.0), (10, 36, 4.0), (14, 31, 2.0)];
    let rows: Vec<Row> = (4..bars).flat_map(|b| notes.map(|(s, k, n)| (b * 16 + s, k, 1.0, n))).collect();
    add("sub bass", &render(&state, sounds, &rows, &[], step, frames), 0.5, 0);

    let (state, sounds) = preset("Minor Stab");
    let rows: Vec<Row> = (4..bars).flat_map(|b| [(b * 16 + 3, 45, 0.9, 1.0), (b * 16 + 6, 45, 0.6, 1.0), (b * 16 + 11, 43, 0.9, 2.0)]).collect();
    add("stab", &render(&state, sounds, &rows, &[], step, frames), 0.4, 0);

    let (state, sounds) = preset("Hard Kick");
    let rows: Vec<Row> = (8..bars).flat_map(|b| (0..4).map(move |q| (b * 16 + q * 4, 36, 1.0, 3.0))).collect();
    add("hard kick", &render(&state, sounds, &rows, &[], step, frames), 0.45, 0);

    let (state, sounds) = preset("Siren");
    add("siren", &render(&state, sounds, &[(0, 60, 1.0, 28.0)], &[], step, 3 * bar), 0.2, 6 * bar);

    let peak = mix.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs()));
    println!("mix: peak {peak:.2}; {:.1} s of sound in {:.2} s", frames as f64 / SR, started.elapsed().as_secs_f64());
    assert!(peak > 0.1, "silence");
    write(&path, &mix, 0.95 / peak);
}

fn write(path: &str, [l, r]: &[Vec<f32>; 2], gain: f32) {
    let data = l.len() as u32 * 4;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend(b"RIFF");
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend([1, 0, 2, 0]);
    b.extend((SR as u32).to_le_bytes());
    b.extend((SR as u32 * 4).to_le_bytes());
    b.extend([4, 0, 16, 0]);
    b.extend(b"data");
    b.extend(data.to_le_bytes());
    for (l, r) in l.iter().zip(r) {
        for v in [l, r] {
            b.extend(((v * gain * 32_767.0).round() as i16).to_le_bytes());
        }
    }
    std::fs::File::create(path).and_then(|mut f| f.write_all(&b)).expect("cannot write the file");
}
