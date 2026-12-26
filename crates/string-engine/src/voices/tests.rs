use super::*;
use crate::kind::STYLES;
use crate::patch::Patch;
use crate::player::{Action, Player};

const RATE: f64 = 48_000.0;

/// The voices and the player that moves them, without the rig.
struct Bench {
    player: Player,
    voices: Voices,
    /// What came out of the cable since it was last emptied.
    out: Vec<f32>,
}

impl Bench {
    fn new(kind: Kind, values: &[(&str, f32)]) -> Self {
        let plain = Patch::init(kind).with("play_human", 0.0).with("play_touch", 0.0).with("strings_drift", 0.0);
        let patch = values.iter().fold(plain, |p, (key, v)| p.with(key, *v));
        let mut player = Player::new(kind, RATE);
        player.set_values(&patch.values);
        Self { player, voices: Voices::new(kind, RATE, &Setup::new(kind, &patch.values)), out: Vec::new() }
    }
    fn on(&mut self, key: u8) -> &mut Self {
        self.player.note_on(key, 0.78);
        self
    }
    fn off(&mut self, key: u8) -> &mut Self {
        self.player.note_off(key);
        self
    }
    fn seconds(&mut self, seconds: f64) -> &mut Self {
        for _ in 0..(seconds * RATE) as usize / STEP {
            self.voices.begin(0.0, true);
            let voices = &mut self.voices;
            self.player.advance(STEP, |at, action: Action| {
                voices.run(at);
                voices.act(&action);
            });
            let cable = self.voices.end(0.0, true).cable;
            self.out.extend(cable);
        }
        self
    }
}

fn hz(key: f32) -> f32 {
    440.0 * ((key - 69.0) / 12.0).exp2()
}

fn style_key(kind: Kind, name: &str) -> u8 {
    kind.style_key() + kind.style_named(name).unwrap() as u8
}

#[test]
fn weight_goes_with_the_note_after_a_harmonic() {
    let kind = Kind::Roots;
    assert!(STYLES > 0);
    for (legato, to) in [(1.0, 40u8), (1.0, 36), (2.0, 40)] {
        let mut b = Bench::new(kind, &[("play_legato", legato)]);
        b.on(style_key(kind, "harmonic")).on(38).seconds(0.3);
        assert!(b.voices.lowest() > 1.5 * hz(38.0), "a harmonic is as high as it sounds");
        b.off(style_key(kind, "harmonic")).seconds(0.1).on(to).seconds(0.02).off(38).seconds(0.5);
        let told = b.voices.lowest();
        assert!((told / hz(to.into()) - 1.0).abs() < 0.01, "{told:.1} Hz for {:.1}", hz(to.into()));
    }
}

#[test]
fn weight_goes_with_what_is_heard_and_not_with_a_string_that_has_died_away() {
    let kind = Kind::Roots;
    let mut b = Bench::new(kind, &[("bass_voices", 1.0), ("strings_sustain", 0.3)]);
    // Two that ring count as the lower one.
    b.on(28).seconds(0.2).on(50).seconds(0.2);
    assert!((b.voices.lowest() / hz(28.0) - 1.0).abs() < 0.01, "{:.1} Hz", b.voices.lowest());
    // After some seconds the low one is all but gone, though its key is still down.
    b.off(50).seconds(6.0).on(50).seconds(0.3);
    assert!((b.voices.lowest() / hz(50.0) - 1.0).abs() < 0.01, "{:.1} Hz", b.voices.lowest());
}

/// Two poles down and two up: what is between two frequencies.
fn band(x: &[f32], low: f64, high: f64) -> Vec<f32> {
    use dsp_kit::filter::{Svf, SvfCoefs};
    let (lo, hi) = (SvfCoefs::new(low, 0.707, RATE), SvfCoefs::new(high, 0.707, RATE));
    let mut f = [Svf::default(); 4];
    x.iter()
        .map(|v| {
            let (once, twice) = f.split_at_mut(2);
            let up = once.iter_mut().fold(*v, |x, f| f.tick(&lo, x).high);
            twice.iter_mut().fold(up, |x, f| f.tick(&hi, x).low)
        })
        .collect()
}

fn db(x: &[f32]) -> f64 {
    10.0 * (x.iter().map(|v| f64::from(v * v)).sum::<f64>() / x.len().max(1) as f64).max(1e-14).log10()
}

/// A key struck in a style, 0.31 s of it.
fn struck(kind: Kind, style: &str, values: &[(&str, f32)]) -> Vec<f32> {
    let mut b = Bench::new(kind, values);
    b.on(style_key(kind, style)).seconds(0.05);
    b.out.clear();
    let keys: &[u8] = if kind.is_guitar() { &[57, 60, 64] } else { &[33] };
    keys.iter().for_each(|k| _ = b.on(*k));
    b.seconds(0.31);
    b.out
}
/// Level between two times.
fn between(x: &[f32], from: f64, to: f64) -> f64 {
    db(&x[(from * RATE) as usize..(to * RATE) as usize])
}

#[test]
fn a_stab_starts_with_its_highs_falls_and_loses_them_first() {
    // On strings as bright as the first take has them, and as worn as the second: new ones keep their highs longer.
    let (chop, stab) = ((Kind::Offbeat, "chop"), (Kind::Wacka, "stab"));
    let (new, old) = ((5.0, 1.0), (10.0, 1.5));
    for ((kind, style), bright, (least, slope)) in [(chop, 0.85, new), (stab, 0.85, new), (chop, 0.42, old), (stab, 0.38, old)] {
        let ends = 0.001 * f64::from(Patch::init(kind).get("hand_length").unwrap());
        let strings = ("strings_bright", bright);
        let x = struck(kind, style, &[strings]);
        let highs = band(&x, 3000.0, 9000.0);
        // All strings at once: the thinnest has the most highs, and is the last one that a strum gets to.
        let together = band(&struck(kind, style, &[strings, ("chord_strum", 0.0)]), 3000.0, 9000.0);
        let level = |from: f64| between(&together, from, from + 0.003);
        let start = (0..4).map(|i| level(0.001 + 0.003 * f64::from(i))).fold(-200.0, f64::max);
        let later = (0..20).map(|i| level(0.013 + 0.003 * f64::from(i))).fold(-200.0, f64::max);
        assert!(start > later, "{kind:?}: the highs are there at once, {start:.1} dB, then {later:.1}");
        let left = between(&together, 0.055, 0.065);
        assert!((least..22.0).contains(&(start - left)), "{kind:?} {bright}: {start:.1} dB, {left:.1} after 60 ms");
        // It is no block of sound: it falls while it rings, and does not stop like a gate.
        let falls = between(&x, 0.01, 0.03) - between(&x, ends - 0.015, ends);
        assert!((slope..9.0).contains(&falls), "{kind:?} {bright} falls by {falls:.1} dB");
        let lows = band(&x, 60.0, 1500.0);
        // The last string is struck, and let go, a strum later than the first.
        let over = |x: &[f32]| {
            let before = between(x, ends - 0.02, ends);
            let at = |i: i32| ends + 0.005 * f64::from(i);
            (0..40).find(|i| between(x, at(*i), at(*i) + 0.01) < before - 20.0)
        };
        let (lows, highs) = (over(&lows).unwrap(), over(&highs).unwrap());
        assert!((3..13).contains(&lows), "{kind:?}: gone after {} ms", 5 * lows);
        assert!(highs <= lows, "{kind:?}: the highs {} ms, the lows {} ms", 5 * highs, 5 * lows);
    }
}

#[test]
fn a_pick_is_heard_on_the_string_and_more_of_a_hard_one() {
    for kind in Kind::INSTRUMENTS {
        let style = kind.styles()[if kind.is_guitar() { 1 } else { 0 }].key;
        let start = |values: &[(&str, f32)]| between(&band(&struck(kind, style, values), 1500.0, 9000.0), 0.0, 0.012);
        let without = start(&[("play_noise", 0.0)]);
        // As the knob stands by itself: some takes have less, and brighter strings that cover it.
        let with = start(&[("play_noise", 0.4)]);
        assert!(with > without + 1.0, "{kind:?}: {with:.1} dB, {without:.1} without");
        let (soft, hard) = (start(&[("hand_hard", 0.1)]), start(&[("hand_hard", 0.95)]));
        assert!(hard > soft + 3.0, "{kind:?}: Attack all the way up {hard:.1} dB, down {soft:.1}");
    }
}

#[test]
fn open_strings_stop_like_fretted_ones_and_the_highs_go_first() {
    for kind in [Kind::Roots, Kind::Wacka] {
        for release in [60.0, 300.0] {
            let of = |key: u8| {
                let range = |low, high| dies(kind, key, release, (low, high), 25.0);
                (range(30.0, 400.0), range(700.0, 6000.0))
            };
            // The A string open, and the E string at its third fret.
            let (open, fretted) = (of(kind.tuning()[1]), of(kind.tuning()[0] + 3));
            assert!((0.5..2.0).contains(&(open.0 / fretted.0)), "{kind:?} {release}: open {open:?}, fretted {fretted:?} s");
            // `dies` looks every 10 ms.
            assert!(open.1 < open.0 + 0.015 && fretted.1 < fretted.0 + 0.015, "{kind:?} {release}: open {open:?}, fretted {fretted:?} s");
        }
    }
}

#[test]
fn a_tuner_is_heard_to_slip_only_when_it_is_told_to() {
    for (drift, least, most) in [(0.0f32, 0.0f32, 1e-6f32), (0.1, 0.002, 0.03), (1.0, 0.15, 0.6)] {
        let mut b = Bench::new(Kind::Roots, &[("strings_drift", drift)]);
        let mut off = 0.0f32;
        for _ in 0..40 {
            b.voices.begin(0.0, true);
            (0..SLIPS * 4).for_each(|_| b.voices.slip());
            off = off.max(b.voices.courses.iter().map(|c| (c.drift * b.voices.setup.drift.powf(1.5) * DRIFT).abs()).fold(0.0, f32::max));
        }
        assert!((least..most).contains(&off.min(DRIFT)), "Drift {drift}: {off} semitones");
    }
}

/// Seconds from the end of a key until its band has fallen so many dB, for good.
fn dies(kind: Kind, key: u8, release: f32, (low, high): (f64, f64), by: f64) -> f64 {
    let mut b = Bench::new(kind, &[("hand_release", release), ("play_style", if kind.is_guitar() { 1.0 } else { 0.0 })]);
    b.on(key).seconds(0.4);
    let up = b.out.len();
    b.player.note_off(key);
    b.seconds(1.0);
    let y = band(&b.out, low, high);
    let level: Vec<f64> = y[up - 2400..].chunks(480).map(db).collect();
    let from = level[..5].iter().fold(-200.0, |m: f64, x| m.max(*x));
    (level[5..].iter().rposition(|x| *x > from - by).map_or(0, |i| i + 1)) as f64 * 0.01
}

#[test]
fn reset_makes_it_new_whether_it_rang_or_slept() {
    for kind in Kind::INSTRUMENTS {
        for asleep in [false, true] {
            let mut b = Bench::new(kind, &[]);
            b.on(40).seconds(0.3);
            let first = std::mem::take(&mut b.out);
            if asleep {
                b.off(40).seconds(5.0);
                assert!(b.voices.idle(), "{kind:?}");
            }
            b.voices.reset();
            b.player = Bench::new(kind, &[]).player;
            b.out.clear();
            b.on(40).seconds(0.3);
            assert!(b.out == first, "{kind:?}, asleep {asleep}: to the last bit");
        }
    }
}

/// One key, struck with this velocity while the string is set up like that, and only the string is heard.
fn alone(kind: Kind, key: u8, velocity: f32, values: &[(&str, f32)]) -> Vec<f32> {
    let still = [("play_noise", 0.0), ("hand_length", 2000.0)];
    let values: Vec<_> = still.iter().chain(values).filter(|(k, _)| Patch::init(kind).get(k).is_some()).copied().collect();
    let mut b = Bench::new(kind, &values);
    b.player.note_on(key, velocity);
    b.seconds(0.6);
    b.out
}

#[test]
fn growl_fretless_and_brightness_do_what_they_say() {
    for kind in [Kind::Upright, Kind::Roots] {
        // How much of 300-2800 Hz there is against the lows.
        let grit = |velocity: f32, from: f64, to: f64, values: &[(&str, f32)]| {
            let x = alone(kind, kind.tuning()[1] + 3, velocity, values);
            between(&band(&x, 300.0, 2800.0), from, to) - between(&band(&x, 30.0, 300.0), from, to)
        };
        // Under a soft finger near the neck, whose own highs do not hide it, and on the Upright as the microphone hears
        // it: the pickup under a bridge gets some of the buzz at any touch.
        let finger = [("hand_place", 0.1), ("hand_hard", 0.3), ("body_blend", 0.0)];
        let ear = if kind == Kind::Upright { &finger[..] } else { &finger[..2] };
        let growl = |velocity: f32, growl: f32| grit(velocity, 0.02, 0.3, &[&[("strings_action", growl)], ear].concat());
        let (soft, hard) = (growl(0.35, 0.8) - growl(0.35, 0.2), growl(0.93, 0.8) - growl(0.93, 0.2));
        assert!(hard > 8.0 && soft < hard - 4.0, "{kind:?}: Growl gives {soft:.1} dB to a soft note, {hard:.1} to a hard one");
        if kind == Kind::Roots {
            let of = |fretless: f32| grit(0.6, 0.06, 0.2, &[&[("strings_fretless", fretless), ("strings_action", 0.35)], ear].concat());
            assert!(of(1.0) > of(0.0) + 5.0, "{:.1} dB with frets, {:.1} without", of(0.0), of(1.0));
        }
    }
    for kind in Kind::INSTRUMENTS {
        let left = |bright: f32| {
            let x = band(&alone(kind, kind.tuning()[1] + 3, 0.78, &[("strings_bright", bright)]), 1500.0, 9000.0);
            between(&x, 0.06, 0.1) - between(&x, 0.0, 0.02)
        };
        let [old, months, new] = [0.05, 0.5, 0.95].map(left);
        assert!(old < months - 3.0 && months < new - 2.0, "{kind:?}: highs after 60 ms: old {old:.1}, {months:.1}, new {new:.1} dB");
    }
}

/// How far the strongest line of a sound stands out of what is around it, in dB.
fn line(x: &[f32]) -> f64 {
    let n = 2400;
    let bins: Vec<f64> = (4..100).map(|i| db_of(string_model::analysis::tone(x, RATE, 20.0 * f64::from(i), 0, n.min(x.len())).0)).collect();
    (6..bins.len() - 6).map(|i| {
        let mut around: Vec<f64> = (i - 6..=i + 6).filter(|j| j.abs_diff(i) > 1).map(|j| bins[j]).collect();
        around.sort_by(f64::total_cmp);
        bins[i] - around[around.len() / 2]
    }).fold(0.0, f64::max)
}
fn db_of(x: f64) -> f64 {
    20.0 * x.max(1e-9).log10()
}
#[test]
fn a_dead_stroke_is_noise_and_short_wherever_the_hand_is() {
    for (kind, style) in [(Kind::Offbeat, "scratch"), (Kind::Wacka, "scratch"), (Kind::Wacka, "chuck")] {
        // At the twelfth fret the octave would shine through.
        for up in [0u8, 5, 12] {
            let keys = [57 + up, 60 + up, 64 + up];
            let mut b = Bench::new(kind, &[]);
            keys.iter().for_each(|k| _ = b.on(*k));
            b.seconds(0.3);
            keys.iter().for_each(|k| _ = b.off(*k));
            b.seconds(0.4).on(style_key(kind, style)).seconds(0.05);
            b.out.clear();
            keys.iter().for_each(|k| _ = b.on(*k));
            b.seconds(0.2);
            assert!(line(&b.out) < 18.0, "{kind:?} {style}, {up} up: a note stands out by {:.0} dB", line(&b.out));
            let (first, later) = (between(&b.out, 0.0, 0.03), between(&b.out, 0.05, 0.07));
            assert!(later < first - 25.0, "{kind:?} {style}, {up} up: {first:.0} dB, {later:.0} after 50 ms");
        }
    }
}

/// What the display says of the string struck last.
fn seen(b: &Bench) -> crate::telemetry::StringView {
    let mut t = Telemetry::default();
    b.player.show(&mut t);
    b.voices.show(&mut t);
    t.strings[b.voices.lead]
}

#[test]
fn a_bend_is_seen_from_the_fret_it_starts_at_up_to_the_note() {
    use crate::look::{BEND, PUSHES};
    let single = [("chord_keys", 3.0), ("play_neck", 5.0)];
    let mut b = Bench::new(Kind::Wacka, &single);
    b.on(style_key(Kind::Wacka, "bend")).on(64).seconds(0.02);
    let before = seen(&b);
    assert_eq!(before.bend, 0.0, "it begins a moment after the stroke");
    b.seconds(f64::from(PUSHES + 0.5 * BEND * 2.0) - 0.02);
    let half = seen(&b);
    assert!((0.7..1.1).contains(&half.bend), "{half:?}");
    b.seconds(0.2);
    let after = seen(&b);
    assert_eq!((after.fret, after.bend), (before.fret, 1.75), "not quite a whole tone");
    // The two together are what sounds: two frets under the key and up from there.
    let sounds = f32::from(Kind::Wacka.tuning()[b.voices.lead]) + after.fret + after.bend;
    assert!((sounds - 63.75).abs() < 1e-3 && (b.voices.lead() / hz(sounds) - 1.0).abs() < 1e-3, "{sounds}");
}

#[test]
fn vibrato_and_the_wheel_are_seen_together_and_slides_are_not() {
    for kind in [Kind::Upright, Kind::Roots] {
        let mut b = Bench::new(kind, &[("play_vibrato", 1.0), ("play_legato", 2.0)]);
        b.on(36).seconds(0.6);
        let mut between = (f32::MAX, f32::MIN);
        for _ in 0..40 {
            let bend = seen(b.seconds(0.01)).bend;
            between = (between.0.min(bend), between.1.max(bend));
        }
        let (low, high) = between;
        assert!(high > 0.05 && low < -0.05 && (high + low).abs() < 0.1 * high, "{kind:?} rocks around the note: {low} {high}");
        b.player.pitch_bend(0.5);
        let middle = (0..40).map(|_| seen(b.seconds(0.01)).bend).sum::<f32>() / 40.0;
        assert!((middle - 1.0).abs() < 0.05, "{kind:?}: half of two semitones up, and still rocking: {middle}");
        // Nobody rocks on an open string, but the wheel pulls it too.
        let mut b = Bench::new(kind, &[("play_vibrato", 1.0)]);
        b.player.pitch_bend(-1.0);
        b.on(28).seconds(0.6);
        assert!((0..20).all(|_| seen(b.seconds(0.01)).bend == -2.0), "{kind:?}");
        // On its way from one note to the other it is the fret that moves.
        let mut b = Bench::new(kind, &[("play_legato", 2.0)]);
        b.on(34).seconds(0.4).on(41);
        let way: Vec<_> = (0..30).map(|_| seen(b.seconds(0.005))).collect();
        assert!(way.iter().all(|s| s.bend == 0.0) && way.iter().any(|s| s.fret.fract() != 0.0), "{kind:?}: {way:?}");
    }
}
