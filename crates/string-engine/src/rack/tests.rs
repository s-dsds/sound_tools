use super::*;
use crate::params;
use crate::patch::Patch;

const SR: f64 = 48_000.0;

/// Sends a plucked note after another through a rack; `change` may change the sound at each step.
struct Bench {
    rack: Rack,
    sound: Sound,
    kind: Kind,
    now: Moment,
    t: usize,
}

impl Bench {
    fn new(patch: &Patch) -> Self {
        let mut rack = Rack::new(patch.kind, SR);
        rack.foot(0.4, 0.0);
        let now = Moment { bpm: 120.0, beat: 0.0, pitch: 110.0, echo: 0.0, trem: 0.0 };
        Self { rack, sound: Sound::new(patch.kind, &patch.values), kind: patch.kind, now, t: 0 }
    }
    fn set(&mut self, patch: &Patch) {
        self.sound = Sound::new(self.kind, &patch.values);
    }
    /// `steps` steps of a steady tone of so many Hz, or of silence.
    fn run(&mut self, steps: usize, tone: Option<f64>) -> Vec<[f32; 2]> {
        let mut all = Vec::new();
        for _ in 0..steps {
            let mut cable: Mono = std::array::from_fn(|i| {
                let t = (self.t + i) as f64 / SR;
                tone.map_or(0.0, |hz| 0.25 * (std::f64::consts::TAU * hz * t).sin()) as f32
            });
            let mut out = [SILENCE; 2];
            self.rack.process(&self.sound, &self.now, &mut cable, &SILENCE, &mut out);
            all.extend((0..STEP).map(|i| [out[0][i], out[1][i]]));
            self.t += STEP;
            self.now.beat += STEP as f64 / SR * self.now.bpm / 60.0;
        }
        all
    }
}

fn peak(x: &[[f32; 2]]) -> f32 {
    x.iter().flatten().fold(0.0, |p, x| p.max(x.abs()))
}

/// Largest second difference: a corner in a low tone.
fn corner(x: &[[f32; 2]]) -> f32 {
    (0..2).flat_map(|c| x.windows(3).map(move |w| (w[2][c] - 2.0 * w[1][c] + w[0][c]).abs())).fold(0.0, f32::max)
}

/// Clean and dry, whatever the defaults are.
fn plain(kind: Kind) -> Patch {
    let mut p = Patch::init(kind).with("amp_on", 0.0).with("comp_on", 0.0).with("room_mix", 0.0).with("master_clip", 0.0);
    p = p.with("amp_cab", 0.0).with("amp_direct", 0.0);
    for key in ["spring_on", "wah_on", "pickup_hum", "master_weight"] {
        if params::index_of(key).is_some_and(|i| params::exposed(kind).contains(&i)) {
            p.set(key, 0.0);
        }
    }
    p
}

#[test]
fn silence_in_silence_out_and_every_tail_ends() {
    for kind in Kind::ALL {
        let mut b = Bench::new(&Patch::init(kind).on(&["echo", "comp"]).with("room_mix", 0.5));
        assert_eq!(peak(&b.run(200, None)), 0.0, "{kind:?}");
        assert!(b.rack.idle(), "{kind:?}");
        assert!(peak(&b.run(1000, Some(110.0))) > 0.05 && !b.rack.idle());
        let mut steps = 0;
        while !b.rack.idle() {
            b.run(100, None);
            steps += 100;
            assert!(steps < 40_000, "{kind:?} still rings after {} s", steps as f64 * STEP as f64 / SR);
        }
    }
}

#[test]
fn every_switch_can_be_thrown_while_it_sounds() {
    for kind in [Kind::Offbeat, Kind::Roots] {
        let base = plain(kind);
        let mut switches: Vec<(&str, f32)> = vec![
            ("comp_on", 1.0), ("phaser_on", 1.0), ("amp_on", 1.0), ("trem_on", 1.0), ("echo_on", 1.0), ("spring_on", 1.0),
            ("dub_sends_only", 1.0), ("amp_cab", 2.0), ("amp_direct", 1.0), ("room_mix", 0.5),
        ];
        if kind == Kind::Roots {
            switches.extend([("wah_on", 1.0), ("fuzz_on", 1.0)]);
        }
        for (key, value) in switches {
            let on = base.clone().with(key, value);
            let mut b = Bench::new(&base);
            // Both changes come at the top of a wave, 0.27 of the way round: in its zeros nothing clicks.
            b.run(600, Some(80.0));
            let before = corner(&b.run(605, Some(80.0)));
            b.set(&on);
            let turning = b.run(60, Some(80.0));
            b.run(1500, Some(80.0));
            let after = corner(&b.run(615, Some(80.0)));
            b.set(&base);
            let back = b.run(60, Some(80.0));
            // A tone of 80 Hz has corners of its own of 3e-5; a click of 1 % has one of 1e-2.
            let limit = 3.0 * before.max(after) + 3.5e-3;
            assert!(corner(&turning) < limit && corner(&back) < limit, "{kind:?} {key}: {} {} of {limit}", corner(&turning), corner(&back));
        }
    }
}

#[test]
fn turning_the_wah_and_the_fuzz_round_does_not_click() {
    let base = plain(Kind::Roots).on(&["wah", "fuzz"]).with("fuzz_gain", 0.2);
    let mut b = Bench::new(&base);
    b.run(600, Some(80.0));
    let before = corner(&b.run(305, Some(80.0)));
    b.set(&base.clone().with("wah_after_fuzz", 1.0));
    let turning = corner(&b.run(60, Some(80.0)));
    let after = corner(&b.run(300, Some(80.0)));
    assert!(b.rack.after_fuzz);
    assert!(turning < 2.0 * before.max(after) + 1e-3, "{before} {turning} {after}");
}

#[test]
fn echoes_only_leaves_the_dry_sound_alone() {
    let filtered = plain(Kind::Roots).on(&["echo"]).with("dub_highpass", 8.0).with("echo_send", 0.0);
    let mut both = Bench::new(&filtered);
    let mut sends = Bench::new(&filtered.with("dub_sends_only", 1.0));
    let (both, sends) = (both.run(2000, Some(80.0)), sends.run(2000, Some(80.0)));
    assert!(peak(&both[32_000..]) < 0.01 && peak(&sends[32_000..]) > 0.1, "{} {}", peak(&both[32_000..]), peak(&sends[32_000..]));
}

#[test]
fn a_throw_and_a_splash_are_heard_though_everything_is_off() {
    let mut b = Bench::new(&plain(Kind::Roots));
    b.rack.throw(true);
    b.run(300, Some(110.0));
    b.rack.throw(false);
    b.run(10, None);
    assert!(peak(&b.run(3000, None)) > 0.05, "the echo comes back");
    assert!(peak(&b.run(30_000, None)[20_000 * STEP..]) < 1e-3, "and ends");
    b.rack.splash(1.0);
    assert!(peak(&b.run(3000, None)) > 0.02, "the tank crashes");
}

#[test]
fn only_a_bass_without_an_amp_is_wide() {
    for (amp, wide) in [(0.0, true), (1.0, false)] {
        let mut b = Bench::new(&plain(Kind::Upright).with("amp_on", amp));
        let mut out = [SILENCE; 2];
        for _ in 0..50 {
            b.rack.process(&b.sound, &b.now, &mut [0.1; STEP], &[0.05; STEP], &mut out);
        }
        assert_eq!((out[0][9] - out[1][9]).abs() > 0.01, wide);
    }
}

#[test]
fn the_wheel_opens_an_echo_and_a_tremolo_that_are_off() {
    let mut b = Bench::new(&plain(Kind::Offbeat));
    let still = b.run(1500, Some(200.0));
    (b.now.echo, b.now.trem) = (1.0, 1.0);
    let moving = b.run(1500, Some(200.0));
    let loudness = |x: &[[f32; 2]]| x.chunks(480).map(peak).fold((9.0f32, 0.0f32), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let (lo, hi) = loudness(&still[24_000..]);
    assert!(hi < 1.1 * lo);
    let (lo, hi) = loudness(&moving[24_000..]);
    assert!(hi > 1.5 * lo, "{lo} {hi}");
}
