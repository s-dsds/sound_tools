//! Other instruments are built of these units too: as they come out of the box they stay as they
//! are, to the last bit. The sums were taken before the Clean quality came in;
//! `UNCHANGED=print` prints them. The maths library decides the last bit, so only here.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use bass_fx::*;

const SR: f64 = 44_100.0;

/// Half a second of a saw with noise, silence, and the saw again, louder.
fn input() -> [Vec<f32>; 2] {
    let mut state = 7u32;
    let mut noise = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state as i32 as f32 / 2_147_483_648.0
    };
    let mut out = [Vec::new(), Vec::new()];
    for i in 0..22_050 {
        let gain = [0.3, 0.0, 0.8][i / 7350];
        let saw = |hz: f32| (i as f32 * hz / SR as f32).fract() * 2.0 - 1.0;
        out[0].push(gain * (saw(55.0) + 0.1 * noise()));
        out[1].push(gain * (saw(55.7) + 0.1 * noise()));
    }
    out
}

fn sum(x: &[&[f32]]) -> u64 {
    let bytes = x.iter().flat_map(|x| x.iter()).flat_map(|x| x.to_bits().to_le_bytes());
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// The input in blocks of 64 through `f`, which gets the place 0..1 as well.
fn through(mut f: impl FnMut(f32, &mut [f32], &mut [f32])) -> u64 {
    let [mut l, mut r] = input();
    let n = l.len() as f32;
    for (i, (l, r)) in l.chunks_mut(64).zip(r.chunks_mut(64)).enumerate() {
        f(i as f32 * 64.0 / n, l, r);
    }
    sum(&[&l, &r])
}

fn sums() -> Vec<(String, u64)> {
    let mut all = Vec::new();
    for &kind in &FilterKind::ALL[..16] {
        let mut unit = Filter::new(SR);
        let s = |x: f32| FilterSettings { kind, cutoff: 200.0 + 6000.0 * x, reso: x, drive: 0.6 * x, morph: 1.0 - x, mix: 0.5 + 0.5 * x, level: -3.0 };
        all.push((format!("Filter {kind:?}"), through(|x, l, r| { unit.set(&s(x)); unit.process(l, r) })));
    }
    for &kind in &DistKind::ALL[..9] {
        let mut unit = Dist::new(SR);
        let s = |x: f32| DistSettings { kind, drive: x, bias: x - 0.5, tone: 0.5 - x, mix: 0.4 + 0.6 * x, lowcut: 20.0 + 300.0 * x };
        all.push((format!("Dist {kind:?}"), through(|x, l, r| { unit.set(&s(x)); unit.process(l, r) })));
    }
    macro_rules! unit {
        ($name:literal, $unit:expr, $settings:expr) => {{
            let mut unit = $unit;
            all.push(($name.into(), through(|x, l, r| { unit.set(&$settings(x)); unit.process(l, r) })));
        }};
    }
    unit!("Squash", Squash::new(SR), |x: f32| SquashSettings { depth: x, up: 1.0 - 0.5 * x, down: 0.5 + 0.5 * x, time: 1.0 - 0.5 * x, low: x, mid: -x, high: 3.0 * x });
    unit!("Output", Output::new(SR), |x: f32| OutputSettings { volume: 6.0 * x, width: x, clip: x });
    unit!("Hyper", Hyper::new(SR), |x: f32| HyperSettings { rate: 0.6, detune: x, size: x, mix: x });
    for kind in [PhaserKind::Phaser, PhaserKind::Flanger, PhaserKind::BarberPole] {
        unit!("Phaser", Phaser::new(SR), |x: f32| PhaserSettings { kind, rate: 2.0, depth: x, center: 900.0, feedback: x, mix: 0.5 });
    }
    unit!("Shifter", Shifter::new(SR), |x: f32| ShifterSettings { shift: 300.0 * x, feedback: x, mix: 0.7 });
    unit!("Eq", Eq::new(SR), |x: f32| EqSettings { low: 12.0 * x, mid: -9.0 * x, high: 6.0 * x, ..EqSettings::default() });
    unit!("Delay", Delay::new(SR), |x: f32| DelaySettings { time: 0.05 + 0.01 * x, ..DelaySettings::default() });
    unit!("Reverb", Reverb::new(SR), |x: f32| ReverbSettings { size: 0.5, mix: x, ..ReverbSettings::default() });

    let [l, r] = input();
    let mut split = Split::new(SR);
    split.set(&SplitSettings { freq: 120.0 });
    let (mut hl, mut hr, mut low) = (l.clone(), r.clone(), vec![0.0; l.len()]);
    split.process(&mut hl, &mut hr, &mut low);
    all.push(("Split".into(), sum(&[&hl, &hr, &low])));
    let (mut ul, mut ur) = (vec![0.0; 2 * l.len()], vec![0.0; 2 * l.len()]);
    Up2::new().process([&l, &r], [&mut ul, &mut ur]);
    let (mut dl, mut dr) = (vec![0.0; l.len()], vec![0.0; l.len()]);
    Down2::new().process([&ul, &ur], [&mut dl, &mut dr]);
    all.push(("Up2 and Down2".into(), sum(&[&ul, &ur, &dl, &dr])));
    all
}

#[test]
fn every_unit_there_was_is_the_same_to_the_last_bit() {
    let now: Vec<String> = sums().into_iter().map(|(name, sum)| format!("{sum:016x} {name}")).collect();
    if std::env::var("UNCHANGED").is_ok_and(|v| v == "print") {
        now.iter().for_each(|line| println!("\n{line}"));
        return;
    }
    let was: Vec<&str> = include_str!("unchanged.txt").lines().collect();
    assert_eq!(was.len(), 37);
    assert_eq!(now, was);
}
