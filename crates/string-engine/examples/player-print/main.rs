//! Prints what the player's hands do as guitar tab over time, to read with a musician's eye.
//!
//! ```text
//! cargo run -p string-engine --example player-print              # all scenes
//! cargo run -p string-engine --example player-print -- one-drop  # those with this in their name
//! ... -- one-drop --raw --set play_human=0 --set groove_feel=12
//! ```
//!
//! A bar is a row, a sixteenth is 8 characters. On the strings: `7` struck, `x` struck dead, `X`
//! the flat hand, `<7>` a harmonic, `h7` `p5` hammered on and pulled off, `/7` `\5` slid, `b`
//! pushed up, `=7` bowed, `.` let go or damped. Under them the hand: `v` down, `^` up and how hard
//! (0-9), then knocks, splashes, echo throws and the pedal (0-99).

mod scenes;
mod tab;

use scenes::Scene;
use string_engine::player::Player;

const SAMPLE_RATE: f64 = 48_000.0;

/// Plays a scene in blocks of an odd size, as a host would.
fn play(scene: &Scene) -> Vec<(f64, string_engine::player::Action)> {
    let mut player = Player::new(scene.patch.kind, SAMPLE_RATE);
    player.set_grooves(&scene.patch.grooves);
    player.set_values(&scene.patch.values);
    let frame = |beat: f64| (beat * 60.0 / scene.bpm * SAMPLE_RATE).round() as usize;
    let mut events = Vec::new();
    for n in &scene.notes {
        events.push((frame(n.beat), n.key, Some(n.velocity)));
        events.push((frame(n.beat + n.beats), n.key, None));
    }
    // An end comes before a start at the same time.
    events.sort_by_key(|e| (e.0, e.2.is_some()));
    let end = frame(scene.beats) + SAMPLE_RATE as usize / 2;
    let mut out = Vec::new();
    let (mut now, mut next) = (0, 0);
    while now < end {
        while let Some((_, key, velocity)) = events.get(next).filter(|e| e.0 <= now) {
            match velocity {
                Some(v) => player.note_on(*key, *v),
                None => player.note_off(*key),
            }
            next += 1;
        }
        let until = events.get(next).map_or(end, |e| e.0).min(now + 113).min(end);
        let beat = now as f64 / SAMPLE_RATE * scene.bpm / 60.0;
        player.transport(scene.bpm, scene.song.then_some(beat));
        player.advance(until - now, |offset, action| out.push(((now + offset) as f64 / SAMPLE_RATE, action)));
        now = until;
    }
    out
}

fn main() {
    let mut wanted = Vec::new();
    let mut values = Vec::new();
    let mut raw = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--raw" => raw = true,
            "--set" => values.push(args.next().unwrap_or_default()),
            _ => wanted.push(arg),
        }
    }
    for mut scene in scenes::all() {
        if !wanted.is_empty() && !wanted.iter().any(|w| scene.name.contains(w.as_str())) {
            continue;
        }
        for v in &values {
            if let Some((key, value)) = v.split_once('=') {
                if let (Some(_), Ok(value)) = (scene.patch.get(key), value.parse()) {
                    scene.patch.set(key, value);
                }
            }
        }
        let actions = play(&scene);
        println!("\n== {} ({:?}, {} bpm)\n   {}\n", scene.name, scene.patch.kind, scene.bpm, scene.about);
        if raw {
            for (t, a) in &actions {
                println!("{:9.1} ms  beat {:7.3}  {a:?}", t * 1000.0, t * scene.bpm / 60.0);
            }
        } else {
            print!("{}", tab::write(scene.patch.kind, &actions, scene.bpm, scene.beats));
        }
    }
}
