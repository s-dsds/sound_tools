//! Cymbals as pieces of metal: a thin, slightly domed plate of cast bronze with a free edge and a
//! bell. Its size and thickness say where its modes are and how close together, how soon the air
//! takes the high ones away and how little it hears of the low ones.

use super::bank::{Bank, Mode, LANES};
use super::skin_table::SkinTable;
use crate::dsp::{hash, Rng};
use std::f32::consts::PI;
use std::ops::Range;
use std::sync::OnceLock;

/// Kilograms per cubic metre, and metres per second along a sheet of it.
const DENSITY: f32 = 8600.0;
const ALONG: f32 = 3800.0;
const SOUND: f32 = 343.0;
/// Air: its density times its speed of sound.
const AIR: f32 = 412.0;

/// A way a free plate moves: `m` lines across; `j` radians from the middle to the edge; `size`,
/// one over the root of its mean square; whether only the edge moves.
struct Shape {
    m: usize,
    j: f32,
    size: f32,
    edge: bool,
}

/// From here on the waves are so short that a cymbal, never quite round nor even, has no regular
/// shapes any more: every spot moves as chance has it.
const SMALL: f32 = 30.0;

/// How far a shape with these numbers is out at `r` (0 to 1), before its size.
fn out(t: &SkinTable, m: usize, j: f32, r: f32) -> f32 {
    // Next to a free edge a bending wave swings wider.
    t.j(m, j * r) * (1.0 + 0.8 * (-(1.0 - r) * j).exp())
}

/// The shapes from the lowest up. They follow those of a skin, whose edge is held, with a free edge's
/// longer waves.
fn shapes() -> &'static [Shape] {
    static LIST: OnceLock<Vec<Shape>> = OnceLock::new();
    LIST.get_or_init(|| {
        let t = SkinTable::get();
        let mut list = vec![];
        for s in &t.shapes {
            let m = s.m as f32;
            let edge = s.j < m + 2.5 * m.cbrt() + 1.2;
            if edge && s.m < 2 {
                continue;
            }
            let j = s.j - if edge { 2.95 } else { 2.5 };
            let mean = (0..64).map(|i| (i as f32 + 0.5) / 64.0).map(|r| 2.0 * r * out(t, s.m, j, r).powi(2)).sum::<f32>() / 64.0;
            let mean = mean * if s.m == 0 { 1.0 } else { 0.5 };
            list.push(Shape { m: s.m, j, size: mean.max(1e-9).sqrt().recip(), edge });
        }
        list.retain(|s| s.j < SMALL);
        list.sort_by(|a, b| a.j.total_cmp(&b.j));
        list
    })
}

/// Builds the list; not for the audio thread.
pub fn prepare() {
    shapes();
}

/// One cymbal and where it is struck.
#[derive(Clone, Copy, Debug)]
pub struct Plate {
    /// Metres.
    pub radius: f32,
    pub thick: f32,
    /// How many times higher everything is than the metal says.
    pub pitch: f32,
    /// Hz below which the dome keeps the metal from bending in and out.
    pub dome: f32,
    /// Seconds in which the low part falls by 60 dB.
    pub decay: f32,
    /// Part of the energy the metal and what sticks to it keep per radian.
    pub dull: f32,
    /// Hz from which it loses still more: thin metal gives its high part to the air and the felt.
    pub tired: f32,
    /// Per second: what somebody or something touching it takes.
    pub held: f32,
    /// 0 to 1: how uneven the hammering is.
    pub uneven: f32,
    /// Which of all cymbals like it.
    pub which: u32,
    /// Where it is struck: how far out, and which way round.
    pub place: f32,
    pub angle: f32,
    /// How much of the stick lands, metres: waves shorter than that hardly notice it.
    pub wide: f32,
    /// How loud the bell is, 0 to 1.
    pub bell: f32,
    /// How much more of the high ones is heard than of the low: 0 for the plain metal, up to 0.6
    /// for freshly lathed, down to -0.6 for old and dirty.
    pub shine: f32,
    /// How many modes it may have, and how loud the microphones hear it.
    pub modes: usize,
    pub heard: f32,
    /// How much of the struck spot itself the close microphone gets.
    pub spot: f32,
    /// How strongly the places along the edge are tied to its modes (for what touches it there).
    pub rim: f32,
    /// Whether the smallest waves lie still on the metal, so that the stick finds others when it lands a finger's
    /// width further on. Without it they are as strong wherever it lands.
    pub field: bool,
    /// dB more of what is above some 8 kHz.
    pub air: f32,
}

/// Where the modes went, and how much the metal resists being stretched.
pub struct Metal {
    pub groups: Range<usize>,
    pub stiff: f32,
}

/// The ear cannot follow more modes than this in the space of a critical band; it hears noise. High
/// up a few that wander do for that.
const DENSE: f32 = 9.0;

/// Adds the modes of a cymbal.
pub fn build(bank: &mut Bank, p: &Plate) -> Metal {
    let t = SkinTable::get();
    let start = bank.cut();
    let bend = p.thick * ALONG / 12f32.sqrt();
    let area = PI * p.radius * p.radius;
    let weight = DENSITY * p.thick;
    let mass = weight * area;
    let unit = mass.sqrt().recip();
    // Above this the waves in the metal are faster than those in the air, and drive them well.
    let meets = SOUND * SOUND / bend / (2.0 * PI);
    let mut rng = Rng::new(hash(p.which));
    let turn = |j: f32, edge: bool| {
        let flat = bend * (j / p.radius).powi(2);
        let dome = 2.0 * PI * p.dome * if edge { 0.12 } else { 1.0 };
        (flat * flat + dome * dome).sqrt() * p.pitch
    };
    let turn_of = |s: &Shape| turn(s.j, s.edge);
    let last = 2.0 * PI * 17_500.0;
    // How many of the plate's modes there are per Hz, both of each pair; how many to keep.
    let per_hz = area / (2.0 * bend * p.pitch);
    let keep = |w: f32| {
        let hz = w / (2.0 * PI);
        let band = 24.7 * (0.00437 * hz + 1.0);
        (DENSE / (1.0 + (hz / 5500.0).powi(2)).sqrt() / (per_hz * band)).min(1.0)
    };
    // One in eight tells enough about how many that would be.
    let mut wanted: f32 = shapes().iter().step_by(8).map(turn_of).filter(|w| *w < last).map(|w| 16.0 * keep(w)).sum();
    let small = turn(SMALL, false);
    let step = (last - small).max(0.0) / 16.0;
    wanted += (0..16).map(|i| keep(small + (i as f32 + 0.5) * step)).sum::<f32>() * step / (2.0 * PI) * per_hz;
    let thinner = (p.modes as f32 / wanted).min(1.0);

    let add = |bank: &mut Bank, rng: &mut Rng, w: f32, m: usize, at: f32, tap: f32, slope: f32, many: f32| {
        let hz = w / (2.0 * PI);
        let y = (hz / meets).powf(1.9);
        // Longer waves in the air than the cymbal is wide run round its edge and cancel.
        let wide = (w * p.radius / SOUND).powi(2);
        let sends = y / (1.0 + y) * (wide / (1.0 + wide)).powi(4 + (m as i32).min(4));
        // Among modes of one pitch a few send their sound off well, and are soon done; most do it badly
        // and go on for long. That is the ping of a ride above its wash.
        let u = rng.unit();
        let sends = sends * (0.1 + 2.7 * u * u);
        // The felt it sits on takes from the slowest.
        let loss = 6.91 / p.decay * (1.0 + (260.0 / hz).powi(2)) + 0.5 * p.dull * w * (1.0 + (hz / p.tired).powi(2)) + p.held + 0.3 * AIR * sends / weight;
        // A metre away; which way a mode sends its sound is as good as chance.
        let heard = p.heard * (hz / 3000.0).powf(p.shine);
        let heard = if p.air == 0.0 {
            heard
        } else {
            let x = (hz / 8000.0).powi(4);
            heard * (1.0 + (crate::dsp::db(p.air) - 1.0) * x / (1.0 + x))
        };
        let far = heard * AIR * (sends / (4.0 * PI * weight)).sqrt() * 1.7;
        // Two places hear the same of a long wave and different things of a short one.
        let apart = (hz / 900.0).min(1.0) * 0.8;
        let one = rng.noise();
        let (left, right) = (far * one, far * (one * (1.0 - apart) + rng.noise() * apart) * (1.0 + 0.6 * apart * (1.0 - apart)));
        let root = many.sqrt();
        let at = at / (1.0 + (w / (bend * p.pitch)).sqrt() * p.wide).powi(2);
        // The close one also gets the spot itself.
        let near = 3.0 * far * rng.noise() + heard * p.spot * 1.2e-3 * w.min(6.0e4) * at;
        let mode = Mode { hz: f64::from(hz), loss: f64::from(loss), at: at * root, tap: tap * root, near, left, right };
        if let Some(k) = bank.add(&mode) {
            bank.bend(k, slope * root / (1.0 + (hz / 5900.0).powi(2)).powf(0.36));
            bank.stand_for(k, 2.0 * (many - 1.0) / per_hz);
        }
    };

    let mut owed = 0.0f32;
    let mut many = 0.0f32;
    for s in shapes() {
        let w = turn_of(s);
        if w >= last || bank.room() < 10 {
            break;
        }
        let share = keep(w) * thinner;
        // Every mode with lines across comes twice, a quarter wave apart; bent metal does not have
        // them at quite the same pitch.
        let twice = if s.m == 0 { 1 } else { 2 };
        let apart = rng.noise() * (0.002 + 0.02 * p.uneven);
        let off = 1.0 + rng.noise() * (0.004 + 0.05 * p.uneven);
        let turned = rng.unit() * PI;
        for half in 0..twice {
            many += 1.0;
            owed += share;
            if owed < 1.0 {
                continue;
            }
            owed -= 1.0;
            let wave = |angle: f32| (s.m as f32 * angle + turned + half as f32 * 0.5 * PI).cos();
            let lane = bank.room() % LANES;
            let edge = if p.rim == 0.0 { 0.0 } else { out(t, s.m, s.j, 0.97) * s.size * unit };
            // Each place along the edge is tied to one mode in eight, and so to each more strongly.
            let tap = p.rim * edge * wave(2.0 * PI * lane as f32 / LANES as f32) * (LANES as f32).sqrt();
            let slope = s.j / p.radius * unit * rng.noise() * 1.7;
            let w = w * off * if half == 0 { 1.0 + apart } else { 1.0 - apart };
            let shape = out(t, s.m, s.j, p.place) * s.size * unit;
            add(bank, &mut rng, w, s.m, shape * wave(p.angle), tap, slope, many);
            many = 0.0;
        }
    }
    let mut w = small;
    // Their second half, a quarter wave on: drawn from dice of its own.
    let mut second = Rng::new(hash(p.which ^ 0x3b1d));
    let along = p.radius * p.place * (1.0 + p.angle);
    while bank.room() > 10 {
        let many = 1.0 / (keep(w) * thinner);
        w += 2.0 * PI * many / per_hz * (0.4 + 1.2 * rng.unit());
        if w >= last {
            break;
        }
        let j = p.radius * (w / (bend * p.pitch)).sqrt();
        let mut swing = |r: f32| (1.0 + 0.8 * (-(1.0 - r) * j).exp()) * unit * 1.73 * rng.noise();
        let (at, tap) = (swing(p.place), swing(0.97));
        let at = if p.field {
            let other = unit * 1.73 * second.noise();
            let (s, c) = (j / p.radius * along).sin_cos();
            at * c + other * s
        } else {
            at
        };
        let slope = j / p.radius * unit * rng.noise() * 1.7;
        add(bank, &mut rng, w, 9, at, p.rim * tap * (LANES as f32).sqrt(), slope, many);
    }
    // The bell is thick and tight: a few notes of its own that only a blow on it sets off well.
    let on_bell = ((0.34 - p.place) / 0.2).clamp(0.0, 1.0);
    let bell = p.bell * (0.1 + 0.9 * on_bell);
    let high = p.pitch * (p.thick / 0.0015).powf(0.5) * (0.25 / p.radius).powf(0.4);
    for (hz, level) in [(560.0, 0.5), (955.0, 0.8), (1490.0, 1.0), (2230.0, 0.9), (3120.0, 0.7), (4290.0, 0.5)] {
        if bank.room() == 0 {
            break;
        }
        let hz = hz * high * (1.0 + 0.03 * rng.noise());
        let far = p.heard * AIR * (0.35 / (4.0 * PI * weight)).sqrt();
        let way = if rng.noise() < 0.0 { -1.0 } else { 1.0 };
        bank.add(&Mode {
            hz: f64::from(hz),
            loss: f64::from(6.91 / (0.55 * p.decay).min(2.6) + 0.5 * p.dull * 2.0 * PI * hz + p.held),
            at: bell * level * 2.0,
            tap: 0.0,
            near: 3.0 * far * way,
            left: far,
            right: far * way,
        });
    }
    let groups = start..bank.cut();
    Metal { groups, stiff: 0.5 * DENSITY * ALONG * ALONG * p.thick * area }
}

/// The stick itself, which sounds too when it lands on something hard: added to the modes it hits, so
/// that it gives way as they do.
pub fn stick(bank: &mut Bank, loud: f32, ring: f32) {
    // A hickory stick, both ends free.
    for (hz, level) in [(338.0, 0.6), (932.0, 1.0), (1826.0, 1.0), (3020.0, 0.8), (4510.0, 0.6), (6300.0, 0.4)] {
        bank.add(&Mode { hz, loss: 6.91 / f64::from(ring) * (0.7 + hz / 3000.0), at: 7.0, tap: 0.0, near: loud * level * 0.9, left: loud * level * 0.3, right: loud * level * 0.3 });
    }
}

#[cfg(test)]
mod tests {
    use super::super::stretch::Stretch;
    use super::*;

    const RIDE: Plate = Plate {
        radius: 0.254,
        thick: 0.0016,
        pitch: 1.0,
        dome: 300.0,
        decay: 6.0,
        dull: 3e-4,
        tired: 1.0e6,
        held: 0.0,
        uneven: 0.1,
        which: 1,
        place: 0.6,
        angle: 0.0,
        wide: 0.0,
        bell: 0.5,
        shine: 0.0,
        modes: 380,
        heard: 1.0,
        spot: 1.0,
        rim: 0.0,
        field: false,
        air: 0.0,
    };

    #[test]
    fn a_ride_has_its_lowest_modes_where_a_ride_has_them_and_more_than_it_needs_above() {
        let mut bank = Bank::new(48_000.0);
        build(&mut bank, &RIDE);
        let mut hz: Vec<f32> = bank.list().iter().map(|m| m.0).collect();
        hz.sort_by(f32::total_cmp);
        assert!((25.0..90.0).contains(&hz[0]), "{}", hz[0]);
        assert!(hz.len() > 200, "{} modes", hz.len());
        for (a, least) in [(800.0f32, 12), (2000.0, 12), (5000.0, 10), (10_000.0, 7)] {
            let band = 24.7 * (0.00437 * a + 1.0);
            let n = hz.iter().filter(|h| (*h - a).abs() < band).count();
            assert!(n >= least, "{n} modes in two bands around {a} Hz");
        }
    }

    #[test]
    fn stretching_hands_energy_on_but_makes_none() {
        let mut bank = Bank::new(48_000.0);
        let metal = build(&mut bank, &Plate { decay: 1e6, dull: 0.0, thick: 0.001, ..RIDE });
        let mut stretch = Stretch::new(&bank, metal.groups.clone(), 10.0 * metal.stiff);
        let mut step = |bank: &mut Bank, push: f32| {
            stretch.step(bank, metal.groups.clone(), push, &[0.0; LANES]);
            2.0 * bank.strain(metal.groups.clone()) + 0.5 * stretch.energy()
        };
        let first = step(&mut bank, 0.08);
        let later = (0..4800).map(|_| step(&mut bank, 0.0)).last().unwrap();
        assert!(first > 1e-3 && later < 1.001 * first, "{first} J, later {later} J");
    }
}
