//! The window alone, without a host or a sound card. For development and pictures.
//!
//! space-dev [--snapshot OUT.png] [--preset NAME] [--set PARAM=VALUE]... [--empty] [--drag X,Y,DX,DY]
//!
//! There is no audio thread here: the effect runs once over a second of noise bursts, and the window shows what
//! that left on its meters. `--empty` shows the window before any sound, `--drag` pulls at a place first.

use space::core::Core;
use space::editor::{Editor, HEIGHT, WIDTH};
use space_engine::Space;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Pos, WindowOptions};

const RATE: f64 = 48_000.0;

/// Short bursts of noise, four in a second.
fn bursts(frames: usize) -> Vec<f32> {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    (0..frames)
        .map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let white = (seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0;
            (0.5 * white * (-(i as f64 / RATE % 0.25) * 60.0).exp()) as f32
        })
        .collect()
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
                core.load_preset(space_engine::presets::find(&name).unwrap_or_else(|| panic!("no preset {name}")));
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
        let mut left = bursts(RATE as usize);
        let mut right = left.clone();
        let mut space = Space::new(RATE);
        space.set(&core.settings());
        space.process(&mut left, &mut right);
        core.telemetry.store(space.telemetry());
    }
    let options =
        WindowOptions { title: "Space".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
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
