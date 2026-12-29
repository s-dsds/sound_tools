//! What the window draws of a sound before anybody plays it: how a note goes, how loud a touch is,
//! when the strings of a strum are struck. All of it comes from the player and the strings
//! themselves, so the pictures cannot say anything else than the sound. Not for the audio thread.

use crate::kind::{Kind, MAX_STRINGS};
use crate::params::{self, Values, PLAY};
use crate::player::gesture::direction;
use crate::player::hands::{across, on_the_way};
use crate::player::settings::{KeyMode, Settings, USUAL};
use crate::player::styles::{Grip, Length, Manner, Means};
use crate::player::{Action, Player};
use crate::rig::STEP;
use crate::voices::{is_hollow, pickup, Setup, Voices};
use dsp_kit::filter::{Svf, SvfCoefs};

mod low;
pub use crate::player::hands::{BEND, PUSHES};
pub use low::{weight, BoxView, WeightView};

/// Points of a [`NoteShape`].
pub const POINTS: usize = 64;
/// Nothing is drawn below this, in dB.
pub const FLOOR: f32 = -60.0;

/// How one note goes, in even steps of time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteShape {
    /// How long all of it is.
    pub seconds: f32,
    /// When the hand starts to end it: Chop Length for short styles, else the key that comes up.
    pub ends: f32,
    /// Loudness of its lows and of its highs, in dB under the loudest moment of the two; [`FLOOR`]
    /// at the least.
    pub lows: [f32; POINTS],
    pub highs: [f32; POINTS],
}

/// What a touch is worth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchView {
    /// What it plays, index into `Kind::styles`.
    pub style: u8,
    /// About how loud, in dB against a usual touch.
    pub db: f32,
}

/// Pull and brightness together: so much more is heard than is pulled, in dB per dB.
const HEARD: f32 = 1.1;
/// About how much quieter than a note of the same pull a dead one is, in dB.
const DEAD: [f32; Kind::INSTRUMENTS.len()] = [-8.5, -5.5, -9.0, -18.0];

/// How loud a key of this velocity is, and in which style it is played.
pub fn touch(kind: Kind, values: &Values, velocity: f32) -> TouchView {
    let s = Settings::new(kind, values);
    let pull = |style: u8, velocity: f32| {
        let m = s.manner(kind, style);
        let dead = if matches!(m.grip, Grip::Dead(_)) { DEAD[kind as usize] } else { 0.0 };
        let strength = (s.strength(s.dig, s.level_of(m, velocity)) * m.strength).clamp(0.02, 1.0);
        HEARD * 20.0 * strength.log10() + dead
    };
    let velocity = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { USUAL };
    let style = if s.touch { s.touched(kind, s.style, velocity) } else { s.style };
    TouchView { style, db: pull(style, velocity) - pull(s.style, USUAL) }
}

/// When the strings of the set are struck by the first stroke of the style that is set, in seconds
/// after the first of them; None: not in the set. On a bass there is nothing to strum.
pub fn strum(kind: Kind, values: &Values, velocity: f32) -> [Option<f32>; MAX_STRINGS] {
    let mut out = [None; MAX_STRINGS];
    if kind.is_guitar() {
        let s = Settings::new(kind, values);
        let m = s.manner(kind, s.style);
        let up = match m.stroke {
            crate::patch::Stroke::Down => false,
            crate::patch::Stroke::Up => true,
            crate::patch::Stroke::Auto => direction(&s, true, false),
        };
        let (first, last) = s.strings;
        let n = last - first;
        let whole = across(kind, &s, m, n, s.level_of(m, velocity));
        for i in 0..n {
            let u = i as f64 / (n - 1).max(1) as f64;
            out[if up { last - 1 - i } else { first + i }] = Some(whole * on_the_way(u) as f32);
        }
    }
    out
}

/// One coil of a pickup.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoilView {
    /// The middle of it, in metres from the bridge.
    pub place: f32,
    /// How much of the string it hears, in metres.
    pub width: f32,
    /// How loud it is, against the others of this instrument.
    pub gain: f32,
}

/// The coils that hear the strings with this entry of `Kind::pickup_names`, the one farther from the bridge
/// first unless they share a case. None: it has only one, or none under the strings, as the double bass.
/// Up the neck, where little of a string is left, they come along towards the bridge; that is not in here.
pub fn coils(kind: Kind, select: usize) -> [Option<CoilView>; 2] {
    if kind == Kind::Upright || select >= kind.pickup_names().len() {
        return [None; 2];
    }
    let view = |c: string_model::Coil| CoilView { place: c.place as f32, width: c.width as f32, gain: c.gain as f32 };
    pickup(kind, select, 0.5, 0.5, 0.0).coils.map(|c| Some(view(c)).filter(|c| c.gain > 0.0))
}

/// An instrument of its own to try sounds on. Building one takes a while: keep it.
pub struct Look {
    kind: Kind,
    player: Player,
    voices: Voices,
}

/// Enough for the picture, and half the work.
const RATE: f64 = 24_000.0;
/// A key held for this long shows how a long note goes.
const HELD: f32 = 0.9;
/// Longest picture, in seconds.
const LONGEST: f32 = 2.0;

impl Look {
    pub fn new(kind: Kind) -> Self {
        let values = params::defaults(kind);
        Self { kind, player: Player::new(kind, RATE), voices: Voices::new(kind, RATE, &Setup::new(kind, &values)) }
    }

    /// How a note of the style that is set goes, struck as usual: the strings alone, without a rig.
    pub fn note(&mut self, values: &Values) -> NoteShape {
        // By nobody in particular, or the picture would tremble while a knob is turned.
        let mut values = *values;
        for (offset, value) in [(params::play::HUMAN, 0.0), (params::play::RIGHT_KEYS, 0.0)] {
            values[PLAY.at(offset)] = value;
        }
        values[params::GROOVE.at(params::groove::ON)] = 0.0;
        let s = Settings::new(self.kind, &values);
        let m = s.manner(self.kind, s.style);
        let (ends, tail) = self.plan(&s, m);
        let seconds = (ends + tail).min(LONGEST);

        self.player.set_values(&values);
        self.player.reset();
        // The first one takes the strings of the last picture to rest; from rest they are as new.
        self.voices.reset();
        self.voices.set(&Setup::new(self.kind, &values));
        self.voices.reset();
        self.voices.act(&Action::Bend { semitones: 0.0 });
        let chord = self.kind.is_guitar() && s.keys == KeyMode::AsPlayed;
        let keys: &[u8] = if chord { &[57, 60, 64] } else if self.kind.is_guitar() { &[57] } else { &[33] };
        keys.iter().for_each(|k| self.player.note_on(*k, USUAL));

        let (low, high) = if self.kind.is_guitar() { (700.0, 2000.0) } else { (250.0, 700.0) };
        let coefs = [low, high].map(|hz| SvfCoefs::new(hz, 0.707, RATE));
        let mut filters = [Svf::default(); 2];
        let frames = (f64::from(seconds) * RATE) as usize;
        let up = (f64::from(ends) * RATE) as usize;
        let mut sums = [[0.0f32; POINTS]; 2];
        let mut held = true;
        for step in 0..frames.div_ceil(STEP) {
            let at = step * STEP;
            if held && at >= up {
                keys.iter().for_each(|k| self.player.note_off(*k));
                held = false;
            }
            let (player, voices) = (&mut self.player, &mut self.voices);
            voices.begin(0.0, true);
            player.advance(STEP, |at, action| {
                voices.run(at);
                voices.act(&action);
            });
            let cable = voices.end(0.0, false).cable;
            for (i, x) in cable.iter().enumerate().filter(|(i, _)| at + i < frames) {
                let point = (at + i) * POINTS / frames;
                sums[0][point] += filters[0].tick(&coefs[0], *x).low.powi(2);
                sums[1][point] += filters[1].tick(&coefs[1], *x).high.powi(2);
            }
        }
        let most = sums.iter().flatten().fold(1e-12f32, |m, x| m.max(*x));
        let [lows, highs] = sums.map(|band| band.map(|x| (10.0 * (x / most).max(1e-9).log10()).max(FLOOR)));
        NoteShape { seconds, ends, lows, highs }
    }

    /// When the hand ends the note, and how long it takes to be gone.
    fn plan(&self, s: &Settings, m: &Manner) -> (f32, f32) {
        match (m.length, m.grip, m.means) {
            (_, Grip::Dead(seconds), _) => (seconds, 2.0 * seconds + 0.04),
            (.., Means::Knock) => (0.1, 0.3),
            (Length::Chop(times), ..) => ((s.chop * times).min(0.75 * LONGEST), (0.5 * s.chop).clamp(0.08, 0.3)),
            _ => (HELD, (1.3 * s.release).clamp(0.1, LONGEST - HELD)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::Patch;

    fn patch(kind: Kind, style: &str) -> Patch {
        Patch::init(kind).with("play_style", kind.style_named(style).unwrap() as f32)
    }
    /// When a line has fallen by so many dB from its highest point for good, in seconds.
    fn falls(shape: &NoteShape, line: &[f32], by: f32) -> f32 {
        let most = line.iter().fold(FLOOR, |m, x| m.max(*x));
        let last = line.iter().rposition(|x| *x > most - by).unwrap_or(0);
        (last + 1) as f32 / POINTS as f32 * shape.seconds
    }

    #[test]
    fn the_shape_of_a_note_follows_its_knobs() {
        for (kind, style) in [(Kind::Offbeat, "chop"), (Kind::Wacka, "stab")] {
            let mut look = Look::new(kind);
            for length in [60.0, 120.0, 250.0] {
                let shape = look.note(&patch(kind, style).with("hand_length", length).values);
                assert!((shape.ends - 0.001 * length).abs() < 1e-3, "{kind:?}: {}", shape.ends);
                let gone = falls(&shape, &shape.lows, 20.0);
                assert!(gone > shape.ends && gone < shape.ends + 0.09, "{kind:?} {length}: gone at {gone}");
                assert!(falls(&shape, &shape.highs, 20.0) <= gone, "{kind:?}: the highs go first");
            }
        }
        let mut look = Look::new(Kind::Roots);
        let mut last = 0.0;
        for release in [40.0, 200.0, 700.0] {
            let shape = look.note(&patch(Kind::Roots, "finger").with("hand_release", release).values);
            let gone = falls(&shape, &shape.lows, 25.0);
            assert!(gone > last && gone > shape.ends, "{release}: {gone}");
            last = gone;
        }
    }

    #[test]
    fn a_picture_is_the_same_every_time_whatever_was_drawn_before() {
        for kind in Kind::INSTRUMENTS {
            let mut look = Look::new(kind);
            // A usual note, a dead one, and one that slides or hammers.
            for style in [0, crate::player::styles::ghost(kind) as usize, 8].map(|i| &kind.styles()[i]) {
                let values = patch(kind, style.key).values;
                let first = look.note(&values);
                look.note(&patch(kind, kind.styles()[1].key).with("hand_release", 1500.0).values);
                assert_eq!(first, look.note(&values), "{kind:?} {}", style.key);
                assert!(first.lows.iter().chain(&first.highs).all(|x| (FLOOR..=0.0).contains(x)), "{kind:?} {}", style.key);
                assert!(first.seconds > 0.05 && first.ends < first.seconds, "{kind:?} {}", style.key);
            }
        }
    }

    #[test]
    fn a_strum_is_drawn_as_it_is_played() {
        for kind in [Kind::Offbeat, Kind::Wacka] {
            for direction in [2.0, 3.0] {
                let values = [("chord_direction", direction), ("chord_strings", 4.0), ("play_human", 0.0), ("play_neck", 0.0)];
                let patch = values.iter().fold(patch(kind, "strum"), |p, (key, v)| p.with(key, *v));
                let drawn = strum(kind, &patch.values, 0.7);
                assert_eq!(drawn.iter().flatten().count(), 6);
                let mut player = Player::new(kind, 48_000.0);
                player.set_values(&patch.values);
                [40, 47, 52, 56, 59, 64].iter().for_each(|k| player.note_on(*k, 0.7));
                player.advance(24_000, |_, _| {});
                let mut t = crate::Telemetry::default();
                player.show(&mut t);
                for (s, (a, b)) in drawn.iter().zip(&t.strum).enumerate() {
                    // An upstroke may leave the lowest strings alone.
                    let Some(b) = b else { continue };
                    assert!((a.unwrap() - b).abs() < 0.001, "{kind:?} {direction} string {s}: {drawn:?} {:?}", t.strum);
                }
            }
        }
        assert_eq!(strum(Kind::Roots, &Patch::init(Kind::Roots).values, 0.7), [None; MAX_STRINGS]);
    }

    #[test]
    fn a_harder_touch_is_louder_and_changes_style_at_the_borders() {
        for kind in Kind::INSTRUMENTS {
            let values = Patch::init(kind).with("play_soft", 0.3).values;
            let ghost = crate::player::styles::ghost(kind);
            let views: Vec<_> = (0..=100).map(|v| touch(kind, &values, v as f32 / 100.0)).collect();
            assert!(views.windows(2).all(|w| w[1].db >= w[0].db || w[0].style != w[1].style), "{kind:?}: {views:?}");
            assert!(views.iter().enumerate().all(|(v, t)| (t.style == ghost) == (v < 30)), "{kind:?}: {views:?}");
            assert_eq!(touch(kind, &values, USUAL).db, 0.0);
            assert!(touch(kind, &values, f32::NAN).db.is_finite());
        }
    }

    #[test]
    fn every_pickup_of_the_list_has_its_coils_and_nothing_else_has_any() {
        for kind in Kind::INSTRUMENTS {
            for select in 0..kind.pickup_names().len() {
                let coils = coils(kind, select);
                assert_eq!(coils[0].is_some(), kind != Kind::Upright, "{kind:?} {select}");
                // Where the name has two, there are two; a humbucker is two in one case.
                let name = kind.pickup_names()[select];
                assert_eq!(coils[1].is_some(), name.contains('+') || name == "Humbucker", "{kind:?} {name}");
                for c in coils.iter().flatten() {
                    let half = 0.5 * kind.scale_length() as f32;
                    assert!(c.place > 0.02 && c.place < half && c.width > 0.0 && c.gain > 0.0, "{kind:?} {name}: {c:?}");
                }
            }
            for select in [kind.pickup_names().len(), usize::MAX] {
                assert_eq!(super::coils(kind, select), [None; 2]);
            }
        }
    }

    #[test]
    #[ignore = "measures; run it in release"]
    fn what_a_picture_costs() {
        for kind in Kind::INSTRUMENTS {
            let start = std::time::Instant::now();
            let mut look = Look::new(kind);
            let new = start.elapsed();
            let values = Patch::init(kind).values;
            let start = std::time::Instant::now();
            (0..20).for_each(|_| _ = look.note(&values));
            let note = start.elapsed() / 20;
            // Against a second of one key in the whole engine, as clocks differ and move.
            let patch = Patch::init(kind);
            let key = crate::RenderNote { beat: 0.0, beats: 2.0, key: kind.tuning()[1], velocity: 0.78 };
            let start = std::time::Instant::now();
            (0..5).for_each(|_| _ = std::hint::black_box(crate::render(&patch, 48_000.0, &[key], 120.0, 1.0)));
            let second = start.elapsed() / 5;
            println!("{kind:?}: new {new:?}, a note {note:?}, {:.2} of a second of playing", note.as_secs_f64() / second.as_secs_f64());
        }
    }
}
