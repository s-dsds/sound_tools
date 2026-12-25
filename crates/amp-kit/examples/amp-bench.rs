//! What each unit costs, as a share of one core at 48 kHz in blocks of 32 frames, settings moving.
//! `cargo run --release -p amp-kit --example amp-bench`

mod common;
use amp_kit::*;
use common::*;
use std::time::Instant;

const SR: f64 = 48_000.0;

/// Runs a second of plucked notes through `step` in blocks, ten times; prints the best.
fn cost(name: &str, mut step: impl FnMut(usize, &mut [f32], &mut [f32])) {
    let mut input = vec![0.0; 48_000];
    (0..4).for_each(|i| pluck(&mut input, 0.25 * f64::from(i), 110.0, 0.4, 0.2, 0.5, SR));
    let mut best = f64::MAX;
    for _ in 0..10 {
        let (mut l, mut r) = (input.clone(), input.clone());
        let start = Instant::now();
        for (i, (l, r)) in l.chunks_mut(32).zip(r.chunks_mut(32)).enumerate() {
            step(i, l, r);
        }
        best = best.min(start.elapsed().as_secs_f64());
        assert!(l.iter().chain(&r).all(|v| v.is_finite()));
    }
    println!("{name:24} {:6.3} %  ({:5.1} ns a frame)", 100.0 * best, best * 1e9 / 48_000.0);
}

/// Something that never stands still, 0..=1.
fn moving(i: usize) -> f32 {
    0.5 + 0.5 * (i as f32 * 0.05).sin()
}

/// Everything between the string and the ear, as the engine orders it.
struct Rack {
    comp: Comp,
    wah: Wah,
    fuzz: Fuzz,
    amp: Amp,
    cab: Cab,
    trem: Trem,
    echo: Echo,
    spring: Spring,
    desk: Desk,
    weight: Weight,
}

impl Rack {
    fn new() -> Self {
        Self {
            comp: Comp::new(SR),
            wah: Wah::new(SR),
            fuzz: Fuzz::new(SR),
            amp: Amp::new(SR),
            cab: Cab::new(SR),
            trem: Trem::new(SR),
            echo: Echo::new(SR),
            spring: Spring::new(SR),
            desk: Desk::new(SR),
            weight: Weight::new(SR),
        }
    }

    /// `pedals`: wah and fuzz are on.
    fn run(&mut self, i: usize, l: &mut [f32], r: &mut [f32], pedals: bool, model: AmpModel, kind: CabKind) {
        let n = l.len();
        self.comp.set(&CompSettings::default());
        self.comp.process(l);
        if pedals {
            self.wah.set(&WahSettings { pedal: moving(i), ..Default::default() });
            self.wah.process(l);
            self.fuzz.set(&FuzzSettings::default());
            self.fuzz.process(l);
        }
        let mut cable = [0.0; 32];
        cable[..n].copy_from_slice(l);
        self.amp.set(&AmpSettings { model, ..Default::default() });
        self.amp.process(l);
        let mut amp = [0.0; 32];
        amp[..n].copy_from_slice(l);
        self.cab.set(&CabSettings { kind, ..Default::default() });
        self.cab.process(&amp[..n], &cable[..n], l, r);
        self.trem.set(&TremSettings::default());
        self.trem.process(l, r);
        let mut wet = [[0.0f32; 32]; 4];
        let [a, b, c, d] = &mut wet;
        self.echo.set(&EchoSettings::default());
        self.echo.process([l, r], [&mut a[..n], &mut b[..n]]);
        self.spring.set(&SpringSettings::default());
        self.spring.process([l, r], [&mut c[..n], &mut d[..n]]);
        for k in 0..n {
            l[k] += a[k] + c[k];
            r[k] += b[k] + d[k];
        }
        self.desk.set(&DeskSettings { highpass: 150.0, lowpass: 8000.0 });
        self.desk.process(l, r);
        self.weight.set(&WeightSettings { amount: 0.5, pitch: 110.0 });
        self.weight.process(l, r);
    }
}

fn main() {
    macro_rules! mono {
        ($name:expr, $unit:ident, $i:ident => $settings:expr) => {
            let mut u = $unit::new(SR);
            cost($name, |$i, l, _| {
                u.set(&$settings);
                u.process(l);
            });
        };
    }
    macro_rules! stereo {
        ($name:expr, $unit:ident, $i:ident => $settings:expr) => {
            let mut u = $unit::new(SR);
            cost($name, |$i, l, r| {
                u.set(&$settings);
                u.process(l, r);
            });
        };
    }
    macro_rules! send {
        ($name:expr, $unit:ident, $i:ident => $settings:expr) => {
            let mut u = $unit::new(SR);
            cost($name, |$i, l, r| {
                u.set(&$settings);
                let (mut a, mut b) = ([0.0; 32], [0.0; 32]);
                a[..l.len()].copy_from_slice(l);
                b[..l.len()].copy_from_slice(r);
                u.process([&a[..l.len()], &b[..l.len()]], [l, r]);
            });
        };
    }
    mono!("Comp", Comp, i => CompSettings { amount: moving(i), ..Default::default() });
    for &model in WahModel::ALL {
        mono!(&format!("Wah {model:?}"), Wah, i => WahSettings { model, pedal: moving(i), ..Default::default() });
    }
    mono!("Fuzz", Fuzz, i => FuzzSettings { gain: moving(i), ..Default::default() });
    for &model in AmpModel::ALL {
        mono!(&format!("Amp {model:?}"), Amp, _i => AmpSettings { model, ..Default::default() });
    }
    mono!("Amp, all knobs moving", Amp, i => {
        let m = moving(i);
        AmpSettings { drive: m, bass: m, mid: m, treble: m, sag: m, ..Default::default() }
    });
    for kind in [CabKind::Open1x12, CabKind::Open2x12, CabKind::Bass8x10] {
        let mut u = Cab::new(SR);
        cost(&format!("Cab {kind:?}, moving"), |i, l, r| {
            u.set(&CabSettings { kind, mic: moving(i), direct: 0.3 });
            let mut amp = [0.0; 32];
            amp[..l.len()].copy_from_slice(l);
            u.process(&amp[..l.len()], &amp[..l.len()], l, r);
        });
    }
    let mut u = Cab::new(SR);
    cost("Cab standing still", |_, l, r| {
        u.set(&CabSettings::default());
        let mut amp = [0.0; 32];
        amp[..l.len()].copy_from_slice(l);
        u.process(&amp[..l.len()], &amp[..l.len()], l, r);
    });
    stereo!("Trem", Trem, i => TremSettings { depth: moving(i), ..Default::default() });
    send!("Echo", Echo, i => EchoSettings { tone: moving(i), ..Default::default() });
    send!("Echo, time moving", Echo, i => EchoSettings { time: 0.2 + 0.2 * moving(i / 8), ..Default::default() });
    send!("Spring", Spring, i => SpringSettings { mix: moving(i), ..Default::default() });
    stereo!("Desk", Desk, i => DeskSettings { highpass: 100.0 + 500.0 * moving(i / 40), lowpass: 9000.0 });
    stereo!("Weight", Weight, i => WeightSettings { amount: moving(i), pitch: 110.0 });
    println!("whole racks:");
    for (name, pedals, model, kind) in [
        ("skank", false, AmpModel::BlackPanel, CabKind::Open2x12),
        ("wacka, wah and fuzz on", true, AmpModel::BlackPanel, CabKind::Open2x12),
        ("roots", false, AmpModel::FlipTop, CabKind::Bass1x15),
        ("everything, 8x10", true, AmpModel::FlipTop, CabKind::Bass8x10),
    ] {
        let mut rack = Rack::new();
        cost(name, |i, l, r| rack.run(i, l, r, pedals, model, kind));
    }
}
