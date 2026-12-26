//! The factory patches, one file per instrument, built from [`Patch::named`] with what is below.
//!
//! ```ignore
//! Patch::named(Kind::Roots, "Steppers", "Dub")
//!     .all(&[("hand_mute", 0.2), ("amp_drive", 0.4)])
//!     .unit("tape", &[("drive", 0.5)])
//!     .pick("tape_speed", "7.5 ips")
//!     .plays(0, "Steppers", Grid::Sixteenth, "finger*90 . . finger:fifth*75 | . . mute:third=2 .")
//! ```
//!
//! Every sound is written once and built in every take of its instrument ([`crate::takes`]). What differs between
//! them is mostly said where the instrument starts; words that only one take of a sound needs stand in `only`, and
//! `loud` has a volume for each take, in their order:
//!
//! ```ignore
//! preset("Dry Cut", "Reggae").all(&[("hand_length", 48.0)]).only("worn", |p| p.with("amp_treble", 0.7)).loud([1.5, 2.0])
//! ```
//!
//! What patterns are written in is said at [`pattern`]. `cargo run --release -p string-engine
//! --example instrument-render -- <directory> groove` plays the first patterns of each instrument,
//! and `--example instrument-probe` measures.

mod dubwise;
mod offbeat;
mod roots;
mod upright;
mod wacka;

use crate::kind::Kind;
use crate::patch::{Degree, Grid, Groove, Part, Patch, Step, Stroke, STEPS};
use std::sync::LazyLock;

/// The factory sounds of an instrument in its first take, the starting point first. Built on first use, not for
/// the audio thread.
pub fn factory_patches(kind: Kind) -> &'static [Patch] {
    &factory_takes(kind)[0]
}

/// The factory sounds in all takes of the instrument: the same ones at the same places.
pub fn factory_takes(kind: Kind) -> &'static [Vec<Patch>] {
    static PATCHES: LazyLock<[Vec<Vec<Patch>>; Kind::ALL.len()]> = LazyLock::new(|| {
        Kind::ALL.map(|kind| (0..kind.takes().len().max(1)).map(|take| written(kind, take)).collect())
    });
    &PATCHES[kind as usize]
}

/// A sentence about a factory sound, by its place in [`factory_patches`]; "" if there is none: so far only the
/// sounds of the effect have one.
pub fn about(kind: Kind, index: usize) -> &'static str {
    let desk = index.checked_sub(1).filter(|_| kind.is_effect()).and_then(|i| crate::rigs::desks::desks().get(i));
    desk.map_or("", |d| d.about)
}

fn written(kind: Kind, take: usize) -> Vec<Patch> {
    let all = match kind {
        Kind::Upright => upright::all(take),
        Kind::Offbeat => offbeat::all(take),
        Kind::Wacka => wacka::all(take),
        Kind::Roots => roots::all(take),
        Kind::Dubwise => dubwise::all(),
    };
    std::iter::once(Patch::recorded(kind, take, "Init", "Init")).chain(all).collect()
}

/// Shorthand. All of it panics on names that do not exist: a test builds every patch.
impl Patch {
    /// Plain values by key.
    fn all(self, values: &[(&str, f32)]) -> Self {
        values.iter().fold(self, |p, (key, v)| p.with(key, *v))
    }
    /// Turns a block on and sets some of its values by the second half of their keys.
    fn unit(self, block: &str, values: &[(&str, f32)]) -> Self {
        values.iter().fold(self.on(&[block]), |p, (key, v)| p.with(&format!("{block}_{key}"), *v))
    }
    /// What only one take has, by its key.
    fn only(self, take: &str, more: impl FnOnce(Self) -> Self) -> Self {
        let place = self.kind.take_named(take).unwrap_or_else(|| panic!("{:?} has no take {take:?}", self.kind));
        if usize::from(self.take) == place { more(self) } else { self }
    }
    /// The volume of each take.
    fn loud<const TAKES: usize>(self, volumes: [f32; TAKES]) -> Self {
        assert_eq!(TAKES, self.kind.takes().len(), "{} needs a volume for each take", self.name);
        let volume = volumes[usize::from(self.take)];
        self.with("master_volume", volume)
    }
    /// Puts a [`pattern`] in a slot, from 0.
    fn plays(self, slot: usize, name: &str, grid: Grid, steps: &str) -> Self {
        let groove = pattern(self.kind, name, grid, steps);
        self.groove(slot, groove)
    }
}

/// Reads a pattern: one word a step, up to 32 of them. `|` only parts bars for the eye. `.` is a
/// step on which nothing is struck. All others begin with the key of a style ("finger", "chop"; see
/// `kind.rs`), followed by any of these in any order:
///
/// * `:third`, `:walk` .. which note, by the key of a [`Degree`]; on guitars a single note then.
///   `:high`, `:low`: a part of the chord.
/// * `>` the hand goes down, `<` it goes up.
/// * `*85` velocity in percent. `=1.8` length in steps.
/// * `+1`, `-2` semitones on top.
/// * `%70` where the wah pedal goes, in percent, if the foot follows the groove. Also after a `.`.
///
/// # Panics
/// If there is anything in it that does not mean anything.
pub fn pattern(kind: Kind, name: &str, grid: Grid, text: &str) -> Groove {
    let words: Vec<&str> = text.split_whitespace().filter(|w| *w != "|").collect();
    assert!((1..=STEPS).contains(&words.len()), "{name:?} has {} steps", words.len());
    let mut groove = Groove::empty();
    (groove.grid, groove.len) = (grid, words.len() as u8);
    groove.set_name(name);
    for (step, word) in groove.steps.iter_mut().zip(&words) {
        *step = read(kind, word).unwrap_or_else(|| panic!("{name:?}: what is {word:?}?"));
    }
    groove
}

fn read(kind: Kind, word: &str) -> Option<Step> {
    let mark = |c: char| ":><*=+-%".contains(c);
    let end = word.find(mark).unwrap_or(word.len());
    let (style, mut rest) = word.split_at(end);
    let mut step = Step::OFF;
    if style != "." {
        step.on = true;
        step.style = kind.style_named(style)? as u8;
    }
    while let Some(sign) = rest.chars().next() {
        let end = rest[1..].find(mark).map_or(rest.len(), |i| i + 1);
        let what = &rest[1..end];
        rest = &rest[end..];
        let number = || what.parse::<f32>().ok().filter(|v| *v >= 0.0);
        match sign {
            ':' => match Part::ALL.iter().find(|p| **p != Part::Note && p.key() == what) {
                Some(part) => step.part = *part,
                None => {
                    step.degree = *Degree::ALL.iter().find(|d| d.key() == what)?;
                    step.part = if kind.is_guitar() { Part::Note } else { Part::All };
                }
            },
            '>' | '<' if !what.is_empty() => return None,
            '>' => step.stroke = Stroke::Down,
            '<' => step.stroke = Stroke::Up,
            '*' => step.velocity = number().filter(|v| *v <= 100.0)? / 100.0,
            '=' => step.length = number()?,
            '+' => step.shift = number()? as i8,
            '-' => step.shift = -(number()? as i8),
            _ => step.wah = number().filter(|v| *v <= 100.0)? / 100.0,
        }
    }
    Some(step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_says_what_is_played() {
        let g = pattern(Kind::Roots, "Two bars", Grid::Eighth, "finger:fifth*80=1.7 . | mute:low_seventh-1 .%25");
        assert_eq!((g.name(), g.grid, g.len), ("Two bars", Grid::Eighth, 4));
        let want = Step { on: true, style: 0, velocity: 0.8, length: 1.7, degree: Degree::Fifth, ..Step::OFF };
        assert_eq!(g.steps[0], want);
        assert_eq!((g.steps[1].on, g.steps[2].style, g.steps[2].shift, g.steps[2].degree), (false, 2, -1, Degree::LowSeventh));
        assert_eq!((g.steps[3].on, g.steps[3].wah), (false, 0.25));
        let g = pattern(Kind::Wacka, "", Grid::Sixteenth, "stab<:high*90%100 line:octave scratch>");
        assert_eq!((g.steps[0].part, g.steps[0].stroke, g.steps[0].wah), (Part::High, Stroke::Up, 1.0));
        assert_eq!((g.steps[1].part, g.steps[1].degree), (Part::Note, Degree::Octave));
        assert_eq!((g.steps[2].part, g.steps[2].stroke), (Part::All, Stroke::Down));
    }

    #[test]
    fn nonsense_is_not_read() {
        for word in ["fingr", "finger:eleventh", "finger*loud", "finger*120", "finger>2", "finger=", "finger+-1", "*80", "finger%-3"] {
            assert_eq!(read(Kind::Roots, word), None, "{word}");
        }
    }

    #[test]
    fn a_sound_has_the_same_name_place_and_patterns_in_every_take() {
        for kind in Kind::INSTRUMENTS {
            let takes = factory_takes(kind);
            assert_eq!(takes.len(), kind.takes().len());
            for (i, take) in takes.iter().enumerate() {
                assert_eq!(take.len(), takes[0].len());
                for (p, first) in take.iter().zip(&takes[0]) {
                    assert_eq!((usize::from(p.take), p.origin.as_str()), (i, p.name.as_str()));
                    assert_eq!((&p.name, &p.category), (&first.name, &first.category));
                    assert_eq!(p.grooves, first.grooves, "{kind:?} {}", p.name);
                }
            }
        }
    }

    #[test]
    fn every_patch_is_clean_and_has_a_name_of_its_own() {
        for kind in Kind::ALL {
            let patches = factory_patches(kind);
            assert_eq!(patches[0], Patch::init(kind));
            for (i, p) in patches.iter().enumerate() {
                assert!(p.kind == kind && !p.name.is_empty() && !p.category.is_empty());
                assert!(patches[..i].iter().all(|q| q.name != p.name), "{kind:?} {} is there twice", p.name);
                assert!(p.grooves.iter().all(|g| *g == g.sanitized()), "{kind:?} {}", p.name);
            }
        }
    }
}
