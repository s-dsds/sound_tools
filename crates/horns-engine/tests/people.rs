//! Who plays: other people in other seats, a section that parts, a soloist who shapes a line.

mod common;
use common::*;
use horns_engine::horn::hz;
use horns_engine::measure::{db, rms};
use horns_engine::render::{render, RenderNote};
use horns_engine::{Articulation, Patch};

/// Largest likeness of two sounds over shifts of up to 5 ms, 0..=1.
fn alike(a: &[f32], b: &[f32]) -> f64 {
    let reach = (0.005 * SR) as usize;
    let mid = &a[reach..a.len() - reach];
    let likeness = |shift: usize| {
        let other = &b[shift..shift + mid.len()];
        let dot: f64 = mid.iter().zip(other).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum();
        dot / (mid.len() as f64 * rms(mid) * rms(other))
    };
    (0..2 * reach).step_by(4).map(|s| likeness(s).abs()).fold(0.0, f64::max)
}

fn seated(patch: &Patch, seat: f32) -> [Vec<f32>; 2] {
    let line: Vec<RenderNote> = [60, 63, 67, 65].iter().enumerate().map(|(i, k)| RenderNote::new(i as f64, 0.9, *k, 0.8)).collect();
    render(&patch.clone().with("seat", seat), SR, &line, 120.0, 2.2)
}

#[test]
fn two_sections_in_other_seats_are_other_people() {
    let patch = Patch::init().pick("breath_tone", "Clean").pick("sax_reed", "Open").with("section_spread", 0.4);
    let (first, again, other) = (seated(&patch, 0.0), seated(&patch, 0.0), seated(&patch, 3.0));
    assert!(first == again, "the same people play the same");
    let dot: f64 = first[0].iter().zip(&other[0]).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum();
    let plain = dot / (first[0].len() as f64 * rms(&first[0]) * rms(&other[0]));
    println!("seats 0 and 3: {plain:.2} as they are, {:.2} at the best shift", alike(&first[0], &other[0]));
    assert!(plain.abs() < 0.5, "{plain}");
}

/// The seat of the first sounds is seat 0, and coming back to it after a reset brings them back.
#[test]
fn a_seat_taken_and_left_again_leaves_nothing_behind() {
    let mut e = playing(&Patch::init());
    let seat = horns_engine::params::index_of("seat").unwrap();
    let mut take = |s: f32| {
        e.values[seat] = s;
        e.note_on(60, 0.8);
        let x = run(&mut e, 0.3);
        e.reset();
        x
    };
    let (a, b, c) = (take(0.0), take(5.0), take(0.0));
    assert!(a == c && a != b);
}

#[test]
fn a_section_parts_in_tune_and_time_as_far_as_it_is_told() {
    // Each on its own, over some notes: when it starts and how far it is off.
    let habits = |spread: f32| {
        let mut all = Vec::new();
        for who in 0..3 {
            let patch = clean(who).with("section_spread", spread);
            for seat in 0..6 {
                let x = note(&patch.clone().with("seat", seat as f32), 60, 0.8, 1.0, 0.6);
                let start = x.iter().position(|v| v.abs() > 0.004).unwrap() as f64 / SR;
                all.push((who, 1000.0 * start, 100.0 * off(&x, 60, 0.45, 0.0).unwrap()));
            }
        }
        all
    };
    let (none, full) = (habits(0.0), habits(1.0));
    println!("{none:.1?}\n{full:.1?}");
    let far = |all: &[(usize, f64, f64)]| all.iter().map(|h| h.2.abs()).fold(0.0, f64::max);
    assert!(far(&none) < 1.0 && (4.0..11.0).contains(&far(&full)), "{} {}", far(&none), far(&full));
    let late: Vec<f64> = full.iter().zip(&none).map(|(a, b)| a.1 - b.1).collect();
    assert!(late[..6].iter().all(|l| (4.0..7.0).contains(l)), "the trumpet leads, a little after the key: {late:?}");
    let others = &late[6..];
    assert!(others.iter().any(|l| *l < 5.0) && others.iter().any(|l| *l > 8.0) && others.iter().all(|l| (-1.0..22.0).contains(l)), "{others:?}");
}

#[test]
fn falls_of_a_section_end_at_other_times() {
    let falls = |spread: f32| -> Vec<f64> {
        (0..6).map(|seat| {
            let patch = clean(1).with("section_spread", spread).with("seat", seat as f32);
            let x = played(&patch, 55, 0.8, 0.4, 1.4, Articulation::Fall);
            let held = rms(part(&x, 0.2, 0.4));
            levels(&x, 0.01).iter().rposition(|l| *l > 0.03 * held).unwrap() as f64 * 10.0
        }).collect()
    };
    let width = |x: &[f64]| x.iter().fold(f64::MIN, |m, v| m.max(*v)) - x.iter().fold(f64::MAX, |m, v| m.min(*v));
    let (none, full) = (falls(0.0), falls(1.0));
    println!("falls end at {none:.0?} ms, spread {full:.0?} ms");
    assert!(width(&none) <= 10.0 && width(&full) > 40.0);
}

#[test]
fn a_soloist_lets_a_long_note_swell_and_the_vibrato_grow() {
    let patch = |phrasing: f32| clean(2).pick("mode", "Solo").with("phrasing", phrasing).with("sax_vib_depth", 24.0).with("sax_vib_delay", 380.0);
    let level = |phrasing: f32| {
        let x = note(&patch(phrasing), 60, 0.6, 3.0, 2.8);
        let at = |from: f64| db(rms(part(&x, from, from + 0.2)));
        [at(0.15), at(0.85), at(2.3)]
    };
    let (plain, shaped) = (level(0.0), level(1.0));
    println!("level at the start, in the swell, after it: {plain:.1?}, shaped {shaped:.1?}");
    assert!((shaped[1] - plain[1]) > 1.0 && (shaped[1] - plain[1]) < 2.5 && (shaped[2] - plain[2]).abs() < 0.5);
    let wide = |phrasing: f32, from: f64| {
        let x = note(&patch(phrasing), 60, 0.6, 3.0, 2.8);
        let all: Vec<f64> = (0..40).filter_map(|i| off(&x, 60, from + 0.01 * f64::from(i), 0.0)).map(|s| 100.0 * s).collect();
        all.iter().fold(f64::MIN, |m, v| m.max(*v)) - all.iter().fold(f64::MAX, |m, v| m.min(*v))
    };
    let (early, late, even) = (wide(1.0, 0.7), wide(1.0, 2.2), wide(0.0, 2.2));
    println!("vibrato from edge to edge: {early:.0} cents at 0.7 s, {late:.0} at 2.2 s; without phrasing {even:.0}");
    assert!(late > 1.4 * even && early < 0.6 * late);
}

#[test]
fn phrasing_is_for_the_soloist_only() {
    let patch = |p: f32| clean(2).with("phrasing", p);
    assert!(note(&patch(0.0), 60, 0.8, 1.0, 1.2) == note(&patch(1.0), 60, 0.8, 1.0, 1.2), "nothing in Chords");
}

/// Another saxophone may be chosen while one sounds: the next note is played on it, in tune.
#[test]
fn a_saxophone_can_be_changed_between_notes() {
    let mut e = playing(&clean(2));
    let size = horns_engine::params::index_of("sax_size").unwrap();
    for (value, key) in [(0.0f32, 60), (1.0, 62), (2.0, 55), (1.0, 72)] {
        e.values[size] = value;
        e.note_on(key, 0.8);
        let [x, _] = run(&mut e, 0.6);
        let held = &x[(0.3 * SR) as usize..];
        let f = horns_engine::measure::pitch(held, hz(f64::from(key)), SR).unwrap();
        assert!(horns_engine::measure::cents(hz(f64::from(key)), f).abs() < 6.0, "{value} {key}");
        e.note_off(key);
        run(&mut e, 0.02);
    }
}

#[test]
fn the_clean_section_does_not_depend_on_the_size_of_the_blocks() {
    let patch = Patch::init().pick("breath_tone", "Clean").pick("sax_reed", "Open").pick("mode", "Solo").with("phrasing", 1.0).with("section_spread", 1.0);
    let play = |size: usize| {
        let mut e = playing(&patch);
        let (mut l, mut r) = (vec![0.0f32; 48_000], vec![0.0f32; 48_000]);
        for at in (0..48_000).step_by(size) {
            // The notes come at the same frames, whatever the blocks.
            match at {
                0 => e.note_on(60, 0.8),
                9600 => e.note_on(69, 0.9),
                19_200 => e.note_off(69),
                24_000 => e.note_off(60),
                38_400 => e.note_on(65, 0.7),
                _ => {}
            }
            let to = (at + size).min(48_000);
            e.process(&mut l[at..to], &mut r[at..to]);
        }
        (l, r)
    };
    assert!(play(9600 / 2) == play(100) && play(100) == play(32));
}
