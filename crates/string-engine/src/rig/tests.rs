use super::shelf::Now;
use super::*;
use crate::kind::Kind;
use crate::patch::Patch;
use std::f64::consts::TAU;

const SR: f64 = 48_000.0;

/// Sends a steady tone, or silence, through a rig that may change at any step.
struct Bench {
    rig: Runner,
    now: Moment,
    t: usize,
    /// Half of what left has more than right.
    side: f32,
}

impl Bench {
    fn new(board: &Board) -> Self {
        let mut rig = Runner::new(SR);
        let now = Moment { now: Now { bpm: 120.0, beat: 0.0, pitch: 110.0 }, hands: [0.0; HANDS], throw: false };
        assert!(rig.change(&mut change(&Rig::EMPTY, board), true));
        Self { rig, now, t: 0, side: 0.0 }
    }
    fn of(patch: &Patch) -> Self {
        Self::new(&patch.board())
    }
    /// Another rig, as soon as it takes it.
    fn set(&mut self, board: &Board) {
        let mut c = change(self.rig.rig(), board);
        // Cables that go, then cables that come, 10 ms each.
        let steps = (0..40).find(|_| self.rig.change(&mut c, false) || self.run(1, None).is_empty());
        assert!(steps.is_some(), "the last change never gets done");
    }
    /// `steps` steps of a steady tone of so many Hz, or of silence.
    fn run(&mut self, steps: usize, tone: Option<f64>) -> Vec<[f32; 2]> {
        let mut all = Vec::with_capacity(steps * STEP);
        for _ in 0..steps {
            let x: Mono = std::array::from_fn(|i| {
                let t = (self.t + i) as f64 / SR;
                tone.map_or(0.0, |hz| 0.25 * (TAU * hz * t).sin()) as f32
            });
            let cable = [x.map(|x| x + self.side), x.map(|x| x - self.side)];
            let mut out = [SILENCE; 2];
            self.rig.process(&self.now, &[cable, [SILENCE; 2]], &mut out);
            all.extend((0..STEP).map(|i| [out[0][i], out[1][i]]));
            self.t += STEP;
            self.now.now.beat += STEP as f64 / SR * self.now.now.bpm / 60.0;
        }
        all
    }
    /// Seconds until nothing rings, or None after `most`.
    fn ends(&mut self, most: f64) -> Option<f64> {
        let mut steps = 0;
        while !self.rig.idle() {
            self.run(50, None);
            steps += 50;
            if (steps * STEP) as f64 / SR > most {
                return None;
            }
        }
        Some((steps * STEP) as f64 / SR)
    }
}

fn change(now: &Rig, board: &Board) -> RigChange {
    let mut values = crate::params::defaults(Kind::Upright);
    crate::params::set_knobs(&mut values, &board.knobs);
    RigChange::new(now, &board.rig, &values, SR)
}

fn peak(x: &[[f32; 2]]) -> f32 {
    x.iter().flatten().fold(0.0, |p, x| p.max(x.abs()))
}

/// Largest second difference: a corner in a low tone.
fn corner(x: &[[f32; 2]]) -> f32 {
    (0..2).flat_map(|c| x.windows(3).map(move |w| (w[2][c] - 2.0 * w[1][c] + w[0][c]).abs())).fold(0.0, f32::max)
}

/// Nothing but a cable, whatever the instrument starts with.
fn plain(kind: Kind) -> Patch {
    let off = ["amp_on", "comp_on", "wah_on", "spring_on", "amp_cab", "amp_direct", "room_mix", "desk_on", "tape_on"];
    off.iter().fold(Patch::init(kind), |p, key| p.with(key, 0.0))
}

/// One box in the cable.
fn single(device: &str, values: &[(&str, f32)]) -> Board {
    let mut board = Board::EMPTY;
    let place = board.put(device, (1.0, 0.0), values).unwrap();
    board.rig.connect(End::Input(0), End::Box(place), 1.0);
    board.rig.connect(End::Box(place), End::Output, 1.0);
    board
}

#[test]
fn silence_in_silence_out_and_every_tail_ends() {
    for kind in Kind::ALL {
        let mut b = Bench::of(&Patch::init(kind).on(&["echo", "comp", "spring"]).with("room_mix", 0.5));
        assert_eq!(peak(&b.run(200, None)), 0.0, "{kind:?}");
        assert!(b.rig.idle(), "{kind:?}");
        assert!(peak(&b.run(1000, Some(110.0))) > 0.05 && !b.rig.idle());
        assert!(b.ends(27.0).is_some(), "{kind:?} still rings");
    }
}

#[test]
fn a_cable_changes_nothing() {
    let mut b = Bench::of(&plain(Kind::Roots));
    b.side = 0.1;
    let y = b.run(20, Some(500.0));
    let want = |i: usize| 0.25 * (TAU * 500.0 * i as f64 / SR).sin() as f32;
    assert!(y.iter().enumerate().all(|(i, y)| *y == [want(i) + 0.1, want(i) - 0.1]));
}

#[test]
fn every_box_comes_and_goes_without_a_click() {
    let base = plain(Kind::Roots);
    let words: [(&str, f32); 13] = [
        ("comp_on", 1.0), ("phaser_on", 1.0), ("amp_on", 1.0), ("trem_on", 1.0), ("echo_on", 1.0), ("spring_on", 1.0), ("wah_on", 1.0),
        ("fuzz_on", 1.0), ("amp_cab", 2.0), ("amp_cab", 7.0), ("room_mix", 0.5), ("dub_highpass", 1.0), ("dub_lowpass", 3000.0),
    ];
    for (word, value) in words {
        let on = base.clone().with(word, value);
        let mut b = Bench::of(&base);
        // Both changes come at the top of a wave, 0.27 of the way round: in its zeros nothing clicks.
        b.run(600, Some(80.0));
        let before = corner(&b.run(605, Some(80.0)));
        b.set(&on.board());
        let coming = b.run(60, Some(80.0));
        b.run(1500, Some(80.0));
        let after = corner(&b.run(615, Some(80.0)));
        b.set(&base.board());
        let going = b.run(60, Some(80.0));
        // A tone of 80 Hz has corners of its own of 3e-5; a click of 1 % has one of 1e-2.
        let limit = 3.0 * before.max(after) + 3.5e-3;
        assert!(corner(&coming) < limit && corner(&going) < limit, "{word}: {} {} of {limit}", corner(&coming), corner(&going));
        let device = |b: &Option<DeviceBox>| b.map(|b| b.device);
        let went = on.rig.boxes.iter().zip(&base.rig.boxes).filter(|(on, base)| on.is_some() && device(on) != device(base)).count();
        assert_eq!(std::iter::from_fn(|| b.rig.retired()).count(), went, "{word}: what went is given back");
    }
}

#[test]
fn every_switch_can_be_thrown_while_it_sounds() {
    for model in models() {
        let board = single(model.key, &[]);
        let mut b = Bench::new(&board);
        b.run(600, Some(80.0));
        let before = corner(&b.run(605, Some(80.0)));
        let mut off = board;
        off.knobs[0][0] = 0.0;
        b.rig.set_knobs(&off.knobs);
        let going = b.run(60, Some(80.0));
        let past = b.run(615, Some(80.0));
        // Bridged, what comes out is what goes in; what keeps a sound rings out meanwhile.
        let rings = matches!(model.category, amp_kit::Category::Echoes | amp_kit::Category::Spaces);
        assert!(rings || (peak(&past[600 * STEP..]) - 0.25).abs() < 1e-3, "{}: {}", model.key, peak(&past[600 * STEP..]));
        b.rig.set_knobs(&board.knobs);
        let coming = b.run(60, Some(80.0));
        let limit = 3.0 * before + 4e-3;
        assert!(corner(&going) < limit && corner(&coming) < limit, "{}: {} {} of {limit}", model.key, corner(&going), corner(&coming));
    }
}

#[test]
fn a_box_that_is_off_can_be_exchanged_for_another_that_is_off() {
    let off = |device: &str| {
        let mut board = single(device, &[]);
        board.knobs[0][0] = 0.0;
        board
    };
    let mut b = Bench::new(&off("fuzz"));
    b.run(600, Some(80.0));
    for device in ["amp_tweed", "tremolo", "squeeze", "isolator", "fuzz"] {
        b.set(&off(device));
        let y = b.run(100, Some(80.0));
        assert!(corner(&y) < 1e-4 && (peak(&y) - 0.25).abs() < 1e-3, "{device}: {} {}", corner(&y), peak(&y));
    }
}

#[test]
fn an_echo_that_is_off_is_a_cable_or_nothing_at_all() {
    for (beside, loud) in [(false, 0.25), (true, 0.25)] {
        // Nothing dry comes out of it. In the middle of the way that would be the end of the sound.
        let mut board = single("tape_echo", &[("mix", 1.0)]);
        if beside {
            board.rig.connect(End::Input(0), End::Output, 1.0);
        }
        board.knobs[0][0] = 0.0;
        let mut b = Bench::new(&board);
        assert!((peak(&b.run(100, Some(200.0))) - loud).abs() < 1e-3, "once, and not twice; beside: {beside}");
    }
}

#[test]
fn turning_two_boxes_round_does_not_click() {
    let base = plain(Kind::Roots).on(&["wah", "fuzz"]).with("fuzz_gain", 0.2);
    let mut b = Bench::of(&base);
    b.run(600, Some(80.0));
    let before = corner(&b.run(305, Some(80.0)));
    b.set(&base.with("wah_after_fuzz", 1.0).board());
    let turning = corner(&b.run(80, Some(80.0)));
    let after = corner(&b.run(300, Some(80.0)));
    assert!(turning < 2.0 * before.max(after) + 2e-3, "{before} {turning} {after}");
}

#[test]
fn a_box_that_does_nothing_goes_into_a_cable_unheard() {
    let (mut a, mut b) = (Bench::of(&plain(Kind::Roots)), Bench::of(&plain(Kind::Roots)));
    let mut board = plain(Kind::Roots).board();
    let place = board.put("mixer", (0.0, 0.0), &[]).unwrap();
    let dry = board.rig.between(End::Input(0), End::Output).unwrap();
    assert!(board.rig.insert(dry, place));
    (a.run(7, Some(300.0)), b.run(7, Some(300.0)));
    b.set(&board);
    let (x, y) = (a.run(100, Some(300.0)), b.run(100, Some(300.0)));
    let off = x.iter().zip(&y).map(|(x, y)| (x[0] - y[0]).abs()).fold(0.0, f32::max);
    assert!(off < 1e-6, "old and new cross over and add up to one: {off}");
    b.set(&plain(Kind::Roots).board());
    let (x, y) = (a.run(100, Some(300.0)), b.run(100, Some(300.0)));
    let off = x.iter().zip(&y).map(|(x, y)| (x[0] - y[0]).abs()).fold(0.0, f32::max);
    assert!(off < 1e-6, "and when it goes again: {off}");
}

#[test]
fn a_whole_row_of_boxes_goes_into_a_cable_unheard() {
    let base = plain(Kind::Roots).board();
    let (mut a, mut b) = (Bench::new(&base), Bench::new(&base));
    (a.run(7, Some(300.0)), b.run(7, Some(300.0)));
    let mut board = base;
    // The spring gives nothing of its own: its mix is down. But it keeps what it hears.
    for (device, values) in [("mixer", &[][..]), ("spring", &[("mix", 0.0)]), ("mixer", &[])] {
        let place = board.put(device, (0.0, 0.0), values).unwrap();
        let last = board.ways_in(End::Output)[0];
        assert!(board.rig.insert(last, place));
    }
    for board in [&board, &base] {
        b.set(board);
        let (x, y) = (a.run(100, Some(300.0)), b.run(100, Some(300.0)));
        let off = x.iter().zip(&y).map(|(x, y)| (x[0] - y[0]).abs()).fold(0.0, f32::max);
        assert!(off < 1e-5, "one fade on every way: {off}");
    }
}

#[test]
fn what_does_not_change_rings_on() {
    let board = plain(Kind::Roots).on(&["echo"]).with("echo_send", 1.0).with("echo_wear", 0.0).board();
    let (mut a, mut b) = (Bench::new(&board), Bench::new(&board));
    (a.run(300, Some(200.0)), b.run(300, Some(200.0)));
    let mut more = board;
    let wah = more.put("wah", (0.0, 0.0), &[]).unwrap();
    more.rig.connect(End::Input(0), End::Box(wah), 1.0);
    more.rig.connect(End::Box(wah), End::Output, 1.0);
    b.set(&more);
    let (x, y) = (a.run(3000, None), b.run(3000, None));
    let far = x[2000..].iter().zip(&y[2000..]).map(|(x, y)| (x[0] - y[0]).abs()).fold(0.0, f32::max);
    assert!(peak(&x[20_000..]) > 0.05 && far < 1e-4, "the same echoes: {far}");
}

#[test]
fn changes_wait_for_each_other_and_nothing_gets_lost() {
    let mut b = Bench::new(&single("wah", &[]));
    b.run(10, Some(100.0));
    let mut first = change(b.rig.rig(), &single("fuzz", &[]));
    let mut second = change(&first.rig, &single("squeeze", &[]));
    assert!(b.rig.change(&mut first, false) && first.units() == 0);
    assert!(!b.rig.change(&mut second, false) && second.units() == 1, "the first is still coming in");
    b.run(40, Some(100.0));
    assert!(b.rig.change(&mut second, false) && second.units() == 1, "it brings the wah back");
    b.run(40, Some(100.0));
    assert_eq!(b.rig.retired().map(|u| u.model().key), Some("fuzz"));
    assert!(b.rig.retired().is_none());
    // Asleep, there is nothing to cross over.
    let mut third = change(b.rig.rig(), &single("wah", &[]));
    assert!(b.rig.change(&mut third, true) && b.rig.retired().is_some());
}

#[test]
fn a_box_without_its_device_is_a_cable() {
    let board = single("fuzz", &[]);
    let mut b = Bench::new(&board);
    let mut empty = change(&board.rig, &board);
    empty.rig.boxes[0].as_mut().unwrap().device = row("wah").unwrap();
    assert!(b.rig.change(&mut empty, true));
    assert!((peak(&b.run(100, Some(200.0))) - 0.25).abs() < 1e-3);
}

#[test]
fn echoes_only_leaves_the_dry_sound_alone() {
    let filtered = plain(Kind::Roots).on(&["echo"]).with("dub_highpass", 8.0).with("echo_send", 0.0);
    let mut both = Bench::of(&filtered);
    let mut sends = Bench::of(&filtered.with("dub_sends_only", 1.0));
    let (both, sends) = (both.run(2000, Some(80.0)), sends.run(2000, Some(80.0)));
    assert!(peak(&both[32_000..]) < 0.01 && peak(&sends[32_000..]) > 0.1, "{} {}", peak(&both[32_000..]), peak(&sends[32_000..]));
}

#[test]
fn a_throw_and_a_splash_are_heard_though_nothing_else_goes_in() {
    let mut b = Bench::of(&plain(Kind::Roots).on(&["echo"]).with("echo_send", 0.0));
    b.rig.throw(true);
    b.run(300, Some(110.0));
    b.rig.throw(false);
    b.run(10, None);
    assert!(peak(&b.run(3000, None)) > 0.05, "the echo comes back");
    assert!(b.ends(30.0).is_some(), "and ends");
    // The knob does the same as the hand.
    b.now.throw = true;
    b.run(300, Some(110.0));
    b.now.throw = false;
    b.run(20, None);
    assert!(peak(&b.run(3000, None)) > 0.05);
    let mut b = Bench::of(&plain(Kind::Offbeat).on(&["spring"]));
    b.rig.splash(1.0);
    assert!(peak(&b.run(3000, None)) > 0.02, "the tank crashes");
}

#[test]
fn a_throw_opens_the_way_in_and_not_the_way_round() {
    let mut board = plain(Kind::Roots).on(&["echo"]).with("echo_send", 0.0).with("echo_feedback", 0.0).board();
    let echo = board.rig.find(|m| m.key == "tape_echo").unwrap() as u8;
    board.rig.connect(End::Box(echo), End::Box(echo), 0.05).unwrap();
    let mut b = Bench::new(&board);
    b.now.throw = true;
    b.run(1500, Some(300.0));
    assert!(b.ends(20.0).is_some(), "open, the loop would never end");
}

#[test]
fn an_amp_adds_both_sides_up_and_a_cable_does_not() {
    for (amp, wide) in [(0.0, true), (1.0, false)] {
        let mut b = Bench::of(&plain(Kind::Upright).with("amp_on", amp));
        b.side = 0.05;
        let y = b.run(50, Some(100.0));
        assert_eq!(y[800..].iter().any(|y| (y[0] - y[1]).abs() > 0.01), wide);
    }
}

#[test]
fn a_squeeze_does_not_make_a_wide_sound_lean() {
    let mut b = Bench::new(&single("squeeze", &[("amount", 1.0)]));
    b.side = 0.05;
    let y = b.run(400, Some(100.0));
    assert!(y[3200..].iter().all(|y| (y[0] - y[1] - 0.1).abs() < 1e-4), "the sides stay as they are");
}

#[test]
fn the_wheel_opens_an_echo_and_a_tremolo_that_are_off() {
    let loudness = |x: &[[f32; 2]]| x.chunks(480).map(peak).fold((9.0f32, 0.0f32), |(lo, hi), p| (lo.min(p), hi.max(p)));
    for target in ["Echo", "Tremolo"] {
        let mut b = Bench::of(&plain(Kind::Offbeat).pick("play_wheel", target).pick("play_press", target));
        let (lo, hi) = loudness(&b.run(1500, Some(200.0))[24_000..]);
        assert!(hi < 1.1 * lo, "{target}");
        b.now.hands = [1.0, 0.0];
        let (lo, hi) = loudness(&b.run(1500, Some(200.0))[24_000..]);
        assert!(hi > 1.15 * lo, "{target}: {lo} {hi}");
        b.now.hands = [0.0, 0.0];
        b.run(300, None);
        assert!(b.ends(30.0).is_some());
        b.now.hands = [0.0, 0.7];
        let (lo, hi) = loudness(&b.run(1500, Some(200.0))[24_000..]);
        assert!(hi > 1.15 * lo, "{target}: {lo} {hi}, the pressure too");
    }
}

#[test]
fn the_foot_moves_every_wah_and_each_keeps_its_distance() {
    let mut board = single("wah", &[("pedal", 0.3)]);
    let second = board.put("wah", (0.0, 1.0), &[("pedal", 0.5)]).unwrap();
    board.rig.connect(End::Input(0), End::Box(second), 1.0);
    board.rig.connect(End::Box(second), End::Output, 1.0);
    assert_eq!(wah(&board.rig, &board.knobs), Some(board.knobs[0][2]));
    let mut b = Bench::new(&board);
    b.rig.foot(0.6, 0.01);
    b.run(100, None);
    let view = b.rig.view();
    assert!((view.boxes[0].turn - 0.6).abs() < 1e-3 && (view.boxes[1].turn - 0.8).abs() < 1e-3, "{:?}", &view.boxes[..2]);
    let mut off = board.knobs;
    off[0][0] = 0.0;
    assert_eq!(wah(&board.rig, &off), Some(off[1][2]), "and it goes by the first that is on");
}

#[test]
fn a_loop_howls_and_does_not_blow_up() {
    let mut board = single("mixer", &[("level", 20.0)]);
    board.rig.connect(End::Box(0), End::Box(0), 2.0).unwrap();
    let mut b = Bench::new(&board);
    b.run(20, Some(200.0));
    let howl = peak(&b.run(5000, None));
    assert!(howl > 1.0 && howl <= 32.0 && !b.rig.idle(), "{howl}");
    b.rig.reset();
    assert!(peak(&b.run(100, None)) == 0.0 && b.rig.idle());
}

#[test]
fn a_loop_is_one_step_late_and_softly_bent() {
    let mut board = single("mixer", &[]);
    board.rig.connect(End::Box(0), End::Box(0), 0.5).unwrap();
    let mut b = Bench::new(&board);
    // A single click goes round every 32 frames, half as loud each time.
    let mut cable = [SILENCE; 2];
    cable[0][5] = 0.01;
    let mut out = [SILENCE; 2];
    for turn in 0..5 {
        b.rig.process(&b.now, &[cable, [SILENCE; 2]], &mut out);
        cable = [SILENCE; 2];
        assert!((out[0][5] - 0.01 * 0.5f32.powi(turn)).abs() < 1e-5, "{turn}: {}", out[0][5]);
    }
}

#[test]
fn what_nobody_hears_is_not_worked_out() {
    let mut board = plain(Kind::Roots).board();
    let fuzz = board.put("fuzz", (0.0, 0.0), &[]).unwrap();
    board.rig.connect(End::Input(0), End::Box(fuzz), 1.0);
    let mut b = Bench::new(&board);
    b.run(100, Some(200.0));
    assert_eq!(b.rig.view().boxes[usize::from(fuzz)].output, 0.0);
    // Plugged in, it is heard at once.
    board.rig.connect(End::Box(fuzz), End::Output, 1.0);
    b.set(&board);
    b.run(60, Some(200.0));
    assert!(b.rig.view().boxes[usize::from(fuzz)].output > 0.1);
}

#[test]
fn an_empty_place_is_silent() {
    let mut b = Bench::new(&single("fuzz", &[]));
    b.run(50, Some(200.0));
    b.set(&Board::EMPTY);
    b.run(50, None);
    assert!(b.rig.idle(), "whatever was in the box when it went");
}

#[test]
fn a_loop_that_is_unplugged_leaves_nothing_behind() {
    let mut board = single("mixer", &[]);
    let round = board.rig.connect(End::Box(0), End::Box(0), 0.5).unwrap();
    let mut b = Bench::new(&board);
    b.run(50, Some(200.0));
    board.rig.cables[round] = None;
    b.set(&board);
    b.run(50, None);
    assert!(b.rig.idle());
}

#[test]
fn a_device_nobody_hears_can_be_exchanged() {
    let with = |device: &str| {
        let mut board = plain(Kind::Roots).board();
        board.put(device, (0.0, 0.0), &[]).unwrap();
        board
    };
    let mut b = Bench::new(&with("fuzz"));
    b.run(10, Some(200.0));
    for device in ["wah", "squeeze", "tape"] {
        b.set(&with(device));
        b.run(5, Some(200.0));
    }
}

#[test]
fn the_picture_says_what_the_boxes_do() {
    let board = plain(Kind::Roots).on(&["echo", "comp"]).with("comp_amount", 0.9).pick("echo_time", "1/4").with("echo_send", 0.5).board();
    let mut b = Bench::new(&board);
    b.run(1000, Some(150.0));
    let view = b.rig.view();
    let at = |key: &str| view.boxes[board.rig.find(|m| m.key == key).unwrap()];
    assert_eq!(at("tape_echo").seconds, 0.5);
    assert!(at("tape_echo").output > 0.01 && at("squeeze").held < -1.0, "{:?} {:?}", at("tape_echo"), at("squeeze"));
    let into = board.ways_in(End::Box(board.rig.find(|m| m.key == "tape_echo").unwrap() as u8))[0];
    assert!((view.cables[into] / at("squeeze").output - 0.5).abs() < 0.1);
    let turned = at("tape_echo").turn;
    b.run(75, None);
    let on = (b.rig.view().boxes[board.rig.find(|m| m.key == "tape_echo").unwrap()].turn - turned).rem_euclid(1.0);
    assert!((on - 0.1).abs() < 0.01, "the tape goes round in the time of an echo: {on}");
}

/// A small deterministic random source.
struct Dice(u64);
impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
    fn unit(&mut self) -> f32 {
        self.below(10_001) as f32 / 10_000.0
    }
    fn end(&mut self) -> End {
        let place = self.below(BOXES) as u8;
        [End::Input(0), End::Output, End::Box(place), End::Box(place), End::Box(place)][self.below(5)]
    }
    /// Any boxes, knobs and cables, all of them as loud as they go; `round`: loops too.
    fn board(&mut self, round: bool) -> Board {
        let mut board = Board::EMPTY;
        for i in 0..BOXES {
            board.rig.boxes[i] = (self.below(4) > 0).then(|| DeviceBox { device: self.below(shelf::count()) as u8, x: 0.0, y: 0.0 });
            board.knobs[i] = std::array::from_fn(|k| if k == 0 { f32::from(u8::from(self.below(6) > 0)) } else { self.unit() });
        }
        for cable in &mut board.rig.cables {
            let (from, to) = (self.end(), self.end());
            let forwards = !matches!((from, to), (End::Box(a), End::Box(b)) if a >= b);
            *cable = (round || forwards).then_some(Cable { from, to, gain: 2.0 });
        }
        for hand in &mut board.rig.hands {
            let on = if self.below(2) == 0 {
                Handle::Cable(self.below(CABLES) as u8)
            } else {
                Handle::Knob { place: self.below(BOXES) as u8, knob: self.below(KNOBS) as u8 }
            };
            *hand = Some(Grip { on, to: self.unit() });
        }
        board.sanitized()
    }
}

/// `seconds` of a note now and then through any rigs, with everything moving, then silence. It says how
/// long it rang.
fn abuse(seed: u64, seconds: usize) -> f64 {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    // Every other one without loops: those have to end.
    let round = seed % 2 == 0;
    let mut board = dice.board(round);
    let mut b = Bench::new(&board);
    let mut most = 0.0f32;
    for tenth in 0..10 * seconds {
        let tone = (dice.below(3) > 0).then(|| 40.0 + 900.0 * f64::from(dice.unit()).powi(3));
        let y = b.run(150, tone);
        assert!(y.iter().flatten().all(|y| y.is_finite()), "seed {seed}, {tenth}");
        most = most.max(peak(&y));
        match dice.below(12) {
            0 => {
                board = dice.board(round);
                b.set(&board);
            }
            1 | 2 => {
                board.knobs[dice.below(BOXES)][dice.below(KNOBS + 1)] = dice.unit();
                b.rig.set_knobs(&board.knobs);
            }
            3 => b.now.hands = [dice.unit(), dice.unit()],
            4 => b.now.throw ^= true,
            5 => b.rig.splash(dice.unit()),
            6 => b.rig.foot(dice.unit(), dice.unit()),
            7 => b.now.now.bpm = 40.0 + 160.0 * f64::from(dice.unit()),
            _ => {}
        }
    }
    // 24 cables of gain 2 with +30 dB in each.
    assert!(most <= 24.0 * 2.0 * 32.0, "seed {seed}: {most}");
    let feeds_itself = |i: usize| board.rig.device(i).is_some_and(|m| m.category == amp_kit::Category::Echoes);
    if b.rig.rig().plan().late.contains(&true) || (0..BOXES).any(feeds_itself) {
        let y = b.run(1500, None);
        assert!(y.iter().flatten().all(|y| y.is_finite()) && peak(&y) <= 24.0 * 2.0 * 32.0, "seed {seed} howls");
        return 1.0;
    }
    let ends = b.ends(40.0);
    assert!(ends.is_some(), "seed {seed}: nothing in {board:?} goes round, and it does not end");
    assert!(peak(&b.run(100, None)) < 1e-3);
    ends.unwrap_or(0.0)
}

/// So many rigs, three at a time.
fn many(seeds: std::ops::Range<u64>, seconds: usize) {
    let next = std::sync::atomic::AtomicU64::new(seeds.start);
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| loop {
                let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if seed >= seeds.end {
                    break;
                }
                let start = std::time::Instant::now();
                let ring = abuse(seed, seconds);
                println!("rig {seed}: {:.1} s for {:.1} s of sound", start.elapsed().as_secs_f64(), ring + seconds as f64);
            });
        }
    });
}

#[test]
fn any_rig_stays_a_sound() {
    many(1..13, 4);
}

/// Takes minutes: `cargo test --release -p string-engine --lib a_minute -- --ignored`.
#[test]
#[ignore = "takes minutes"]
fn any_rig_stays_a_sound_for_a_minute() {
    many(100..160, 60);
}

#[test]
fn a_tremolo_is_in_time_from_the_first_wave_on() {
    let board = single("tremolo", &[("depth", 1.0), ("shape", 1.0)]);
    for at in [0.0, 0.1, 0.25, 0.4] {
        let mut b = Bench::new(&board);
        // Half a pulse of eighths is loud, half is not. It rests, and comes back at some other time.
        b.now.now.beat = at;
        for _ in 0..3 {
            let turn = |beat: f64| (2.0 * beat).fract();
            let start = b.now.now.beat;
            let y = b.run(30, Some(1000.0));
            for (step, y) in y.chunks(STEP).enumerate() {
                let turn = turn(start + step as f64 * STEP as f64 / SR * 2.0);
                if (0.35..0.65).contains(&turn) {
                    assert!(peak(y) < 0.02, "{at}, step {step}: {}", peak(y));
                } else if !(0.15..0.85).contains(&turn) {
                    assert!(peak(y) > 0.2, "{at}, step {step}: {}", peak(y));
                }
            }
            b.run(217, None);
        }
    }
}
