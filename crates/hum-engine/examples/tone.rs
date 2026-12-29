//! A small song made in code, played into a file: `cargo run --release -p hum-engine --example tone -- tone.wav`
//!
//! Two instruments of ours for eight bars, one of them through an effect of ours, with a value column and an envelope.
//! The plugins are those built along with this program, after `cargo build --release -p hum-engine --examples`; other
//! folders or files can be named after the sound file.
//!
//! With `--load` instead of the sound file it is played as with a sound card, but into ALSA's `null`, which is silent, and
//! what is printed is how much of the time there is the playing takes.

mod common;

use hum_engine::Engine;
use hum_link::{Link, Play, Point, Render};
use hum_song::{Builder, EnvTarget, MachineId, Shape, Song, TrackSpec};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

const RATE: u32 = 48_000;

/// Fast broken drums would go over this: a growling bass that opens up, and a round one under it.
const FIRST: &str = "
00: C-3 .. 7F  10 | C-2 .. 70
03: ===           | ...
06: D#3 .. 60  40~| ===
08: C-3 .. 7F     | C-2 .. 60
0B: ===           | ...
0C: ...        C0 | G-1 .. 70
0E: G-3 .. 50     | ===
10: F-3 .. 7F  20 | F-1 .. 7F
14: ===           | ...
16: G#3 .. 60  80~| ===
18: F-3 .. 7F     | F-1 .. 60
1A: === .. ..  FF | ...
1C: D#3 .. 70     | D#2 .. 60
1E: D-3 .. 70     | D-2 .. 60
1F: ===           | ===";

fn song(engine: &mut Engine) -> Result<Song, String> {
    let mut b = Builder::new("Tone", 172.0);
    let mut add = |b: &mut Builder, name: &str, id: &str| -> Result<MachineId, String> {
        let template = engine.template("clap", id)?;
        Ok(b.plugin(name, id, template.ports, template.params))
    };
    let growl = add(&mut b, "Growl", "com.dsds.growl")?;
    let roots = add(&mut b, "Roots", "com.dsds.roots")?;
    let echo = add(&mut b, "Dubwise", "com.dsds.dubwise")?;
    b.through(growl, echo);
    let position = b.param(growl, "Osc 1 Position");
    let numbers = [b.instrument(growl), b.instrument(roots)];
    let tracks =
        [TrackSpec::notes("Growl", numbers[0], 1).value(growl, position.param), TrackSpec::notes("Roots", numbers[1], 1)];
    let pattern = b.pattern("A", 32, &tracks, FIRST);
    for bar in 0..4 {
        b.play(pattern, 8.0 * f64::from(bar));
    }
    let lane = b.lane("Song");
    let volume = b.param(growl, "Master Volume");
    let swell = b.song.add_envelope(lane, EnvTarget::Param(volume)).map_err(|error| error.to_string())?;
    for (at, value) in [(0.0, 0.55), (16.0, 0.75), (30.0, 0.75), (32.0, 0.4)] {
        let point = hum_song::Point { at, value, shape: Shape::Line };
        b.song.add_envelope_point(swell, point).map_err(|error| error.to_string())?;
    }
    Ok(b.build())
}

/// The plugins that were built along with this program, if they are there.
fn neighbours() -> Vec<PathBuf> {
    let program = std::env::current_exe().unwrap_or_default();
    let files = ["growl", "roots", "dubwise"].map(|name| program.with_file_name(format!("libplugin_{name}.so")));
    if files.iter().all(|file| file.is_file()) { files.to_vec() } else { Vec::new() }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let file = args.next().ok_or("tone WAV|--load [PLUGINS...]")?;
    let named: Vec<PathBuf> = args.collect();
    let mut engine = common::engine(if named.is_empty() { neighbours() } else { named }, RATE);
    let song = Arc::new(song(&mut engine)?);
    if file.as_os_str() == "--load" {
        return measure(&mut engine, &song);
    }
    let what = Render {
        pattern: None,
        from: 0.0,
        run_up: hum_link::RunUp::None,
        to: song.length(),
        tail: 3.0,
        point: Point::Master,
        sample_rate: RATE,
        file: Some(file),
        bits: 24,
        keep: false,
        song,
    };
    common::render(&mut engine, &what).map(|_| ())
}

fn measure(engine: &mut Engine, song: &Arc<Song>) -> Result<(), String> {
    const FRAMES: u32 = 256;
    engine.set_song(song);
    engine.open_output("null", RATE, FRAMES)?;
    engine.play(Play::Song { from: 0.0 });
    let start = Instant::now();
    let mut loads = Vec::new();
    while engine.status().beat < song.length() {
        std::thread::sleep(Duration::from_millis(20));
        engine.happened(&mut Vec::new());
        loads.push(engine.status().load);
    }
    loads.sort_by(f32::total_cmp);
    let (middle, most) = (loads[loads.len() / 2], loads[loads.len() - 1]);
    println!("load with {FRAMES} frames at {RATE} Hz: {:.1} %, at most {:.1} %", 100.0 * middle, 100.0 * most);
    println!("{:.1} s for {} beats, {} underruns", start.elapsed().as_secs_f64(), song.length(), engine.status().underruns);
    Ok(())
}

fn main() -> ExitCode {
    if common::was_scan() {
        return ExitCode::SUCCESS;
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
