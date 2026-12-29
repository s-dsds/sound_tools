//! The window alone, without a host or a sound card. For development and pictures.
//!
//! duck-dev [--snapshot OUT.png] [--preset NAME] [--set PARAM=VALUE]... [--empty] [--drag X,Y,DX,DY]
//!
//! There is no audio thread here: the effect runs once over five seconds of a made-up loop, and the window shows
//! what it left behind. `--empty` shows the window before any sound, `--drag` pulls at a place first.

use std::f64::consts::TAU;
use duck::core::Core;
use duck::editor::{Editor, HEIGHT, WIDTH};
use duck_engine::{Duck, Song};
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Pos, WindowOptions};

const RATE: f64 = 48_000.0;

/// A kick on every beat, a bass between, and a hat: enough to move every meter.
fn loop_of(frames: usize) -> [Vec<f32>; 2] {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    let (mut left, mut right) = (Vec::with_capacity(frames), Vec::with_capacity(frames));
    let (mut kick, mut pink) = (0.0f64, 0.0f64);
    for i in 0..frames {
        let t = i as f64 / RATE;
        let (beat, eighth) = (t % 0.5, t % 0.25);
        kick = if beat < 1.0 / RATE { 0.0 } else { kick + TAU * (48.0 + 140.0 * (-beat * 30.0).exp()) / RATE };
        let white = noise();
        pink += (white - pink) * 0.05;
        let bass: f64 = (1..12).map(|k| (TAU * 55.0 * f64::from(k) * t).sin() / f64::from(k)).sum::<f64>() * (1.0 - (-beat * 12.0).exp());
        let hat = white * (-eighth * 60.0).exp() * 0.15;
        let both = 0.6 * kick.sin() * (-beat * 9.0).exp() + 0.16 * bass + 0.15 * pink;
        left.push((both + hat + 0.05 * (TAU * 660.0 * t).sin()) as f32);
        right.push((both + hat * 0.6 + 0.05 * (TAU * 880.0 * t).sin()) as f32);
    }
    [left, right]
}

fn main() {
    let mut args = std::env::args().skip(1);
    let core = Core::new();
    let (mut snapshot, mut empty, mut script) = (None, false, Vec::new());
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));
        match arg.as_str() {
            "--snapshot" => snapshot = Some(Snapshot { path: value().into(), frame: 12 }),
            "--preset" => {
                let name = value();
                core.load_preset(duck_engine::presets::find(&name).unwrap_or_else(|| panic!("no preset {name}")));
            }
            "--set" => {
                let value = value();
                let (key, number) = value.split_once('=').expect("--set needs PARAM=VALUE");
                let index = core.params.index_of_key(key).unwrap_or_else(|| panic!("no parameter {key}"));
                core.params.set(index, number.parse().expect("--set needs a number"));
            }
            "--drag" => {
                let four: Vec<f32> = value().split(',').map(|v| v.parse().expect("--drag needs four numbers")).collect();
                let [x, y, dx, dy] = four[..] else { panic!("--drag needs four numbers") };
                script = vec![Act::Move(Pos::new(x, y)), Act::Press, Act::Move(Pos::new(x + dx, y + dy)), Act::Release];
            }
            "--empty" => empty = true,
            other => panic!("unknown argument {other}"),
        }
    }
    if !empty {
        let [mut left, mut right] = loop_of((5.12 * RATE) as usize);
        let key = left.clone();
        let mut duck = Duck::new(RATE);
        duck.set(&core.settings());
        core.activated(&duck);
        duck.process(&mut left, &mut right, Some([&key, &key]), &Song { beat: Some(0.0), tempo: 120.0 });
        core.telemetry.store(duck.telemetry());
    }
    let options =
        WindowOptions { title: "Duck".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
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
}
