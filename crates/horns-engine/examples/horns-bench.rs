//! What the parts cost: nanoseconds per sample of the model, and the share of one core a held
//! note of the whole section takes. `cargo run --release -p horns-engine --example horns-bench`

use horns_engine::bell::Bell;
use horns_engine::gesture::{Lead, Style};
use horns_engine::horn::Horn;
use horns_engine::instrument;
use horns_engine::params::{defaults, Articulation, PLAYERS, PLAYER_NAMES};
use horns_engine::player::{Cue, Player, Touch};
use horns_engine::{render, Patch};
use std::hint::black_box;
use std::time::Instant;

const N: usize = 96_000;

fn time(what: &str, mut each: impl FnMut() -> f32) {
    // The best of a few: whatever else the machine does only makes it slower.
    let best = (0..5).map(|_| {
        let start = Instant::now();
        (0..N).for_each(|_| {
            black_box(each());
        });
        start.elapsed().as_secs_f64()
    });
    println!("{what:24} {:7.1} ns", best.fold(f64::MAX, f64::min) / N as f64 * 1e9);
}

fn main() {
    let mut x = 1.0f64;
    time("a square root (scale)", || {
        x = (x + 1.0).sqrt();
        x as f32
    });
    let mut bell = Bell::new(96_000.0);
    time("bell", || bell.tick(black_box(0.1)));
    let values = defaults();
    let lead = Lead::read(&values);
    for who in 0..PLAYERS {
        let mut horn = Horn::new(instrument::of(who), 96_000.0);
        horn.jump(60.0, 0.7, 1.0);
        time(&format!("{} model", PLAYER_NAMES[who]), || horn.tick(0.0) as f32);
        let style = Style::read(&values, who);
        let mut player = Player::new(who, 0, 96_000.0);
        player.cue(Cue::Start { key: 60, velocity: 0.8, how: Articulation::Plain }, &style, &lead);
        time(&format!("{} player", PLAYER_NAMES[who]), || player.sample(&style, &lead, &Touch::default()));
    }
    let new = Patch::init().pick("breath_tone", "Clean").pick("sax_reed", "Open");
    for (what, patch) in [("the section on one note", Patch::init()), ("the same, clean and open", new)] {
        let mut e = render::engine(&patch, 48_000.0);
        e.note_on(60, 0.8);
        let (mut l, mut r) = ([0.0; 480], [0.0; 480]);
        let best = (0..100).map(|_| {
            let start = Instant::now();
            e.process(&mut l, &mut r);
            start.elapsed().as_secs_f64()
        });
        println!("{what}: {:.1} % of a core at 48 kHz", 100.0 * best.fold(f64::MAX, f64::min) / 0.01);
    }
}
