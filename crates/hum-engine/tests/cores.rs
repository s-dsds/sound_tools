//! More threads make the same sound. Alone in its file: it changes the environment, which is that of the whole process.

mod common;

use common::*;
use hum_song::{Builder, TrackSpec};
use std::sync::Arc;

#[test]
fn a_song_with_plugins_side_by_side_is_the_same_to_the_last_bit_with_one_thread_and_with_four() {
    let mut engine = engine();
    let mut b = Builder::new("Wide", 140.0);
    let ids = ["com.dsds.growl", "com.dsds.roots", "com.dsds.pads", "com.dsds.growl", "com.dsds.roots", "com.dsds.pads"];
    let add_numbered = |(n, id): (usize, &&str)| add(&mut engine, &mut b, id, &format!("{} {n}", &id[9..]));
    let players: Vec<_> = ids.iter().enumerate().map(add_numbered).collect();
    let echoes = ["com.dsds.dubwise", "com.dsds.repeater"].map(|id| add(&mut engine, &mut b, id, &id[9..]));
    b.through(players[0], echoes[0]);
    b.through(players[1], echoes[1]);
    let tracks: Vec<_> = players.iter().map(|player| TrackSpec::notes("Notes", b.instrument(*player), 1)).collect();
    let keys = ["C-2", "E-3", "G-3", "A-2", "D-4", "F-3"];
    let cell = |n: usize| format!("{} .. 7F", keys[n % keys.len()]);
    let row = |shift: usize| (0..keys.len()).map(|n| cell(n + shift)).collect::<Vec<_>>().join(" | ");
    let text: String = (0..32).step_by(4).map(|n| format!("{n:02X}: {}\n", row(n / 4))).collect();
    let pattern = b.pattern("P", 32, &tracks, &text);
    b.play(pattern, 0.0);
    let song = Arc::new(b.build());

    std::env::remove_var("HUM_THREADS");
    let alone = hear(&mut engine, &everything(&song));
    assert!(peak(&alone[0]) > 0.01 && alone[0].len() > 3 * RATE as usize);
    // With 1 it says whether a second render is the same at all; the others, whether more threads change it.
    for threads in ["1", "4"] {
        std::env::set_var("HUM_THREADS", threads);
        let shared = hear(&mut engine, &everything(&song));
        for (a, b) in alone.iter().zip(&shared) {
            let differs = (0..a.len()).find(|at| a[*at].to_bits() != b[*at].to_bits());
            assert_eq!(differs, None, "with HUM_THREADS={threads}: the first frame that differs, of {}", a.len());
        }
    }
    std::env::remove_var("HUM_THREADS");
}
