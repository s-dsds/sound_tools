//! What makes it sound like a string under fingers and not like an oscillator: highs that are gone
//! before the body of the note, skin on winding, fingers that let go, and a neck in the way.

use string_model::analysis::*;
use string_model::*;

const RATE: f64 = 48_000.0;

fn one(spec: StringSpec, support: &Support) -> Rig {
    Rig::new(&[spec], support, RATE)
}
/// (pickup, bridge) of the next seconds.
fn run(rig: &mut Rig, seconds: f64) -> (Vec<f32>, Vec<f32>) {
    let n = (seconds * RATE) as usize;
    let (mut a, mut b) = (vec![0.0; n], vec![0.0; n]);
    rig.process(&mut a, &mut b);
    (a, b)
}
/// Level from `low` to `high` Hz in the `span` samples (a power of two) from `at` seconds.
fn band(x: &[f32], at: f64, span: usize, low: f64, high: f64) -> f64 {
    band_db(x, RATE, (at * RATE) as usize, span, low, high)
}
fn mean(x: &[f64]) -> f64 {
    x.iter().sum::<f64>() / x.len() as f64
}

/// A finger's stroke as hard as the engine makes it of velocity 0.5, 0.8 and 1.
const TOUCH: [f64; 3] = [0.21, 0.48, 0.99];
/// String and stop of the notes that are tried.
const NOTES: [(usize, f64); 5] = [(0, 0.0), (0, 5.0), (1, 3.0), (2, 4.0), (3, 9.0)];

/// Level from 300 to 2800 Hz just after the stroke, and at 60, 150 and 400 ms.
fn neck(spec: StringSpec, upright: bool, set: &StringSettings, stop: f64, strength: f64) -> [f64; 4] {
    let mut rig = one(spec, if upright { &Support::UPRIGHT } else { &Support::SOLID_BASS });
    let s = rig.string(0);
    s.set(&StringSettings { noise: 0.1, ..*set });
    s.stop(stop);
    let (place, angle, tip) = if upright { (0.227, 0.25, Tip::hardness(0.385)) } else { (0.16, 0.08, Tip::hardness(0.486)) };
    s.pluck(&Pluck { place, strength, angle, tip, ring_on: 0.0 });
    let (p, f) = run(&mut rig, 0.5);
    [0.0, 0.06, 0.15, 0.4].map(|at| band(if upright { &f } else { &p }, at, 2048, 300.0, 2800.0))
}

/// What `set` adds to that against a neck out of the way, on average.
fn adds(spec: fn(usize) -> StringSpec, upright: bool, set: &StringSettings, strength: f64) -> [f64; 4] {
    let clear = StringSettings { growl: 0.35, ..Default::default() };
    let all = NOTES.map(|(string, stop)| {
        let (a, b) = (neck(spec(string), upright, set, stop, strength), neck(spec(string), upright, &clear, stop, strength));
        std::array::from_fn::<f64, 4, _>(|i| a[i] - b[i])
    });
    std::array::from_fn(|i| mean(&all.map(|a| a[i])))
}

#[test]
fn a_plucked_string_growls_as_much_as_it_is_told_and_as_hard_as_it_is_played() {
    let strings: [(&str, fn(usize) -> StringSpec, bool, f64); 4] = [
        ("steel", |s| StringSpec::for_upright(0, s), true, 6.0),
        ("gut", |s| StringSpec::for_upright(1, s), true, 6.0),
        ("nickel", |s| StringSpec::for_bass(1, s), false, 7.0),
        ("flat", |s| StringSpec::for_bass(0, s), false, 4.0),
    ];
    for (name, spec, upright, most) in strings {
        let at = |growl: f64, touch: usize| adds(spec, upright, &StringSettings { growl, ..Default::default() }, TOUCH[touch]);
        let (none, some, much) = (at(0.0, 1), at(0.5, 1), at(1.0, 1));
        let (soft, hard) = (at(0.5, 0), at(0.5, 2));
        println!("{name}: none {none:.1?}, half {some:.1?}, all {much:.1?}; half, played softly {soft:.1?}, hard {hard:.1?} dB");
        assert!(none.iter().all(|d| d.abs() < 0.01), "{name}: {none:?}");
        assert!(some[1] > 1.0 && much[1] > most && much[2] > most, "{name}: {some:?} {much:?}");
        assert!(soft[1] < 0.5 && hard[1] > some[1] - 0.5 && hard[1] > 3.0, "{name}: {soft:?} {hard:?}");
    }
}

#[test]
fn a_fretless_sings_after_the_stroke() {
    let set = StringSettings { growl: 0.6, fretless: true, ..Default::default() };
    let strings: [(&str, fn(usize) -> StringSpec); 2] = [("nickel", |s| StringSpec::for_bass(1, s)), ("flat", |s| StringSpec::for_bass(0, s))];
    for (name, spec) in strings {
        let d = adds(spec, false, &set, TOUCH[0] * 1.6);
        println!("{name}: {d:.1?} dB against frets at 0, 60, 150, 400 ms");
        // Not there at once: it comes up while the frets are already losing it.
        let more = if name == "flat" { 0.5 } else { 2.0 };
        assert!(d[2] > d[0] + more && d[1] > 3.0 && d[2] > 4.0, "{name}: {d:?}");
    }
}

#[test]
fn a_neck_that_moves_under_a_buzzing_string_does_not_click() {
    for fretless in [false, true] {
        let mut rig = one(StringSpec::for_bass(1, 1), &Support::SOLID_BASS);
        let set = |growl| StringSettings { growl, fretless, noise: 0.0, ..Default::default() };
        rig.string(0).set(&set(1.0));
        rig.string(0).stop(3.0);
        rig.string(0).pluck(&Pluck { place: 0.16, strength: 0.6, angle: 0.08, tip: Tip::FINGERTIP, ring_on: 0.0 });
        let before = roughest(&run(&mut rig, 0.2).0, 2400, 7200);
        let mut worst = 0.0f64;
        for i in 0..40 {
            rig.string(0).set(&set([0.1, 1.0, 0.5, 0.8][i % 4]));
            worst = worst.max(roughest(&run(&mut rig, 0.01).0, 0, 480));
        }
        println!("fretless {fretless}: bends {:.2} of those of the buzz itself", worst / before);
        assert!(worst < 1.6 * before, "{worst} {before}");
    }
}

#[test]
fn a_bright_start_and_a_warm_body() {
    let falls = |bright: f64, low: f64, high: f64| {
        let all: Vec<f64> = [(0, 1), (0, 2), (2, 1)].into_iter().map(|(kind, string)| {
            let mut rig = one(StringSpec::for_guitar(kind, string), &Support::SOLID_GUITAR);
            rig.string(0).set(&StringSettings { bright, ..Default::default() });
            rig.string(0).stop(5.0);
            rig.string(0).pluck(&Pluck { place: 0.13, strength: 0.5, angle: 0.25, tip: Tip::PICK, ring_on: 0.0 });
            let (x, _) = run(&mut rig, 0.2);
            band(&x, 0.0, 512, low, high) - band(&x, 0.06, 512, low, high)
        }).collect();
        mean(&all)
    };
    let (new, months, years) = (falls(1.0, 3000.0, 9000.0), falls(0.5, 3000.0, 9000.0), falls(0.0, 3000.0, 9000.0));
    let body = falls(0.5, 150.0, 1000.0);
    println!("in 60 ms the highs fall {new:.0} dB on new strings, {months:.0} after months, {years:.0} after years, the body {body:.0}");
    assert!(months > 10.0 && years > months + 8.0 && new < months - 5.0 && body < 4.0, "{new} {months} {years} {body}");
}

#[test]
fn skin_on_winding_is_heard_for_a_moment_and_never_twice_the_same() {
    let play = |noise: f64, vary: f64, before: usize| {
        let mut rig = one(StringSpec::for_upright(0, 1), &Support::UPRIGHT);
        rig.string(0).set(&StringSettings { noise, growl: 0.2, ..Default::default() });
        rig.string(0).stop(3.0);
        let stroke = Pluck { place: 0.24, strength: 0.5, angle: 0.25, tip: Tip { vary, ..Tip::SIDE }, ring_on: 0.0 };
        for _ in 0..before {
            rig.string(0).pluck(&stroke);
            run(&mut rig, 0.3);
        }
        rig.string(0).pluck(&stroke);
        run(&mut rig, 0.4).1
    };
    let (none, some) = (play(0.0, 0.0, 0), play(0.5, 0.0, 0));
    let at = |x: &[f32], at: f64| band(x, at, 512, 1000.0, 4000.0);
    let (start, later) = (at(&some, 0.0) - at(&none, 0.0), at(&some, 0.25) - at(&none, 0.25));
    println!("noise adds {start:.0} dB from 1 to 4 kHz to the stroke, {later:.0} dB a quarter of a second later");
    assert!(start > 6.0 && start < 25.0 && later < 4.0, "{start} {later}");
    // Strokes that are told to be alike are, but for their noise; others are not, a little.
    let apart = |vary: f64| {
        let (a, b) = (play(0.0, vary, 0), play(0.0, vary, 1));
        let off: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a - b).collect();
        // The one before takes a few milliseconds to be gone.
        to_db(rms(&off[480..9600]) / rms(&a[480..9600]))
    };
    let (alike, others) = (apart(0.0), apart(0.5));
    println!("two strokes differ by {alike:.0} dB, by {others:.0} with a hand's differences");
    assert!(alike < -24.0 && others > alike + 5.0 && others < -6.0, "{alike} {others}");
}

/// The strongest line from 300 Hz to 6 kHz in the 80 ms from `at`, over what is around it (a third of an octave).
fn line(x: &[f32], at: f64) -> f64 {
    let p = spectrum(x, (at * RATE) as usize, 4096);
    let hz = RATE / 4096.0;
    let power = |i: usize| p[i] * p[i];
    ((300.0 / hz) as usize..(6000.0 / hz) as usize).map(|i| {
        let around = (i as f64 / 1.26) as usize..=(i as f64 * 1.26) as usize;
        let others: Vec<f64> = around.filter(|k| k.abs_diff(i) > 2).map(power).collect();
        10.0 * (power(i) / mean(&others)).log10()
    }).fold(0.0, f64::max)
}

#[test]
fn a_scratch_is_noise_and_sings_no_note() {
    let mut lines = vec![];
    for kind in 0..3 {
        for fret in [2.0, 3.0, 5.0, 7.0, 9.0] {
            let specs: Vec<_> = (0..6).map(|s| StringSpec::for_guitar(kind, s)).collect();
            let mut rig = Rig::new(&specs, &Support::SOLID_GUITAR, RATE);
            for s in 0..6 {
                rig.string(s).damp(Some(0.05));
                rig.string(s).touch(0, Touch::fingers(0.648 * 2f64.powf(-fret / 12.0), 0.85));
            }
            run(&mut rig, 0.03);
            let mut x = vec![];
            for s in 0..6 {
                rig.string(s).pluck(&Pluck { place: 0.13, strength: 0.4, angle: 0.2, tip: Tip::NAIL, ring_on: 0.1 });
                x.extend(run(&mut rig, 0.0017).0);
            }
            x.extend(run(&mut rig, 0.2).0);
            let level = |i: usize| rms(&x[i * 240..(i + 1) * 240]);
            let top = (0..30).map(level).fold(0.0, f64::max);
            let long = (0..30).filter(|i| level(*i) > 0.1 * top).max().unwrap_or(0) as f64 * 5.0 + 5.0;
            let (hump, below) = (band(&x, 0.0, 2048, 1000.0, 3000.0), band(&x, 0.0, 2048, 100.0, 1000.0));
            lines.push(line(&x, 0.0));
            let (sings, more) = (lines[lines.len() - 1], hump - below);
            println!("kind {kind}, fret {fret}: {sings:.0} dB of line, {long} ms long, 1-3 kHz {more:+.0} dB against below");
            assert!((10.0..=45.0).contains(&long) && hump > below - 6.0, "kind {kind}, fret {fret}: {long} ms, {hump} {below}");
        }
    }
    let (all, worst) = (mean(&lines), lines.iter().fold(0.0f64, |a, b| a.max(*b)));
    println!("{all:.1} dB on average, {worst:.1} at most");
    assert!(all < 11.0 && worst < 14.0, "{lines:.1?}");
}

#[test]
fn fingers_that_let_go_take_the_highs_first() {
    let mut rig = one(StringSpec::for_guitar(0, 2), &Support::SOLID_GUITAR);
    rig.string(0).stop(5.0);
    rig.string(0).pluck(&Pluck { place: 0.13, strength: 0.5, tip: Tip::PICK, ..Default::default() });
    run(&mut rig, 0.05);
    rig.string(0).damp(Some(0.08));
    let (x, _) = run(&mut rig, 0.3);
    let fallen = |low: f64, high: f64, at: f64| band(&x, 0.0, 512, low, high) - band(&x, at, 512, low, high);
    let (lows, highs, end) = (fallen(100.0, 600.0, 0.025), fallen(2500.0, 8000.0, 0.025), fallen(100.0, 600.0, 0.12));
    println!("25 ms after letting go the lows are {lows:.0} dB down, the highs {highs:.0}; after 120 ms the lows {end:.0}");
    assert!(highs > lows + 8.0 && lows > 3.0 && end > 35.0, "{lows} {highs} {end}");
}

#[test]
fn a_hand_that_ends_the_note_reaches_every_piece_of_the_string() {
    // Something heavy in the middle cuts the string in two; the piece at the bridge has to die too.
    let left = |damp: Option<f64>| {
        let mut rig = one(StringSpec::for_guitar(0, 2), &Support::SOLID_GUITAR);
        rig.string(0).touch(1, Touch { place: 0.3, width: 0.01, weight: 1.0, spring: 1.0, flat: false });
        run(&mut rig, 0.03);
        rig.string(0).pluck(&Pluck { place: 0.1, strength: 0.5, tip: Tip::PICK, ..Default::default() });
        run(&mut rig, 0.02);
        rig.string(0).damp(damp);
        let (x, _) = run(&mut rig, 0.2);
        to_db(rms(&x[4800..9600]))
    };
    let (free, held) = (left(None), left(Some(0.06)));
    println!("0.1 s later: {free:.0} dB, {held:.0} under the hand");
    assert!(held < free - 25.0, "{free} {held}");
}

#[test]
fn a_double_bass_falls_fast_and_then_slowly() {
    for (kind, string, stop, hz) in [(0, 0, 3.0, 49.0), (0, 1, 5.0, 73.42), (1, 1, 5.0, 73.42)] {
        let mut rig = one(StringSpec::for_upright(kind, string), &Support::UPRIGHT);
        rig.string(0).set(&StringSettings { growl: 0.2, noise: 0.0, ..Default::default() });
        rig.string(0).stop(stop);
        rig.string(0).pluck(&Pluck { place: 0.24, strength: 0.45, angle: 0.25, tip: Tip::SIDE, ring_on: 0.0 });
        let (_, f) = run(&mut rig, 3.0);
        let falls = |from: f64, to: f64| 60.0 / t60(&f, RATE, hz, from, to, 0.15);
        let (first, then) = (falls(0.05, 0.6), falls(1.6, 2.6));
        println!("kind {kind}, string {string}, stop {stop}: {first:.0} dB in a second at first, {then:.0} later");
        assert!(first > 1.25 * then && then > 3.0, "kind {kind}, string {string}, stop {stop}: {first} {then}");
    }
}

#[test]
fn a_reset_fades_and_what_is_set_at_rest_is_there_at_once() {
    let spec = StringSpec::for_upright(0, 0);
    let mut rig = one(spec, &Support::UPRIGHT);
    let stroke = Pluck { place: 0.24, strength: 0.8, ..Default::default() };
    rig.string(0).pluck(&stroke);
    let (p, f) = run(&mut rig, 0.103);
    rig.string(0).reset();
    let (q, g) = run(&mut rig, 0.3);
    let jump = |a: &[f32], b: &[f32]| f64::from((b[0] - a[a.len() - 1]).abs()) / peak(a);
    println!("reset: from {:.2} to {:.2} N, from {:.4} to {:.4} at the pickup", f[f.len() - 1], g[0], p[p.len() - 1], q[0]);
    assert!(jump(&f, &g) < 0.12 && jump(&p, &q) < 0.12, "{} {}", jump(&f, &g), jump(&p, &q));
    assert!(peak(&g[12_000..]) < 0.02 * peak(&f), "{}", peak(&g[12_000..]));

    // A pickup that was chosen while nothing sounded.
    let other = PickupSettings { resonance: 1200.0, tone: 0.4, coils: [Coil::at(0.2), Coil::NONE], ..Default::default() };
    let (mut a, mut b) = (one(spec, &Support::UPRIGHT), one(spec, &Support::UPRIGHT));
    a.set_pickup(&other);
    run(&mut a, 1.0);
    b.set_pickup(&other);
    a.string(0).pluck(&stroke);
    b.string(0).pluck(&stroke);
    assert_eq!(run(&mut a, 0.1).0, run(&mut b, 0.1).0);
}

#[test]
fn a_stroke_finds_the_string_free_of_fingers_that_were_told_to_go() {
    let level = |held: bool| {
        let mut rig = one(StringSpec::for_guitar(0, 3), &Support::SOLID_GUITAR);
        rig.string(0).set(&StringSettings { noise: 0.0, ..Default::default() });
        if held {
            rig.string(0).pluck(&Pluck { strength: 0.1, ..Default::default() });
            rig.string(0).damp(Some(0.05));
            rig.string(0).touch(0, Touch::fingers(0.4, 1.0));
            run(&mut rig, 0.1);
            rig.string(0).damp(None);
            rig.string(0).touch(0, Touch::NONE);
        }
        rig.string(0).pluck(&Pluck { tip: Tip { vary: 0.0, ..Tip::PICK }, strength: 0.6, place: 0.12, angle: 0.3, ring_on: 0.0 });
        let (x, _) = run(&mut rig, 0.3);
        [(100.0, 1000.0), (1000.0, 6000.0)].map(|(low, high)| band(&x, 0.05, 4096, low, high))
    };
    let (free, held) = (level(false), level(true));
    println!("free {free:.1?}, just let go of {held:.1?} dB");
    assert!(free.iter().zip(&held).all(|(a, b)| (a - b).abs() < 1.0), "{free:?} {held:?}");
}
