//! Mouths. Two or three strong resonances travel over a rich, driven wave.

use super::sound::*;
use super::{recipe, Recipe};
use std::f64::consts::TAU;

pub const ALL: &[Recipe] = &[
    recipe("Growl", "yoi", "Yoi", 96, yoi),
    recipe("Growl", "yah", "Yah", 64, yah),
    recipe("Growl", "wow", "Wow", 64, wow),
    recipe("Growl", "yeow", "Yeow", 96, yeow),
    recipe("Growl", "rrr", "Rrr", 160, rrr),
    recipe("Growl", "robot_talk", "Robot Talk", 128, robot_talk),
    recipe("Growl", "gargle", "Gargle", 128, gargle),
    recipe("Growl", "monster", "Monster", 64, monster),
    recipe("Growl", "neuro_throat", "Neuro Throat", 64, neuro_throat),
    recipe("Growl", "fm_growl", "FM Growl", 96, fm_growl),
    recipe("Growl", "jaw", "Jaw", 64, jaw),
    recipe("Growl", "snarl", "Snarl", 64, snarl),
    recipe("Growl", "bark", "Bark", 96, bark),
];

/// A mouth over a saw: resonate, overdrive so the resonance grows harmonics of its own and the
/// space between the pulses fills up, then resonate again to carve the mouth back out.
fn mouth(source: Sound, f: [f64; 3], drive: f64) -> Sound {
    let first = [Peak(f[0], 20.0, 5.0), Peak(f[1], 22.0, 8.0), Peak(f[2], 14.0, 9.0)];
    // The fourth is the hiss and spit above a mouth; it follows the tongue.
    let spit = 2500.0 + 1.3 * f[1];
    let second = [Peak(f[0], 10.0, 4.0), Peak(f[1], 13.0, 6.0), Peak(f[2], 9.0, 6.0), Peak(spit, 9.0, 3.5)];
    source.peaks(0.4, &first).drive(drive).peaks(0.24, &second).gain(|hz| 1.0 + (hz / 3000.0).min(2.5)).bass(0.75)
}

/// "Yoi": the tongue falls back and jumps forward again.
fn yoi(t: f64) -> Sound {
    let f = [track(&[290.0, 560.0, 300.0], t), track(&[2300.0, 760.0, 2500.0], t), track(&[3300.0, 2500.0, 3600.0], t)];
    mouth(Sound::saw().tilt(1.5), f, 3.0)
}

/// "Yah": the jaw drops.
fn yah(t: f64) -> Sound {
    let f = [track(&[270.0, 900.0], t), track(&[2500.0, 1350.0], t), track(&[3400.0, 2700.0], t)];
    mouth(Sound::saw().tilt(1.5), f, 3.0)
}

/// "Wow": lips open and close, everything rises and falls together.
fn wow(t: f64) -> Sound {
    let f = [track(&[260.0, 880.0, 260.0], t), track(&[560.0, 1700.0, 560.0], t), track(&[1900.0, 3400.0, 1900.0], t)];
    mouth(Sound::saw().tilt(1.0).low(slide(700.0, 6000.0, arch(t)), 0.8), f, 2.5)
}

/// "Yeow": wide open in the middle, dark at the end.
fn yeow(t: f64) -> Sound {
    let f = [
        track(&[280.0, 620.0, 950.0, 480.0, 270.0], t),
        track(&[2600.0, 2000.0, 1450.0, 850.0, 600.0], t),
        track(&[3700.0, 3000.0, 2800.0, 2500.0, 2200.0], t),
    ];
    mouth(Sound::pulse(0.2).tilt(1.5), f, 3.5)
}

/// A rolled R: the mouth flaps five times on its way open.
fn rrr(t: f64) -> Sound {
    let flap = arch((t * 5.0).fract());
    let open = slide(1.0, 1.9, t);
    let f = [slide(320.0, 640.0, flap) * open.sqrt(), slide(750.0, 1750.0, flap) * open, slide(2300.0, 3300.0, flap)];
    mouth(Sound::saw().tilt(1.5), f, 3.0).gain(move |hz| 1.0 + 0.6 * (flap - 0.5) * (hz / 1500.0).min(1.0))
}

/// Vowels in a row, a throat of three pulses per cycle: a robot reading a sentence.
fn robot_talk(t: f64) -> Sound {
    let f = [
        track(&[300.0, 850.0, 420.0, 330.0, 750.0, 280.0, 600.0], t),
        track(&[700.0, 1300.0, 2300.0, 900.0, 1900.0, 2700.0, 1000.0], t),
        track(&[2400.0, 2700.0, 3200.0, 2300.0, 2900.0, 3600.0, 2500.0], t),
    ];
    let source = Sound::draw(|p| {
        let x = (p * 3.0).fract();
        (if x < 0.22 { 1.0 } else { -0.3 }) * [1.0, 0.55, 0.8][(p * 3.0) as usize % 3]
    });
    mouth(source, f, 4.0)
}

/// Two mouths bubbling at different speeds.
fn gargle(t: f64) -> Sound {
    let (a, b) = (arch((t * 3.0).fract()), arch((t * 5.0).fract()));
    let f = [slide(350.0, 900.0, a), slide(900.0, 2600.0, b), slide(2400.0, 4200.0, a)];
    mouth(Sound::saw().tilt(2.0).times(|p| 1.0 + 0.7 * sine(4.0 * p)), f, 4.0)
}

/// Deep and hollow: only the odd harmonics have weight, low resonances creak upward.
fn monster(t: f64) -> Sound {
    let f = [slide(150.0, 420.0, t), slide(380.0, 1150.0, t), slide(850.0, 3000.0, ease(t))];
    let source = Sound::harmonics(|h| (if h % 2 == 1 { 1.0 } else { 0.3 } / (h as f64).powf(0.8), 0.0));
    mouth(source, f, 6.0)
}

/// One big whistle-like resonance with its shadow an octave and a half below: the neuro sweep.
fn neuro_throat(t: f64) -> Sound {
    let f = slide(260.0, 3600.0, t);
    Sound::saw()
        .tilt(1.0)
        .peaks(0.3, &[Peak(f, 26.0, 9.0), Peak(f * 0.36, 16.0, 6.0)])
        .drive(5.0)
        .dip(f * 0.6, 0.22, 0.9)
        .dip(f * 1.7, 0.3, 0.85)
        .bass(0.7)
}

/// Two-operator growl: the modulator follows the note, its strength opens and closes the mouth.
fn fm_growl(t: f64) -> Sound {
    let index = 0.5 + 15.0 * t.powf(1.3);
    let second = 5.0 * arch(t);
    let cry = slide(500.0, 2800.0, ease(t));
    Sound::draw(|p| {
        let m = (index * sine(p) + second * sine(3.0 * p)) / TAU;
        sine(2.0 * p + m) + 0.8 * sine(11.0 * p + 2.0 * m)
    })
    .peaks(0.6, &[Peak(cry, 12.0, 4.0), Peak(cry * 2.2, 10.0, 5.0)])
    .drive(2.0)
    .bass(0.7)
}

/// A wall of harmonics with a gap in it: the gap is the mouth, and it travels.
fn jaw(t: f64) -> Sound {
    let f = slide(300.0, 4200.0, t);
    Sound::saw()
        .tilt(2.5)
        .dip(f, 0.45, 0.97)
        .dip(f * 2.6, 0.35, 0.9)
        .peaks(1.0, &[Peak(f * 1.55, 14.0, 8.0), Peak(f * 0.62, 14.0, 7.0)])
        .drive(2.0)
        .dip(f, 0.4, 0.9)
        .bass(0.7)
}

/// Teeth: a wave folded over and over, with the folds pushed through a rising mouth.
fn snarl(t: f64) -> Sound {
    let fold = 1.0 + 5.0 * t;
    let f = [slide(400.0, 780.0, t), slide(950.0, 2400.0, ease(t)), slide(2600.0, 4200.0, t)];
    let source = Sound::draw(|p| (fold * (sine(p) + 0.35 * sine(2.0 * p) + 0.2 * t)).sin()).plus(Sound::saw(), 0.7);
    mouth(source, f, 3.0)
}

/// Short and square-jawed: opens fast, closes slowly.
fn bark(t: f64) -> Sound {
    let open = if t < 0.3 { ease(t / 0.3) } else { 1.0 - ease((t - 0.3) / 0.7) };
    let f = [slide(240.0, 1050.0, open), slide(700.0, 1900.0, open), slide(1700.0, 3100.0, open)];
    mouth(Sound::pulse(0.35).tilt(1.5).low(slide(900.0, 9000.0, open), 0.7), f, 4.0)
}
