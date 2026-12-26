//! How obvious each knob is: what turning a macro or the wheel all the way does to the picture of a
//! sound, level by level.

use crate::loudness::{db, Biquad, Sound};
use crate::{parallel, phrases, RATE};
use bass_engine::patch::MACROS;
use bass_engine::render::engine;
use bass_engine::Patch;

/// Two notes of two beats, the second one tied to the first, and a beat of tail.
fn play(p: &Patch, wheel: f32) -> Sound {
    let bpm = phrases::tempo(p);
    let beat = (60.0 / bpm * RATE) as usize;
    let mut e = engine(p, RATE);
    e.transport(bpm, Some(0.0));
    e.mod_wheel(wheel);
    let (mut l, mut r) = (vec![0.0; 5 * beat], vec![0.0; 5 * beat]);
    e.note_on(29, 0.9);
    e.process(&mut l[..2 * beat], &mut r[..2 * beat]);
    e.note_on(36, 0.9);
    e.note_off(29);
    e.process(&mut l[2 * beat..4 * beat], &mut r[2 * beat..4 * beat]);
    e.note_off(36);
    e.process(&mut l[4 * beat..], &mut r[4 * beat..]);
    [l, r]
}

/// Levels in dB of middle and side, in 14 bands from 90 Hz to 8 kHz, 25 ms apart.
fn picture(sound: &Sound) -> Vec<f32> {
    let mix = |sign: f32| -> Vec<f32> { sound[0].iter().zip(&sound[1]).map(|(l, r)| 0.5 * (l + sign * r)).collect() };
    let mut all = Vec::new();
    for x in [mix(1.0), mix(-1.0)] {
        for k in 0..14 {
            let y = Biquad::new('b', 90.0 * std::f64::consts::SQRT_2.powi(k), 2.0, RATE).run(&x);
            all.extend(y.chunks(1200).map(|c| db((c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).max(-50.0)));
        }
    }
    all
}

/// Average distance of two pictures in dB, where at least one of them shows something.
fn distance(a: &[f32], b: &[f32]) -> f32 {
    let seen: Vec<f32> = a.iter().zip(b).filter(|(a, b)| a.max(**b) > -49.0).map(|(a, b)| (a - b).abs()).collect();
    seen.iter().sum::<f32>() / seen.len().max(1) as f32
}

pub fn print(patches: &[(usize, &Patch)]) {
    println!("From 0 to 100 %, the average change of the picture in dB. Under 1 is hard to hear, 3 is plain.");
    let rows = parallel(patches, |&(_, p)| {
        let shot = |p: &Patch, wheel: f32| picture(&play(p, wheel));
        let mut row = format!("{:18} wheel {:4.1}", p.name, distance(&shot(p, 0.0), &shot(p, 1.0)));
        for n in (1..=MACROS).filter(|n| !p.macro_names[n - 1].starts_with("Macro ")) {
            let at = |v: f32| shot(&p.clone().with(&format!("macro{n}"), v), 0.0);
            row += &format!("  {} {:.1}", p.macro_names[n - 1], distance(&at(0.0), &at(1.0)));
        }
        row
    });
    rows.iter().for_each(|row| println!("{row}"));
}
