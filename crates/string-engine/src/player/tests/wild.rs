//! Whatever anybody plays: nothing hangs, nothing breaks, and blocks do not matter.

use super::*;
use crate::params::{exposed, table};

/// A small generator for tests.
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) % n.max(1)
    }
    fn unit(&mut self) -> f32 {
        self.below(10_001) as f32 / 10_000.0
    }
}

fn random_patch(kind: Kind, rng: &mut Rng) -> Patch {
    let mut patch = Patch::init(kind);
    for &i in exposed(kind) {
        let spec = &table(kind)[i].spec;
        if rng.below(3) == 0 {
            patch.values[i] = spec.sanitize(spec.min + (spec.max - spec.min) * rng.unit());
        }
    }
    for g in &mut patch.grooves {
        g.grid = Grid::ALL[rng.below(4) as usize];
        g.len = 1 + rng.below(32) as u8;
        for step in &mut g.steps {
            *step = Step {
                on: rng.below(2) == 0,
                style: rng.below(12) as u8,
                velocity: rng.unit(),
                length: 0.05 + 5.0 * rng.unit() * rng.unit(),
                degree: Degree::ALL[rng.below(14) as usize],
                part: crate::patch::Part::ALL[rng.below(4) as usize],
                stroke: Stroke::ALL[rng.below(3) as usize],
                shift: rng.below(5) as i8 - 2,
                wah: rng.unit(),
            };
        }
    }
    patch
}

/// What can happen to a player, at a frame.
#[derive(Clone, Debug)]
enum Doing {
    On(u8, f32),
    /// The same, pointed at a string.
    OnString(u8, f32, u8),
    Off(u8),
    Choke(u8),
    Bend(f32),
    Wheel(f32),
    Press(f32),
    Values(Box<Values>),
    Song(Option<f64>, f64),
}

fn random_play(kind: Kind, rng: &mut Rng, patch: &Patch, count: usize) -> Vec<(u64, Doing)> {
    let mut at = 0;
    let mut down: Vec<u8> = Vec::new();
    let mut out = Vec::new();
    for _ in 0..count {
        at += [0, 1, 40, 300, 2_000, 9_000, 30_000][rng.below(7) as usize] * (1 + rng.below(3));
        let doing = match rng.below(20) {
            0..=8 => {
                let (low, high) = kind.range();
                let key = match rng.below(8) {
                    0 => kind.style_key() + rng.below(12) as u8,
                    1 | 2 => 84 + rng.below(12) as u8,
                    3 => rng.below(128) as u8,
                    _ => low + rng.below(u64::from(high - low + 1)) as u8,
                };
                down.push(key);
                Doing::On(key, rng.unit())
            }
            9..=14 if !down.is_empty() => Doing::Off(down.swap_remove(rng.below(down.len() as u64) as usize)),
            15 if !down.is_empty() => Doing::Choke(down.swap_remove(rng.below(down.len() as u64) as usize)),
            16 => Doing::Bend(rng.unit() * 2.0 - 1.0),
            17 => if rng.below(2) == 0 { Doing::Wheel(rng.unit()) } else { Doing::Press(rng.unit()) },
            18 => {
                let i = exposed(kind)[rng.below(exposed(kind).len() as u64) as usize];
                let spec = &table(kind)[i].spec;
                let mut values = patch.values;
                values[i] = spec.sanitize(spec.min + (spec.max - spec.min) * rng.unit());
                Doing::Values(Box::new(values))
            }
            19 => Doing::Song((rng.below(3) > 0).then(|| f64::from(rng.unit()) * 40.0 - 4.0), 40.0 + 160.0 * f64::from(rng.unit())),
            _ => continue,
        };
        out.push((at, doing));
    }
    // Everything comes up in the end, in any order. A key pressed twice comes up twice.
    while !down.is_empty() {
        at += rng.below(2_000);
        out.push((at, Doing::Off(down.swap_remove(rng.below(down.len() as u64) as usize))));
    }
    out
}

/// Most of the notes pointed at some string, or at one that is not there.
fn pointed(rng: &mut Rng, mut play: Vec<(u64, Doing)>) -> Vec<(u64, Doing)> {
    for (_, doing) in &mut play {
        if let Doing::On(key, velocity) = *doing {
            if rng.below(4) > 0 {
                *doing = Doing::OnString(key, velocity, rng.below(8) as u8);
            }
        }
    }
    play
}

fn perform(patch: &Patch, play: &[(u64, Doing)], mut block: impl FnMut() -> usize) -> Stage {
    let mut stage = Stage::new(patch);
    for (at, doing) in play {
        while stage.now < *at {
            stage.block = block();
            stage.until((stage.now + stage.block as u64).min(*at));
        }
        match doing {
            Doing::On(key, velocity) => stage.p.note_on(*key, *velocity),
            Doing::OnString(key, velocity, string) => stage.p.note_on_string(*key, *velocity, *string),
            Doing::Off(key) => stage.p.note_off(*key),
            Doing::Choke(key) => stage.p.choke(*key),
            Doing::Bend(v) => stage.p.pitch_bend(*v),
            Doing::Wheel(v) => stage.p.mod_wheel(*v),
            Doing::Press(v) => stage.p.pressure(*v),
            Doing::Values(v) => stage.p.set_values(v),
            Doing::Song(beat, bpm) => {
                stage.bpm = *bpm;
                stage.song = beat.map(|b| b - stage.now as f64 / RATE * bpm / 60.0);
            }
        }
    }
    stage
}

/// Runs `check`; if it fails, finds out how little of the playing it takes and says so.
fn survives(who: &str, patch: &Patch, play: &[(u64, Doing)], check: impl Fn(&Patch, &[(u64, Doing)])) {
    let fails = |play: &[(u64, Doing)]| {
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(patch, play)));
        run.err().map(|e| e.downcast_ref::<String>().cloned().unwrap_or_default())
    };
    let Some(mut why) = fails(play) else { return };
    let mut play = play.to_vec();
    let mut size = play.len() / 2;
    while size > 0 {
        let mut i = 0;
        while i < play.len() {
            let mut less = play.clone();
            less.drain(i..(i + size).min(less.len()));
            match fails(&less) {
                Some(w) => (why, play) = (w, less),
                None => i += size,
            }
        }
        size /= 2;
    }
    // Values as far as they are not those of a new instrument.
    let plain = Patch::init(patch.kind);
    let knobs = table(patch.kind).iter().zip(patch.values.iter().zip(&plain.values));
    let knobs: Vec<_> = knobs.filter(|(_, (a, b))| a != b).map(|(p, (a, _))| format!("{} {a}", p.key)).collect();
    for (_, doing) in &mut play {
        if matches!(doing, Doing::Values(_)) {
            println!("(values change too)");
        }
    }
    panic!("{who}: {why}\nshortest: {play:?}\nwith {knobs:?}");
}

fn ends_in_silence(patch: &Patch, play: &[(u64, Doing)]) {
    let mut stage = perform(patch, play, || 512);
    // What the shortening has left out may be the end of a note.
    stage.p.all_notes_off();
    for key in 0..128 {
        stage.off(key);
    }
    // Falls and dives take their time.
    stage.seconds(4.0).assert_silent("all keys up");
    let end = stage.out.len();
    stage.seconds(3.0);
    assert_eq!(stage.out.len(), end, "and stays silent");
}

fn keeps_no_block(patch: &Patch, play: &[(u64, Doing)]) {
    let one = perform(patch, play, || 4096);
    let mut sizes = Rng(play.len() as u64 + 1);
    let other = perform(patch, play, || 1 + sizes.below(300) as usize);
    for (i, (a, b)) in one.out.iter().zip(&other.out).enumerate() {
        assert_eq!(a, b, "movement {i}");
    }
    assert_eq!(one.out.len(), other.out.len());
}

/// As many different plays as asked for: more with WILD=20000 in the environment.
fn seeds(usual: u64) -> std::ops::RangeInclusive<u64> {
    1..=std::env::var("WILD").ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}

#[test]
fn whatever_is_played_ends_when_all_keys_are_up() {
    for kind in Kind::INSTRUMENTS {
        for seed in seeds(60) {
            let mut rng = Rng(seed * 7919);
            let patch = random_patch(kind, &mut rng);
            let mut play = random_play(kind, &mut rng, &patch, 150);
            if seed % 3 == 0 {
                play = pointed(&mut rng, play);
            }
            // Without help first: every key comes up by itself.
            survives(&format!("{kind:?} seed {seed}"), &patch, &play, |patch, play| {
                let mut stage = perform(patch, play, || 512);
                let up = |key: u8| play.iter().filter(|p| matches!(p.1, Doing::Off(k) | Doing::Choke(k) if k == key)).count();
                let down = |key: u8| play.iter().filter(|p| matches!(p.1, Doing::On(k, _) | Doing::OnString(k, ..) if k == key)).count();
                if (0..128).all(|key| up(key) == down(key)) {
                    stage.seconds(4.0).assert_silent("every key is up");
                }
                ends_in_silence(patch, play);
            });
        }
    }
}

#[test]
fn the_size_of_blocks_changes_nothing() {
    for kind in Kind::INSTRUMENTS {
        for seed in seeds(12) {
            let mut rng = Rng(seed * 104_729);
            let patch = random_patch(kind, &mut rng).with("groove_on", (seed % 2) as f32);
            let mut play = random_play(kind, &mut rng, &patch, 60);
            if seed % 3 == 0 {
                play = pointed(&mut rng, play);
            }
            survives(&format!("{kind:?} seed {seed}"), &patch, &play, keeps_no_block);
        }
    }
}

/// How many styles play notes: a knock on the wood, the last of Upright, leaves the strings alone.
fn notes_in(kind: Kind) -> u64 {
    if kind == Kind::Upright { 11 } else { 12 }
}

/// One hand on the keys of a line: what is down at the end, the newest last.
fn random_line(kind: Kind, rng: &mut Rng) -> Vec<(u64, Doing)> {
    let (low, high) = kind.range();
    let mut near = low + 6 + rng.below(u64::from(high - low - 12)) as u8;
    let (mut at, mut struck, mut down, mut out) = (0, 0, Vec::new(), Vec::new());
    for _ in 0..14 {
        at += [0, 40, 300, 2_000, 6_000, 12_000, 30_000][rng.below(7) as usize] * (1 + rng.below(3));
        if down.len() < 3 && rng.below(5) < 3 {
            near = (near + rng.below(11) as u8).saturating_sub(5).clamp(low, high);
            // Now and then a style key goes along.
            let style = rng.below(5) == 0;
            let key = if style { kind.style_key() + rng.below(notes_in(kind)) as u8 } else { near };
            if !down.contains(&key) {
                // Keys struck as one are one: only the lowest plays. These come one by one.
                at = at.max(struck + ms(13.0));
                struck = at;
                down.push(key);
                out.push((at, Doing::On(key, 0.3 + 0.6 * rng.unit())));
            }
        } else if !down.is_empty() {
            out.push((at, Doing::Off(down.remove(rng.below(down.len() as u64) as usize))));
        }
    }
    out
}

fn rings_as_held(patch: &Patch, play: &[(u64, Doing)]) {
    let kind = patch.kind;
    let mut held = Vec::new();
    for (_, doing) in play {
        match doing {
            Doing::On(key, _) | Doing::OnString(key, ..) if *key >= kind.range().0 => {
                held.retain(|k| k != key);
                held.push(*key);
            }
            Doing::Off(key) => held.retain(|k| k != key),
            _ => {}
        }
    }
    let mut stage = perform(patch, play, || 512);
    let rings = stage.seconds(0.8).sounding();
    // The octave of Roots, and the other end of the shake of Wacka.
    let too = match kind {
        Kind::Roots => 12,
        Kind::Wacka => 2,
        _ => 0,
    };
    let right = |key: &u8| held.last().is_some_and(|h| key == h || *key == h + too);
    assert!(rings.iter().all(right), "{held:?} are down, {rings:?} ring");
}

#[test]
fn a_line_ends_on_the_key_that_is_held() {
    for kind in Kind::INSTRUMENTS {
        for seed in seeds(150) {
            let mut rng = Rng(seed * 15_485_863);
            let mut patch = Patch::init(kind).with("play_right_keys", 0.0);
            if kind.is_guitar() {
                patch.set("chord_keys", 3.0);
            }
            patch.set("play_style", rng.below(notes_in(kind)) as f32);
            for key in ["play_legato", "play_neck", "play_slide"] {
                let spec = &table(kind)[crate::params::index_of(key).unwrap()].spec;
                patch.set(key, spec.sanitize(spec.min + (spec.max - spec.min) * rng.unit()));
            }
            let mut play = random_line(kind, &mut rng);
            if seed % 3 == 0 {
                play = pointed(&mut rng, play);
            }
            survives(&format!("{kind:?} seed {seed}"), &patch, &play, rings_as_held);
        }
    }
}

#[test]
fn the_same_playing_gives_the_same_movements_after_a_reset() {
    let kind = Kind::Wacka;
    let mut rng = Rng(99);
    let patch = random_patch(kind, &mut rng).with("play_human", 1.0).with("groove_vary", 1.0).with("groove_on", 1.0);
    let once = |p: &mut Stage| {
        let from = p.now;
        p.out.clear();
        p.chord(&[57, 60, 64]).seconds(1.0).let_go(&[57, 60, 64]).seconds(3.0);
        p.out.iter().map(|(t, a)| (t - from, *a)).collect::<Vec<_>>()
    };
    let mut p = Stage::new(&patch);
    let first = once(&mut p);
    p.p.reset();
    assert_eq!(once(&mut p), first);
}

#[test]
fn nonsense_from_outside_is_harmless() {
    for kind in Kind::INSTRUMENTS {
        for rate in [0.0, f64::NAN, 1.0, 44_100.0, 1e12] {
            let mut p = Player::new(kind, rate);
            p.set_values(&[f32::NAN; crate::params::PARAMS]);
            p.transport(f64::NAN, Some(f64::INFINITY));
            for key in 0..=255 {
                p.note_on(key, f32::NAN);
            }
            p.pitch_bend(f32::NAN);
            p.mod_wheel(f32::INFINITY);
            p.pressure(-5.0);
            p.advance(0, |_, _| panic!("no frames, no movements"));
            for beat in [-1e300, -3.0, 1e18, 5.0] {
                p.transport(1e-9, Some(beat));
                p.advance(4096, |_, _| {});
            }
            for key in 0..=255 {
                p.note_off(key);
            }
            p.all_off();
            p.advance(1, |_, _| {});
        }
    }
}
