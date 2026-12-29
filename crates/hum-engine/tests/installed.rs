//! With plugins that are installed on this computer: ten of them, by name; there are more by now. Run by hand:
//! `cargo test --release -p hum-engine --test installed -- --ignored --nocapture`

mod common;

use common::*;
use hum_engine::{Engine, Plugins};
use hum_link::{Link, Point, Render};
use hum_song::{Builder, TrackSpec};
use std::sync::Arc;

const INSTRUMENTS: [&str; 6] = ["growl", "roots", "upright", "offbeat", "wacka", "pads"];
const EFFECTS: [&str; 4] = ["dubwise", "repeater", "glitch", "scratch"];

#[test]
#[ignore = "needs the ten plugins named above to be installed"]
fn all_ten_plugins_play_in_one_song() {
    let mut engine = Engine::new(Plugins::default(), RATE);
    println!("{} plugins, {:?}", engine.rescan().unwrap(), news(&mut engine));
    let mut b = Builder::new("All ten", 150.0);
    let add = |engine: &mut Engine, b: &mut Builder, name: &str| {
        let template = engine.template("clap", &format!("com.dsds.{name}")).unwrap();
        println!("{name}: {:?}, {} parameters", template.ports, template.params.len());
        b.plugin(name, &template.plugin.id, template.ports, template.params)
    };
    let players = INSTRUMENTS.map(|name| add(&mut engine, &mut b, name));
    let effects = EFFECTS.map(|name| add(&mut engine, &mut b, name));
    // Each of the first four through an effect.
    for (player, effect) in players.iter().zip(effects) {
        if !b.song.machine(effect).unwrap().ports.audio_in.is_empty() {
            b.through(*player, effect);
        }
    }
    let tracks = players.map(|player| TrackSpec::notes("Notes", b.instrument(player), 1));
    let text = "00: C-3 .. 7F | C-2 | C-2 | C-4 | E-4 | C-3 \n 08: === | === | === | === | === | D-3 \n 0C: G-3 | G-2 | F-2 | G-4 | C-4 | D#3";
    let pattern = b.pattern("A", 16, &tracks, text);
    (0..4).for_each(|n| _ = b.play(pattern, 4.0 * f64::from(n)));
    let song = Arc::new(b.build());
    let start = std::time::Instant::now();
    let what = Render { tail: 1.0, ..everything(&song) };
    let rendered = render(&mut engine, &what);
    let seconds = rendered.frames as f64 / 48_000.0;
    println!("{seconds:.1} s in {:?}, peak {}, {} LUFS", start.elapsed(), rendered.peak, rendered.loudness);
    assert_eq!(news(&mut engine), []);
    // Without a kit there is nothing in the pads, and without a record nothing under the needle.
    for (player, name) in players.iter().zip(INSTRUMENTS).filter(|(_, name)| *name != "pads") {
        let alone = render(&mut engine, &Render { point: Point::Machine { machine: *player, port: 0 }, ..everything(&song) });
        assert!(alone.peak > 0.001, "{name} is silent");
    }
    // Live as well, with what the plugins hold in the song.
    engine.set_song(&song);
    let mut captured = (*song).clone();
    engine.capture(&mut captured);
    assert!(captured.machines.iter().skip(1).all(|machine| machine.state.is_some()));
    let again = render(&mut engine, &Render { song: Arc::new(captured), ..what });
    assert!((again.loudness - rendered.loudness).abs() < 0.5, "{} and {}", again.loudness, rendered.loudness);
}
