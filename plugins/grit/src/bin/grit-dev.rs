//! The editor in a standalone window, without a host or audio. For development and screenshots.
//!
//! grit-dev [--snapshot OUT.png] [--set PARAM=VALUE]... [--preset NAME] [--play] [--do ACT]...
//!
//! `--set drive=6` sets a parameter by its key (plain value). `--play` runs a real engine over a short
//! loop and shows what it did; without it the window shows its sketch. `--do` pretends a pointer before the
//! snapshot: `move X,Y`, `press`, `double`, `release`, `wheel N`, `wait`. The parameters are printed at the
//! end, so a script can see what a gesture did.

use grit::core::Core;
use grit::editor::{Editor, HEIGHT, WIDTH};
use grit_engine::Engine;
use std::f64::consts::TAU;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Pos, WindowOptions};

const SAMPLE_RATE: f64 = 48_000.0;

/// Runs an engine over a bass note with noise on it, and shows its last moment as an audio thread would.
fn play(core: &Core) {
    let mut engine = Engine::new(SAMPLE_RATE);
    engine.settings = core.settings();
    let mut seed = 1u32;
    let mut l: Vec<f32> = (0..40_960)
        .map(|n| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let (t, noise) = (n as f64 / SAMPLE_RATE, f64::from(seed) / f64::from(u32::MAX) - 0.5);
            let saw: f64 = (1..30).map(|k| (TAU * 110.0 * f64::from(k) * t).sin() / f64::from(k)).sum();
            (0.35 * saw + 0.1 * noise) as f32
        })
        .collect();
    let mut r = l.clone();
    for (l, r) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
        engine.process(l, r, 170.0);
        core.telemetry.store(engine.telemetry());
    }
    core.show(engine.picture());
    core.transport.set_bpm(170.0, true);
}

fn act(text: &str) -> Act {
    let (word, rest) = text.split_once(' ').unwrap_or((text, ""));
    match word {
        "move" => {
            let (x, y) = rest.split_once(',').expect("move X,Y");
            Act::Move(Pos::new(x.parse().expect("X"), y.parse().expect("Y")))
        }
        "press" => Act::Press,
        "double" => Act::Double,
        "release" => Act::Release,
        "wheel" => Act::Wheel(rest.parse().expect("wheel N")),
        "wait" => Act::Wait,
        other => panic!("cannot do {other}"),
    }
}

fn main() {
    let core = Core::new();
    let (mut snapshot, mut sound, mut script) = (None, false, Vec::new());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));
        match arg.as_str() {
            "--snapshot" => snapshot = Some(value()),
            "--play" => sound = true,
            "--do" => script.push(act(&value())),
            "--preset" => {
                let name = value().to_lowercase();
                let index = core.presets.iter().position(|p| p.name.to_lowercase().contains(&name)).expect("no such preset");
                core.load_preset(index);
            }
            "--set" => {
                let text = value();
                let (key, number) = text.split_once('=').expect("--set needs PARAM=VALUE");
                let index = core.params.index_of_key(key).unwrap_or_else(|| panic!("no parameter {key}"));
                core.params.set(index, number.parse().expect("--set needs a number"));
            }
            other => panic!("unknown argument {other}"),
        }
    }
    if sound {
        play(&core);
    }
    let snapshot = snapshot.map(|path| Snapshot { path: path.into(), frame: script.len() as u64 + 6 });
    let options = WindowOptions { title: "Grit".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
    let window = open(options, None, {
        let core = core.clone();
        move |waker| {
            core.set_waker(Some(Box::new(move || waker.wake())));
            Editor::new(core)
        }
    })
    .expect("cannot open window");
    window.run_until_closed().expect("window failed");
    core.shutdown();
    for (i, def) in core.params.defs().iter().enumerate() {
        if core.params.get(i) != def.default {
            println!("{} = {}", def.key, def.text(core.params.get(i)));
        }
    }
}
