//! How long things take. Run by hand, for a machine that is busy says nothing:
//! `cargo test --release -p hum-engine --test speed -- --ignored --nocapture`

mod common;

use common::*;
use hum_link::Link;
use hum_song::{Builder, Note, TrackSpec};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
#[ignore = "measures"]
fn a_song_is_taken_over_after_an_edit() {
    let mut engine = engine();
    let mut b = Builder::new("Twenty", 170.0);
    let gates: Vec<_> = (0..8).map(|n| add_gate(&mut engine, &mut b, &format!("Gate {n}"))).collect();
    let tracks: Vec<_> = gates.iter().map(|gate| TrackSpec::notes("Notes", b.instrument(*gate), 2).value(*gate, GAIN)).collect();
    let cell = "C-4 .. 7F  E-4 .. 60  40";
    let row = vec![cell; gates.len()].join(" | ");
    let text: String = (0..64).step_by(2).map(|n| format!("{n:02X}: {row}\n")).collect();
    let patterns: Vec<_> = (0..20).map(|n| b.pattern(&format!("P{n}"), 64, &tracks, &text)).collect();
    for (n, pattern) in patterns.iter().enumerate() {
        b.play(*pattern, 16.0 * n as f64);
    }
    let mut song = b.build();
    let first = Instant::now();
    engine.set_song(&Arc::new(song.clone()));
    println!("the first time, with eight plugins to load: {:?}", first.elapsed());
    // As with a sound card: nothing is played here.
    let mut playback = engine.hand_out().unwrap();
    let (mut left, mut right) = (vec![0.0; 512], vec![0.0; 512]);
    let mut times: Vec<Duration> = (0..200u8)
        .map(|n| {
            let pattern = patterns[usize::from(n) % patterns.len()];
            let edit = |pattern: &mut hum_song::Pattern| {
                let hum_song::Column::Notes(notes) = &mut pattern.tracks[0].columns[0] else { unreachable!() };
                notes.cells[1].note = Note::Key(n % 100);
                Ok(())
            };
            song.edit_pattern(pattern, edit).unwrap();
            let edited = Arc::new(song.clone());
            let start = Instant::now();
            engine.set_song(&edited);
            let took = start.elapsed();
            playback.process(&mut left, &mut right);
            took
        })
        .collect();
    times.sort();
    println!("set_song after an edit of one cell: {:?}, at worst {:?}", times[times.len() / 2], times[times.len() - 1]);
    engine.take_back(playback);
}

#[test]
#[ignore = "measures"]
fn a_song_is_rendered() {
    let mut engine = engine();
    let mut b = Builder::new("Bars", 170.0);
    let gates: Vec<_> = (0..16).map(|n| add_gate(&mut engine, &mut b, &format!("Gate {n}"))).collect();
    let names = ["com.dsds.growl", "com.dsds.roots", "com.dsds.dubwise"];
    let [growl, roots, echo] = names.map(|id| add(&mut engine, &mut b, id, &id[9..]));
    b.through(growl, echo);
    let players = [&gates[..], &[growl, roots]].concat();
    let tracks: Vec<_> = players.iter().map(|player| TrackSpec::notes("Notes", b.instrument(*player), 1)).collect();
    let row = vec!["C-3 .. 7F"; players.len()].join(" | ");
    let text: String = (0..32).step_by(4).map(|n| format!("{n:02X}: {row}\n")).collect();
    let pattern = b.pattern("P", 32, &tracks, &text);
    (0..4).for_each(|n| _ = b.play(pattern, 8.0 * f64::from(n)));
    let song = Arc::new(b.build());
    let mut say = |what: &str, song: &Arc<hum_song::Song>, point| {
        let start = Instant::now();
        let rendered = render(&mut engine, &hum_link::Render { point, keep: false, ..everything(song) });
        let seconds = rendered.frames as f64 / f64::from(RATE);
        println!("{what}: {:.1} times faster than real time", seconds / start.elapsed().as_secs_f64());
    };
    say("all", &song, hum_link::Point::Master);
    for machine in [growl, roots, echo, gates[0]] {
        say(&song.machine(machine).unwrap().name, &song, hum_link::Point::Machine { machine, port: 0 });
    }
    // Without a plugin: what the engine itself takes for a hundred cables and the notes of sixteen tracks.
    let mut b = Builder::new("Hubs", 170.0);
    let hubs: Vec<_> = (0..100).map(|n| b.song.add_machine(&format!("Hub {n}"), hum_song::MachineKind::NoteHub, (0, 0)).unwrap()).collect();
    for pair in hubs.windows(2) {
        b.song.connect_notes(pair[0], pair[1], hum_song::NoteRule::default()).unwrap();
    }
    let tracks: Vec<_> = hubs[..16].iter().map(|hub| TrackSpec::notes("Notes", b.instrument(*hub), 1)).collect();
    let row = vec!["C-3 .. 7F"; 16].join(" | ");
    let text: String = (0..32).step_by(4).map(|n| format!("{n:02X}: {row}\n")).collect();
    let pattern = b.pattern("P", 32, &tracks, &text);
    (0..4).for_each(|n| _ = b.play(pattern, 8.0 * f64::from(n)));
    say("a hundred hubs and no plugin", &Arc::new(b.build()), hum_link::Point::Machine { machine: hubs[99], port: 0 });
}

/// With ALSA's `null`, which plays nothing and takes blocks as fast as they come. Run it once with `HUM_THREADS=1` and
/// once with more, and compare.
#[test]
#[ignore = "measures"]
fn a_song_plays_live() {
    let mut engine = engine();
    let song = side_by_side(&mut engine, 8);
    engine.set_song(&song);
    engine.open_output("null", RATE, 256).expect("the ALSA device `null` is needed for this and did not open");
    engine.play(hum_link::Play::Song { from: 0.0 });
    let (mut loads, mut news) = (Vec::new(), Vec::new());
    while engine.status().beat < 60.0 {
        std::thread::sleep(Duration::from_millis(20));
        engine.happened(&mut news);
        loads.push(engine.status().load);
    }
    let (mean, most) = (loads.iter().sum::<f32>() / loads.len() as f32, loads.iter().fold(0.0f32, |most, load| most.max(*load)));
    let threads = std::env::var("HUM_THREADS").unwrap_or_else(|_| "not set".into());
    println!("HUM_THREADS {threads}: the engine reports a load of {mean:.3} on average and {most:.3} at most");
}
