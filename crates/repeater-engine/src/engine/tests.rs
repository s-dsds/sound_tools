use super::*;
use crate::keys::{RATE_KEYS, REFRESH};

const SR: f64 = 48_000.0;
/// 1/8 at 120 bpm: the default rate, and key 41 in the default layout.
const EIGHTH: usize = 12_000;
const EIGHTH_KEY: u8 = 36 + 5;
/// Crossfade at the default Smooth, plus slack for the ramps' rounding.
const FADE: usize = (0.2 * MAX_FADE_TIME * SR) as usize + 2;
/// Wet/dry ramp on engaging, plus slack.
const ATTACK: usize = (ATTACK_TIME * SR) as usize + 2;

fn modifier(m: usize) -> u8 {
    Layout::default().mod_base + m as u8
}

/// White noise in [-0.5, 0.5), different on each side; never repeats, so every frame is
/// recognisable.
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

/// A slow ramp: each frame tells where it is.
fn ramp(i: usize) -> [f32; 2] {
    let v = i as f32 * 1e-6;
    [v, -v]
}

fn sine(freq: f64) -> impl Fn(usize) -> [f32; 2] {
    move |i| {
        let v = (0.5 * (std::f64::consts::TAU * freq * i as f64 / SR).sin()) as f32;
        [v, v]
    }
}

/// Drives an engine with a test signal. Input frame `i` lands at tape position `i` (until the
/// tape pauses).
struct Rig {
    engine: Engine,
    signal: Box<dyn Fn(usize) -> [f32; 2]>,
    /// Next input frame.
    frame: usize,
    block: usize,
    bpm: f64,
    /// Song position at `frame`, if the host reports one.
    beat: Option<f64>,
}

impl Rig {
    fn new(signal: impl Fn(usize) -> [f32; 2] + 'static) -> Self {
        Self { engine: Engine::new(SR), signal: Box::new(signal), frame: 0, block: 64, bpm: 120.0, beat: None }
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
            self.engine.process(&mut left[..n], &mut right[..n], Transport { bpm: self.bpm, beat: self.beat });
            for k in 0..n {
                assert!(left[k].is_finite() && right[k].is_finite(), "frame {}", self.frame + k);
                out.push([left[k], right[k]]);
            }
            self.frame += n;
            if let Some(beat) = &mut self.beat {
                *beat += n as f64 * self.bpm / 60.0 / SR;
            }
        }
        out
    }

    fn t(&self) -> Telemetry {
        self.engine.telemetry()
    }

    /// The input so far as planar channels, for reading with [`Sinc::read`].
    fn recorded(&self) -> Vec<Vec<f32>> {
        let frames: Vec<[f32; 2]> = (0..self.frame).map(|i| self.input(i)).collect();
        vec![frames.iter().map(|f| f[0]).collect(), frames.iter().map(|f| f[1]).collect()]
    }
}

fn largest_step(out: &[[f32; 2]]) -> f32 {
    out.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max)
}

fn rising_crossings(out: &[[f32; 2]]) -> usize {
    out.windows(2).filter(|w| w[0][0] <= 0.0 && w[1][0] > 0.0).count()
}

#[test]
fn idle_output_is_the_input_bit_for_bit() {
    let mut e = Engine::new(SR);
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
    assert_eq!(at, 2000);
    let bits = |x: &[f32]| x.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&left), bits(&l0));
    assert_eq!(bits(&right), bits(&r0));
    let t = e.telemetry();
    assert!(!t.active);
    assert_eq!(t.head, 1999, "the tape recorded every frame");
    assert_eq!(e.scope().head(), 2000);
}

#[test]
fn empty_or_uneven_buffers_are_handled() {
    let mut e = Engine::new(SR);
    e.controls.hold = true;
    e.process(&mut [], &mut [], Transport::default());
    assert_eq!(e.telemetry(), Telemetry::default());
    assert_eq!(e.tape.head(), 0);
    let (mut left, mut right) = ([0.25f32; 10], [0.5f32; 4]);
    e.process(&mut left, &mut right, Transport::default());
    assert_eq!(e.tape.head(), 4);
    assert_eq!(left[4..], [0.25; 6], "frames beyond the shorter buffer are left alone");
}

#[test]
fn the_first_pass_is_the_input_and_later_passes_repeat_it() {
    let mut rig = Rig::new(noise);
    rig.run(5000);
    rig.engine.note_on(EIGHTH_KEY);
    let out = rig.run(4 * EIGHTH);
    for (j, frame) in out.iter().enumerate().take(EIGHTH) {
        assert_eq!(*frame, rig.input(5000 + j), "first pass, frame {j}");
    }
    for pass in 1..4 {
        for j in FADE..EIGHTH {
            assert_eq!(out[pass * EIGHTH + j], rig.input(5000 + j), "pass {pass}, frame {j}");
        }
    }
    let t = rig.t();
    assert!(t.active);
    assert_eq!(t.pass, 3);
    assert_eq!(t.window_start, 5000.0);
    assert_eq!(t.window_len, EIGHTH as f64);
    assert_eq!(t.source, Source::Division(9));
    assert_eq!(t.head, 5000 + 4 * EIGHTH as u64 - 1);
    assert_eq!(t.gain, 1.0);
    assert_eq!(t.speed, 1.0);
}

#[test]
fn the_period_follows_the_tempo_and_the_division() {
    let rates = Layout::default().rates;
    for bpm in [60.0, 97.5, 174.0] {
        let mut rig = Rig::new(noise);
        rig.bpm = bpm;
        rig.run(1000);
        for (i, &division) in rates.iter().enumerate() {
            let key = 36 + i as u8;
            rig.engine.note_on(key);
            rig.run(64);
            let want = DIVISIONS[usize::from(division)].1 * 60.0 / bpm * SR;
            let t = rig.t();
            assert!((t.period - want).abs() < 1e-6 * want, "{bpm} bpm, key {key}: {} vs {want}", t.period);
            assert_eq!(t.source, Source::Division(usize::from(division)));
            rig.engine.note_off(key);
        }
    }
    // The repeats really are that long: 1/16 at 90 bpm is 8000 frames.
    let mut rig = Rig::new(noise);
    rig.bpm = 90.0;
    rig.engine.note_on(36 + 7);
    rig.run(3 * 8000);
    assert_eq!(rig.t().pass, 2);
    rig.run(1);
    assert_eq!(rig.t().pass, 3);
    // Without a key the Rate control decides, and a broken tempo counts as 120.
    let mut rig = Rig::new(noise);
    rig.bpm = f64::NAN;
    rig.engine.controls.hold = true;
    rig.engine.controls.rate = 6; // 1/4
    rig.run(64);
    assert!((rig.t().period - 24_000.0).abs() < 1e-6);
    assert_eq!(rig.t().source, Source::Division(6));
}

#[test]
fn a_tone_key_repeats_once_per_cycle_of_its_pitch() {
    let mut rig = Rig::new(noise);
    rig.run(10_000);
    rig.engine.note_on(69); // A4
    rig.run(48_000);
    let t = rig.t();
    assert_eq!(t.source, Source::Tone(69));
    assert!((t.period - SR / 440.0).abs() < 1e-9);
    assert!((i64::from(t.pass) - 440).abs() <= 1, "{} repeats in a second", t.pass);

    // The lowest tone key, legato.
    rig.engine.note_on(48);
    rig.run(64);
    assert!((rig.t().period - SR / 130.812_782_650_299_3).abs() < 1e-6);
    // Keys too high for 16 frames are held at the shortest period.
    rig.engine.note_on(127);
    rig.run(64);
    assert_eq!(rig.t().period, MIN_PERIOD_FRAMES);
}

#[test]
fn legato_glides_the_period_steadily_to_the_new_rate() {
    let mut rig = Rig::new(noise);
    rig.engine.controls.glide_ms = 200.0;
    rig.engine.note_on(36 + 3); // 1/4
    rig.run(30_000);
    let before = rig.t();
    assert!((before.period - 24_000.0).abs() < 1e-6, "no glide on the first key");
    rig.engine.note_on(36 + 7); // 1/16, legato
    let mut last = before.period;
    let mut moving = 0;
    for _ in 0..(1.5 * SR / 64.0) as usize {
        rig.run(64);
        let period = rig.t().period;
        assert!(period <= last, "{period} after {last}");
        if period < last {
            moving += 1;
        }
        last = period;
    }
    assert!((last - 6000.0).abs() < 1e-6, "ends on the new rate: {last}");
    assert!(moving > 100, "a glide, not a jump: {moving} blocks");
    let after = rig.t();
    assert_eq!(after.window_start, before.window_start, "legato does not grab");
    assert!(after.pass > before.pass);

    // The Rate control glides the same way.
    let mut rig = Rig::new(noise);
    rig.engine.controls.glide_ms = 200.0;
    rig.engine.controls.hold = true;
    rig.run(1000);
    rig.engine.controls.rate = 12; // 1/16
    rig.run(64 * 20);
    let mid = rig.t().period;
    assert!(mid < 12_000.0 && mid > 6000.0, "{mid}");
}

#[test]
fn releasing_the_newest_key_falls_back_to_the_older_one_still_held() {
    let mut rig = Rig::new(noise);
    let quarter = 36 + 3;
    let sixteenth = 36 + 7;
    rig.engine.note_on(quarter);
    rig.run(1000);
    let start = rig.t().window_start;
    let source = |rig: &mut Rig| {
        rig.run(64);
        rig.t().source
    };
    assert_eq!(source(&mut rig), Source::Division(6));
    rig.engine.note_on(sixteenth);
    assert_eq!(source(&mut rig), Source::Division(12));
    rig.engine.note_on(60);
    assert_eq!(source(&mut rig), Source::Tone(60));
    rig.engine.note_off(sixteenth);
    assert_eq!(source(&mut rig), Source::Tone(60), "releasing an older key changes nothing");
    rig.engine.note_on(5); // no role
    assert_eq!(source(&mut rig), Source::Tone(60), "keys without a role are ignored");
    rig.engine.note_off(60);
    assert_eq!(source(&mut rig), Source::Division(6));
    assert!((rig.t().period - 24_000.0).abs() < 1e-6);
    assert_eq!(rig.t().window_start, start, "no new grab along the way");
    rig.engine.note_off(quarter);
    assert_eq!(source(&mut rig), Source::None);
    rig.run(1000);
    assert!(!rig.t().active, "key 5 alone does not engage");
}

#[test]
fn reverse_plays_the_audio_just_heard_backwards() {
    let mut rig = Rig::new(ramp);
    rig.run(30_000);
    rig.engine.controls.reverse = true;
    rig.engine.note_on(EIGHTH_KEY);
    let out = rig.run(3 * EIGHTH);
    let t = rig.t();
    assert_eq!(t.window_start, 18_000.0, "the slice is the eighth that just went by");
    assert_eq!(t.speed, -1.0);
    for (j, frame) in out.iter().enumerate().take(EIGHTH).skip(ATTACK) {
        assert_eq!(*frame, rig.input(30_000 - j), "first pass, frame {j}");
    }
    for pass in 1..3 {
        for j in FADE..EIGHTH {
            assert_eq!(out[pass * EIGHTH + j], rig.input(30_000 - j), "pass {pass}, frame {j}");
        }
    }
    // The Reverse key flips it back to forward. The speed takes a few ms to turn round (even at
    // Weight 0), so compare the pass after.
    rig.engine.note_on(modifier(REVERSE));
    rig.run(EIGHTH);
    let out = rig.run(EIGHTH);
    for (j, frame) in out.iter().enumerate().skip(FADE) {
        assert_eq!(*frame, rig.input(18_000 + j), "forward again, frame {j}");
    }
}

#[test]
fn refresh_one_at_half_speed_plays_the_first_half_of_each_window_slowly() {
    let mut rig = Rig::new(noise);
    rig.run(20_000);
    rig.engine.controls.refresh = 1;
    rig.engine.controls.speed = 0.5;
    rig.engine.note_on(EIGHTH_KEY);
    let out = rig.run(4 * EIGHTH);
    let tape = rig.recorded();
    let sinc = Sinc::new();
    for pass in 0..4 {
        let start = 20_000 + pass * EIGHTH;
        // Past the crossfade, and far enough behind the input that the full kernel applies.
        for j in FADE.max(48)..EIGHTH {
            let want = sinc.read(&tape, start as f64 + 0.5 * j as f64, 0.5);
            assert_eq!(out[pass * EIGHTH + j], want, "pass {pass}, frame {j}");
        }
    }
    assert_eq!(rig.t().window_start, (20_000 + 3 * EIGHTH) as f64);
    assert_eq!(rig.t().pass, 0);
}

#[test]
fn refresh_grabs_new_audio_every_n_repeats() {
    let mut rig = Rig::new(noise);
    rig.run(1000);
    rig.engine.controls.refresh = 2;
    rig.engine.note_on(EIGHTH_KEY);
    let mut starts = Vec::new();
    for _ in 0..6 {
        rig.run(EIGHTH);
        starts.push((rig.t().window_start as usize, rig.t().pass));
    }
    let e = EIGHTH;
    assert_eq!(starts, [(1000, 0), (1000, 1), (1000 + 2 * e, 0), (1000 + 2 * e, 1), (1000 + 4 * e, 0), (1000 + 4 * e, 1)]);
    // The Fresh key is refresh 1: each pass is the input again.
    let mut rig = Rig::new(noise);
    rig.engine.controls.refresh = 3;
    rig.engine.note_on(modifier(FRESH));
    let out = rig.run(3 * EIGHTH);
    for pass in 0..3 {
        for j in FADE..EIGHTH {
            let frame = pass * EIGHTH + j;
            assert_eq!(out[frame], rig.input(frame), "pass {pass}, frame {j}");
        }
    }
    assert_eq!(REFRESH[0], 0);
}

#[test]
fn reverse_on_a_tape_that_just_started_is_silent_where_nothing_was_recorded() {
    // Hold + Reverse from the very first frame (a saved preset after a reset): there is no past
    // to play backwards yet, and holding the oldest frame instead would be a DC step.
    let mut rig = Rig::new(|_| [0.5, 0.5]);
    rig.engine.controls.hold = true;
    rig.engine.controls.reverse = true;
    rig.engine.controls.rate = 1;
    let out = rig.run(96_000);
    let steady = out[2000..90_000].iter().filter(|f| f[0].abs() > 1e-3).count();
    assert_eq!(steady, 0, "{:?}", &out[2000..2004]);
    // Once a whole window has gone by, the next pass plays it backwards.
    let out = rig.run(96_000);
    assert!(out[48_000][0] > 0.4, "{:?}", out[48_000]);
}

#[test]
fn shuffle_refreshes_from_earlier_repeats_the_same_way_every_time() {
    let starts = |shuffle: u32| {
        let mut rig = Rig::new(noise);
        rig.run(20 * EIGHTH);
        rig.engine.controls.refresh = 1;
        rig.engine.controls.shuffle = shuffle;
        rig.engine.note_on(EIGHTH_KEY);
        (0..24)
            .map(|_| {
                rig.run(EIGHTH);
                rig.t().window_start as i64
            })
            .collect::<Vec<_>>()
    };
    let plain = starts(0);
    let shuffled = starts(4);
    assert_eq!(shuffled, starts(4), "the same performance shuffles the same way");
    // The first pass is live; every later one starts a whole number of repeats (0..=4) back.
    assert_eq!(shuffled[0], plain[0]);
    let back: Vec<i64> = plain.iter().zip(&shuffled).map(|(p, s)| (p - s) / EIGHTH as i64).collect();
    for (pass, (p, s)) in plain.iter().zip(&shuffled).enumerate() {
        assert_eq!((p - s) % EIGHTH as i64, 0, "pass {pass}");
    }
    assert!(back.iter().all(|b| (0..=4).contains(b)), "{back:?}");
    for want in 0..=4 {
        assert!(back.contains(&want), "never went {want} back: {back:?}");
    }
    // What is heard is that older audio.
    let mut rig = Rig::new(noise);
    rig.run(20 * EIGHTH);
    rig.engine.controls.refresh = 1;
    rig.engine.controls.shuffle = 4;
    rig.engine.note_on(EIGHTH_KEY);
    let out = rig.run(6 * EIGHTH);
    for pass in 1..6 {
        let from = shuffled[pass] as usize;
        for j in FADE..EIGHTH {
            assert_eq!(out[pass * EIGHTH + j], rig.input(from + j), "pass {pass}, frame {j}");
        }
    }
}

#[test]
fn decay_makes_each_repeat_quieter_than_the_one_before() {
    let mut rig = Rig::new(noise);
    rig.engine.controls.decay = 0.5;
    rig.engine.controls.smooth = 0.0;
    rig.run(1000);
    rig.engine.note_on(EIGHTH_KEY);
    let out = rig.run(4 * EIGHTH);
    for pass in 0..4 {
        let g = 0.5f32.powi(pass as i32);
        for j in ATTACK..EIGHTH {
            let [l, r] = rig.input(1000 + j);
            assert_eq!(out[pass * EIGHTH + j], [l * g, r * g], "pass {pass}, frame {j}");
        }
    }
    assert_eq!(rig.t().gain, 0.125);
}

#[test]
fn gate_silences_the_rest_of_each_repeat_and_chop_halves_it() {
    let mut rig = Rig::new(noise);
    rig.engine.controls.gate = 0.5;
    rig.engine.controls.smooth = 0.0;
    rig.run(1000);
    rig.engine.note_on(EIGHTH_KEY);
    let check = |out: &[[f32; 2]], rig: &Rig, open: usize| {
        for pass in 0..out.len() / EIGHTH {
            for j in ATTACK..EIGHTH {
                let got = out[pass * EIGHTH + j];
                if j + 10 < open {
                    assert_eq!(got, rig.input(1000 + j), "pass {pass}, frame {j}");
                } else if j > open + 10 {
                    assert_eq!(got, [0.0; 2], "pass {pass}, frame {j}");
                }
            }
        }
    };
    let out = rig.run(3 * EIGHTH);
    check(&out, &rig, EIGHTH / 2);
    rig.engine.note_on(modifier(CHOP));
    let out = rig.run(2 * EIGHTH);
    check(&out, &rig, EIGHTH / 4);
}

#[test]
fn smoothed_gate_edges_ramp_instead_of_jumping() {
    let mut rig = Rig::new(sine(110.0));
    rig.engine.controls.gate = 0.5;
    rig.engine.controls.smooth = 1.0;
    rig.run(1000);
    rig.engine.note_on(EIGHTH_KEY);
    let out = rig.run(3 * EIGHTH);
    let own = (0.5 * std::f64::consts::TAU * 110.0 / SR) as f32;
    assert!(largest_step(&out) < 1.5 * own, "{} vs {own}", largest_step(&out));
    // Silent between the end of the fade-out and the start of the next pass.
    assert!(out[EIGHTH / 2 + 1000..EIGHTH].iter().all(|f| *f == [0.0; 2]));
}

#[test]
fn climb_changes_the_pitch_of_each_repeat() {
    let pitches = |climb: f32| {
        let mut rig = Rig::new(sine(440.0));
        rig.engine.controls.climb = climb;
        rig.engine.controls.smooth = 0.0;
        rig.run(1000);
        rig.engine.note_on(EIGHTH_KEY);
        let out = rig.run(3 * EIGHTH);
        // Skip the start of each pass, where the speed is still settling.
        let seconds = (EIGHTH - 500) as f64 / SR;
        (0..3)
            .map(|pass| rising_crossings(&out[pass * EIGHTH + 500..(pass + 1) * EIGHTH]) as f64 / seconds)
            .collect::<Vec<_>>()
    };
    let fifth = 2f64.powf(7.0 / 12.0);
    for (got, want) in pitches(7.0).into_iter().zip([440.0, 440.0 * fifth, 440.0 * fifth * fifth]) {
        assert!((got - want).abs() < 15.0, "{got} Hz, want {want}");
    }
    for (got, want) in pitches(-12.0).into_iter().zip([440.0, 220.0, 110.0]) {
        assert!((got - want).abs() < 15.0, "{got} Hz, want {want}");
    }
}

#[test]
fn ramp_shortens_each_repeat_like_a_bouncing_ball() {
    let mut rig = Rig::new(noise);
    rig.engine.controls.ramp = 1.0;
    rig.run(1000);
    rig.engine.note_on(EIGHTH_KEY);
    rig.run(EIGHTH);
    assert_eq!((rig.t().pass, rig.t().period), (0, 12_000.0));
    rig.run(1);
    assert_eq!((rig.t().pass, rig.t().period), (1, 6000.0));
    rig.run(6000);
    assert_eq!((rig.t().pass, rig.t().period), (2, 3000.0));
    rig.run(3000);
    assert_eq!((rig.t().pass, rig.t().period), (3, 1500.0));
    rig.run(1500 + 750 + 375 + 188 + 94 + 47 + 23 + 20 * 16);
    assert_eq!(rig.t().period, MIN_PERIOD_FRAMES, "accelerates down to a buzz");

    // Negative ramp slows down.
    let mut rig = Rig::new(noise);
    rig.engine.controls.ramp = -0.5;
    rig.engine.note_on(EIGHTH_KEY);
    rig.run(EIGHTH + 1);
    assert!((rig.t().period - 12_000.0 * 2f64.sqrt()).abs() < 1e-6);
}

#[test]
fn scan_moves_the_slice_through_the_tape() {
    let mut rig = Rig::new(noise);
    rig.run(30_000);
    rig.engine.controls.scan = 0.5;
    rig.engine.note_on(EIGHTH_KEY);
    rig.run(EIGHTH + 1);
    assert_eq!(rig.t().window_start, 36_000.0);
    rig.run(EIGHTH - 1);
    let out = rig.run(EIGHTH);
    assert_eq!(rig.t().window_start, 42_000.0);
    for (j, frame) in out.iter().enumerate().skip(FADE) {
        assert_eq!(*frame, rig.input(42_000 + j), "frame {j}");
    }
    assert_eq!(rig.engine.tape.protected(), None, "a moving slice is not held on the tape");

    // Backwards, until it would fall off the start of the tape: then it grabs afresh.
    let mut rig = Rig::new(noise);
    rig.run(30_000);
    rig.engine.controls.scan = -1.0;
    rig.engine.note_on(EIGHTH_KEY);
    let mut starts = Vec::new();
    for _ in 0..4 {
        rig.run(EIGHTH);
        starts.push(rig.t().window_start as usize);
    }
    assert_eq!(starts, [30_000, 18_000, 6000, 30_000 + 3 * EIGHTH]);
}

#[test]
fn mix_zero_leaves_the_input_untouched() {
    let mut rig = Rig::new(noise);
    rig.engine.controls.mix = 0.0;
    rig.engine.controls.reverse = true;
    rig.run(20_000);
    rig.engine.note_on(EIGHTH_KEY);
    let out = rig.run(3 * EIGHTH);
    assert!(rig.t().active);
    for (j, frame) in out.iter().enumerate() {
        assert_eq!(*frame, rig.input(20_000 + j), "frame {j}");
    }
}

#[test]
fn smoothing_removes_the_jump_at_each_wrap() {
    // 27.5 cycles per eighth: each repeat starts in the opposite phase to where the last ended.
    let largest = |smooth: f32| {
        let mut rig = Rig::new(sine(110.0));
        rig.engine.controls.smooth = smooth;
        // Grab on a peak, so the jump is as large as it gets.
        rig.run((46.25 * SR / 110.0).round() as usize);
        rig.engine.note_on(EIGHTH_KEY);
        largest_step(&rig.run(4 * EIGHTH))
    };
    let own = (0.5 * std::f64::consts::TAU * 110.0 / SR) as f32;
    assert!(largest(0.0) > 0.9, "hard cuts: {}", largest(0.0));
    assert!(largest(1.0) < 1.25 * own, "{} vs the signal's own {own}", largest(1.0));
    assert!(largest(0.2) < 2.0 * own, "{} vs the signal's own {own}", largest(0.2));
}

#[test]
fn hold_repeats_without_any_key_and_is_not_snapped() {
    let mut rig = Rig::new(noise);
    rig.beat = Some(0.0);
    rig.engine.controls.snap_beats = 1.0;
    rig.run(30_100);
    rig.engine.controls.hold = true;
    let out = rig.run(2 * EIGHTH);
    let t = rig.t();
    assert!(t.active);
    assert_eq!(t.window_start, 30_100.0);
    assert_eq!(t.source, Source::Division(9));
    for (j, frame) in out.iter().enumerate().take(EIGHTH) {
        assert_eq!(*frame, rig.input(30_100 + j));
    }
    for j in FADE..EIGHTH {
        assert_eq!(out[EIGHTH + j], rig.input(30_100 + j));
    }
    // A key while holding is legato: new rate, same slice.
    rig.engine.note_on(36 + 7);
    rig.run(64);
    assert_eq!(rig.t().window_start, 30_100.0);
    assert!((rig.t().period - 6000.0).abs() < 1e-6);
    rig.engine.controls.hold = false;
    rig.run(64);
    assert!(rig.t().active, "the key still holds it");
    rig.engine.note_off(36 + 7);
    rig.run(1000);
    assert!(!rig.t().active);
}

#[test]
fn a_late_note_starts_as_if_it_had_been_played_on_the_grid() {
    let mut rig = Rig::new(noise);
    rig.beat = Some(0.0);
    rig.engine.controls.snap_beats = 0.25; // 1/16, 6000 frames at 120 bpm
    rig.run(30_100); // 100 frames after the grid point at frame 30000
    rig.engine.note_on(EIGHTH_KEY);
    let out = rig.run(2 * EIGHTH);
    assert_eq!(rig.t().window_start, 30_000.0);
    // Still live during the first pass, which ends one period after the grid point.
    for (j, frame) in out.iter().enumerate().take(EIGHTH - 100).skip(ATTACK) {
        assert_eq!(*frame, rig.input(30_100 + j), "frame {j}");
    }
    for j in FADE..EIGHTH {
        assert_eq!(out[EIGHTH - 100 + j], rig.input(30_000 + j), "second pass, frame {j}");
    }
}

#[test]
fn a_late_note_catches_up_through_whole_repeats() {
    // 1/64 repeats (1500 frames) speeding up, 9000 frames late on a 1-bar grid.
    let mut rig = Rig::new(noise);
    rig.beat = Some(0.0);
    rig.engine.controls.snap_beats = 4.0;
    rig.engine.controls.ramp = 0.25;
    rig.run(96_000 + 9000);
    rig.engine.note_on(47);
    rig.run(1);
    let t = rig.t();
    let (mut pass, mut left) = (0, 9001.0);
    let period = |n: i32| 1500.0 * 2f64.powf(-0.25 * f64::from(n));
    while left >= period(pass) {
        left -= period(pass);
        pass += 1;
    }
    assert!(pass > 10);
    assert_eq!(t.pass, pass as u32);
    assert!((t.period - period(pass)).abs() < 1e-6);
    assert!((f64::from(t.phase) - left / t.period).abs() < 1e-4, "{} vs {}", t.phase, left / t.period);
    assert_eq!(t.window_start, 96_000.0);
}

#[test]
fn an_early_note_waits_for_the_grid_and_a_release_before_then_cancels_it() {
    let mut rig = Rig::new(noise);
    rig.beat = Some(0.0);
    rig.engine.controls.snap_beats = 0.25;
    rig.run(29_900); // 100 frames before the grid point at 30000
    rig.engine.note_on(EIGHTH_KEY);
    let out = rig.run(100);
    assert!(!rig.t().active);
    for (j, frame) in out.iter().enumerate() {
        assert_eq!(*frame, rig.input(29_900 + j), "dry while waiting");
    }
    rig.run(1);
    assert!(rig.t().active);
    assert_eq!(rig.t().window_start, 30_000.0);

    let mut rig = Rig::new(noise);
    rig.beat = Some(0.0);
    rig.engine.controls.snap_beats = 0.25;
    rig.run(29_900);
    rig.engine.note_on(EIGHTH_KEY);
    rig.run(50);
    rig.engine.note_off(EIGHTH_KEY);
    let out = rig.run(500);
    for (j, frame) in out.iter().enumerate() {
        assert_eq!(*frame, rig.input(29_950 + j));
    }
    assert!(!rig.t().active);

    // Without a song position there is nothing to snap to.
    let mut rig = Rig::new(noise);
    rig.engine.controls.snap_beats = 0.25;
    rig.run(29_900);
    rig.engine.note_on(EIGHTH_KEY);
    rig.run(1);
    assert_eq!(rig.t().window_start, 29_900.0);
}

#[test]
fn releasing_fades_out_and_returns_to_the_input_bit_for_bit() {
    let mut rig = Rig::new(noise);
    rig.engine.controls.reverse = true;
    rig.run(20_000);
    rig.engine.note_on(EIGHTH_KEY);
    rig.run(30_000);
    rig.engine.note_off(EIGHTH_KEY);
    let out = rig.run(2000);
    let release = (RELEASE_TIME * SR) as usize + 2;
    assert!(out[1..release - 4].iter().enumerate().any(|(j, f)| *f != rig.input(50_001 + j)), "fading");
    for (j, frame) in out.iter().enumerate().skip(release) {
        assert_eq!(*frame, rig.input(50_000 + j), "frame {j}");
    }
    assert!(!rig.t().active);
    assert_eq!(rig.engine.tape.protected(), None);
}

#[test]
fn pressing_again_during_the_release_grabs_a_new_slice() {
    let mut rig = Rig::new(noise);
    rig.run(1000);
    rig.engine.note_on(EIGHTH_KEY);
    rig.run(30_000);
    rig.engine.note_off(EIGHTH_KEY);
    rig.run(64);
    assert!(rig.t().active, "still fading out");
    rig.engine.note_on(EIGHTH_KEY);
    let out = rig.run(2 * EIGHTH);
    assert_eq!(rig.t().window_start, 31_064.0);
    for j in FADE..EIGHTH {
        assert_eq!(out[j], rig.input(31_064 + j), "live again, frame {j}");
        assert_eq!(out[EIGHTH + j], rig.input(31_064 + j), "repeating the new slice, frame {j}");
    }
}

#[test]
fn half_and_double_speed_keys_and_reverse_key_set_the_tape_speed() {
    let mut rig = Rig::new(noise);
    rig.engine.note_on(EIGHTH_KEY);
    let speed = |rig: &mut Rig| {
        rig.run(4800);
        rig.t().speed
    };
    assert_eq!(speed(&mut rig), 1.0);
    rig.engine.note_on(modifier(HALF_SPEED));
    assert_eq!(speed(&mut rig), 0.5);
    rig.engine.note_on(modifier(DOUBLE_SPEED));
    assert_eq!(speed(&mut rig), 1.0);
    rig.engine.note_off(modifier(HALF_SPEED));
    assert_eq!(speed(&mut rig), 2.0);
    rig.engine.note_on(modifier(REVERSE));
    assert_eq!(speed(&mut rig), -2.0);
    rig.engine.controls.reverse = true;
    assert_eq!(speed(&mut rig), 2.0, "the key flips the control");
    assert_eq!(rig.t().modifiers, 1 << REVERSE | 1 << DOUBLE_SPEED);

    // Modifier keys alone engage.
    let mut rig = Rig::new(noise);
    rig.engine.note_on(modifier(CHOP));
    rig.run(64);
    assert!(rig.t().active);
    assert_eq!(rig.t().source, Source::Division(9));
}

#[test]
fn weight_turns_a_reverse_into_a_platter_spinning_down_and_back() {
    let mut rig = Rig::new(noise);
    rig.engine.controls.weight = 1.0;
    rig.engine.note_on(EIGHTH_KEY);
    rig.run(2000);
    rig.engine.controls.reverse = true;
    let mut speeds = Vec::new();
    for _ in 0..(5.0 * SR / 64.0) as usize {
        rig.run(64);
        speeds.push(rig.t().speed);
    }
    assert!(speeds.windows(2).all(|w| w[1] <= w[0]), "slows down steadily");
    let zero = speeds.iter().position(|&s| s < 0.0).unwrap() as f64 * 64.0 / SR;
    assert!(zero > 0.5 && zero < 0.8, "through zero after {zero} s");
    assert!((speeds.last().unwrap() + 1.0).abs() < 0.02);
}

#[test]
fn brake_slows_the_tape_to_a_stop_and_silence() {
    let mut rig = Rig::new(noise);
    rig.engine.note_on(EIGHTH_KEY);
    rig.run(20_000);
    rig.engine.note_on(modifier(BRAKE));
    rig.run((0.35 * SR) as usize);
    let speed = rig.t().speed;
    assert!((speed - (-1.0f32).exp()).abs() < 0.05, "{speed} after one time constant");
    rig.run((2.0 * SR) as usize);
    let out = rig.run(4800);
    assert!(rig.t().speed < 0.01);
    assert!(rig.t().gain < 0.05, "the meter falls with the stopped tape: {}", rig.t().gain);
    let peak = out.iter().map(|f| f[0].abs()).fold(0.0, f32::max);
    assert!(peak < 0.05, "{peak}");
    rig.engine.note_off(modifier(BRAKE));
    rig.run(2400);
    assert_eq!(rig.t().speed, 1.0, "back up to speed once released");
}

#[test]
fn a_brake_pressed_alone_starts_from_full_speed_and_slows_down() {
    for speed in [1.0f32, -0.5] {
        let mut rig = Rig::new(noise);
        (rig.engine.controls.speed, rig.engine.controls.reverse) = (speed.abs(), speed < 0.0);
        rig.run(20_000);
        rig.engine.note_on(modifier(BRAKE));
        let level = |out: &[[f32; 2]]| (out.iter().map(|f| f[0] * f[0]).sum::<f32>() / out.len() as f32).sqrt();
        let first = rig.run(64);
        assert!((rig.t().speed / speed - 1.0).abs() < 0.01, "{}", rig.t().speed);
        assert!(level(&first) > 0.2, "{}", level(&first));
        rig.run((0.35 * SR) as usize - 64);
        assert!((rig.t().speed / speed - (-1.0f32).exp()).abs() < 0.01, "{} after one time constant", rig.t().speed);
        rig.run((2.5 * SR) as usize);
        assert!(rig.t().speed.abs() < 0.01 && level(&rig.run(4800)) < 0.05);
    }
}

#[test]
fn a_brake_pressed_late_is_where_one_pressed_in_time_would_be() {
    let after = |late: usize| {
        let mut rig = Rig::new(noise);
        rig.engine.controls.snap_beats = 0.25;
        rig.block = 100;
        rig.beat = Some(0.0);
        rig.run(24_000 + late);
        rig.engine.note_on(modifier(BRAKE));
        rig.run(4800 - late);
        (rig.t().read_pos, rig.t().speed)
    };
    let (there, late) = (after(0), after(1000));
    assert!((there.0 - late.0).abs() < 0.01 && (there.1 - late.1).abs() < 1e-4, "{there:?} {late:?}");
}

#[test]
fn a_long_hold_keeps_repeating_the_same_slice_and_recovers_after_release() {
    let mut rig = Rig::new(noise);
    rig.block = 512;
    rig.run(1000);
    rig.engine.note_on(EIGHTH_KEY);
    for _ in 0..40 {
        rig.run(SR as usize);
    }
    let t = rig.t();
    assert_eq!(t.window_start, 1000.0);
    assert_eq!(t.head, rig.engine.tape.capacity() as u64 - 1, "the tape paused when full");
    // Run to the next repeat boundary, then compare a whole repeat with the slice.
    let to_boundary = ((1.0 - f64::from(t.phase)) * t.period).round() as usize;
    rig.run(to_boundary);
    let out = rig.run(EIGHTH);
    for (j, frame) in out.iter().enumerate().skip(FADE) {
        assert_eq!(*frame, rig.input(1000 + j), "40 s later, frame {j}");
    }

    rig.engine.note_off(EIGHTH_KEY);
    rig.run(10_000);
    assert!(!rig.t().active);
    assert!(rig.t().head > t.head + 9000, "recording again");
    rig.engine.note_on(EIGHTH_KEY);
    let from = rig.frame;
    let out = rig.run(2 * EIGHTH);
    for j in FADE..EIGHTH {
        assert_eq!(out[j], rig.input(from + j), "live, frame {j}");
        assert_eq!(out[EIGHTH + j], rig.input(from + j), "repeating the new slice, frame {j}");
    }
}

#[test]
fn the_scope_draws_every_recorded_frame() {
    let mut rig = Rig::new(noise);
    rig.run(10_000);
    let scope = rig.engine.scope();
    let per = scope.frames_per_bucket() as usize;
    assert_eq!(per, 192);
    assert!(scope.buckets() * per >= rig.engine.tape.capacity());
    assert_eq!(scope.head(), 10_000);
    for b in 0..10_000 / per {
        let mono: Vec<f32> = (b * per..(b + 1) * per).map(|i| 0.5 * (noise(i)[0] + noise(i)[1])).collect();
        let lo = mono.iter().copied().fold(f32::MAX, f32::min);
        let hi = mono.iter().copied().fold(f32::MIN, f32::max);
        assert_eq!(scope.get(b as u64), Some((lo, hi)));
    }
    rig.engine.reset();
    assert_eq!(scope.head(), 0);
    assert_eq!(scope.get(0), None);
}

#[test]
fn reset_drops_notes_and_clears_the_tape() {
    let mut rig = Rig::new(noise);
    rig.run(5000);
    rig.engine.note_on(EIGHTH_KEY);
    rig.run(5000);
    rig.engine.reset();
    assert_eq!(rig.t(), Telemetry::default());
    let out = rig.run(1000);
    assert!(!rig.t().active);
    assert_eq!(rig.t().head, 999);
    for (j, frame) in out.iter().enumerate() {
        assert_eq!(*frame, rig.input(10_000 + j));
    }
}

#[test]
fn non_finite_input_does_not_poison_the_tape() {
    let mut rig = Rig::new(|i| if (5000..5010).contains(&i) { [f32::NAN, f32::INFINITY] } else { noise(i) });
    rig.run(4000);
    rig.engine.controls.speed = 1.3;
    rig.engine.note_on(EIGHTH_KEY);
    // The bad frames arrive while repeating, and every repeat reads across them; the rig fails
    // on any output that is not finite.
    let out = rig.run(4 * EIGHTH);
    assert_eq!(rig.engine.tape.get(5003), Some([0.0, 0.0]));
    assert_eq!(out[1005], [0.0, 0.0]);
    assert!(out[EIGHTH..].iter().filter(|f| f[0] != 0.0).count() > 3 * EIGHTH - 100);
}

#[test]
fn layout_changes_apply_to_held_keys() {
    let mut rig = Rig::new(noise);
    rig.engine.note_on(60);
    rig.run(64);
    assert_eq!(rig.t().source, Source::Tone(60));
    rig.engine.set_layout(Layout { rate_base: 60, ..Layout::default() });
    rig.run(64);
    assert_eq!(rig.t().source, Source::Division(1));
    rig.engine.set_layout(Layout { tone_base: 100, rate_base: 0, mod_base: 70, ..Layout::default() });
    rig.run(1000);
    assert!(!rig.t().active, "key 60 has no role any more");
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
}

#[test]
fn random_controls_notes_and_block_sizes_stay_finite_and_bounded() {
    let mut rng = Rng(0x5EED_1234_ABCD_0001);
    for sample_rate in [44_100.0, 96_000.0] {
        let mut e = Engine::new(sample_rate);
        let mut left = vec![0.0f32; 1024];
        let mut right = vec![0.0f32; 1024];
        let mut beat = 0.0;
        let mut active = 0;
        for step in 0..2500 {
            if rng.chance(0.3) {
                e.note_on(rng.below(140) as u8);
            }
            if rng.chance(0.3) {
                e.note_off(rng.below(140) as u8);
            }
            if rng.chance(0.02) {
                e.all_notes_off();
            }
            if rng.chance(0.002) {
                e.reset();
            }
            if rng.chance(0.01) {
                let [mod_base, rate_base, tone_base] = [(); 3].map(|_| rng.below(128) as u8);
                let rates = [(); RATE_KEYS].map(|_| rng.below(30) as u8);
                e.set_layout(Layout { mod_base, rate_base, tone_base, rates });
            }
            if rng.chance(0.1) {
                let c = &mut e.controls;
                match rng.below(16) {
                    0 => c.hold = rng.chance(0.5),
                    1 => c.rate = rng.below(30),
                    2 => c.speed = rng.range(-1.0, 6.0),
                    3 => c.reverse = rng.chance(0.5),
                    4 => c.refresh = REFRESH[rng.below(REFRESH.len())],
                    5 => c.gate = rng.range(-0.5, 1.5),
                    6 => c.decay = rng.range(-0.5, 1.5),
                    7 => c.climb = rng.range(-20.0, 20.0),
                    8 => c.ramp = rng.range(-2.0, 2.0),
                    9 => c.scan = rng.range(-3.0, 3.0),
                    10 => c.glide_ms = rng.range(-10.0, 3000.0),
                    11 => c.weight = rng.range(-0.5, 1.5),
                    12 => c.smooth = rng.range(-0.5, 1.5),
                    13 => c.mix = rng.range(-0.5, 1.5),
                    14 => c.level = rng.range(-1.0, 8.0),
                    _ => c.snap_beats = if rng.chance(0.3) { f32::NAN } else { rng.range(0.0, 5.0) },
                }
            }
            if rng.chance(0.01) {
                e.controls.speed = f32::NAN;
                e.controls.climb = f32::INFINITY;
            }
            let bpm = match rng.below(20) {
                0 => 0.0,
                1 => f64::NAN,
                2 => -50.0,
                3 => 1e6,
                _ => 60.0 + 120.0 * rng.unit(),
            };
            let transport = Transport { bpm, beat: if rng.chance(0.5) { Some(beat) } else { None } };
            let n = if rng.chance(0.05) { 0 } else { 1 + rng.below(700) };
            for k in 0..n {
                left[k] = rng.range(-1.0, 1.0);
                right[k] = rng.range(-1.0, 1.0);
            }
            let bad = n > 0 && rng.chance(0.02);
            if bad {
                left[0] = f32::NAN;
                right[n - 1] = f32::INFINITY;
            }
            let input = (left[..n].to_vec(), right[..n].to_vec());
            e.process(&mut left[..n], &mut right[..n], transport);
            for k in 0..n {
                for (out, inp) in [(left[k], input.0[k]), (right[k], input.1[k])] {
                    // Bad input passes through untouched while idle; it must not leak elsewhere.
                    if inp.is_finite() {
                        assert!(out.is_finite() && out.abs() <= 16.0, "step {step} frame {k}: {out} (input {inp})");
                    }
                }
            }
            beat += n as f64 * 2.0 / sample_rate;
            if e.telemetry().active {
                active += 1;
            }
        }
        assert!(active > 1000, "repeating in only {active} blocks: the test is not testing much");
    }
}
