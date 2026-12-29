use super::*;
use crate::pads::factory;
use repeater_engine::{key_hz, Source};
use std::f64::consts::TAU;

const SR: f64 = 48_000.0;
/// 1/8 and 1/16 at 120 bpm.
const EIGHTH: usize = 12_000;
const SIXTEENTH: usize = 6000;
/// The tape's crossfade at the default Smooth, plus slack.
const FADE: usize = (0.2 * 0.020 * SR) as usize + 2;
/// Engage ramps (rack and output), plus slack.
const ATTACK: usize = (0.003 * SR) as usize + 2;

/// White noise in [-0.5, 0.5), different on each side; never repeats.
fn noise(i: usize) -> [f32; 2] {
    let hash = |x: u64| {
        let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let value = |x: u64| (hash(x) >> 40) as f32 / (1u64 << 24) as f32 - 0.5;
    [value(2 * i as u64), value(2 * i as u64 + 1)]
}

/// The same noise on both sides.
fn mono_noise(i: usize) -> [f32; 2] {
    [noise(i)[0]; 2]
}

fn sine(freq: f64, amplitude: f64) -> impl Fn(usize) -> [f32; 2] {
    move |i| {
        let v = (amplitude * (TAU * freq * i as f64 / SR).sin()) as f32;
        [v, v]
    }
}

/// Drives an engine with a test signal, 120 bpm, the song playing from beat 0.
struct Rig {
    engine: Engine,
    signal: Box<dyn Fn(usize) -> [f32; 2]>,
    /// Next input frame.
    frame: usize,
    block: usize,
    bpm: f64,
    /// Song position at frame 0, if the host reports one. A block's position is computed from
    /// its first frame, as hosts do, not summed block by block.
    beat: Option<f64>,
}

impl Rig {
    fn new(signal: impl Fn(usize) -> [f32; 2] + 'static) -> Self {
        Self { engine: Engine::new(SR), signal: Box::new(signal), frame: 0, block: 64, bpm: 120.0, beat: Some(0.0) }
    }

    /// Puts `pad` at `index`.
    fn with(mut self, index: usize, pad: Pad) -> Self {
        self.engine.set_pad(index, pad);
        self
    }

    fn input(&self, frame: usize) -> [f32; 2] {
        (self.signal)(frame)
    }

    fn run(&mut self, frames: usize) -> Vec<[f32; 2]> {
        let mut out = Vec::with_capacity(frames);
        let (mut left, mut right) = (vec![0.0f32; self.block], vec![0.0f32; self.block]);
        while out.len() < frames {
            let n = self.block.min(frames - out.len());
            for k in 0..n {
                [left[k], right[k]] = self.input(self.frame + k);
            }
            let beat = self.beat.map(|origin| origin + self.frame as f64 * self.bpm / (60.0 * SR));
            self.engine.process(&mut left[..n], &mut right[..n], Transport { bpm: self.bpm, beat });
            for k in 0..n {
                assert!(left[k].is_finite() && right[k].is_finite(), "frame {}", self.frame + k);
                out.push([left[k], right[k]]);
            }
            self.frame += n;
        }
        out
    }

    /// Runs and checks the output is the input, bit for bit.
    fn run_dry(&mut self, frames: usize) {
        let from = self.frame;
        for (j, frame) in self.run(frames).iter().enumerate() {
            let want = self.input(from + j);
            assert_eq!(frame.map(f32::to_bits), want.map(f32::to_bits), "frame {}", from + j);
        }
    }

    fn t(&self) -> Telemetry {
        self.engine.telemetry()
    }
}

fn channel(out: &[[f32; 2]], c: usize) -> Vec<f32> {
    out.iter().map(|f| f[c]).collect()
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |p, v| p.max(v.abs()))
}

/// Amplitude of the component at `freq` (exact for whole numbers of cycles).
fn amplitude(x: &[f32], freq: f64) -> f64 {
    let coeff = 2.0 * (TAU * freq / SR).cos();
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for &v in x {
        let s = f64::from(v) + coeff * s1 - s2;
        s2 = s1;
        s1 = s;
    }
    2.0 * (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0).sqrt() / x.len() as f64
}

/// The lag in `lags` at which `x` best matches itself.
fn period(x: &[f32], lags: std::ops::Range<usize>) -> usize {
    let score = |lag: usize| x.iter().zip(&x[lag..]).map(|(a, b)| f64::from(a * b)).sum::<f64>();
    lags.max_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap()
}

// ---- idle ---------------------------------------------------------------------------------

#[test]
fn idle_output_is_the_input_bit_for_bit() {
    let mut e = Engine::new(SR);
    e.controls.level = 3.0;
    e.controls.mix = 0.5;
    let mut left: Vec<f32> = (0..2000).map(|i| noise(i)[0]).collect();
    let mut right: Vec<f32> = (0..2000).map(|i| noise(i)[1]).collect();
    for (i, v) in [f32::NAN, f32::INFINITY, -0.0, 1e30, f32::MIN_POSITIVE / 2.0].into_iter().enumerate() {
        left[100 + i] = v;
        right[200 + i] = v;
    }
    let (l0, r0) = (left.clone(), right.clone());
    let mut at = 0;
    for size in [7, 64, 1, 500, 1428] {
        e.process(&mut left[at..at + size], &mut right[at..at + size], Transport::default());
        at += size;
    }
    let bits = |x: &[f32]| x.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&left), bits(&l0));
    assert_eq!(bits(&right), bits(&r0));
    let t = e.telemetry();
    assert_eq!((t.active, t.chaos, t.sounding), (0, 0, 0));
    assert!(!t.tape.active);
    assert_eq!(t.tape.head, 1999, "the tape recorded every frame");
    assert_eq!(e.scope().head(), 2000);
    assert!(t.peak > 0.49 && t.peak <= 0.5, "{}", t.peak);
}

#[test]
fn empty_or_uneven_buffers_are_handled() {
    let mut e = Engine::new(SR);
    e.pad_on(0);
    e.process(&mut [], &mut [], Transport::default());
    assert_eq!(e.telemetry(), Telemetry::default());
    let (mut left, mut right) = ([0.25f32; 10], [0.5f32; 4]);
    e.process(&mut left, &mut right, Transport::default());
    assert_eq!(e.telemetry().tape.head, 3);
    assert_eq!(left[4..], [0.25; 6], "frames beyond the shorter buffer are left alone");
    assert_eq!(Engine::new(f64::NAN).sample_rate(), 48_000.0);
}

// ---- tape ---------------------------------------------------------------------------------

#[test]
fn a_tape_pad_repeats_like_the_repeater_and_lets_go_cleanly() {
    let mut rig = Rig::new(noise);
    rig.run(5000);
    rig.engine.pad_on(0); // Roll 1/8
    let out = rig.run(4 * EIGHTH);
    for (j, frame) in out.iter().enumerate().take(EIGHTH) {
        assert_eq!(*frame, rig.input(5000 + j), "the first pass is live, frame {j}");
    }
    for pass in 1..4 {
        for j in FADE..EIGHTH {
            assert_eq!(out[pass * EIGHTH + j], rig.input(5000 + j), "pass {pass}, frame {j}");
        }
    }
    let t = rig.t();
    assert_eq!((t.active, t.sounding, t.chaos), (1, 1, 0));
    assert!(t.tape.active);
    assert_eq!(t.tape.source, Source::Division(9));
    assert_eq!(t.tape.period, EIGHTH as f64);
    assert_eq!(t.tape.window_start, 5000.0);

    rig.engine.pad_off(0);
    rig.run(1000);
    assert_eq!(rig.t().active, 0);
    assert!(!rig.t().tape.active);
    rig.run_dry(5000);
}

#[test]
fn a_tone_pad_buzzes_and_a_brake_pad_stops_the_tape() {
    let mut rig = Rig::new(noise);
    rig.run(10_000);
    rig.engine.pad_on(6); // Buzz, tone 43
    rig.run(4800);
    let t = rig.t().tape;
    assert_eq!(t.source, Source::Tone(43));
    assert!((t.period - SR / key_hz(43)).abs() < 1e-6, "{}", t.period);
    rig.engine.pad_off(6);
    rig.run(1000);
    assert_eq!(rig.t().tape.source, Source::None);

    rig.engine.pad_on(9); // Tape stop: 1/1 with the brake
    rig.run(4800);
    assert_eq!(rig.t().tape.modifiers, 1 << BRAKE);
    rig.run((2.0 * SR) as usize);
    let out = rig.run(4800);
    assert!(rig.t().tape.speed < 0.01, "{}", rig.t().tape.speed);
    assert!(peak(&channel(&out, 0)) < 0.05);
    rig.engine.pad_off(9);
    rig.run(1000);
    assert_eq!(rig.t().tape.modifiers, 0, "the brake is let go with the pad");
    assert!(!rig.t().tape.active);
}

#[test]
fn the_tape_stop_pad_played_from_rest_slows_down_and_is_not_silent_at_once() {
    let mut rig = Rig::new(noise);
    rig.run(10_000);
    rig.engine.pad_on(9);
    let first = rig.run(4800);
    assert!(peak(&channel(&first, 0)) > 0.2, "{}", peak(&channel(&first, 0)));
    let speed = rig.t().tape.speed;
    assert!((speed - (-0.1f32 / 0.35).exp()).abs() < 0.01, "{speed} after a tenth of a second");
}

#[test]
fn the_newest_pad_of_a_kind_wins_and_the_next_newest_takes_over() {
    let mut rig = Rig::new(noise);
    rig.run(1000);
    rig.engine.pad_on(0); // Roll 1/8
    rig.run(1000);
    let start = rig.t().tape.window_start;
    rig.engine.pad_on(1); // Roll 1/16
    rig.run(64);
    let t = rig.t();
    assert_eq!((t.active, t.sounding), (0b11, 0b10));
    assert_eq!(t.tape.period, SIXTEENTH as f64);
    assert_eq!(t.tape.window_start, start, "switching Tape pads is legato");
    // Kinds are independent.
    rig.engine.pad_on(14); // Crush
    rig.engine.pad_on(15); // Alias
    rig.engine.pad_on(16); // Ring
    rig.run(64);
    assert_eq!(rig.t().sounding, 0b10 | 1 << 15 | 1 << 16);
    rig.engine.pad_off(15);
    rig.engine.pad_off(1);
    rig.run(64);
    assert_eq!(rig.t().sounding, 0b01 | 1 << 14 | 1 << 16);
    assert_eq!(rig.t().tape.period, EIGHTH as f64);
    // Pressing an older pad again makes it the newest.
    rig.engine.pad_on(1);
    rig.run(64);
    rig.engine.pad_on(0);
    rig.run(64);
    assert_eq!(rig.t().sounding & 0b11, 0b01);
    rig.engine.all_off();
    rig.run(64);
    assert_eq!((rig.t().active, rig.t().sounding), (0, 0));
}

#[test]
fn a_tap_between_two_blocks_does_not_stick() {
    let mut rig = Rig::new(noise);
    rig.run(1000);
    rig.engine.pad_on(3);
    rig.engine.pad_off(3);
    rig.engine.pad_on(16);
    rig.engine.pad_off(16);
    rig.run_dry(2000);
    assert_eq!(rig.t().active, 0);
    rig.engine.pad_on(99);
    rig.engine.pad_off(usize::MAX);
    rig.run_dry(100);
}

#[test]
fn the_play_control_holds_a_pad() {
    let mut rig = Rig::new(noise);
    rig.run(1000);
    rig.engine.controls.play = Some(1);
    rig.run(64);
    assert_eq!(rig.t().active, 0b10);
    assert_eq!(rig.t().tape.source, Source::Division(12));
    // A held pad and the played one: the newest press wins.
    rig.engine.pad_on(0);
    rig.run(64);
    assert_eq!(rig.t().sounding, 0b01);
    rig.engine.pad_off(0);
    rig.run(64);
    assert_eq!(rig.t().sounding, 0b10, "still played");
    rig.engine.controls.play = Some(14);
    rig.run(64);
    assert_eq!(rig.t().active, 1 << 14);
    rig.engine.controls.play = None;
    rig.run(2000);
    assert_eq!(rig.t().active, 0);
    rig.engine.controls.play = Some(PADS);
    rig.run_dry(1000);
}

#[test]
fn pad_edits_apply_to_pads_being_held() {
    let mut rig = Rig::new(noise);
    rig.engine.pad_on(0);
    rig.run(1000);
    assert_eq!(rig.t().tape.period, EIGHTH as f64);
    let mut bank = *rig.engine.bank();
    bank[0] = bank[0].with("rate", 6.0); // 1/4
    rig.engine.set_bank(bank);
    rig.run(64);
    assert_eq!(rig.t().tape.period, 2.0 * EIGHTH as f64);
    // A held pad that becomes another kind acts as that kind.
    rig.engine.set_pad(0, Pad::new(Kind::Gate));
    rig.run(1000);
    assert!(!rig.t().tape.active);
    assert_eq!(rig.t().sounding, 1);
    // Edits are sanitised.
    let mut wild = Pad::new(Kind::Ring);
    wild.values[0] = f32::NAN;
    rig.engine.set_pad(5, wild);
    assert_eq!(rig.engine.bank()[5].values[0], 440.0);
    rig.engine.set_pad(PADS, wild);
}

// ---- rack ---------------------------------------------------------------------------------

#[test]
fn crush_holds_samples_and_rounds_them_to_few_levels() {
    let crush = Pad::new(Kind::Crush).with("bits", 4.0).with("rate", 8.0);
    let mut rig = Rig::new(sine(100.0, 0.5)).with(0, crush);
    rig.run(1000);
    rig.engine.pad_on(0);
    let out = channel(&rig.run(9600), 0);
    let mut levels: Vec<f32> = Vec::new();
    for (j, &v) in out.iter().enumerate().skip(ATTACK) {
        let steps = v / 0.125;
        assert!((steps - steps.round()).abs() < 1e-4, "frame {j}: {v}");
        if !levels.iter().any(|l| (l - v).abs() < 1e-6) {
            levels.push(v);
        }
        if j % 8 != 0 {
            assert!((v - out[j - 1]).abs() < 1e-6, "held, frame {j}");
        }
    }
    assert!(levels.len() <= 9, "{levels:?}");
    // Holds are counted at 48 kHz: twice as many frames at 96 kHz.
    let mut e = Engine::new(96_000.0);
    e.set_pad(0, crush.with("bits", 16.0));
    e.pad_on(0);
    let mut left: Vec<f32> = (0..4000).map(|i| (i as f32 * 0.01).sin() * 0.5).collect();
    let mut right = left.clone();
    e.process(&mut left, &mut right, Transport::default());
    let changes = left[1000..].windows(2).filter(|w| (w[1] - w[0]).abs() > 1e-6).count();
    assert!((180..=188).contains(&changes), "{changes} changes in 3000 frames");
}

#[test]
fn ring_modulation_leaves_only_the_sum_and_difference() {
    let ring = Pad::new(Kind::Ring).with("freq", 300.0);
    let mut rig = Rig::new(sine(1000.0, 0.5)).with(0, ring);
    rig.engine.pad_on(0);
    rig.run(4800);
    let out = channel(&rig.run(4800), 0);
    for (freq, want) in [(700.0, 0.25), (1300.0, 0.25), (1000.0, 0.0), (300.0, 0.0)] {
        let got = amplitude(&out, freq);
        assert!((got - want).abs() < 0.005, "{freq} Hz: {got}");
    }
    // Half depth keeps half the input.
    let mut rig = Rig::new(sine(1000.0, 0.5)).with(0, ring.with("depth", 0.5));
    rig.engine.pad_on(0);
    rig.run(4800);
    let out = channel(&rig.run(4800), 0);
    assert!((amplitude(&out, 1000.0) - 0.25).abs() < 0.005);
    assert!((amplitude(&out, 700.0) - 0.125).abs() < 0.005);
    // Full spread: the carrier is upside down on the right.
    let mut rig = Rig::new(sine(1000.0, 0.5)).with(0, ring.with("spread", 1.0));
    rig.engine.pad_on(0);
    rig.run(4800);
    let out = rig.run(4800);
    let sum: Vec<f32> = out.iter().map(|f| f[0] + f[1]).collect();
    assert!(peak(&sum) < 1e-4, "{}", peak(&sum));
}

#[test]
fn the_comb_resonates_at_its_note_and_rings_out_after_release() {
    let comb = Pad::new(Kind::Comb).with("note", 57.0).with("feedback", 0.9).with("damp", 0.0).with("mix", 1.0);
    let signal = |i: usize| if !(20_000..60_000).contains(&i) { noise(i) } else { [0.0; 2] };
    let mut rig = Rig::new(signal).with(0, comb);
    rig.run(1000);
    rig.engine.pad_on(0);
    rig.run(14_000);
    rig.engine.pad_off(0);
    let out = rig.run(10_000);
    let input: Vec<[f32; 2]> = (15_000..25_000).map(|i| rig.input(i)).collect();
    let tail = |range: std::ops::Range<usize>| {
        let diff: Vec<f32> = range.map(|j| out[j][0] - input[j][0]).collect();
        rms(&diff)
    };
    // Not fed after release: it decays by 0.9 per period.
    assert!(tail(4000..5000) < 0.5 * tail(1000..2000), "{} vs {}", tail(4000..5000), tail(1000..2000));
    // The ringing once the input stops repeats once per cycle of A3 (220 Hz).
    let ringing = channel(&out[5000..10_000], 0);
    assert!(rms(&ringing) > 1e-3);
    let lag = period(&ringing, 150..300);
    assert!((lag as f64 - SR / 220.0).abs() <= 1.0, "{lag}");
    // Rings out, then the input passes untouched.
    rig.run(35_000);
    assert!(!rig.engine.rack.busy());
    rig.run_dry(5000);

    // Damped and with negative feedback it stays on the note.
    let comb = comb.with("feedback", -0.9).with("damp", 0.5).with("note", 50.0);
    let mut rig = Rig::new(signal).with(0, comb);
    rig.engine.pad_on(0);
    rig.run(15_000);
    rig.engine.pad_off(0);
    let out = rig.run(10_000);
    let ringing = channel(&out[5000..10_000], 0);
    let lag = period(&ringing, 300..700);
    assert!((lag as f64 - SR / key_hz(50)).abs() <= 1.0, "{lag} vs {}", SR / key_hz(50));
}

#[test]
fn the_filter_cuts_highs_and_sweeps_over_its_time() {
    let low_pass = Pad::new(Kind::Filter).with("cutoff", 500.0).with("sweep", 0.0).with("resonance", 0.0);
    let mut rig = Rig::new(sine(5000.0, 0.5)).with(0, low_pass);
    rig.engine.pad_on(0);
    rig.run(4800);
    assert!(peak(&channel(&rig.run(4800), 0)) < 0.01);
    let mut rig = Rig::new(sine(100.0, 0.5)).with(0, low_pass);
    rig.engine.pad_on(0);
    rig.run(4800);
    assert!(peak(&channel(&rig.run(4800), 0)) > 0.45);

    // 4000 Hz down three octaves over a bar (2 s): a sine at 1414 Hz is at the cutoff, half
    // as loud at Q 0.5, after one second.
    let sweep = low_pass.with("cutoff", 4000.0).with("sweep", -3.0).with("time", 1.0);
    let freq = 4000.0 / 2f64.powf(1.5);
    let mut rig = Rig::new(sine(freq, 0.5)).with(0, sweep);
    rig.engine.pad_on(0);
    let out = channel(&rig.run(3 * 48_000), 0);
    let window = 480;
    let levels: Vec<f32> = out.chunks(window).map(peak).collect();
    let crossing = levels.iter().position(|&level| level < 0.25).unwrap() * window;
    assert!((crossing as f64 / SR - 1.0).abs() < 0.03, "half level after {} s", crossing as f64 / SR);
    // After the sweep it stays at the end: 500 Hz.
    let late = &levels[levels.len() - 50..];
    let (lo, hi) = (late.iter().copied().fold(1.0, f32::min), late.iter().copied().fold(0.0, f32::max));
    assert!(hi - lo < 0.01 && (hi - 0.0555).abs() < 0.01, "{lo}..{hi}");
}

#[test]
fn drive_saturates_without_getting_much_louder() {
    let drive = Pad::new(Kind::Drive);
    let run = |pad: Pad, amplitude: f64| {
        let mut rig = Rig::new(sine(200.0, amplitude)).with(0, pad);
        rig.engine.pad_on(0);
        rig.run(4800);
        let out = channel(&rig.run(9600), 0);
        let input: Vec<f32> = (0..9600).map(|i| sine(200.0, amplitude)(i)[0]).collect();
        (out, rms(&input))
    };
    for pad in [drive, factory()[21].1, drive.with("drive", 48.0).with("bias", 1.0)] {
        let (out, input) = run(pad, 0.5);
        assert!(peak(&out) <= 1.0, "{}", peak(&out));
        assert!(rms(&out) < 1.1 * input, "{} vs {input}", rms(&out));
        assert!(amplitude(&out, 600.0) > 0.02 || amplitude(&out, 400.0) > 0.02, "it distorts");
        // Quiet input comes up, but no further than a typical level.
        let (out, _) = run(pad, 0.05);
        assert!(rms(&out) < 0.3, "{}", rms(&out));
    }
    // No drive, no fold: close to clean.
    let (out, input) = run(drive.with("drive", 0.0), 0.25);
    assert!((rms(&out) / input - 1.0).abs() < 0.05);
    // Bias adds even harmonics, without a lasting offset.
    let (out, _) = run(drive.with("bias", 0.8), 0.5);
    assert!(amplitude(&out, 400.0) > 0.01);
    assert!((out.iter().map(|&v| f64::from(v)).sum::<f64>() / out.len() as f64).abs() < 0.01);
}

#[test]
fn the_gate_silences_the_off_part_of_each_step_on_the_beat_grid() {
    let gate = Pad::new(Kind::Gate); // 1/16, half open
    let mut rig = Rig::new(noise).with(0, gate);
    rig.engine.pad_on(0);
    let out = rig.run(6 * SIXTEENTH);
    for step in 1..6 {
        for j in 0..SIXTEENTH {
            let frame = step * SIXTEENTH + j;
            if (100..2900).contains(&j) {
                assert_eq!(out[frame], rig.input(frame), "open, frame {frame}");
            } else if (3100..SIXTEENTH).contains(&j) {
                assert_eq!(out[frame], [0.0; 2], "closed, frame {frame}");
            }
        }
    }
    // Plucked steps die away.
    let mut rig = Rig::new(noise).with(0, gate.with("shape", 1.0));
    rig.engine.pad_on(0);
    let out = channel(&rig.run(4 * SIXTEENTH), 0);
    let (early, late) = (rms(&out[3 * SIXTEENTH + 100..3 * SIXTEENTH + 400]), rms(&out[3 * SIXTEENTH + 2500..3 * SIXTEENTH + 2900]));
    assert!(late < 0.05 * early && early > 0.1, "{early} {late}");
}

#[test]
fn lfos_follow_the_song_position_or_start_with_the_pad() {
    let gate = Pad::new(Kind::Gate);
    // Half a step into the song: the gate is in its closed half.
    let mut rig = Rig::new(noise).with(0, gate);
    rig.run(SIXTEENTH / 2);
    rig.engine.pad_on(0);
    let out = rig.run(SIXTEENTH);
    assert!(peak(&channel(&out[200..2900], 0)) < 0.05);
    assert_eq!(out[3200], rig.input(SIXTEENTH / 2 + 3200), "opens on the next step");
    // Without a song position the first step starts with the pad.
    let mut rig = Rig::new(noise).with(0, gate);
    rig.beat = None;
    rig.run(SIXTEENTH / 2);
    rig.engine.pad_on(0);
    let out = rig.run(SIXTEENTH);
    for j in 200..2900 {
        assert_eq!(out[j], rig.input(SIXTEENTH / 2 + j), "frame {j}");
    }
    assert!(peak(&channel(&out[3200..5900], 0)) < 1e-6);
}

#[test]
fn pan_moves_the_sound_to_one_side_per_step() {
    let mut rig = Rig::new(mono_noise).with(0, Pad::new(Kind::Pan)); // 1/8
    rig.engine.pad_on(0);
    let out = rig.run(4 * EIGHTH);
    for step in 0..4 {
        let (loud, silent) = if step % 2 == 0 { (0, 1) } else { (1, 0) };
        for j in 200..EIGHTH {
            let frame = step * EIGHTH + j;
            let x = rig.input(frame)[0];
            assert!(out[frame][silent].abs() < 1e-6, "step {step}, frame {frame}");
            assert!((out[frame][loud] - std::f32::consts::SQRT_2 * x).abs() < 1e-5, "step {step}, frame {frame}");
        }
    }
    // A sine sweep passes through the middle half way through each step.
    let mut rig = Rig::new(mono_noise).with(0, Pad::new(Kind::Pan).with("shape", 1.0));
    rig.engine.pad_on(0);
    let out = rig.run(2 * EIGHTH);
    let (l, r) = (channel(&out, 0), channel(&out, 1));
    assert!(rms(&r[5500..6500]) < 0.05 * rms(&l[5500..6500]));
    assert!((rms(&l[EIGHTH - 100..EIGHTH + 100]) / rms(&r[EIGHTH - 100..EIGHTH + 100]) - 1.0).abs() < 0.2);
}

#[test]
fn the_delay_echoes_after_one_delay_time_by_the_feedback_and_rings_out() {
    // A 1 kHz burst at frame 2000, an eighth (12000 frames) of delay.
    let burst = |i: usize| if (2000..4400).contains(&i) { sine(1000.0, 0.5)(i) } else { [0.0; 2] };
    let delay = Pad::new(Kind::Delay).with("time", 9.0).with("feedback", 0.4).with("tone", 1.0).with("spread", 0.0).with("level", 1.0);
    // Held from frame 1000 to 5000; returns everything from frame 0.
    let throw = |pad: Pad, frames: usize| {
        let mut rig = Rig::new(burst).with(0, pad);
        let mut out = rig.run(1000);
        rig.engine.pad_on(0);
        out.extend(rig.run(4000));
        rig.engine.pad_off(0);
        out.extend(rig.run(frames));
        (rig, out)
    };
    let (mut rig, out) = throw(delay, 4 * EIGHTH);
    let out = channel(&out, 0);
    let echo = |n: usize| rms(&out[2000 + n * EIGHTH + 100..2000 + n * EIGHTH + 2300]);
    let burst_rms = 0.5 / 2f64.sqrt();
    assert!((echo(1) / burst_rms - 1.0).abs() < 0.03, "first echo {} vs {burst_rms}", echo(1));
    for n in 2..4 {
        assert!((echo(n) / echo(n - 1) - 0.4).abs() < 0.02, "echo {n}: {}", echo(n) / echo(n - 1));
    }
    assert!(rms(&out[4500..2000 + EIGHTH - 100]) < 1e-3, "silent between echoes");
    // Rings out after release, then the input passes untouched.
    rig.run(4 * 48_000);
    assert!(!rig.engine.rack.busy());
    let mut rig = Rig { signal: Box::new(noise), ..rig };
    rig.run_dry(5000);

    // Ping-pong: the first echo on the left, the second on the right.
    let (_, out) = throw(delay.with("spread", 1.0), 3 * EIGHTH);
    let window = |n: usize, c: usize| rms(&channel(&out[2000 + n * EIGHTH + 100..2000 + n * EIGHTH + 2300], c));
    assert!(window(1, 0) > 0.3 && window(1, 1) < 1e-4, "{} {}", window(1, 0), window(1, 1));
    assert!(window(2, 1) > 0.1 && window(2, 0) < 1e-4, "{} {}", window(2, 1), window(2, 0));
}

#[test]
fn pitch_down_an_octave_halves_the_frequency() {
    // Each grain starts at its own phase, which spreads a shifted sine around its new pitch:
    // count cycles rather than look for a single spectral line.
    for (shift, freq) in [(-12.0, 220.0), (12.0, 880.0), (-7.0, 440.0 * 2f64.powf(-7.0 / 12.0))] {
        let mut rig = Rig::new(sine(440.0, 0.5)).with(0, Pad::new(Kind::Pitch).with("shift", shift));
        rig.engine.pad_on(0);
        rig.run(9600);
        let out = channel(&rig.run(48_000), 0);
        let cycles = out.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f64;
        assert!((cycles / freq - 1.0).abs() < 0.03, "{shift} st: {cycles} Hz, want {freq}");
        assert!(amplitude(&out, 440.0) < 0.01, "{shift} st: the original pitch is gone");
        assert!(rms(&out) > 0.25, "{shift} st: {}", rms(&out));
    }
}

#[test]
fn feedback_makes_the_pitch_keep_diving() {
    let dive = factory()[13].1; // -5 st, feedback 0.7
    let mut rig = Rig::new(sine(880.0, 0.5)).with(0, dive);
    rig.engine.pad_on(0);
    rig.run(24_000);
    let out = channel(&rig.run(24_000), 0);
    let once = 880.0 * 2f64.powf(-5.0 / 12.0);
    let twice = once * 2f64.powf(-5.0 / 12.0);
    assert!(amplitude(&out, once) > 0.05 && amplitude(&out, twice) > 0.03, "{} {}", amplitude(&out, once), amplitude(&out, twice));
}

#[test]
fn amount_zero_leaves_the_rack_unheard_and_mix_zero_leaves_everything_unheard() {
    // The factory bank has no Pan pad: add one.
    let mut rig = Rig::new(noise).with(13, Pad::new(Kind::Pan));
    rig.engine.controls.amount = 0.0;
    rig.run(1000);
    for pad in 12..PADS {
        rig.engine.pad_on(pad);
    }
    rig.run_dry(3 * 48_000);
    assert_eq!(rig.t().sounding.count_ones(), 9, "one of each rack kind");

    let mut rig = Rig::new(noise);
    rig.engine.controls.mix = 0.0;
    rig.run(1000);
    for pad in [0, 12, 14, 16, 17, 19, 21, 22, 23] {
        rig.engine.pad_on(pad);
    }
    rig.run_dry(48_000);
    assert!(rig.t().tape.active);
}

#[test]
fn level_scales_what_is_processed_and_fades_back_to_the_input() {
    let mut rig = Rig::new(noise);
    rig.engine.controls.amount = 0.0;
    rig.engine.controls.level = 2.0;
    rig.run(1000);
    rig.engine.pad_on(16);
    let out = rig.run(2000);
    for (j, frame) in out.iter().enumerate().skip(ATTACK) {
        let [l, r] = rig.input(1000 + j);
        assert_eq!(*frame, [2.0 * l, 2.0 * r], "frame {j}");
    }
    rig.engine.pad_off(16);
    rig.run(2000);
    rig.run_dry(2000);
}

// ---- chaos --------------------------------------------------------------------------------

/// Telemetry of each block of a chaos run.
fn chaos_run(seed: u32, chaos: f32, from_beat: f64, blocks: usize) -> Vec<(u32, u32, u32)> {
    let mut rig = Rig::new(noise);
    rig.block = 600;
    rig.beat = Some(from_beat);
    rig.engine.controls.chaos = chaos;
    rig.engine.controls.seed = seed;
    (0..blocks)
        .map(|_| {
            rig.run(600);
            let t = rig.t();
            (t.active, t.chaos, t.sounding)
        })
        .collect()
}

#[test]
fn chaos_plays_the_same_for_the_same_seed_and_differently_for_another() {
    let a = chaos_run(7, 0.5, 0.0, 400);
    assert_eq!(a, chaos_run(7, 0.5, 0.0, 400));
    assert_ne!(a, chaos_run(8, 0.5, 0.0, 400));
    assert!(a.iter().all(|&(active, fired, _)| active == fired), "nothing but Chaos plays");
    assert!(a.iter().all(|&(_, fired, _)| fired & 1 << 9 == 0), "Tape stop is not open to Chaos");
    // The audio too.
    let audio = |seed: u32| {
        let mut rig = Rig::new(noise);
        rig.engine.controls.chaos = 0.5;
        rig.engine.controls.seed = seed;
        rig.run(4 * 48_000)
    };
    assert_eq!(audio(3), audio(3));
}

#[test]
fn chaos_plays_the_same_wherever_playback_starts() {
    // 16 beats in: arriving from the start or starting there.
    let blocks_to_16 = (16.0 * 0.5 * SR / 600.0) as usize;
    let arrived = chaos_run(42, 0.7, 0.0, blocks_to_16 + 200);
    let started = chaos_run(42, 0.7, blocks_to_16 as f64 * 600.0 / (0.5 * SR), 200);
    assert_eq!(arrived[blocks_to_16..], started[..]);
    assert!(started.iter().any(|&(_, fired, _)| fired.count_ones() == 2), "both lanes were tested");
}

#[test]
fn no_chaos_fires_nothing_and_more_fires_more() {
    let busy = |chaos: f32| chaos_run(5, chaos, 0.0, 600).iter().filter(|&&(_, fired, _)| fired != 0).count();
    assert_eq!(busy(0.0), 0);
    let (low, mid, high) = (busy(0.15), busy(0.5), busy(0.9));
    assert!(0 < low && low < mid && mid < high, "{low} {mid} {high}");
    // Without eligible pads, nothing either.
    let mut rig = Rig::new(noise);
    let mut bank = *rig.engine.bank();
    for pad in &mut bank {
        pad.chaos = false;
    }
    rig.engine.set_bank(bank);
    rig.engine.controls.chaos = 1.0;
    rig.run_dry(48_000);
}

#[test]
fn chaos_switches_pads_on_the_exact_frame_whatever_the_block_size() {
    // When everything falls quiet, the output envelope starts closing at the next chunk; a pad
    // starting within those few ms fades in from wherever it got to. A gate at depth 0, held
    // throughout, keeps the envelope open without being heard, so only Chaos's timing is tested.
    let silent_gate = Pad { chaos: false, ..Pad::new(Kind::Gate).with("depth", 0.0) };
    let render = |block: usize| {
        let mut rig = Rig::new(noise).with(9, silent_gate);
        rig.engine.pad_on(9);
        rig.block = block;
        rig.engine.controls.chaos = 0.8;
        rig.engine.controls.chaos_rate = 15; // 1/32
        rig.engine.controls.seed = 11;
        rig.run(3 * 48_000)
    };
    let reference = render(64);
    for block in [1, 333, 1024] {
        let out = render(block);
        for (j, (a, b)) in reference.iter().zip(&out).enumerate() {
            assert!((a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4, "block {block}, frame {j}: {a:?} vs {b:?}");
        }
    }
}

#[test]
fn chaos_without_a_song_position_counts_beats_from_reset() {
    let run = |rig: &mut Rig| {
        (0..300)
            .map(|_| {
                rig.run(600);
                rig.t().chaos
            })
            .collect::<Vec<_>>()
    };
    let mut rig = Rig::new(noise);
    rig.beat = None;
    rig.engine.controls.chaos = 0.6;
    let first = run(&mut rig);
    assert!(first.iter().any(|&c| c != 0));
    rig.engine.reset();
    assert_eq!(rig.t(), Telemetry::default());
    assert_eq!(run(&mut rig), first);
}

#[test]
fn next_step_finds_the_first_frame_of_the_next_step() {
    let dbeat = 120.0 / 60.0 / SR;
    for clock in [0.0f64, 0.1, 3.999_999, -2.3, 1e6 + 0.37, 0.25 - 1e-12] {
        for step in [0.25f64, 1.0 / 12.0, 0.015_625] {
            let k = step_of(clock, step);
            let i = next_step(clock, dbeat, step, k, 0, 1 << 20);
            let frame_step = |i: usize| step_of(clock + i as f64 * dbeat, step);
            assert!(i >= 1 && frame_step(i) > k && frame_step(i - 1) <= k, "clock {clock}, step {step}: {i}");
        }
    }
    assert_eq!(step_of(0.25 - 1e-12, 0.25), 1.0, "a rounding error short of a boundary is on it");
    assert_eq!(next_step(0.0, 1e-9, 0.25, 0.0, 10, 64), 64, "never past the end");
}

// ---- robustness ---------------------------------------------------------------------------

#[test]
fn non_finite_input_does_not_poison_anything() {
    let bad = |i: usize| if (5000..5010).contains(&i) { [f32::NAN, f32::INFINITY] } else { noise(i) };
    let mut rig = Rig::new(bad);
    rig.run(1000);
    for pad in [0, 13, 17, 19, 21, 23] {
        rig.engine.pad_on(pad);
    }
    // The rig fails on any output that is not finite.
    let out = rig.run(3 * EIGHTH);
    let late = channel(&out[EIGHTH..], 0);
    assert!(late.iter().filter(|v| **v != 0.0).count() > late.len() - 100);
    assert!(rms(&late) > 0.05);
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, lo: f64, hi: f64) -> f32 {
        (lo + (hi - lo) * self.unit()) as f32
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }

    fn pad(&mut self) -> Pad {
        let mut pad = Pad::new(Kind::ALL[self.below(Kind::ALL.len())]);
        for (value, spec) in pad.values.iter_mut().zip(pad.kind.specs()) {
            let span = f64::from(spec.max - spec.min);
            *value = match self.below(10) {
                0 => f32::NAN,
                1 => self.range(f64::from(spec.min) - span, f64::from(spec.max) + span),
                2 => spec.min,
                3 => spec.max,
                _ => self.range(f64::from(spec.min), f64::from(spec.max)),
            };
        }
        pad.chaos = self.chance(0.7);
        pad
    }
}

#[test]
fn random_pads_controls_and_blocks_stay_finite_and_bounded() {
    let mut rng = Rng(0x5EED_1234_ABCD_0002);
    for sample_rate in [44_100.0, 96_000.0, 22_050.0] {
        let mut e = Engine::new(sample_rate);
        let mut left = vec![0.0f32; 1024];
        let mut right = vec![0.0f32; 1024];
        let mut beat = 0.0;
        let mut active = 0;
        for step in 0..2500 {
            if rng.chance(0.3) {
                e.pad_on(rng.below(PADS + 4));
            }
            if rng.chance(0.3) {
                e.pad_off(rng.below(PADS + 4));
            }
            if rng.chance(0.02) {
                e.all_off();
            }
            if rng.chance(0.002) {
                e.reset();
            }
            if rng.chance(0.05) {
                let pad = rng.pad();
                e.set_pad(rng.below(PADS), pad);
            }
            if rng.chance(0.005) {
                let bank = std::array::from_fn(|_| rng.pad());
                e.set_bank(bank);
            }
            if rng.chance(0.1) {
                let c = &mut e.controls;
                match rng.below(10) {
                    0 => c.mix = rng.range(-0.5, 1.5),
                    1 => c.amount = rng.range(-0.5, 1.5),
                    2 => c.level = rng.range(-1.0, 8.0),
                    3 => c.chaos = if rng.chance(0.2) { f32::NAN } else { rng.range(-0.5, 1.5) },
                    4 => c.chaos_rate = rng.below(30),
                    5 => c.seed = rng.next() as u32,
                    6 => c.play = if rng.chance(0.5) { None } else { Some(rng.below(PADS + 4)) },
                    7 => c.glide_ms = rng.range(-10.0, 3000.0),
                    8 => c.weight = rng.range(-0.5, 1.5),
                    _ => c.smooth = if rng.chance(0.2) { f32::INFINITY } else { rng.range(-0.5, 1.5) },
                }
            }
            let bpm = match rng.below(20) {
                0 => 0.0,
                1 => f64::NAN,
                2 => -50.0,
                3 => 1e6,
                _ => 60.0 + 120.0 * rng.unit(),
            };
            if rng.chance(0.01) {
                beat = rng.range(-100.0, 1e5).into();
            }
            let transport = Transport { bpm, beat: if rng.chance(0.7) { Some(beat) } else { None } };
            let n = if rng.chance(0.05) { 0 } else { 1 + rng.below(700) };
            for k in 0..n {
                left[k] = rng.range(-1.0, 1.0);
                right[k] = rng.range(-1.0, 1.0);
            }
            if n > 0 && rng.chance(0.02) {
                left[0] = f32::NAN;
                right[n - 1] = f32::INFINITY;
            }
            let input = (left[..n].to_vec(), right[..n].to_vec());
            e.process(&mut left[..n], &mut right[..n], transport);
            for k in 0..n {
                for (out, inp) in [(left[k], input.0[k]), (right[k], input.1[k])] {
                    // Bad input passes through untouched while idle; it must not leak elsewhere.
                    if inp.is_finite() {
                        assert!(out.is_finite() && out.abs() <= 4.0001, "{sample_rate} Hz, step {step} frame {k}: {out} (input {inp})");
                    }
                }
            }
            beat += n as f64 * 2.0 / sample_rate;
            if e.telemetry().active != 0 {
                active += 1;
            }
        }
        assert!(active > 1000, "acting in only {active} blocks: the test is not testing much");
    }
}

#[test]
fn reset_silences_everything_at_once() {
    let mut rig = Rig::new(noise);
    rig.engine.controls.play = Some(17);
    for pad in [0, 13, 23] {
        rig.engine.pad_on(pad);
    }
    rig.run(20_000);
    rig.engine.controls.play = None;
    rig.engine.reset();
    assert_eq!(rig.t(), Telemetry::default());
    assert!(!rig.engine.rack.busy());
    rig.run_dry(5000);
    assert_eq!(rig.t().tape.head, 4999, "the tape starts over");
}
