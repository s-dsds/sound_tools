//! What hands do, as it comes out.

use string_model::analysis::*;
use string_model::*;

const RATE: f64 = 48_000.0;

fn upright() -> Rig {
    let specs: Vec<_> = (0..4).map(|s| StringSpec::for_upright(0, s)).collect();
    Rig::new(&specs, &Support::UPRIGHT, RATE)
}
fn guitar() -> Rig {
    let specs: Vec<_> = (0..6).map(|s| StringSpec::for_guitar(0, s)).collect();
    Rig::new(&specs, &Support::SOLID_GUITAR, RATE)
}
/// (pickup, bridge) of the next seconds.
fn run(rig: &mut Rig, seconds: f64) -> (Vec<f32>, Vec<f32>) {
    let n = (seconds * RATE) as usize;
    let (mut a, mut b) = (vec![0.0; n], vec![0.0; n]);
    rig.process(&mut a, &mut b);
    (a, b)
}
fn level(x: &[f32], hz: f64, at: f64) -> f64 {
    to_db(tone(x, RATE, hz, (at * RATE) as usize, (0.15 * RATE) as usize).0)
}

/// Deterministic, for the tests that try everything.
struct Dice(u32);
impl Dice {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / f64::from(u32::MAX)
    }
    fn pick(&mut self, n: usize) -> usize {
        ((self.unit() * n as f64) as usize).min(n - 1)
    }
}

/// Does anything there is to do to string `s`, sensible or not.
fn anything(rig: &mut Rig, d: &mut Dice) -> String {
    let i = d.pick(rig.strings());
    let s = rig.string(i);
    // Now and then a number no caller should ever send.
    let wild = |d: &mut Dice, v: f64| match d.pick(60) {
        0 => f64::NAN,
        1 => f64::INFINITY,
        2 => -1e9,
        3 => 1e12,
        _ => v,
    };
    let (a, b, c, e) = (d.unit(), d.unit(), d.unit(), d.unit());
    let what = d.pick(14);
    match what {
        0..=2 => s.pluck(&Pluck { place: wild(d, a), strength: b, angle: c * 3.2 - 1.6, tip: Tip::hardness(e), ring_on: d.unit() }),
        3 => s.stop(wild(d, a * 24.0)),
        4 => s.hammer(a * 24.0, wild(d, b)),
        5 => s.pull(a * 12.0, b),
        6 => s.slide(a * 24.0, wild(d, 0.003 + 0.4 * b), c),
        7 => s.strike(&Strike { place: wild(d, a), strength: b, hard: c }),
        8 => s.touch(d.pick(5), Touch { place: wild(d, a), width: 0.1 * b, weight: c, spring: e, flat: a > 0.5 }),
        9 => s.touch(d.pick(4), Touch::NONE),
        10 => s.bow(if a < 0.6 { Some(Bow { place: wild(d, b), speed: 2.0 * c - 1.0, press: e, hiss: 1.0 }) } else { None }),
        11 => s.damp(if a < 0.5 { Some(wild(d, b)) } else { None }),
        12 => s.bend(wild(d, 24.0 * a - 12.0)),
        _ => {
            s.set(&StringSettings { bright: a, sustain: b, growl: wild(d, c), fretless: e < 0.3, noise: 1.0 });
            if e > 0.9 {
                s.tune(wild(d, 40.0 + 300.0 * b));
            }
        }
    }
    format!("{what} on {i}: {a:.3} {b:.3} {c:.3} {e:.3}, stop {:.2}", s.stopped_at())
}

#[test]
fn an_hour_of_abuse_in_a_minute_never_blows_up() {
    for (rate, seed) in [(44_100.0, 1u32), (48_000.0, 2), (96_000.0, 3), (192_000.0, 4)] {
        for kind in 0..3 {
            let (specs, support): (Vec<_>, _) = match kind {
                0 => ((0..4).map(|s| StringSpec::for_upright(s % 3, s)).collect(), Support::UPRIGHT),
                1 => ((0..4).map(|s| StringSpec::for_bass(s, s)).collect(), Support::SOLID_BASS),
                _ => ((0..6).map(|s| StringSpec::for_guitar(s % 3, s)).collect(), Support::HOLLOW),
            };
            let mut rig = Rig::new(&specs, &support, rate);
            let mut body = Body::upright(rate);
            let mut d = Dice(seed * 977 + kind);
            let (mut p, mut f) = (vec![0.0f32; 700], vec![0.0f32; 700]);
            let mut o = [p.clone(), p.clone(), p.clone()];
            let (mut top_p, mut top_f, mut top_b) = (0.0f64, 0.0f64, 0.0f64);
            let mut done = std::collections::VecDeque::from(vec![String::new(); 12]);
            for _ in 0..450 {
                for _ in 0..1 + d.pick(3) {
                    let act = anything(&mut rig, &mut d);
                    done.push_back(act);
                    done.pop_front();
                }
                rig.set_sympathy(d.unit());
                if d.pick(20) == 0 {
                    let coil = Coil { place: d.unit(), width: 0.05 * d.unit(), gain: 1.0 };
                    rig.set_pickup(&PickupSettings { coils: [coil, Coil::at(d.unit())], height: d.unit(), tone: d.unit(), ..Default::default() });
                }
                let n = 1 + d.pick(700);
                rig.process(&mut p[..n], &mut f[..n]);
                let [l, r, z] = &mut o;
                body.process(&f[..n], l, r, z);
                for v in p[..n].iter().chain(&f[..n]).chain(&l[..n]).chain(&z[..n]) {
                    assert!(v.is_finite() && (*v == 0.0 || v.abs() > 1e-37), "{rate} Hz, kind {kind}: {v:e}");
                }
                (top_p, top_f, top_b) = (top_p.max(peak(&p[..n])), top_f.max(peak(&f[..n])), top_b.max(peak(&l[..n])));
                let swings: Vec<_> = (0..rig.strings()).map(|s| (rig.string(s).swing() * 1e3) as f32).collect();
                assert!(top_f < 1500.0, "swinging {swings:?} mm; {rate} Hz, kind {kind}: {top_f:.0} N after {done:#?}");
            }
            println!("{rate} Hz, kind {kind}: pickup {top_p:.1}, bridge {top_f:.0} N, body {top_b:.1}");
            assert!(top_p < 12.0 && top_f < 1500.0 && top_b < 20.0, "{rate} Hz, kind {kind}: {top_p} {top_f} {top_b}");
            // And it comes to rest.
            for s in 0..rig.strings() {
                rig.string(s).bow(None);
                rig.string(s).damp(Some(0.1));
            }
            let mut rest = 0;
            while !rig.is_idle() {
                rig.process(&mut p, &mut f);
                rest += p.len();
                // Several heavy hands on one string make it creep back slowly.
                assert!((rest as f64) < 40.0 * rate, "{rate} Hz, kind {kind}: never comes to rest");
            }
        }
    }
}

#[test]
fn a_finger_on_a_node_leaves_the_harmonic() {
    for (n, k) in [(2usize, 2.0), (3, 3.0), (4, 4.0)] {
        let mut rig = guitar();
        let hz = 110.0;
        let s = rig.string(1);
        let node = s.node(n);
        s.touch(0, Touch::brush(node));
        s.pluck(&Pluck { place: 0.06, tip: Tip::PICK, ..Default::default() });
        run(&mut rig, 0.12);
        rig.string(1).touch(0, Touch::NONE);
        let (x, _) = run(&mut rig, 0.6);
        let (low, high) = (level(&x, hz, 0.2), level(&x, hz * k, 0.2));
        println!("node {n}: fundamental {low:.0} dB, harmonic {high:.0} dB");
        assert!(high > low + 25.0 && high > -45.0, "node {n}: {low:.1} {high:.1}");
    }
}

#[test]
fn a_dead_string_thuds_and_a_palm_shortens() {
    let ring = |touch: Touch| {
        let mut rig = guitar();
        rig.string(0).stop(3.0);
        rig.string(0).touch(0, touch);
        run(&mut rig, 0.05);
        rig.string(0).pluck(&Pluck { tip: Tip::PICK, place: 0.12, ..Default::default() });
        let (x, _) = run(&mut rig, 0.8);
        let start = peak(&x[..2400]);
        // Seconds until it stays 30 dB under its attack.
        let last = x.iter().rposition(|v| f64::from(v.abs()) > start * 0.0316).unwrap_or(0) as f64 / RATE;
        (start, last)
    };
    let (open, palm, dead) = (ring(Touch::NONE), ring(Touch::palm(0.5)), ring(Touch::fingers(0.4, 0.7)));
    println!("open {open:.2?}, palm {palm:.2?}, dead {dead:.2?} (peak, seconds)");
    assert!(open.1 > 0.75 && palm.1 < 0.6 * open.1 && dead.1 < 0.15, "{open:?} {palm:?} {dead:?}");
    assert!(palm.0 > 0.3 * open.0 && dead.0 > 0.15 * open.0, "{open:?} {palm:?} {dead:?}");
}

#[test]
fn no_partial_slips_through_under_resting_fingers() {
    let mut worst = (0.0, String::new());
    // Laid on the strings wherever a hand may be, not pressed down, and in front of a stop.
    let open = (2..=14).map(|f| (0.0, f64::from(f)));
    let stopped = (0..=5).flat_map(|stop| (stop + 2..=stop + 5).map(move |f| (f64::from(stop), f64::from(f))));
    for (string, (stop, fret)) in open.chain(stopped).flat_map(|at| (0..6).map(move |s| (s, at))) {
        let mut rig = guitar();
        let s = rig.string(string);
        s.stop(0.0);
        let place = 2.0 * s.node(2) * 2f64.powf(-fret / 12.0);
        s.stop(stop);
        s.touch(0, Touch::fingers(place, 0.55));
        run(&mut rig, 0.02);
        rig.string(string).pluck(&Pluck { tip: Tip::PICK, place: 0.12, ..Default::default() });
        let (x, _) = run(&mut rig, 0.4);
        let left = peak(&x[(0.3 * RATE) as usize..]) / peak(&x[..2400]);
        if left > worst.0 {
            worst = (left, format!("string {string}, stopped at {stop}, fingers at fret {fret}"));
        }
    }
    println!("{:.0} dB: {}", 20.0 * worst.0.log10(), worst.1);
    assert!(worst.0 < 0.0032, "a whistle is left, {:.0} dB under the stroke: {}", 20.0 * worst.0.log10(), worst.1);
}

#[test]
fn the_left_hand_changes_the_note_without_a_click() {
    type Move = fn(&mut StringVoice);
    let moves: [(&str, Move, f64); 7] = [
        ("hammer", |s| s.hammer(5.0, 0.6), 5.0),
        ("pull", |s| s.pull(0.0, 0.6), 0.0),
        ("slide up", |s| s.slide(7.0, 0.1, 0.0), 7.0),
        ("slide down", |s| s.slide(0.0, 0.1, 0.0), 0.0),
        ("bend", |s| s.bend(2.0), 5.0),
        ("damp", |s| s.damp(Some(0.2)), 3.0),
        ("stop", |s| s.stop(7.0), 7.0),
    ];
    for bare in [false, true] {
        for (name, act, to) in moves {
            let mut rig = if bare { upright() } else { guitar() };
            let s = rig.string(1);
            // A finger's stroke with its own noise is what to compare with; the left hand makes none here.
            s.set(&StringSettings { growl: 0.0, noise: 0.5, ..Default::default() });
            s.stop(3.0);
            s.pluck(&Pluck { tip: Tip::FINGERTIP, strength: 0.5, ..Default::default() });
            let (x, f) = run(&mut rig, 0.3);
            rig.string(1).set(&StringSettings { growl: 0.0, noise: 0.0, ..Default::default() });
            act(rig.string(1));
            let (y, g) = run(&mut rig, 0.7);
            // Against the attack of the note itself, which is no click either.
            let rough = |a: &[f32], b: &[f32]| roughest(b, 0, 9600) / roughest(a, 0, 4800);
            let (p, b) = (rough(&x, &y), rough(&f, &g));
            let loud = peak(&y) / peak(&x);
            println!("{name}, bare {bare}: bends {p:.2} (pickup) and {b:.2} (bridge) of the attack's, peak {loud:.2}");
            let most = if name == "stop" { 4.0 } else if name == "hammer" || name == "pull" || (name.starts_with("slide") && !bare) { 8.0 } else { 1.5 };
            assert!(p < most && b < most && loud < 1.8, "{name}, bare {bare}: {p} {b} {loud}");
            if name != "damp" {
                let hz = [110.0, 55.0][usize::from(bare)] * 2f64.powf(to / 12.0);
                let off = cents(frequency(&y, RATE, hz, (0.35 * RATE) as usize, (0.2 * RATE) as usize), hz);
                assert!(off.abs() < 12.0, "{name}, bare {bare}: {off:+.1} cents from the new note");
            }
        }
    }
}

#[test]
fn notes_start_within_milliseconds() {
    for (tip, most) in [(Tip::THUMB, 6.0), (Tip::SIDE, 6.0), (Tip::FINGERTIP, 6.0), (Tip::NAIL, 2.0), (Tip::PICK, 2.0)] {
        let mut rig = guitar();
        rig.string(0).pluck(&Pluck { tip, place: 0.1, ..Default::default() });
        let (x, f) = run(&mut rig, 0.1);
        let (p, b) = (attack(&x, RATE, 0.7, 0.02) * 1e3, attack(&f, RATE, 0.7, 0.02) * 1e3);
        println!("release {:.2} ms: pickup {p:.1} ms, bridge {b:.1} ms", tip.release * 1e3);
        assert!(p < most, "{tip:?}: {p} ms");
    }
}

#[test]
fn digging_in_growls_and_a_high_action_does_not() {
    let highs = |growl: f64, angle: f64| {
        let mut rig = guitar();
        rig.string(1).set(&StringSettings { growl, noise: 0.0, ..Default::default() });
        rig.string(1).stop(3.0);
        rig.string(1).pluck(&Pluck { strength: 0.9, angle, ..Default::default() });
        let (x, _) = run(&mut rig, 0.4);
        band_db(&x, RATE, 2400, 8192, 2000.0, 12_000.0)
    };
    let (clean, light, dug) = (highs(0.0, 0.2), highs(0.5, 0.1), highs(0.7, 1.2));
    println!("above 2 kHz: clean {clean:.0} dB, lightly {light:.0} dB, dug in {dug:.0} dB");
    assert!(dug > clean + 15.0 && light < clean + 6.0, "{clean} {light} {dug}");
}

#[test]
fn open_strings_ring_along_and_muted_ones_sleep() {
    let play = |sympathy: f64, mute: bool| {
        let mut rig = upright();
        rig.set_sympathy(sympathy);
        for s in 0..4 {
            rig.string(s).damp(if mute && s != 1 { Some(0.05) } else { None });
        }
        // The A string at the d of the string above it.
        rig.string(1).stop(5.0);
        rig.string(1).pluck(&Pluck { strength: 0.8, ..Default::default() });
        run(&mut rig, 1.0);
        let awake: Vec<bool> = (0..4).map(|s| !rig.string(s).is_idle()).collect();
        let swing = rig.string(2).swing();
        (awake, swing)
    };
    let (awake, swing) = play(1.0, false);
    println!("awake {awake:?}, the d string swings {:.3} mm", swing * 1e3);
    assert!(awake[2] && swing > 2e-5, "{awake:?} {swing}");
    assert_eq!(play(1.0, true).0, [false, true, false, false]);
    assert_eq!(play(0.0, false).0, [false, true, false, false]);
}

#[test]
fn six_strings_on_one_bridge_only_lose() {
    let mut rig = guitar();
    rig.set_sympathy(1.0);
    for s in 0..6 {
        rig.string(s).set(&StringSettings { sustain: 1.0, growl: 0.0, noise: 0.0, ..Default::default() });
        // All the same note, as far as they can: the strongest coupling there is.
        let stop = [12.0, 7.0, 2.0, 0.0, 0.0, 0.0][s];
        rig.string(s).stop(stop);
        rig.string(s).pluck(&Pluck { strength: 0.8, tip: Tip::PICK, ..Default::default() });
    }
    let mut last = f64::MAX;
    for i in 0..10 {
        let (x, _) = run(&mut rig, 1.0);
        let now = rms(&x);
        assert!(now < last * 1.05, "second {i}: {last} then {now}");
        last = now;
    }
}

#[test]
fn strings_at_rest_cost_nothing_and_say_nothing() {
    let mut rig = guitar();
    let (x, f) = run(&mut rig, 0.1);
    assert!(rig.is_idle() && x.iter().chain(&f).all(|v| *v == 0.0));
    rig.string(2).pluck(&Pluck::default());
    assert!(!rig.is_idle());
    run(&mut rig, 0.2);
    for s in 0..6 {
        rig.string(s).damp(Some(0.05));
    }
    run(&mut rig, 1.0);
    assert!(rig.is_idle());
    let mut body = Body::upright(RATE);
    assert!(body.is_idle());
    body.knock(0.2, 0.8, 0.5);
    assert!(!body.is_idle());
    let zero = vec![0.0; 4 * RATE as usize];
    let mut o = [zero.clone(), zero.clone(), zero.clone()];
    let [l, r, p] = &mut o;
    body.process(&zero, l, r, p);
    println!("knock: {:.2}", peak(l));
    assert!(body.is_idle() && (0.05..1.0).contains(&peak(l)));
}

#[test]
fn how_the_host_cuts_time_changes_nothing() {
    let play = |sizes: &[usize]| {
        let mut rig = upright();
        let mut body = Body::upright(RATE);
        let (mut pickup, mut left_ear): (Vec<f32>, Vec<f32>) = (vec![], vec![]);
        for part in 0..6 {
            match part {
                0 => rig.string(0).pluck(&Pluck { angle: 1.0, strength: 0.9, ..Default::default() }),
                1 => rig.string(0).slide(5.0, 0.08, 1.0),
                2 => rig.string(2).bow(Some(Bow { place: 0.1, speed: 0.3, press: 0.5, hiss: 0.5 })),
                3 => rig.string(0).touch(0, Touch::palm(0.4)),
                4 => body.knock(0.5, 0.5, 0.5),
                _ => rig.string(2).bow(None),
            }
            let (mut left, mut i) = (4096, 0);
            while left > 0 {
                let n = sizes[i % sizes.len()].min(left);
                let (mut p, mut f) = (vec![0.0; n], vec![0.0; n]);
                rig.process(&mut p, &mut f);
                let (mut l, mut r, mut z) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
                body.process(&f, &mut l, &mut r, &mut z);
                pickup.extend(p);
                left_ear.extend(l);
                left -= n;
                i += 1;
            }
        }
        (pickup, left_ear)
    };
    let (a, b) = (play(&[4096]), play(&[1, 7, 64, 333]));
    let differs = |a: &[f32], b: &[f32]| a.iter().zip(b).position(|(a, b)| a != b);
    assert_eq!((differs(&a.0, &b.0), differs(&a.1, &b.1)), (None, None), "first frame that differs (pickup, body)");
}
