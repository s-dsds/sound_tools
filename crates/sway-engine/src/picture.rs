//! What an editor draws: where the voices are, and what the notches leave, from the settings and the turns alone.

use crate::law::gains;
use crate::moves;
use crate::params::*;
use crate::sway::LOSS_AT;
use crate::Settings;
use std::f64::consts::{FRAC_PI_2, TAU};

/// One voice: its delay in ms, how far it is in its turn (0 to 1), and the side it is heard on (0 left, 1 right).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voice {
    pub ms: f64,
    pub turn: f64,
    pub side: usize,
}

/// The voices of chorus or ensemble.
pub fn voices(s: &Settings, turns: [f64; 2]) -> Vec<Voice> {
    let depth = s.get(DEPTH);
    let (table, delays) = match s.choice(KIND) {
        CHORUS => (&moves::CHORUS[..], moves::chorus(turns[0], depth).to_vec()),
        ENSEMBLE => (&moves::ENSEMBLE[..], moves::ensemble(turns[0], turns[1], depth).to_vec()),
        _ => return Vec::new(),
    };
    table.iter().zip(delays).map(|(v, d)| Voice { ms: 1e3 * d, turn: (turns[0] + v.1).fract(), side: v.2 }).collect()
}

/// The amplitude of a tone of `hz` on one side, for phaser and flanger, over Low Keep and with Tone open.
pub fn response(s: &Settings, turn: f64, side: usize, hz: f64) -> f64 {
    let g = gains(s);
    let (depth, middle, width) = (s.get(DEPTH), s.get(MIDDLE).log2(), s.get(WIDTH));
    // How far one round turns the sound back.
    let (angle, dry_angle) = match s.choice(KIND) {
        PHASER => {
            let at = moves::phaser(turn, depth, middle, width)[side];
            (2.0 * s.stages() as f64 * (hz / at).atan(), 0.0)
        }
        FLANGER => {
            let through = s.on(THROUGH_ZERO);
            let zero = if through { 1e-3 * moves::ZERO } else { 0.0 };
            (TAU * hz * (zero + moves::flanger(turn, depth, middle, width, through)[side]), TAU * hz * zero)
        }
        _ => return 1.0,
    };
    // The loss of a round in the flanger, which also holds it back a little.
    let loss = if s.choice(KIND) == FLANGER { hz / LOSS_AT } else { 0.0 };
    let back = s.back() / loss.hypot(1.0);
    // wet = mid e / (1 - back l e), with e = exp(-j angle) and l the turn of the loss.
    let (sin, cos) = (-angle).sin_cos();
    let (round_sin, round_cos) = (-angle - loss.atan()).sin_cos();
    let (re, im) = (1.0 - back * round_cos, -back * round_sin);
    let whole = re * re + im * im;
    let (wet_re, wet_im) = (g.mid * (cos * re + sin * im) / whole, g.mid * (sin * re - cos * im) / whole);
    let (dry_im, dry_re) = (-dry_angle).sin_cos();
    (g.dry * dry_re + wet_re).hypot(g.dry * dry_im + wet_im)
}

/// Hz of the notches of a phaser without feedback on one side. In the sound those over 4 kHz lie a little lower, as
/// every digital filter's do.
pub fn notches(s: &Settings, turn: f64, side: usize) -> Vec<f64> {
    let at = moves::phaser(turn, s.get(DEPTH), s.get(MIDDLE).log2(), s.get(WIDTH))[side];
    let stages = s.stages();
    (0..stages / 2).map(|k| at * (FRAC_PI_2 * (2 * k + 1) as f64 / stages as f64).tan()).collect()
}
