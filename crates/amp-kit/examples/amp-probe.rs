//! Measures units and prints tables.
//! `cargo run --release -p amp-kit --example amp-probe -- [what]`

mod common;
use amp_kit::*;
use common::*;

const SR: f64 = 48_000.0;

/// Gain in dB at each frequency for a sine of `level`.
fn response(freqs: &[f64], level: f64, mut unit: impl FnMut(&mut [f32])) -> Vec<f64> {
    freqs
        .iter()
        .map(|&hz| {
            let mut x: Vec<f32> = sine(hz, level, 19_200, SR);
            x.chunks_mut(64).for_each(&mut unit);
            db(tone(&x[9600..], hz, SR).0 / level)
        })
        .collect()
}

fn octaves(from: f64, to: f64, per: f64) -> Vec<f64> {
    let n = ((to / from).log2() * per).round() as usize;
    (0..=n).map(|i| from * (i as f64 / per).exp2()).collect()
}

fn row(name: &str, values: &[f64]) {
    print!("{name:22}");
    values.iter().for_each(|v| print!("{v:7.1}"));
    println!();
}

/// The test chord: A7 on four strings.
fn a7(sr: f64, seconds: f64) -> Vec<f32> {
    let mut x = vec![0.0; (seconds * sr) as usize];
    chord(&mut x, 0.0, &[220.0, 277.18, 329.63, 392.0], 0.2, seconds, 0.012, false, sr);
    x
}

fn wah() {
    let freqs = octaves(50.0, 12_800.0, 2.0);
    row("wah", &freqs);
    for &model in WahModel::ALL {
        for pedal in [0.0, 0.4, 1.0] {
            let mut u = Wah::new(SR);
            let v = response(&freqs, 0.001, |x| {
                u.set(&WahSettings { model, pedal, ..Default::default() });
                u.process(x);
            });
            row(&format!("{model:?} {pedal}"), &v);
        }
    }
    println!("loudness of a chord and of a scratch against without, by pedal");
    for &model in WahModel::ALL {
        let mut out = Vec::new();
        for kind in 0..2 {
            for pedal in [0.0, 0.2, 0.4, 0.6, 0.8, 1.0] {
                let mut x = if kind == 0 { a7(SR, 1.0) } else { vec![0.0; 9600] };
                if kind == 1 {
                    scratch(&mut x, 0.0, 0.4, false, &mut Rng(5), SR);
                }
                let before = rms(&x);
                let mut u = Wah::new(SR);
                x.chunks_mut(64).for_each(|x| {
                    u.set(&WahSettings { model, pedal, ..Default::default() });
                    u.process(x);
                });
                out.push(db(rms(&x) / before));
            }
        }
        row(&format!("{model:?}"), &out);
    }
}

/// A plucked bass note.
fn note(hz: f64, level: f64, seconds: f64) -> Vec<f32> {
    let mut x = vec![0.0; (seconds * SR) as usize];
    pluck(&mut x, 0.0, hz, level, seconds, 0.3, SR);
    x
}

fn comp() {
    println!("comp: loudness of a chord (peak {:.2}) and a bass note against without, by amount", peak(&a7(SR, 1.0)));
    let half = a7(SR, 1.0).iter().map(|v| 0.5 * v).collect();
    for (name, input) in [("chord", a7(SR, 1.0)), ("bass", note(55.0, 0.4, 1.0)), ("chord, half as loud", half)] {
        for speed in [0.0, 0.5, 1.0] {
            let (mut loud, mut tops) = (Vec::new(), Vec::new());
            for step in 0..=5 {
                let mut x = input.clone();
                let mut u = Comp::new(SR);
                x.chunks_mut(64).for_each(|x| {
                    u.set(&CompSettings { amount: step as f32 / 5.0, speed, level: 0.0 });
                    u.process(x);
                });
                loud.push(db(rms(&x) / rms(&input)));
                tops.push(f64::from(peak(&x)));
            }
            loud.extend(tops.iter().map(|v| 10.0 * v));
            row(&format!("{name} {speed}"), &loud);
        }
    }
}

fn harmonics(x: &[f32], hz: f64) -> Vec<f64> {
    let base = tone(x, hz, SR).0;
    (1..=9).map(|h| if h == 1 { db(base) } else { db(tone(x, hz * h as f64, SR).0 / base) }).collect()
}

fn fuzz() {
    println!("fuzz: loudness of chord, bass note, single note against without, by gain");
    let single = note(220.0, 0.4, 1.0);
    for (name, input) in [("chord", a7(SR, 1.0)), ("bass", note(55.0, 0.4, 1.0)), ("single", single)] {
        for starve in [0.0, 1.0] {
            let v: Vec<f64> = (0..=10)
                .map(|step| {
                    let mut x = input.clone();
                    let mut u = Fuzz::new(SR);
                    x.chunks_mut(64).for_each(|x| {
                        u.set(&FuzzSettings { gain: step as f32 / 10.0, starve, ..Default::default() });
                        u.process(x);
                    });
                    db(rms(&x) / rms(&input))
                })
                .collect();
            row(&format!("{name} starve {starve}"), &v);
        }
    }
    println!("harmonics of a 200 Hz sine by level");
    for gain in [0.2, 0.6, 1.0] {
        for level in [0.003, 0.01, 0.03, 0.1, 0.3] {
            let mut x: Vec<f32> = sine(200.0, level, 48_000, SR);
            let mut u = Fuzz::new(SR);
            x.chunks_mut(64).for_each(|x| {
                u.set(&FuzzSettings { gain, ..Default::default() });
                u.process(x);
            });
            row(&format!("gain {gain} level {level}"), &harmonics(&x[24_000..], 200.0));
        }
    }
}

fn weight() {
    println!("weight: level of fundamental and octave under it against without, then peaks");
    for hz in [32.7, 41.2, 55.0, 65.4, 82.4, 110.0, 164.8] {
        let mut out = Vec::new();
        for thin in [false, true] {
            let mut input = note(hz, 0.4, 1.5);
            if thin {
                let mut desk = Desk::new(SR);
                desk.set(&DeskSettings { highpass: 70.0, lowpass: 20_000.0 });
                let mut copy = input.clone();
                desk.process(&mut input, &mut copy);
            }
            let (mut l, mut r) = (input.clone(), input.clone());
            let mut u = Weight::new(SR);
            for (l, r) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
                u.set(&WeightSettings { amount: 1.0, pitch: hz as f32 });
                u.process(l, r);
            }
            let base = tone(&input, hz, SR).0;
            out.extend([hz, 0.5 * hz].map(|hz| db(tone(&l, hz, SR).0 / base)));
            out.extend([&input, &l].map(|x| 10.0 * f64::from(peak(x))));
        }
        row(&format!("{hz}"), &out);
    }
}

fn amp() {
    let freqs = octaves(35.0, 12_800.0, 2.0);
    row("amp, quiet, drive 0.3", &freqs);
    for &model in AmpModel::ALL {
        for (name, bass, mid, treble) in [
            ("noon", 0.5, 0.5, 0.5),
            ("bass 0", 0.0, 0.5, 0.5),
            ("bass 1", 1.0, 0.5, 0.5),
            ("mid 0", 0.5, 0.0, 0.5),
            ("mid 1", 0.5, 1.0, 0.5),
            ("treble 0", 0.5, 0.5, 0.0),
            ("treble 1", 0.5, 0.5, 1.0),
        ] {
            let mut u = Amp::new(SR);
            let v = response(&freqs, 0.0005, |x| {
                u.set(&AmpSettings { model, bass, mid, treble, ..Default::default() });
                u.process(x);
            });
            row(&format!("{model:?} {name}"), &v);
        }
    }
    println!("harmonics of 110 Hz by drive");
    for &model in AmpModel::ALL {
        for level in [0.1, 0.35] {
            for drive in [0.0, 0.3, 0.6, 1.0] {
                let mut x: Vec<f32> = sine(110.0, level, 48_000, SR);
                let mut u = Amp::new(SR);
                x.chunks_mut(64).for_each(|x| {
                    u.set(&AmpSettings { model, drive, ..Default::default() });
                    u.process(x);
                });
                row(&format!("{model:?} {drive} in {level}"), &harmonics(&x[24_000..], 110.0));
            }
        }
    }
}

/// Chord or bass note through the amps, by drive.
fn loudness() {
    println!("loudness against without, by drive; then the middle between the ends");
    for &model in AmpModel::ALL {
        let inputs = if matches!(model, AmpModel::FlipTop | AmpModel::BassTower | AmpModel::BassHouse) {
            [("E1", note(41.2, 0.45, 1.0)), ("A1", note(55.0, 0.45, 1.0)), ("D2", note(73.4, 0.45, 1.0))]
        } else {
            [("chord", a7(SR, 1.0)), ("chop", a7(SR, 0.1)), ("single", note(220.0, 0.4, 0.6))]
        };
        let (mut low, mut high) = ([f64::MAX; 11], [f64::MIN; 11]);
        for (name, input) in &inputs {
            let v: Vec<f64> = (0..=10)
                .map(|step| {
                    let mut x = input.clone();
                    let mut u = Amp::new(SR);
                    x.chunks_mut(64).for_each(|x| {
                        u.set(&AmpSettings { model, drive: step as f32 / 10.0, ..Default::default() });
                        u.process(x);
                    });
                    db(rms(&x) / rms(input))
                })
                .collect();
            low.iter_mut().zip(&v).for_each(|(s, v)| *s = s.min(*v));
            high.iter_mut().zip(&v).for_each(|(s, v)| *s = s.max(*v));
            row(&format!("{model:?} {name}"), &v);
        }
        let middle: Vec<f64> = low.iter().zip(&high).map(|(a, b)| 0.5 * (a + b)).collect();
        row("middle", &middle);
    }
}

fn cab() {
    let freqs = octaves(35.0, 12_800.0, 2.0);
    row("cab, left", &freqs);
    for &kind in CabKind::ALL {
        for mic in [0.0, 0.35, 1.0] {
            let mut right = Vec::new();
            let mut out = Vec::new();
            for &hz in &freqs {
                let x: Vec<f32> = sine(hz, 0.1, 19_200, SR);
                let (mut l, mut r) = (vec![0.0; x.len()], vec![0.0; x.len()]);
                let mut u = Cab::new(SR);
                u.set(&CabSettings { kind, mic, direct: 0.0 });
                u.process(&x, &x, &mut l, &mut r);
                out.push(db(tone(&l[9600..], hz, SR).0 / 0.1));
                right.push(db(tone(&r[9600..], hz, SR).0 / 0.1));
            }
            row(&format!("{kind:?} {mic}"), &out);
            if mic == 0.35 {
                row("  right", &right);
            }
        }
    }
    println!("loudness of chord, bass note against without");
    for &kind in CabKind::ALL {
        let v: Vec<f64> = [a7(SR, 1.0), note(41.2, 0.4, 1.0), note(55.0, 0.4, 1.0), note(98.0, 0.4, 1.0)]
            .iter()
            .map(|x| {
                let (mut l, mut r) = (vec![0.0; x.len()], vec![0.0; x.len()]);
                let mut u = Cab::new(SR);
                u.set(&CabSettings { kind, ..Default::default() });
                u.process(x, x, &mut l, &mut r);
                db(rms(&l) / rms(x))
            })
            .collect();
        row(&format!("{kind:?}"), &v);
    }
}

/// Where the Envelope's peak goes during a chord, by how hard it is played.
fn auto() {
    println!("auto mu: peak in Hz at 5, 10, 20, 40, 80, 160, 320, 640 ms after a chord");
    for level in [0.1, 0.25, 0.5, 1.0] {
        let mut u = Wah::new(SR);
        let mut x: Vec<f32> = a7(SR, 1.0).iter().map(|v| v * level).collect();
        let mut hz = Vec::new();
        for (i, x) in x.chunks_mut(48).enumerate() {
            u.set(&WahSettings { model: WahModel::Envelope, pedal: 0.0, ..Default::default() });
            u.process(x);
            if [5, 10, 20, 40, 80, 160, 320, 640].contains(&i) {
                hz.push(f64::from(u.peak_hz()));
            }
        }
        row(&format!("level {level}"), &hz);
    }
}

/// Reads the pitch of a tone every 20 ms from its zero crossings.
fn pitches(x: &[f32], sr: f64) -> Vec<f64> {
    x.chunks((0.02 * sr) as usize)
        .map(|c| {
            let mut at = Vec::new();
            for i in 1..c.len() {
                if c[i - 1] < 0.0 && c[i] >= 0.0 {
                    at.push(i as f64 - f64::from(c[i]) / f64::from(c[i] - c[i - 1]));
                }
            }
            if at.len() < 3 || rms(c) < 1e-4 { 0.0 } else { (at.len() - 1) as f64 * sr / (at[at.len() - 1] - at[0]) }
        })
        .collect()
}

fn echo() {
    let send = EchoSettings { send: 1.0, duck: 0.0, width: 0.0, wear: 0.0, ..Default::default() };
    println!("pitch of the echo of 440 Hz while the time goes from 400 to 200 ms at 1 s (every 20 ms from 0.96 s)");
    for (a, b) in [(0.4, 0.2), (0.2, 0.4), (2.0, 0.02)] {
        let mut u = Echo::new(SR);
        let x: Vec<f32> = sine(440.0, 0.2, (3.0 * SR) as usize, SR);
        let (mut l, mut r) = (vec![0.0; x.len()], vec![0.0; x.len()]);
        for (i, ((x, l), r)) in x.chunks(64).zip(l.chunks_mut(64)).zip(r.chunks_mut(64)).enumerate() {
            u.set(&EchoSettings { time: if i as f64 * 64.0 < SR * 2.2 { a } else { b }, feedback: 0.0, ..send });
            u.process([x, x], [l, r]);
        }
        println!("{a} to {b}: {:.0?}", pitches(&l[(2.18 * SR) as usize..(2.98 * SR) as usize], SR));
    }
    println!("peaks of each echo of a click-like note, by feedback");
    for feedback in [0.3, 0.45, 0.7, 0.9, 1.0] {
        let mut u = Echo::new(SR);
        let mut x = vec![0.0; (8.0 * SR) as usize];
        pluck(&mut x, 0.0, 330.0, 0.4, 0.1, 0.8, SR);
        let (mut l, mut r) = (vec![0.0; x.len()], vec![0.0; x.len()]);
        u.set(&EchoSettings { feedback, time: 0.5, ..send });
        u.process([&x, &x], [&mut l, &mut r]);
        let v: Vec<f64> = l.chunks((0.5 * SR) as usize).map(|c| db(rms(&c[..9600]))).collect();
        row(&format!("feedback {feedback}"), &v);
    }
    println!("a minute at full feedback: level every 4 s, by tone");
    for tone in [0.0, 0.4, 1.0] {
        let mut u = Echo::new(SR);
        let mut x = vec![0.0; (60.0 * SR) as usize];
        pluck(&mut x, 0.0, 110.0, 0.4, 0.3, 0.5, SR);
        let (mut l, mut r) = (vec![0.0; x.len()], vec![0.0; x.len()]);
        u.set(&EchoSettings { feedback: 1.0, tone, wear: 0.5, ..send });
        u.process([&x, &x], [&mut l, &mut r]);
        let v: Vec<f64> = l.chunks((4.0 * SR) as usize).map(|c| db(rms(c))).collect();
        row(&format!("tone {tone}, peak {:.2}", peak(&l)), &v);
    }
}

fn spring() {
    println!("spring: loudness of a chop's tail against the chop, at mix 1, by drip; time to lose 60 dB");
    for decay in [0.5, 2.2, 6.0] {
        for drip in [0.0, 0.5, 1.0] {
            let mut u = Spring::new(SR);
            let mut x = vec![0.0; (4.0 * SR) as usize];
            chord(&mut x, 0.0, &[220.0, 277.18, 329.63, 392.0], 0.2, 0.08, 0.009, false, SR);
            let (mut l, mut r) = (vec![0.0; x.len()], vec![0.0; x.len()]);
            u.set(&SpringSettings { decay, drip, mix: 1.0, ..Default::default() });
            u.process([&x, &x], [&mut l, &mut r]);
            let at = |t: f64| db(rms(&l[(t * SR) as usize..((t + 0.2) * SR) as usize]));
            let (a, b) = (at(0.2), at(0.2 + 0.4 * f64::from(decay)));
            let loud = [9600, 48_000].map(|n| db(rms(&l[..n]) / rms(&x[..n])));
            let time = 60.0 * 0.4 * f64::from(decay) / (a - b);
            row(&format!("decay {decay} drip {drip}"), &[loud[0], loud[1], f64::from(peak(&l)), time]);
        }
    }
}

/// Frames of delay of what oversamples, from the phase of a sine at `hz`.
fn latency() {
    for hz in [200.0, 1000.0, 3000.0] {
        let x: Vec<f32> = sine(hz, 0.01, 19_200, SR);
        let delay = |f: &mut dyn FnMut(&mut [f32])| {
            let mut y = x.clone();
            y.chunks_mut(64).for_each(f);
            let turn = (tone(&x[9600..], hz, SR).1 - tone(&y[9600..], hz, SR).1).rem_euclid(std::f64::consts::TAU);
            (if turn < 1.0 { turn } else { turn - std::f64::consts::TAU }) / (std::f64::consts::TAU * hz) * SR
        };
        let mut w = Wah::new(SR);
        w.set(&WahSettings { mix: 0.0, ..Default::default() });
        let mut a = Amp::new(SR);
        a.set(&AmpSettings { model: AmpModel::SolidState, ..Default::default() });
        println!("latency at {hz} Hz: wah {:.2}, amp {:.2} frames", delay(&mut |x| w.process(x)), delay(&mut |x| a.process(x)));
    }
}

/// Phase of amp and cabinet against the cable, and what is left of a sum of both.
fn direct() {
    let freqs = [35.0, 41.2, 49.0, 55.0, 65.4, 82.4, 110.0, 146.8, 220.0, 330.0, 440.0, 660.0, 880.0, 1320.0, 1760.0, 2640.0];
    row("degrees against cable", &freqs);
    for kind in [CabKind::Bass1x15, CabKind::Bass8x10, CabKind::Scoop2x18, CabKind::Open2x12] {
        let (mut turn, mut alone, mut half) = (Vec::new(), Vec::new(), Vec::new());
        for hz in freqs {
            let x: Vec<f32> = sine(hz, 0.1, 38_400, SR);
            let run = |direct: f32| {
                let mut amp = x.clone();
                let mut a = Amp::new(SR);
                a.set(&AmpSettings { model: AmpModel::FlipTop, sag: 0.0, ..Default::default() });
                a.process(&mut amp);
                let (mut l, mut r) = (vec![0.0; x.len()], vec![0.0; x.len()]);
                let mut u = Cab::new(SR);
                u.set(&CabSettings { kind, direct, ..Default::default() });
                u.process(&amp, &x, &mut l, &mut r);
                tone(&l[19_200..], hz, SR)
            };
            let (wet, dry, both) = (run(0.0), run(1.0), run(0.5));
            turn.push((wet.1 - dry.1).to_degrees().rem_euclid(360.0));
            alone.push(db(wet.0 / 0.1));
            half.push(db(both.0 / 0.1));
        }
        row(&format!("{kind:?}"), &turn);
        row("  amp and cab, dB", &alone);
        row("  half direct, dB", &half);
    }
}

fn main() {
    let what = std::env::args().nth(1).unwrap_or_default();
    let all: [(&str, fn()); 12] = [
        ("amp", amp),
        ("latency", latency),
        ("loudness", loudness),
        ("cab", cab),
        ("direct", direct),
        ("wah", wah),
        ("auto", auto),
        ("comp", comp),
        ("fuzz", fuzz),
        ("echo", echo),
        ("spring", spring),
        ("weight", weight),
    ];
    for (name, f) in all {
        if name.contains(&what) {
            f();
        }
    }
}
