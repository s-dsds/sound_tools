//! The drums alone: every track's, and every ready-made kit, its sixteen sounds one after the other
//! and then four bars.

use super::*;
use crate::presets::slug;
use crate::sound::{fade, loudness, peak};
use crate::tracks::Track;

/// Somebody who shows a kit: tempo, and four bars from bar 0 on.
fn four_bars(kit: &str) -> (f64, Drummer) {
    let t = Time { steps: 4, swing: 0.1, accents: &[0.7, 0.2, 0.44, 0.24] };
    let four = |p| t.bars(0, 4, p);
    match kit {
        "One Drop" => {
            let d = Drummer::new(kit, Feel::LAID_BACK, 0.0)
                .on(KICK, &[four("---- X--- ---- X---")])
                .on(STICK, &[t.bars(0, 3, "---- X--- ---- X--- | ---- X--- ---. X--."), t.bars(3, 4, "---- X--- ---- ----")])
                .on(SNARE_2, &[t.bars(3, 4, "---- ---- F-xx X-x-")])
                .on(FLOOR, &[t.bars(3, 4, "---- ---- ---- -x-X")])
                .fills(&[(14.0, 16.0)])
                .on(CLOSED, &[four("h-h- h-hh h-h- h-h- | h-h- h-hh h-h- h---")])
                .on(OPEN, &[four("---- ---- ---- ---- | ---- ---- ---- --x-")]);
            (74.0, d)
        }
        "Break Room" => {
            let d = Drummer::new(kit, Feel::EAGER, 0.0)
                .on(KICK, &[four("X--x ---- --x- ---- | X--- --x- --xx ----")])
                .on(SNARE, &[t.bars(0, 3, "---- X--. -.-- X--. | ---- X-.- .--. X-.x"), t.bars(3, 4, "---- X-.- xx-- ----")])
                .on(HIGH, &[t.bars(3, 4, "---- ---- --xx ----")])
                .on(FLOOR, &[t.bars(3, 4, "---- ---- ---- XxxX")])
                .fills(&[(14.0, 16.0)])
                .on(CLOSED, &[four("h-h- h-h- h-h- h-h- | h-h- h-h- h-h- h---")])
                .on(OPEN, &[four("---- ---- ---- ---- | ---- ---- ---- --x-")]);
            (122.0, d)
        }
        "Walking Brushes" => {
            let t = Time { steps: 2, swing: 0.7, accents: &[0.5, 0.25, 0.68, 0.36] };
            let d = Drummer::new(kit, Feel::SWINGING, 0.0)
                .on(SNARE_2, &[t.bars(0, 4, "x- x- x- x-")])
                .on(SNARE, &[t.bars(0, 2, "o- x. o- x.")])
                .on(RIDE, &[t.bars(2, 4, "h- hh h- hh")])
                .on(PEDAL, &[t.bars(0, 4, "-- x- -- x-")])
                .on(KICK, &[t.bars(0, 4, ".- .- .- .- | .- .- .- .o")]);
            (132.0, d)
        }
        "Two-Tone" => {
            let t = Time { steps: 4, swing: 0.0, accents: &[0.42, 0.15, 0.78, 0.18] };
            let d = Drummer::new(kit, Feel::DRIVING, 0.0)
                .on(KICK, &[t.bars(0, 4, "---- X--- ---- X--- | ---- X--- ---- X-x-")])
                .on(SNARE, &[t.bars(0, 3, "---- X--- ---- X--- | ---- X-.- --.- X-.."), t.bars(3, 4, "---- X--- BBBB X-X-")])
                .fills(&[(14.0, 16.0)])
                .on(CLOSED, &[t.bars(0, 2, "h-h- h-h- h-h- h-h-")])
                .on(RIDE, &[t.bars(2, 4, "h-h- h-h- h-h- h-h-")]);
            (150.0, d)
        }
        _ => {
            let d = Drummer::new(kit, Feel::POCKET, 0.0)
                .on(KICK, &[four("X--x --x- -x-- ---- | X--- --x- -xx- ----")])
                .on(SNARE, &[t.bars(0, 3, "---- X--. -.-- X--. | ---- X--. -.-. X-.-"), t.bars(3, 4, "---- X--. ---x XxXX")])
                .on(CLOSED, &[four("hhhh hhhh hhhh hhhh | hhhh hhhh hhhh hh-h")])
                .on(OPEN, &[four("---- ---- ---- ---- | ---- ---- ---- --x-")]);
            (102.0, d)
        }
    }
}

/// The sounds in the order of the pads, cymbals a little longer, and what follows them.
fn show(kit: &str) -> Result<Sound, String> {
    let (bpm, d) = four_bars(kit);
    d.check()?;
    let mut at = 0.1;
    let mut strokes = Vec::new();
    for pad in 0..pads_engine::BANK_PADS {
        strokes.push((at, pad, 0.9));
        at += if matches!(pad, OPEN | CRASH | RIDE) { 1.6 } else { 0.7 };
    }
    let bars = frames(16.0 * 60.0 / bpm + 1.5);
    let mut out = perform(&d.desk.kit, d.desk.controls, &strokes, frames(at) + bars);
    let played = d.render(bpm, 0.0, bars);
    for (to, from) in out.iter_mut().zip(&played) {
        to[frames(at)..].iter_mut().zip(from).for_each(|(a, b)| *a += b);
    }
    fade(&mut out, 0.0, 0.8);
    Ok(out)
}

/// As loud as [`LOUD`], or as loud as its peaks let it be: no limiter touches them.
fn even(mut sound: Sound) -> Sound {
    const LOUD: f32 = -18.0;
    let turn = crate::sound::gain(LOUD - loudness(&sound)).min(0.94 / peak(&sound).max(1e-6));
    sound.iter_mut().flatten().for_each(|x| *x *= turn);
    sound
}

/// Name and sound of everything there is of drums alone.
pub fn all(tracks: &[Track], wanted: impl Fn(&str) -> bool + Sync) -> Result<Vec<(String, Sound)>, String> {
    let kits: Vec<&str> = pads_engine::kits::kits().iter().map(|k| k.name).collect();
    let names: Vec<String> = (tracks.iter().map(|t| format!("drums-{}", t.name)))
        .chain(kits.iter().enumerate().map(|(i, k)| format!("kit-{}-{}", i + 1, slug(k))))
        .collect();
    let jobs: Vec<usize> = (0..names.len()).filter(|i| wanted(&names[*i])).collect();
    let made = crate::parallel(jobs.len(), |j| {
        let sound = match tracks.get(jobs[j]) {
            Some(t) => {
                let mut s = t.kit.render(t.bpm, t.from, t.frames());
                fade(&mut s, 0.0, (0.6 * t.tail).min(1.5));
                Ok(s)
            }
            None => show(kits[jobs[j] - tracks.len()]),
        };
        sound.map(|s| (names[jobs[j]].clone(), even(s)))
    });
    made.into_iter().collect()
}
