//! The engine in a song: chords on the beat, pauses, new tempos.

mod common;
use common::*;
use string_engine::patch::{Grid, Groove, Step};
use string_engine::render::engine;
use string_engine::{Engine, Kind, Patch};

/// Nothing by chance, and a pattern that strikes on the first beat of each bar and nowhere else.
fn on_the_one(kind: Kind, style: &str, feel: f32) -> Patch {
    let mut g = Groove::empty();
    (g.grid, g.len) = (Grid::Eighth, 8);
    g.steps[0] = Step { on: true, style: kind.style_named(style).unwrap() as u8, velocity: 0.8, length: 3.0, ..Step::OFF };
    let p = dry(kind).groove(0, g).with("groove_on", 1.0).with("groove_vary", 0.0).with("groove_swing", 0.0);
    p.with("groove_feel", feel).with("play_right_keys", 1.0)
}

/// Plays up to a frame as a host does: in blocks of its own, with the place in the song at each.
fn until(e: &mut Engine, bpm: f64, at: &mut usize, end: usize, out: &mut Vec<f32>) {
    while *at < end {
        let n = 512.min(end - *at);
        e.transport(bpm, Some(*at as f64 / SR * bpm / 60.0));
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        e.process(&mut l, &mut r);
        out.extend(l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)));
        *at += n;
    }
    e.transport(bpm, Some(*at as f64 / SR * bpm / 60.0));
}

/// Bars of one chord after another, changed on the first frame of each: the peak around each change
/// in dB, and how many strokes the hand made for it.
fn changes(patch: &Patch, bpm: f64, chords: [&[u8]; 2]) -> Vec<(f64, u8)> {
    let mut e = engine(patch, SR);
    let (mut at, mut x, mut out) = (0, Vec::new(), Vec::new());
    e.transport(bpm, Some(0.0));
    chords[0].iter().for_each(|k| e.note_on(*k, 0.8));
    for bar in 1..=4 {
        let on = (bar as f64 * 4.0 * 60.0 / bpm * SR).ceil() as usize;
        until(&mut e, bpm, &mut at, on - 2400, &mut x);
        let strokes = e.telemetry().strokes;
        until(&mut e, bpm, &mut at, on, &mut x);
        chords[(bar - 1) % 2].iter().for_each(|k| e.note_off(*k));
        chords[bar % 2].iter().for_each(|k| e.note_on(*k, 0.8));
        until(&mut e, bpm, &mut at, on + 7200, &mut x);
        out.push((db(peak(&x[on - 2400..on + 7200])), e.telemetry().strokes.wrapping_sub(strokes)));
    }
    out
}

#[test]
fn a_chord_change_on_the_beat_is_one_downbeat_as_loud_as_any() {
    std::thread::scope(|scope| {
        for kind in Kind::INSTRUMENTS {
            scope.spawn(move || {
                let chords: [&[u8]; 2] = if kind.is_guitar() { [&[57, 60, 64], &[55, 59, 62]] } else { [&[33], &[38]] };
                let style = if kind.is_guitar() { "strum" } else { "finger" };
                // Of these tempos only 120 has its beats on the engine's own grid.
                for bpm in [97.3, 120.0, 124.0] {
                    for chords in [chords, [chords[0], chords[0]]] {
                        let straight = changes(&on_the_one(kind, style, 0.0), bpm, chords);
                        let ahead = changes(&on_the_one(kind, style, -20.0), bpm, chords);
                        assert!(straight.iter().chain(&ahead).all(|c| c.1 == 1), "{kind:?} {bpm} bpm: {straight:.1?} {ahead:.1?}");
                        // Two chords are not of one level anyway: against the louder one. A string that
                        // is let go of a fourth down has more of a swing than one struck there.
                        // And no two strokes are alike.
                        let limit = if kind == Kind::Roots { 3.5 } else { 2.6 };
                        let most = |x: &[(f64, u8)]| x.iter().map(|c| c.0).fold(-140.0, f64::max);
                        let near = (most(&ahead) - most(&straight)).abs() < limit;
                        assert!(near, "{kind:?} {bpm} bpm, {chords:?}: {straight:.1?}, running ahead {ahead:.1?}");
                    }
                }
            });
        }
    });
}

#[test]
fn a_phrase_after_a_pause_begins_with_its_key() {
    // Without a song. The engine sleeps in the pause, and must not think that no time went by.
    for kind in Kind::INSTRUMENTS {
        for (held, pause) in [(1.8, 0.7), (0.65, 3.0), (1.1, 9.0)] {
            let style = if kind.is_guitar() { "stab" } else { "finger" };
            let mut e = engine(&on_the_one(kind, if kind == Kind::Offbeat { "chop" } else { style }, 0.0), SR);
            e.transport(120.0, None);
            keys(kind).iter().for_each(|k| e.note_on(*k, 0.8));
            run(&mut e, held);
            keys(kind).iter().for_each(|k| e.note_off(*k));
            run(&mut e, pause);
            let slept = e.is_idle();
            keys(kind).iter().for_each(|k| e.note_on(*k, 0.8));
            let x = run(&mut e, 0.02);
            assert!(peak(&x[0]) > 0.01, "{kind:?}: silent for 20 ms after a pause of {pause} s (slept: {slept})");
        }
    }
}

#[test]
fn a_key_just_after_a_beat_gets_its_step_from_a_sleeping_engine_too() {
    let kind = Kind::Roots;
    for (late, plays) in [(0.02, true), (0.2, false)] {
        let mut e = engine(&on_the_one(kind, "finger", 0.0), SR);
        let (mut at, mut x) = (0, Vec::new());
        until(&mut e, 120.0, &mut at, (SR * (4.0 + late)) as usize, &mut x);
        assert!(e.is_idle());
        e.note_on(33, 0.8);
        assert_eq!(peak(&run(&mut e, 0.05)[0]) > 0.02, plays, "{late} s late");
    }
}

#[test]
fn the_first_echo_after_a_new_tempo_is_on_the_new_beat() {
    let kind = Kind::Roots;
    let patch = dry(kind).with("echo_on", 1.0).pick("echo_time", "1/4").with("echo_send", 1.0).with("echo_wear", 0.0);
    let patch = patch.with("echo_duck", 0.0).with("play_style", 5.0).with("master_weight", 0.0);
    let echo = |before: f64| {
        let mut e = engine(&patch, SR);
        e.transport(before, None);
        e.note_on(45, 0.8);
        run(&mut e, 0.1);
        e.note_off(45);
        assert!(until_idle(&mut e, 40.0).is_some());
        e.transport(90.0, None);
        e.note_on(45, 0.8);
        run(&mut e, 0.1);
        e.note_off(45);
        let x = mono(&run(&mut e, 1.0));
        // From 0.3 s after the key on, there is nothing but the echo.
        0.1 + (0..x.len()).skip(9600).find(|i| x[*i].abs() > 0.02).expect("an echo") as f64 / SR
    };
    let (same, new) = (echo(90.0), echo(180.0));
    assert!((same - 60.0 / 90.0).abs() < 0.03 && (same - new).abs() < 0.003, "{same:.3} s, after another tempo {new:.3} s");
}
