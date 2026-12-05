//! The editor in a standalone window, without a host or audio. For development and screenshots.
//!
//! repeater-dev [--snapshot OUT.png] [--settings] [--active [KEY[,KEY...]]] [--bpm BPM] [--empty]
//!   [--set PARAM=VALUE]... [--zones MOD,RATE,TONE]
//!
//! There is no audio thread here, so the tool runs a real engine offline over a synthetic drum
//! loop and shows what it recorded: `--active` holds KEY (default the 1/16 rate key; several keys
//! separated by commas) through the last beat, `--empty` shows the window before any audio ran,
//! `--set rate=12` sets a parameter by its key (plain value), `--zones 24,36,48` moves the key
//! zones (first key of each; 128 turns the tones off).

use repeater::core::{Core, SongPosition, Tape};
use repeater::editor::{Editor, HEIGHT, WIDTH};
use repeater_engine::{Engine, Layout, Transport, DIVISIONS};
use std::f64::consts::TAU;
use ui_kit::window::Snapshot;
use ui_kit::{open, WindowOptions};

const SAMPLE_RATE: f64 = 48_000.0;
/// Length of the synthetic loop.
const BEATS: f64 = 16.0;

/// A kick, snare and hat pattern, one bar long, at `bpm`.
fn drums(bpm: f64, frames: usize) -> (Vec<f32>, Vec<f32>) {
    let beat_seconds = 60.0 / bpm;
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    // Seconds since the latest hit at or before `beat` among `hits` (beats within a bar).
    let since = |beat: f64, hits: &[f64]| {
        let bar = (beat / 4.0).floor() * 4.0;
        hits.iter().map(|h| bar + h).chain(hits.iter().map(|h| bar - 4.0 + h)).filter(|h| *h <= beat).map(|h| (beat - h) * beat_seconds).fold(f64::INFINITY, f64::min)
    };
    let (mut left, mut right) = (Vec::with_capacity(frames), Vec::with_capacity(frames));
    let (mut kick_phase, mut last_noise) = (0.0f64, 0.0f64);
    for n in 0..frames {
        let beat = n as f64 / SAMPLE_RATE / beat_seconds;
        let kick_t = since(beat, &[0.0, 1.75, 2.5]);
        kick_phase += TAU * (48.0 + 110.0 * (-kick_t * 28.0).exp()) / SAMPLE_RATE;
        let kick = kick_phase.sin() * (-kick_t * 7.0).exp() * 0.9;
        let white = noise();
        let snare_t = since(beat, &[1.0, 3.0]);
        let snare = white * (-snare_t * 16.0).exp() * 0.45 + (TAU * 185.0 * snare_t).sin() * (-snare_t * 24.0).exp() * 0.3;
        let hat_t = since(beat, &[0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5]);
        let hat = (white - last_noise) * (-hat_t * 55.0).exp() * 0.12;
        last_noise = white;
        left.push((kick + snare + hat * 0.6) as f32);
        right.push((kick + snare * 0.9 + hat) as f32);
    }
    (left, right)
}

/// Runs an engine over the drum loop, holding `keys` through the last beat, and hands what it
/// recorded to `core` as an audio thread would.
fn play(core: &Core, bpm: f64, keys: &[u8]) {
    // Stops a little before the end of the loop, so the picture catches a repeat halfway.
    let frames = ((BEATS - 0.06) * 60.0 / bpm * SAMPLE_RATE) as usize;
    let press_at = ((BEATS - 1.0) * 60.0 / bpm * SAMPLE_RATE) as usize;
    let (mut left, mut right) = drums(bpm, frames);
    let mut engine = Engine::new(SAMPLE_RATE);
    engine.set_layout(core.document().layout);
    engine.controls = repeater::params::controls(&core.params);
    let block = 256;
    let mut at = 0;
    while at < frames {
        if at == press_at - press_at % block {
            for &key in keys {
                engine.note_on(key);
            }
        }
        let end = (at + block).min(frames);
        let beat = at as f64 / SAMPLE_RATE * bpm / 60.0;
        engine.process(&mut left[at..end], &mut right[at..end], Transport { bpm, beat: Some(beat) });
        at = end;
    }
    let telemetry = engine.telemetry();
    core.telemetry.store(&telemetry);
    core.set_live_bpm(bpm, true);
    core.set_song_position(Some(SongPosition { head: telemetry.head, beat: telemetry.head as f64 / SAMPLE_RATE * bpm / 60.0 }));
    core.set_tape(Some(Tape { scope: engine.scope(), sample_rate: SAMPLE_RATE }));
}

/// The default key for `--active`: the rate key that repeats 1/16 notes.
fn sixteenth_key() -> u8 {
    let layout = Layout::default();
    let sixteenth = DIVISIONS.iter().position(|(label, _)| *label == "1/16").expect("1/16 is a division") as u8;
    let index = layout.rates.iter().position(|&d| d == sixteenth).expect("a rate key plays 1/16") as u8;
    layout.rate_base + index
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let (mut snapshot, mut settings, mut empty) = (None, false, false);
    let (mut keys, mut bpm, mut sets, mut zones) = (Vec::new(), 120.0, Vec::new(), None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--snapshot" => snapshot = Some(Snapshot { path: args.next().expect("--snapshot needs a path").into(), frame: 4 }),
            "--settings" => settings = true,
            "--empty" => empty = true,
            "--bpm" => bpm = args.next().and_then(|v| v.parse().ok()).expect("--bpm takes a tempo"),
            "--active" => {
                keys = match args.peek().filter(|v| !v.starts_with("--")) {
                    Some(list) => list.split(',').map(|k| k.trim().parse::<u8>().expect("--active takes key numbers")).collect(),
                    None => vec![sixteenth_key()],
                };
                if args.peek().is_some_and(|v| !v.starts_with("--")) {
                    args.next();
                }
            }
            "--set" => {
                let value = args.next().expect("--set needs PARAM=VALUE");
                let (key, number) = value.split_once('=').expect("--set needs PARAM=VALUE");
                sets.push((key.to_owned(), number.parse::<f64>().expect("--set needs a number")));
            }
            "--zones" => {
                let list = args.next().expect("--zones needs MOD,RATE,TONE");
                let bases: Vec<u8> = list.split(',').map(|k| k.trim().parse().expect("--zones takes key numbers")).collect();
                let [mod_base, rate_base, tone_base] = bases[..] else { panic!("--zones needs three keys") };
                zones = Some((mod_base, rate_base, tone_base));
            }
            other => panic!("unknown argument {other}"),
        }
    }

    let core = Core::new();
    for (key, value) in sets {
        let index = core.params.index_of_key(&key).unwrap_or_else(|| panic!("no parameter {key}"));
        core.params.set(index, value);
    }
    if let Some((mod_base, rate_base, tone_base)) = zones {
        core.edit(|d| d.layout = Layout { mod_base, rate_base, tone_base, ..d.layout });
    }
    if !empty {
        play(&core, bpm, &keys);
    }

    let options = WindowOptions { title: "Repeater".into(), width: WIDTH, height: HEIGHT, snapshot, ..WindowOptions::default() };
    let window = open(options, None, {
        let core = core.clone();
        move |waker| {
            core.set_waker(Some(Box::new(move || waker.wake())));
            let mut editor = Editor::new(core);
            if settings {
                editor.show_settings();
            }
            editor
        }
    })
    .expect("cannot open window");
    window.run_until_closed().expect("window failed");
    core.shutdown();
}
