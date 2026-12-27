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
