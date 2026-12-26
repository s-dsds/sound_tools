//! A complete sound: parameter values, the rig, and the patterns the player knows.
//!
//! A [`Patch`] is what presets, saved projects, undo and the editor work with. The audio thread
//! gets the parameter values, the rig and the patterns separately; [`Grooves`] and [`Rig`] are plain
//! data of fixed size, so they can be copied to the audio thread without allocating.

use crate::kind::{Kind, STYLES};
use crate::params::{self, Values, PLAY};
use crate::rig::words::{self, Hold, Words};
use crate::rig::{Board, Name, Rig};

/// Patterns in a patch.
pub const GROOVES: usize = params::groove::SLOTS.len();
/// Most steps in a pattern.
pub const STEPS: usize = 32;

/// How long a step is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grid {
    Eighth,
    EighthTriplet,
    #[default]
    Sixteenth,
    SixteenthTriplet,
}

impl Grid {
    pub const ALL: [Grid; 4] = [Grid::Eighth, Grid::EighthTriplet, Grid::Sixteenth, Grid::SixteenthTriplet];
    /// Shown, and stable for files.
    pub const fn name(self) -> &'static str {
        ["1/8", "1/8T", "1/16", "1/16T"][self as usize]
    }
    pub const fn beats(self) -> f64 {
        [0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0][self as usize]
    }
}

/// Which note of the chord a step plays: always on basses, on guitars when it plays
/// [`Part::Note`]. Notes the chord does not have are taken from the scale that fits it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Degree {
    #[default]
    Root,
    Second,
    Third,
    Fourth,
    Fifth,
    Sixth,
    Seventh,
    Octave,
    /// The third above the octave.
    Tenth,
    /// The fifth below the root.
    LowFifth,
    /// The seventh below the root.
    LowSeventh,
    /// Half a step under the root, on the way to it.
    Below,
    /// Half a step over it.
    Above,
    /// The player walks: chord notes on the strong beats, steps between them, and a half step
    /// into the next chord. The same place in the song always walks the same way.
    Walk,
}

impl Degree {
    pub const ALL: [Degree; 14] = {
        use Degree::*;
        [Root, Second, Third, Fourth, Fifth, Sixth, Seventh, Octave, Tenth, LowFifth, LowSeventh, Below, Above, Walk]
    };
    pub const fn name(self) -> &'static str {
        ["1", "2", "3", "4", "5", "6", "7", "8", "10", "Low 5", "Low 7", "Below", "Above", "Walk"][self as usize]
    }
    /// Stable, for files.
    pub const fn key(self) -> &'static str {
        [
            "root", "second", "third", "fourth", "fifth", "sixth", "seventh", "octave", "tenth", "low_fifth", "low_seventh", "below",
            "above", "walk",
        ][self as usize]
    }
}

/// Which strings of the chord a step of a guitar strikes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    All,
    /// The upper half of the chord.
    High,
    /// The lower half.
    Low,
    /// A single note: see [`Step::degree`].
    Note,
}

impl Part {
    pub const ALL: [Part; 4] = [Part::All, Part::High, Part::Low, Part::Note];
    pub const fn name(self) -> &'static str {
        ["All", "High", "Low", "Note"][self as usize]
    }
    pub const fn key(self) -> &'static str {
        ["all", "high", "low", "note"][self as usize]
    }
}

/// Which way the hand moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stroke {
    /// As the Direction parameter says.
    #[default]
    Auto,
    Down,
    Up,
}

impl Stroke {
    pub const ALL: [Stroke; 3] = [Stroke::Auto, Stroke::Down, Stroke::Up];
    pub const fn name(self) -> &'static str {
        ["Auto", "Down", "Up"][self as usize]
    }
    pub const fn key(self) -> &'static str {
        ["auto", "down", "up"][self as usize]
    }
}

/// One step of a pattern.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub on: bool,
    /// Index into [`Kind::styles`].
    pub style: u8,
    /// 0..=1.
    pub velocity: f32,
    /// In steps, [`Step::SHORTEST`]..=[`Step::LONGEST`]; the next note ends it anyway.
    pub length: f32,
    pub degree: Degree,
    pub part: Part,
    pub stroke: Stroke,
    /// Semitones on top, -12..=12: chromatic slides, passing chords.
    pub shift: i8,
    /// Where the wah pedal goes, 0..=1, when its motion is Groove. Also read on steps that are off.
    pub wah: f32,
}

impl Step {
    pub const SHORTEST: f32 = 0.05;
    pub const LONGEST: f32 = 16.0;
    pub const OFF: Step = Step {
        on: false,
        style: 0,
        velocity: 0.8,
        length: 0.9,
        degree: Degree::Root,
        part: Part::All,
        stroke: Stroke::Auto,
        shift: 0,
        wah: 0.5,
    };
    /// Everything in range, nothing broken.
    pub fn sanitized(mut self) -> Self {
        let within = |v: f32, lo: f32, hi: f32, or: f32| if v.is_finite() { v.clamp(lo, hi) } else { or };
        self.style = self.style.min(STYLES as u8 - 1);
        self.velocity = within(self.velocity, 0.0, 1.0, Self::OFF.velocity);
        self.length = within(self.length, Self::SHORTEST, Self::LONGEST, Self::OFF.length);
        self.shift = self.shift.clamp(-12, 12);
        self.wah = within(self.wah, 0.0, 1.0, Self::OFF.wah);
        self
    }
}

/// Longest name of a pattern, in bytes.
pub const NAME: usize = 24;

/// A pattern: the first `len` of `steps`, over and over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Groove {
    name: [u8; NAME],
    pub grid: Grid,
    /// 1..=[`STEPS`].
    pub len: u8,
    pub steps: [Step; STEPS],
}

impl Groove {
    pub const fn empty() -> Self {
        Self { name: [0; NAME], grid: Grid::Sixteenth, len: 16, steps: [Step::OFF; STEPS] }
    }
    pub fn name(&self) -> &str {
        let end = self.name.iter().position(|b| *b == 0).unwrap_or(NAME);
        std::str::from_utf8(&self.name[..end]).unwrap_or("")
    }
    /// Names too long are cut between characters.
    pub fn set_name(&mut self, name: &str) {
        self.name = [0; NAME];
        let mut end = 0;
        for c in name.chars().filter(|c| !c.is_control()) {
            if end + c.len_utf8() > NAME {
                break;
            }
            c.encode_utf8(&mut self.name[end..]);
            end += c.len_utf8();
        }
    }
    /// The steps that play.
    pub fn active(&self) -> &[Step] {
        &self.steps[..(self.len as usize).clamp(1, STEPS)]
    }
    pub fn sanitized(mut self) -> Self {
        self.len = self.len.clamp(1, STEPS as u8);
        self.steps = self.steps.map(Step::sanitized);
        self
    }
    pub fn is_empty(&self) -> bool {
        !self.active().iter().any(|s| s.on)
    }
}

/// All patterns of a patch.
pub type Grooves = [Groove; GROOVES];

/// Place in `params::play::TARGETS` of what the rig says.
const RIG: f32 = (params::play::TARGETS.len() - 1) as f32;

#[derive(Clone, Debug)]
pub struct Patch {
    pub kind: Kind,
    pub name: String,
    pub category: String,
    /// Also the switches and knobs of the boxes in the rig.
    pub values: Values,
    pub rig: Rig,
    pub grooves: Grooves,
    /// Which of [`Kind::takes`] it is. Files keep its key.
    pub take: u8,
    /// The factory sound it came from. It survives edits and saving under another name; empty: nobody knows.
    pub origin: Name,
    /// What has been said to its rig so far, and the rig that came of it: see [`Patch::set`].
    words: Option<Box<(Words, Board)>>,
}

impl PartialEq for Patch {
    /// How it was made does not matter.
    fn eq(&self, other: &Self) -> bool {
        (self.kind, &self.name, &self.category, &self.rig) == (other.kind, &other.name, &other.category, &other.rig)
            && (self.take, self.origin) == (other.take, other.origin)
            && self.values == other.values
            && self.grooves == other.grooves
    }
}

impl Patch {
    /// The starting point of a new sound: the instrument as it leaves the workshop.
    pub fn init(kind: Kind) -> Self {
        Self::recorded(kind, 0, "Init", "Init")
    }
    /// An init patch with a name, for building presets.
    pub fn named(kind: Kind, name: &str, category: &str) -> Self {
        Self::recorded(kind, 0, name, category)
    }
    /// The same in one of the takes of the instrument: see [`crate::takes`].
    pub fn recorded(kind: Kind, take: usize, name: &str, category: &str) -> Self {
        let words = Words::new(kind, take);
        let board = words::start(kind, take);
        Self {
            kind,
            name: name.into(),
            category: category.into(),
            values: params::starting(kind, take),
            rig: board.rig,
            grooves: [Groove::empty(); GROOVES],
            take: take as u8,
            origin: Name::new(name),
            words: (!kind.is_effect()).then(|| Box::new((words, board))),
        }
    }

    /// The rig with its knobs.
    pub fn board(&self) -> Board {
        Board { rig: self.rig, knobs: params::knobs(&self.values) }
    }

    /// Another rig, with its knobs. All else stays.
    pub fn set_board(&mut self, board: &Board) {
        let board = board.sanitized();
        self.rig = board.rig;
        params::set_knobs(&mut self.values, &board.knobs);
        self.words = None;
    }

    /// [`Patch::set_board`] with a rig out of [`crate::rigs`].
    ///
    /// # Panics
    /// If there is none of this name.
    pub fn rigged(mut self, name: &str) -> Self {
        let preset = crate::rigs::named(name).unwrap_or_else(|| panic!("no rig {name:?}"));
        self.set_board(&preset.board);
        self
    }

    /// Sets a parameter by key ("hand_place") to a plain value; it is brought in range.
    ///
    /// Or it says a word to the rig ("amp_drive"): see [`words`]. As long as nothing else has been done to
    /// it, that is the rig of the instrument with all that has been said so far. In any other rig the word
    /// finds a box of its family.
    ///
    /// # Panics
    /// If the instrument does not show such a parameter, or its rig has no such box: only for keys known
    /// to be right.
    pub fn set(&mut self, key: &str, value: f32) -> &mut Self {
        let key = words::parameter(key);
        if words::spec(key).is_some() {
            self.say(key, value);
            // The knobs of a wah are also what a foot goes by.
            match key {
                "wah_depth" => return self.set("foot_depth", value),
                "wah_foot" => return self.set("foot_speed", value),
                _ => return self,
            }
        }
        for (hand, wheel) in [params::play::WHEEL, params::play::PRESS].into_iter().enumerate() {
            if params::index_of(key) == Some(PLAY.at(wheel)) && value != RIG {
                self.hold(hand, Hold::Nothing);
            }
        }
        let i = params::index_of(key).filter(|i| params::exposed(self.kind).contains(i));
        let i = i.unwrap_or_else(|| panic!("{:?} has no parameter {key:?}", self.kind));
        self.values[i] = params::table(self.kind)[i].spec.sanitize(value);
        self
    }
    /// [`set`](Self::set) for building in one expression.
    pub fn with(mut self, key: &str, value: f32) -> Self {
        self.set(key, value);
        self
    }
    fn say(&mut self, word: &str, value: f32) {
        let mut board = self.board();
        if let Some((words, built)) = self.words.as_deref_mut().filter(|(_, built)| *built == board) {
            words.say(word, value);
            *built = words.build();
            board = *built;
        } else {
            self.words = None;
            assert!(words::say(&mut board, word, value), "the rig {:?} of {:?} has no box for {word:?}", board.rig.name, self.name);
        }
        self.rig = board.rig;
        params::set_knobs(&mut self.values, &board.knobs);
    }

    /// What the wheel (0) or the pressure (1) moves in the rig, as the presets say it.
    fn hold(&mut self, hand: usize, hold: Hold) {
        let mut board = self.board();
        if let Some((words, built)) = self.words.as_deref_mut().filter(|(_, built)| *built == board) {
            words.hands[hand] = hold;
            *built = words.build();
            board = *built;
        } else {
            self.words = None;
            board.rig.hands[hand] = words::grip(&board, hold);
        }
        self.rig = board.rig;
        params::set_knobs(&mut self.values, &board.knobs);
    }

    /// Picks a list entry by its label ("Flip-top"), ignoring case.
    ///
    /// # Panics
    /// If the parameter or the label does not exist.
    pub fn pick(mut self, key: &str, label: &str) -> Self {
        let hand = ["play_wheel", "play_press"].iter().position(|k| *k == key);
        if let (Some(hand), Some(hold)) = (hand, Hold::named(label)) {
            self.hold(hand, hold);
            return self.with(key, RIG);
        }
        let own = words::spec(key).copied();
        let table = || params::index_of(words::parameter(key)).map(|i| params::table(self.kind)[i].spec);
        let spec = own.or_else(table).unwrap_or_else(|| panic!("no parameter {key:?}"));
        let at = match spec.shape {
            dsp_kit::spec::Shape::Choice(labels) => labels.iter().position(|l| l.eq_ignore_ascii_case(label)),
            _ => None,
        };
        let at = at.unwrap_or_else(|| panic!("{key} has no choice {label:?}"));
        self.with(key, at as f32)
    }
    /// Turns blocks on ("wah", "echo").
    pub fn on(mut self, blocks: &[&str]) -> Self {
        for b in blocks {
            self.set(&format!("{b}_on"), 1.0);
        }
        self
    }
    /// The value of a parameter, or how the rig stands to a word.
    pub fn get(&self, key: &str) -> Option<f32> {
        let key = words::parameter(key);
        if words::spec(key).is_some() {
            let board = self.board();
            return match self.words.as_deref().filter(|(_, built)| *built == board) {
                Some((words, _)) => Some(words.get(key)),
                None => words::read(&board, key),
            };
        }
        params::index_of(key).map(|i| self.values[i])
    }
    pub fn groove(mut self, slot: usize, groove: Groove) -> Self {
        self.grooves[slot] = groove.sanitized();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cut_between_characters() {
        let mut g = Groove::empty();
        g.set_name("Où est la ligne de basse, là-bas?");
        assert!(g.name().starts_with("Où est la ligne") && g.name().len() <= NAME);
        g.set_name("One drop");
        assert_eq!(g.name(), "One drop");
    }

    #[test]
    fn broken_steps_are_put_right() {
        let s = Step { style: 200, velocity: f32::NAN, length: 1e9, shift: 100, wah: -3.0, ..Step::OFF }.sanitized();
        assert_eq!((s.style, s.velocity, s.length, s.shift, s.wah), (11, 0.8, 16.0, 12, 0.0));
    }

    #[test]
    fn patches_start_with_the_instruments_own_defaults() {
        let p = Patch::init(Kind::Roots).pick("amp_model", "Tweed").on(&["echo"]);
        assert_eq!((p.get("amp_model"), p.get("echo_on")), (Some(1.0), Some(1.0)));
        assert_eq!(p.get("amp_cab"), Patch::init(Kind::Roots).get("amp_cab"));
        assert_ne!(p.get("amp_cab"), Patch::init(Kind::Wacka).get("amp_cab"), "a bass has its own speakers");
    }
}
