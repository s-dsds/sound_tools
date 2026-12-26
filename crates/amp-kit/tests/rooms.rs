//! Rooms and plate: dense at once, no tone of their own, highs dying first.

mod common;
use common::*;

const SR: f64 = 48_000.0;
type Knobs = &'static [(&'static str, f32)];

/// Spaces as somebody would set them.
const ROOMS: [(&str, Knobs); 5] = [
    ("dead booth", &[("size", 0.0), ("decay", 0.15), ("tone", 0.2)]),
    ("tiled stairwell", &[("size", 0.35), ("decay", 1.3), ("tone", 0.95)]),
    ("club", &[("size", 0.6), ("decay", 0.6)]),
    ("small hall", &[("size", 1.0), ("decay", 1.6), ("distance", 0.7)]),
    ("as it comes", &[]),
];

fn answer(key: &str, knobs: &[(&str, f32)], x: &[f32]) -> [Vec<f32>; 2] {
    let mut d = device(key, knobs, SR);
    d.turn(d.spec().knob("mix").unwrap(), 1.0);
    through(&mut d, x)
}

fn click_in(seconds: f64) -> Vec<f32> {
    let mut x = vec![0.0; (seconds * SR) as usize];
    x[0] = 1.0;
    x
}

#[test]
fn rooms_are_dense_from_the_first_milliseconds_on() {
    for (name, knobs) in ROOMS {
        for side in answer("room", knobs, &click_in(0.3)) {
            for ms in [15.0, 20.0, 25.0, 30.0] {
                let d = density(&side, (ms * 0.048 * 1000.0) as usize, SR);
                assert!(d > 0.75, "{name}: {d:.2} after {ms} ms");
            }
        }
    }
}

#[test]
fn a_plate_is_dense_at_once_and_its_highs_arrive_first() {
    let [l, _] = answer("plate", &[("predelay", 0.0), ("lowcut", 20.0)], &click_in(0.5));
    for ms in [5, 10, 20, 40, 80] {
        let d = density(&l, ms * 48, SR);
        assert!(d > 0.65, "{d:.2} after {ms} ms");
    }
    let begins = |hz: f64| {
        let x = only(&l, hz, SR);
        let top = peak(&x[..4800]);
        x.iter().position(|v| v.abs() > 0.4 * top).unwrap() as f64 / 48.0
    };
    let (high, middle, low) = (begins(8000.0), begins(1500.0), begins(300.0));
    assert!(high + 1.0 < middle && middle + 2.0 < low, "{high:.1}, {middle:.1}, {low:.1} ms");
}

/// Noise bursts as from a muted string, short enough to leave the rest to the room.
fn scratches() -> Vec<f32> {
    let mut rng = Rng(77);
    let mut x: Vec<f32> = (0..1200).map(|_| 0.3 * rng.noise()).collect();
    x.resize(48_000, 0.0);
    x
}

/// The room nobody can build: noise that dies away evenly.
fn ideal(x: &[f32], seconds: f64, seed: u64) -> Vec<f32> {
    let mut rng = Rng(seed);
    let tail: Vec<f32> = (0..30_000).map(|i| rng.noise() * 10f32.powf((-3.0 * i as f64 / SR / seconds) as f32)).collect();
    let mut y = vec![0.0; x.len()];
    for (i, x) in x.iter().enumerate().filter(|(_, x)| **x != 0.0) {
        y[i..].iter_mut().zip(&tail).for_each(|(y, t)| *y += x * t);
    }
    y
}

#[test]
fn no_tone_of_a_tail_sticks_out_more_than_in_noise() {
    // In a short piece of noise some line always stands over the rest, more so after a burst that has lines of
    // its own. So the yardstick is noise that dies as quickly, after the same sound.
    let over = |tail: &[f32]| highest_line(&tail[2400..2400 + 24_000], 300.0, 6000.0, SR);
    for (name, key, knobs, seconds) in [
        ("stairwell", "room", ROOMS[1].1, 1.2),
        ("club", "room", ROOMS[2].1, 0.5),
        ("hall", "room", ROOMS[3].1, 1.4),
        ("plate", "plate", &[][..], 1.4),
        ("long plate", "plate", &[("decay", 4.0), ("damper", 0.0)], 3.2),
    ] {
        for (what, x) in [("click", click_in(1.0)), ("scratch", scratches())] {
            let [l, r] = answer(key, knobs, &x);
            let ((left, hz), (right, _)) = (over(&l), over(&r));
            let noise = (1..=6).map(|seed| over(&ideal(&x, seconds, seed * 7919)).0).sum::<f64>() / 6.0;
            let most = 0.5 * (left + right);
            println!("{name}, {what}: {left:.1} and {right:.1} dB, noise {noise:.1} dB");
            assert!(most < noise + 2.0, "{name}, {what}: {left:.1} dB at {hz:.0} Hz and {right:.1} dB, noise {noise:.1} dB");
        }
    }
}

#[test]
fn a_chord_dies_and_none_of_its_notes_stays_behind() {
    // Single tones fade in and out in any room; what must not happen is that one of them goes on ringing.
    let x = chop(SR, 96_000);
    for (name, knobs) in &ROOMS[1..4] {
        let [l, _] = answer("room", knobs, &x);
        let notes = [440.0, 523.25, 659.26, 880.0, 1046.5, 1318.5];
        let mut left = notes.map(|hz| {
            let start = db(tone(&l[..9600], hz, SR).0);
            db(tone(&l[14_400..24_000], hz, SR).0) - start
        });
        left.sort_by(f64::total_cmp);
        assert!(left[5] < left[2] + 13.0 && left[5] < -6.0, "{name}: {left:.0?}");
    }
}

#[test]
fn decay_is_seconds_and_highs_go_first() {
    for (key, decay) in [("room", 0.4f32), ("room", 1.5), ("plate", 1.0), ("plate", 3.0)] {
        let [l, _] = answer(key, &[("decay", decay)], &click_in(4.0));
        let at = |hz| t60(&only(&l, hz, SR), SR) / f64::from(decay);
        let (low, middle, high) = (at(250.0), at(700.0), at(6000.0));
        assert!((0.75..1.3).contains(&middle), "{key} {decay} s: {middle:.2}");
        assert!((0.75..1.4).contains(&low), "{key} {decay} s: {low:.2}");
        assert!(high < 0.75 * middle, "{key} {decay} s: {middle:.2} and {high:.2}");
    }
}

#[test]
fn a_room_is_as_loud_as_what_goes_in_and_wide_from_one_string() {
    for (name, knobs) in ROOMS {
        let x = scratches();
        let [l, r] = answer("room", knobs, &x);
        let gain = band(&l, 300.0, 3000.0, SR) - band(&x, 300.0, 3000.0, SR);
        assert!(gain.abs() < 3.5, "{name}: {gain:.1} dB");
        let same: f64 = l.iter().zip(&r).map(|(a, b)| f64::from(a * b)).sum::<f64>() / (rms(&l) * rms(&r) * l.len() as f64);
        assert!(same.abs() < 0.35, "{name}: alike by {same:.2}");
        // Basses stay out of it.
        let low = band(&l, 40.0, 70.0, SR) - band(&x, 40.0, 70.0, SR);
        assert!(low < gain - 10.0, "{name}: {low:.1} dB");
    }
}

#[test]
fn walls_and_plate_move_without_a_click() {
    for (key, knob, ends) in [("room", "size", [0.1, 0.9]), ("room", "decay", [0.2, 2.0]), ("plate", "predelay", [0.0, 120.0])] {
        let mut d = device(key, &[("mix", 1.0)], 96_000.0);
        let i = d.spec().knob(knob).unwrap();
        let mut l = sine(300.0, 0.1, 96_000.0, 192_000);
        let mut r = l.clone();
        for (b, (l, r)) in l.chunks_mut(32).zip(r.chunks_mut(32)).enumerate() {
            d.turn(i, ends[b / 700 % 2]);
            d.process(l, r);
        }
        let click = click(&l[9600..]);
        assert!(click < 0.001, "{key} {knob}: {click}");
    }
}
