//! What filters do to the spectrum, roughly: enough to draw a curve that tells the kinds apart
//! and shows where they sit. The real ones are in `bass_fx`.

/// A complex number, as (real, imaginary).
type C = (f32, f32);

fn mul(a: C, b: C) -> C {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}
fn div(a: C, b: C) -> C {
    let d = (b.0 * b.0 + b.1 * b.1).max(1e-12);
    ((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)
}
fn add(a: C, b: C) -> C {
    (a.0 + b.0, a.1 + b.1)
}
fn size(a: C) -> f32 {
    a.0.hypot(a.1)
}

/// The settings of a filter, in plain units.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    /// Index in `params::FILTERS`.
    pub kind: usize,
    pub cutoff: f32,
    pub reso: f32,
    pub morph: f32,
    pub mix: f32,
}

/// Lowest and highest frequency drawn.
pub const LOW: f32 = 20.0;
pub const HIGH: f32 = 20_000.0;

/// The frequency at `x` (0..=1) of a drawing.
pub fn hz(x: f32) -> f32 {
    LOW * (HIGH / LOW).powf(x)
}

/// Where a frequency is in a drawing (0..=1).
pub fn place(hz: f32) -> f32 {
    ((hz.max(1.0) / LOW).ln() / (HIGH / LOW).ln()).clamp(0.0, 1.0)
}

/// First three formants of A E I O U.
const VOWELS: [[f32; 3]; 5] =
    [[800.0, 1150.0, 2900.0], [400.0, 1700.0, 2600.0], [300.0, 2100.0, 3000.0], [450.0, 800.0, 2830.0], [325.0, 700.0, 2530.0]];

/// Loudness of frequency `f` after the filter, in dB, -60..=40.
pub fn filter_db(s: &Shape, f: f32) -> f32 {
    let w = f / s.cutoff.clamp(10.0, 24_000.0);
    let reso = s.reso.clamp(0.0, 1.0);
    // The usual second-order denominator, sharper with resonance.
    let q = 0.7 * (1.0 + 24.0 * reso * reso);
    let second = |q: f32| (1.0 - w * w, w / q);
    let ladder = |poles: i32, most: f32| {
        let one = (1.0, w);
        let mut all = one;
        for _ in 1..poles {
            all = mul(all, one);
        }
        let k = most * reso;
        let fat = 1.0 + s.morph.clamp(0.0, 1.0) * k * 0.8;
        div((fat, 0.0), add(all, (k, 0.0)))
    };
    let wet: C = match s.kind {
        0 => ladder(4, 3.85),
        // Two poles alone cannot ring: let it peak like a state variable filter.
        1 | 3 | 15 => div((1.0, 0.0), second(q)),
        2 => ladder(3, 7.4),
        4 => mul(div((1.0, 0.0), second(q)), div((1.0, 0.0), second(0.7))),
        5 => div((0.0, w / 0.7), second(q)),
        6 => {
            let band = div((0.0, w / 0.9), second(q.sqrt()));
            mul(band, band)
        }
        7 => div((-w * w, 0.0), second(q)),
        8 => mul(div((-w * w, 0.0), second(q)), div((-w * w, 0.0), second(0.7))),
        9 => div((1.0 - w * w, 0.0), second(0.4 + 3.0 * reso)),
        10 => add((1.0, 0.0), mul((1.0 + 6.0 * reso, 0.0), div((0.0, w / q), second(q)))),
        11 | 12 => {
            let g = (0.3 + 0.67 * reso) * if s.kind == 11 { 1.0 } else { -1.0 };
            let turn = std::f32::consts::TAU * w;
            let damp = 1.0 / (1.0 + s.morph * w * 0.3);
            div((1.0 - g.abs() * 0.5, 0.0), (1.0 - g * damp * turn.cos(), g * damp * turn.sin()))
        }
        13 => {
            // Allpass stages mixed with the dry sound: notches around the centre.
            let spread = 1.0 + 2.0 * s.morph.clamp(0.0, 1.0);
            let mut all = (1.0, 0.0);
            for stage in 0..8 {
                let u = w * spread.powf(stage as f32 / 3.5 - 1.0);
                all = mul(all, div((1.0, -u), (1.0, u)));
            }
            let g = 0.75 * reso;
            let fed = div(all, add((1.0, 0.0), mul((-g, 0.0), all)));
            mul((0.5, 0.0), add((1.0, 0.0), mul((1.0 - g, 0.0), fed)))
        }
        14 => {
            let at = s.morph.clamp(0.0, 1.0) * 4.0;
            let (a, b) = (at as usize, (at as usize + 1).min(4));
            let mut sum = (0.0, 0.0);
            for formant in 0..3 {
                let center = (VOWELS[a][formant] + (VOWELS[b][formant] - VOWELS[a][formant]) * at.fract()) * s.cutoff / 800.0;
                let u = f / center.max(1.0);
                let q = 4.0 + 16.0 * reso;
                sum = add(sum, div((0.0, [1.0, 0.7, 0.4][formant] * u / q), (1.0 - u * u, u / q)));
            }
            sum
        }
        // Phases only: a flat line, whatever it does to the attack.
        16 => (1.0, 0.0),
        17 => {
            let octaves = 0.25 + 1.25 * s.morph.clamp(0.0, 1.0);
            let q = 1.5 * 8f32.powf(reso);
            (0..6).fold((1.0, 0.0), |all, i| {
                let u = w * (octaves * (2.0 - i as f32)).exp2();
                mul(all, div((1.0 - u * u, (0.25 - 0.25 * reso) * u / q), (1.0 - u * u, u / q)))
            })
        }
        _ => (1.0, 0.0),
    };
    let mix = s.mix.clamp(0.0, 1.0);
    db(size(add((1.0 - mix, 0.0), mul((mix, 0.0), wet))))
}

fn db(gain: f32) -> f32 {
    let db = 20.0 * gain.max(1e-6).log10();
    if db.is_finite() { db.clamp(-60.0, 40.0) } else { 0.0 }
}

/// The settings of the equaliser, in plain units.
#[derive(Clone, Copy, Debug)]
pub struct Eq {
    pub low: (f32, f32),
    /// Frequency, gain, Q.
    pub mid: (f32, f32, f32),
    pub high: (f32, f32),
}

/// Loudness of frequency `f` after the equaliser, in dB.
pub fn eq_db(e: &Eq, f: f32) -> f32 {
    let shelf = |u: f32, gain: f32| gain / (1.0 + u * u);
    let u = f / e.mid.0.max(1.0);
    let off = (u - 1.0 / u.max(1e-6)) * e.mid.2.max(0.05);
    let bell = e.mid.1 / (1.0 + off * off);
    (shelf(f / e.low.0.max(1.0), e.low.1) + bell + shelf(e.high.0 / f.max(1.0), e.high.1)).clamp(-60.0, 60.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bass_engine::params::FILTERS;

    fn shape(kind: &str) -> Shape {
        let kind = FILTERS.iter().position(|k| *k == kind).unwrap();
        Shape { kind, cutoff: 800.0, reso: 0.6, morph: 0.0, mix: 1.0 }
    }

    #[test]
    fn low_filters_take_the_highs_and_high_filters_the_lows() {
        for kind in ["Ladder 24", "Ladder 12", "Acid", "Clean low 12", "Clean low 24", "Scream"] {
            let s = shape(kind);
            assert!(filter_db(&s, 8000.0) < filter_db(&s, 60.0) - 20.0, "{kind}");
            assert!(filter_db(&s, 60.0) > -16.0, "{kind}");
        }
        for kind in ["High 12", "High 24"] {
            assert!(filter_db(&shape(kind), 60.0) < -25.0 && filter_db(&shape(kind), 8000.0).abs() < 3.0, "{kind}");
        }
        for kind in ["Band 12", "Band 24"] {
            let s = shape(kind);
            assert!(filter_db(&s, 800.0) > filter_db(&s, 100.0) + 12.0 && filter_db(&s, 800.0) > filter_db(&s, 6400.0) + 12.0, "{kind}");
        }
    }

    #[test]
    fn resonance_raises_the_cutoff_and_a_notch_removes_it() {
        for kind in ["Ladder 24", "Clean low 12", "Peak"] {
            let sharp = Shape { reso: 0.9, ..shape(kind) };
            let around = |s: &Shape| (0..200).map(|i| filter_db(s, hz(i as f32 / 199.0))).fold(f32::MIN, f32::max);
            assert!(around(&sharp) > around(&Shape { reso: 0.0, ..sharp }) + 2.0, "{kind}");
        }
        assert!(filter_db(&shape("Notch"), 800.0) < -40.0);
    }

    #[test]
    fn every_kind_gives_sane_numbers_at_every_extreme() {
        for kind in 0..FILTERS.len() + 3 {
            for cutoff in [20.0, 800.0, 20_000.0] {
                for reso in [0.0, 1.0] {
                    for morph in [0.0, 0.5, 1.0] {
                        for i in 0..=40 {
                            let v = filter_db(&Shape { kind, cutoff, reso, morph, mix: 1.0 }, hz(i as f32 / 40.0));
                            assert!((-60.0..=40.0).contains(&v), "kind {kind}: {v}");
                        }
                    }
                }
            }
        }
        for f in [20.0, 1000.0, 20_000.0] {
            assert!(filter_db(&Shape { mix: 0.0, ..shape("Ladder 24") }, f).abs() < 1e-3, "all dry is flat");
        }
    }

    #[test]
    fn the_equaliser_lifts_what_it_should() {
        let e = Eq { low: (120.0, 6.0), mid: (900.0, -9.0, 2.0), high: (5000.0, 3.0) };
        assert!((eq_db(&e, 25.0) - 6.0).abs() < 0.6);
        assert!((eq_db(&e, 900.0) + 9.0).abs() < 0.6);
        assert!((eq_db(&e, 19_000.0) - 3.0).abs() < 0.6);
    }

    #[test]
    fn frequencies_and_places_are_each_others_inverse() {
        for f in [20.0, 440.0, 20_000.0] {
            assert!((hz(place(f)) / f - 1.0).abs() < 1e-3);
        }
        assert_eq!((place(0.0), place(f32::MAX)), (0.0, 1.0));
    }
}
