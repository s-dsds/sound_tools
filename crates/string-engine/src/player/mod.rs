//! The player: keys, wheels, song and patterns in, movements of two hands and a foot out.
//!
//! ```text
//! keys ─ left hand (chords, fingering) ─┐
//!        right hand keys, styles ───────┼─ gestures ─ hands ─ queue ─▶ Action, at its frame
//! song ─ clock ─ pattern ───────────────┘
//! ```
//!
//! * [`action`]: what comes out. The strings need to know nothing else.
//! * [`chords`]: names and notes of chords. [`voicing`]: how a hand holds them on six strings.
//!   [`fingering`]: where a hand plays single notes. [`walk`]: walking bass lines.
//! * [`styles`]: what every style means, as tables.
//! * [`groove`]: clock and patterns. [`foot`]: the wah.
//! * `left`, `right`, `pattern`: the three that ask for gestures.
//! * [`hands`]: from a gesture to every string. `plan`: which strings and when; `ring`: what becomes
//!   of a note afterwards; `wire`: what a string does now, and will do as things are planned.
//!
//! Whatever is up to time (a step, the next stroke of a tremolo) is decided at a frame of its own
//! and not at the start of a block, so the size of blocks changes nothing. Nothing here
//! allocates, locks or panics.

pub mod action;
pub mod chords;
pub mod fingering;
pub mod foot;
pub mod gesture;
pub mod groove;
pub mod hands;
pub mod keys;
mod left;
mod pattern;
mod plan;
pub mod random;
mod right;
mod ring;
pub mod settings;
pub mod styles;
pub mod voicing;
pub mod walk;
mod wire;

pub use action::{Action, Landing, Strike, Tool};

use crate::kind::{Kind, MAX_STRINGS, RIGHT_KEY, RIGHT_KEYS, STYLES};
use crate::params::{Values, PARAMS};
use crate::patch::{Groove, Grooves, GROOVES};
use crate::telemetry::{Hit, Telemetry, CHORD, HITS};
use action::Event;
use fingering::Hand;
use foot::Foot;
use gesture::{Gesture, Holder};
use groove::{Clock, Due, Reading, Stepper};
use hands::Hands;
use keys::Keys;
use left::Grasp;
use right::Repeat;
use settings::{target, KeyMode, Motion, RightMode, Settings};
use styles::Again;

/// Keys that come within this belong to one stroke, in seconds. The first strikes at once; hands
/// on keys are rarely together, and a second stroke 20 ms later is a mess, not a strum.
const TOGETHER: f32 = 0.03;
/// A key held for less than this is still one of a chord that is rolled in, not a line's last note.
const ROLLED: f32 = 0.08;
/// After letting go of some keys of a chord, the hand waits so long for the rest of them.
const SETTLE: f32 = 0.06;
/// The display names the style of a stroke for at least so long, however short its sound.
const SHOWN: f32 = 0.15;
/// A key this late still gets the step it was late for.
const LATE: f32 = 0.06;
/// Keys of a chord that come from one hand or one line of a song are no further apart than this, in
/// time and in semitones.
const AT_ONCE: f32 = 0.01;
const IN_REACH: u8 = 5;

/// What plays the patterns' part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    /// The parameters say.
    Knob,
    /// Picked with a key.
    Picked(u8),
    Stopped,
}

/// What a frame is decided for.
enum Decision {
    Settle,
    Step(Due),
    Again,
    Rock,
    /// The foot follows a knob or a wheel.
    Rest,
}

/// What the display shows, as it happened and not as it is planned.
#[derive(Clone, Copy, Default)]
struct Seen {
    damped: [bool; MAX_STRINGS],
    hits: [u8; MAX_STRINGS],
    strokes: u8,
    up: bool,
    place: f32,
    style: Option<u8>,
    /// The frame of the last stroke.
    struck: Option<u64>,
    groove: Option<(u8, u8)>,
    /// Frame, velocity and style of the last strokes, the newest first.
    last: [Option<(u64, f32, u8)>; HITS],
    /// The frames the strings of the last one were struck at.
    strum: [Option<u64>; MAX_STRINGS],
}

pub struct Player {
    kind: Kind,
    sample_rate: f64,
    values: Values,
    s: Settings,
    grooves: Grooves,
    /// The first frame that is not handed out yet.
    frame: u64,

    left: Keys,
    right: Keys,
    style_keys: Keys,
    latched: Option<u8>,
    /// Bend -1..=1, wheel and pressure 0..=1.
    bend: f32,
    wheel: f32,
    pressure: f32,
    /// Wheels or knobs moved since they were last passed on.
    bent: bool,
    moved: bool,

    grasp: Grasp,
    hand: Hand,
    hands: Hands,
    foot: Foot,
    /// The single note that rings: string and key.
    line: Option<(u8, u8)>,
    /// When the first key of the chord that is being pressed went down.
    group: u64,
    /// The stroke of that chord, for keys that come a moment later.
    stroke: Option<Gesture>,
    /// The right hand has its own keys: the left one only fingers.
    fingers_only: bool,
    right_used: bool,
    /// When a chord that lost some keys is looked at again.
    settle: Option<u64>,
    /// When the last key of the left hand was let go.
    let_go: Option<u64>,
    repeat: Option<Repeat>,
    /// Strokes so far, and which way the last one went, and when.
    strokes: u32,
    up: bool,
    struck: u64,

    clock: Clock,
    stepper: Stepper,
    slot: Slot,
    /// The step that sounds, and its notes.
    sounds: Option<(i64, [u8; MAX_STRINGS])>,
    /// The last note of a walking bass: its beat, its key, and the key before it.
    walked: Option<(i64, u8, Option<u8>)>,
    /// The number and the stroke of the last step, for keys that come a moment after it.
    step: Option<(i64, Gesture)>,
    seen: Seen,
}

/// Everything a gesture is played with, borrowing only the settings.
macro_rules! cx {
    ($p:expr) => {
        $crate::player::gesture::Cx {
            kind: $p.kind,
            s: &$p.s,
            sample_rate: $p.sample_rate,
            now: $p.frame,
            dig: ($p.s.dig + $p.target($crate::player::settings::target::DIG)).min(1.0),
            mute: ($p.s.mute + $p.target($crate::player::settings::target::MUTE)).min(1.0),
            vibrato: $p.target($crate::player::settings::target::VIBRATO) * $crate::player::hands::VIBRATO,
        }
    };
}
use cx;

impl Player {
    pub fn new(kind: Kind, sample_rate: f64) -> Self {
        let sample_rate = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 768_000.0) } else { 48_000.0 };
        let values = crate::params::defaults(kind);
        let s = Settings::new(kind, &values);
        Self {
            kind,
            sample_rate,
            values,
            s,
            grooves: [Groove::empty(); GROOVES],
            frame: 0,
            left: Keys::NONE,
            right: Keys::NONE,
            style_keys: Keys::NONE,
            latched: None,
            bend: 0.0,
            wheel: 0.0,
            pressure: 0.0,
            bent: false,
            moved: true,
            grasp: Grasp::new(kind, &s),
            hand: Hand::new(s.neck),
            hands: Hands::new(kind.tuning().len()),
            foot: Foot::default(),
            line: None,
            group: 0,
            stroke: None,
            fingers_only: false,
            right_used: false,
            settle: None,
            let_go: None,
            repeat: None,
            strokes: 0,
            up: true,
            struck: 0,
            clock: Clock::new(sample_rate),
            stepper: Stepper::default(),
            slot: Slot::Knob,
            sounds: None,
            walked: None,
            step: None,
            seen: Seen { place: from_nut(kind, &s, s.place), ..Seen::default() },
        }
    }

    /// As new, with the same values and patterns.
    pub fn reset(&mut self) {
        let new = Self::new(self.kind, self.sample_rate);
        let old = std::mem::replace(self, new);
        self.clock.lag = old.clock.lag;
        self.set_grooves(&old.grooves);
        self.set_values(&old.values);
        self.stand_on(old.s.wah.then_some(old.s.pedal));
    }

    /// The wah in the rig that the foot is on, and where it rests, 0..=1; None: there is none.
    pub fn stand_on(&mut self, pedal: Option<f32>) {
        // One that is no number would never be where it was told to rest, and be told so for ever.
        let pedal = pedal.map(|p| if p.is_finite() { p.clamp(0.0, 1.0) } else { 0.4 });
        let new = (pedal.is_some(), pedal.unwrap_or(self.s.pedal));
        if new != (self.s.wah, self.s.pedal) {
            (self.s.wah, self.s.pedal) = new;
            self.moved = true;
        }
    }

    /// Plain parameter values. Cheap when they are the ones it has.
    pub fn set_values(&mut self, values: &[f32; PARAMS]) {
        if *values == self.values {
            return;
        }
        self.values = *values;
        let new = Settings { wah: self.s.wah, pedal: self.s.pedal, ..Settings::new(self.kind, values) };
        let was = std::mem::replace(&mut self.s, new);
        if (was.style, was.latch) != (self.s.style, self.s.latch) {
            self.latched = None;
        }
        if (was.groove, was.slot, was.right) != (self.s.groove, self.s.slot, self.s.right) {
            self.slot = Slot::Knob;
        }
        self.moved = true;
        self.bent |= was.bend != self.s.bend && self.bend != 0.0;
        if was.neck != self.s.neck {
            self.hand.position = self.s.neck.max(1);
        }
        // The hand may have to hold the same keys in another way; what rings does so to its end.
        if (was.keys, was.quality, was.key, was.scale, was.strings, was.neck, was.groove)
            != (self.s.keys, self.s.quality, self.s.key, self.s.scale, self.s.strings, self.s.neck, self.s.groove)
        {
            self.regrasp();
        }
        self.drop_unheld();
    }

    pub fn set_grooves(&mut self, grooves: &Grooves) {
        let mut changed = 0;
        for (to, from) in self.grooves.iter_mut().zip(grooves) {
            let from = from.sanitized();
            changed += usize::from(*to != from);
            *to = from;
        }
        // Nobody edits two at once: this is another patch, and what was picked was of the old one.
        if changed > 1 {
            self.slot = Slot::Knob;
        }
    }

    /// Frames that patterns are to be behind the song, for a caller that passes keys on up to that
    /// much after the frame they were pressed at.
    pub fn lag(&mut self, frames: u64) {
        self.clock.lag = frames;
    }

    /// Time goes by, and nothing is wanted from the player: it was idle, or nobody would hear it.
    pub fn pass(&mut self, frames: usize) {
        self.frame += frames as u64;
        self.seen.struck = None;
    }

    /// After a rest that was spent with [`pass`](Self::pass): patterns go on from now. Steps that
    /// nobody was asked for are not made up for.
    pub fn wake(&mut self) {
        if let Some(slot) = self.pattern() {
            let r = Reading { kind: self.kind, s: &self.s, clock: &self.clock, grooves: &self.grooves, slot };
            self.stepper.wake(&r, self.frame, self.frame.saturating_sub(self.frames(LATE)));
        }
    }

    /// Tempo, and the song position in beats at the next frame; None: not running.
    pub fn transport(&mut self, bpm: f64, beat: Option<f64>) {
        // A phrase that began with its key has a time of its own, whatever the song does.
        let follows = !self.s.key_sync;
        if self.clock.set(bpm, beat, self.frame, follows) && follows {
            if let Some(slot) = self.pattern() {
                let r = Reading { kind: self.kind, s: &self.s, clock: &self.clock, grooves: &self.grooves, slot };
                self.stepper.seek(&r, self.frame);
            }
        }
    }

    pub fn note_on(&mut self, key: u8, velocity: f32) {
        self.press(key, velocity, None);
    }

    /// The same with a wish: on this string, 0 the lowest, as somebody pointed at it. It is followed where the
    /// key is one note and the string has it; the hand then goes there, however far that is, and a note that
    /// rings on another string is left and not hammered from. Without a wish the next note is free again.
    /// The wish says nothing for a key that means a chord or is one of a chord, while a pattern plays or the
    /// right hand has keys of its own, for keys that are no notes, and for strings that have no such key.
    pub fn note_on_string(&mut self, key: u8, velocity: f32, string: u8) {
        let there = self.is_note(key) && fingering::on_string(self.kind, string, key).is_some();
        self.press(key, velocity, there.then_some(string));
    }

    fn press(&mut self, key: u8, velocity: f32, string: Option<u8>) {
        let velocity = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 0.8 };
        let first = self.kind.style_key();
        let (low, high) = self.kind.range();
        match key {
            k if (first..first + STYLES as u8).contains(&k) => {
                self.style_keys.press(k, velocity, self.frame);
                if self.s.latch {
                    self.latched = Some(k - first);
                }
            }
            k if self.is_top(k) => self.press_left(k, velocity, string),
            k if (RIGHT_KEY..RIGHT_KEY + RIGHT_KEYS as u8).contains(&k) => {
                if self.s.right != RightMode::Off {
                    self.press_right(k, velocity);
                }
            }
            k if (low..=high).contains(&k) => self.press_left(k, velocity, string),
            _ => {}
        }
    }

    /// Whether `key`, pressed now, is one for the left hand: a note, no style and no stroke. The top of a
    /// high chord that is being pressed is one.
    pub fn is_note(&self, key: u8) -> bool {
        let (low, high) = self.kind.range();
        (low..=high).contains(&key) || self.is_top(key)
    }

    /// Whether a key among those of the right hand is the top of a chord that is being pressed: a
    /// third or a fourth over it, at the same time, and not one of its notes. What is struck with the
    /// left hand's chord comes from further up, or strikes what is there already.
    fn is_top(&self, key: u8) -> bool {
        let chords = self.kind.is_guitar() && self.s.keys == KeyMode::AsPlayed;
        if !chords || key < RIGHT_KEY || self.left.is_empty() || self.frame - self.group > self.frames(AT_ONCE) {
            return false;
        }
        let mut chord = self.left.meant().filter(|k| k.at >= self.group);
        let top = chord.clone().map(|k| k.key).max().unwrap_or(0);
        key > top && key - top <= IN_REACH && chord.all(|k| k.key % 12 != key % 12)
    }

    pub fn note_off(&mut self, key: u8) {
        if self.style_keys.lift(key) {
            return;
        }
        if self.right.lift(key) {
            self.drop_unheld();
            return;
        }
        self.lift_left(key);
    }

    /// Ends a key's note without its release.
    pub fn choke(&mut self, key: u8) {
        let ringing = |h: Holder| h == Holder::Key(key) || h == Holder::Right(key) || h == Holder::Chord && self.left.holds(key);
        let held: [bool; MAX_STRINGS] = std::array::from_fn(|s| ringing(self.hands.courses[s].holder));
        self.note_off(key);
        let cx = cx!(self);
        for s in (0..MAX_STRINGS).filter(|s| held[*s]) {
            if self.hands.courses[s].holder == Holder::Nobody {
                self.hands.stop(&cx, s, 0.01);
            }
        }
    }

    pub fn all_notes_off(&mut self) {
        self.left.clear();
        self.right.clear();
        self.style_keys.clear();
        self.settle = None;
        self.let_go = Some(self.frame);
        self.regrasp();
        self.drop_unheld();
    }

    /// Every string still at once; everything planned is off.
    pub fn all_off(&mut self) {
        self.all_notes_off();
        self.hands.queue.clear();
        let cx = cx!(self);
        for s in 0..self.kind.tuning().len() {
            self.hands.stop(&cx, s, 0.01);
        }
        self.hands.push(self.frame, Action::Throw { on: false });
        // The wheels are still where they are, and whoever clears the strings forgets the vibrato.
        self.moved = true;
    }

    pub fn pitch_bend(&mut self, bend: f32) {
        self.bend = if bend.is_finite() { bend.clamp(-1.0, 1.0) } else { 0.0 };
        self.bent = true;
    }
    pub fn mod_wheel(&mut self, value: f32) {
        self.wheel = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
        self.moved = true;
    }
    pub fn pressure(&mut self, value: f32) {
        self.pressure = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
        self.moved = true;
    }

    /// How far the wheel and pressure together move one of `params::play::TARGETS`, 0..=1. The
    /// player looks after Vibrato, Wah, Mute and Dig itself; Tone, Echo and Tremolo are the rig's.
    pub fn target(&self, target: usize) -> f32 {
        let of = |assigned: usize, value: f32| if assigned == target { value } else { 0.0 };
        (of(self.s.wheel, self.wheel) + of(self.s.press, self.pressure)).min(1.0)
    }

    /// The next `frames` frames: calls `act` with each movement and its offset, in order.
    pub fn advance(&mut self, frames: usize, mut act: impl FnMut(usize, Action)) {
        let start = self.frame;
        let end = start + frames as u64;
        if frames == 0 {
            return;
        }
        self.pass_on_controls();
        loop {
            let next = self.next_decision(end);
            // What comes before it happens before it: a decision looks at strings as they are then.
            let until = next.as_ref().map_or(end, |n| n.0);
            while let Some((frame, event)) = self.hands.pop(until) {
                self.see(frame, &event);
                if let Event::Do(action) = event {
                    act(frame.saturating_sub(start) as usize, action);
                }
            }
            let Some((frame, decision)) = next else { break };
            self.frame = frame;
            match decision {
                Decision::Settle => self.settled(),
                Decision::Step(due) => {
                    self.play_step(&due);
                    self.stepper.done(due);
                }
                Decision::Again => self.again(),
                Decision::Rock => {
                    let (cx, wheel) = (cx!(self), self.target(target::WAH));
                    self.foot.rock(&cx, &self.clock, &mut self.hands, wheel);
                }
                Decision::Rest => {
                    let (cx, wheel) = (cx!(self), self.target(target::WAH));
                    self.foot.rest(&cx, &mut self.hands, wheel);
                }
            }
        }
        self.frame = end;
    }

    /// The first thing to decide before `end`.
    fn next_decision(&mut self, end: u64) -> Option<(u64, Decision)> {
        let now = self.frame;
        let mut next: Option<(u64, Decision)> = None;
        let mut consider = |frame: u64, decision: Decision| {
            if frame < end && next.as_ref().is_none_or(|n| frame < n.0) {
                next = Some((frame, decision));
            }
        };
        if let Some(at) = self.settle {
            consider(at.max(now), Decision::Settle);
        }
        match self.pattern() {
            Some(slot) => {
                let r = Reading { kind: self.kind, s: &self.s, clock: &self.clock, grooves: &self.grooves, slot };
                if let Some(due) = self.stepper.due(&r, now, end) {
                    consider(due.frame, Decision::Step(due));
                }
            }
            None => self.stepper.forget(),
        }
        if let Some(repeat) = &self.repeat {
            consider(repeat.next().max(now), Decision::Again);
        }
        if let Some(at) = self.foot.strays(&self.s, self.target(target::WAH)) {
            consider(at.max(now), Decision::Rest);
        }
        let awake = !self.left.is_empty();
        if let Some(at) = self.foot.due(&self.s, &self.clock, awake, now, end) {
            consider(at, Decision::Rock);
        }
        next
    }

    /// The pattern that plays, if one does.
    fn pattern(&self) -> Option<u8> {
        match self.slot {
            Slot::Knob => self.s.groove.then_some(self.s.slot),
            Slot::Picked(i) => Some(i),
            Slot::Stopped => None,
        }
    }

    fn frames(&self, seconds: f32) -> u64 {
        (f64::from(seconds) * self.sample_rate) as u64
    }

    /// Plays a gesture and everything that goes with it.
    fn play(&mut self, g: Gesture) {
        let (cx, wheel) = (cx!(self), self.target(target::WAH));
        let at = self.hands.play(&cx, &g);
        if g.joins.is_some() {
            // Not another stroke, only more of the one there is.
            if let Some(r) = &mut self.repeat {
                r.first = Gesture { shape: g.shape, over: g.over, holder: g.holder, ..r.first };
            } else if g.manner.again != Again::Once {
                // It was given up with the old keys.
                let every = self.pulse(g.manner.again);
                let mut r = Repeat { first: Gesture { at: at.min(g.at), joins: None, ..g }, every, count: 0, rests: true };
                r.resume(self.frame, 0);
                self.repeat = Some(r);
            }
            return;
        }
        let level = cx.s.level_of(&g.manner, g.level);
        if g.manner.into == styles::Into::Scratch {
            self.foot.stroke(&cx, &mut self.hands, wheel, g.at.max(cx.now), false, level, g.manner.with);
        }
        self.foot.stroke(&cx, &mut self.hands, wheel, at, g.up, level, g.manner.with);
        self.repeat = None;
        if g.manner.again != Again::Once {
            let every = self.pulse(g.manner.again);
            self.repeat = Some(Repeat { first: Gesture { at, ..g }, every, count: 0, rests: false });
        }
        self.strokes = self.strokes.wrapping_add(1);
        (self.up, self.struck) = (g.up, at);
    }

    /// Lets go of everything nobody holds any more.
    fn drop_unheld(&mut self) {
        let (left, right) = (&self.left, &self.right);
        let any = left.last().is_some();
        let pattern = self.pattern().is_some();
        let holds = |h: Holder| match h {
            Holder::Nobody => false,
            Holder::Key(k) => left.meant().any(|l| l.key == k),
            Holder::Chord => any,
            // Its finger is one of the left hand.
            Holder::Right(k) => any && right.holds(k),
            Holder::Pattern => any && pattern,
        };
        // A tremolo of the right hand goes on over whatever the left one takes next.
        let rolls = |h: Holder| holds(h) || matches!(h, Holder::Right(k) if right.holds(k));
        if self.repeat.is_some_and(|r| !rolls(r.first.holder)) {
            self.repeat = None;
        }
        self.hands.release_all_but(&cx!(self), holds);
    }

    /// Wheels and knobs that moved.
    fn pass_on_controls(&mut self) {
        if std::mem::take(&mut self.bent) {
            self.hands.push(self.frame, Action::Bend { semitones: self.bend * self.s.bend });
        }
        if std::mem::take(&mut self.moved) {
            self.hands.follow(&cx!(self));
        }
    }

    fn see(&mut self, frame: u64, event: &Event) {
        let seen = &mut self.seen;
        match *event {
            Event::Stroke { style, up, place, velocity } => {
                (seen.style, seen.struck, seen.up) = (Some(style), Some(frame), up);
                seen.last.rotate_right(1);
                seen.last[0] = Some((frame, velocity, style));
                seen.strum = [None; MAX_STRINGS];
                seen.place = from_nut(self.kind, &self.s, place);
                seen.strokes = seen.strokes.wrapping_add(1);
            }
            Event::Do(Action::Stop { string, .. }) => seen.damped[string as usize % MAX_STRINGS] = false,
            Event::Do(Action::Damp { string, .. }) => seen.damped[string as usize % MAX_STRINGS] = true,
            Event::Do(Action::Strike { string, .. }) => {
                let s = string as usize % MAX_STRINGS;
                seen.hits[s] = seen.hits[s].wrapping_add(1);
                seen.strum[s] = seen.strum[s].or(Some(frame));
            }
            _ => {}
        }
    }

    /// Fills in what the player knows: strings, strokes, style, chord and pattern.
    pub fn show(&self, t: &mut Telemetry) {
        for (s, view) in t.strings.iter_mut().enumerate() {
            view.fret = self.hands.courses[s].wire.fret;
            view.held = self.hands.courses[s].holder != Holder::Nobody || self.grasp.has(s);
            view.damped = f32::from(u8::from(self.seen.damped[s]));
            view.hits = self.seen.hits[s];
        }
        t.place = self.seen.place;
        let since = |from: u64, to: u64| (to.saturating_sub(from) as f64 / self.sample_rate) as f32;
        t.hits = self.seen.last.map(|h| h.map(|(at, velocity, style)| Hit { velocity, style, age: since(at, self.frame) }));
        let first = self.seen.strum.iter().flatten().min().copied().unwrap_or(0);
        t.strum = self.seen.strum.map(|at| at.map(|at| since(first, at)));
        (t.strokes, t.up) = (self.seen.strokes, self.seen.up);
        // While nothing rings, the style the next key would be played in. A scratch never rings, and is
        // to be seen all the same.
        let rings = (0..MAX_STRINGS).any(|s| self.hands.sounds(s));
        let now = |at: u64| self.frame < at + (f64::from(SHOWN) * self.sample_rate) as u64;
        t.style = self.seen.style.filter(|_| rings || self.seen.struck.is_some_and(now)).unwrap_or(self.style());
        t.chord = self.chord();
        t.groove = self.seen.groove.filter(|_| self.pattern().is_some() && !self.left.is_empty());
    }

    /// Name of what the left hand holds, padded with 0.
    pub fn chord(&self) -> [u8; CHORD] {
        if self.left.last().is_some() { self.grasp.name() } else { [0; CHORD] }
    }

    /// Whether any key is down that means notes.
    pub fn holds(&self) -> bool {
        !self.left.is_empty()
    }

    /// Nothing is planned and nothing will be until something comes in.
    pub fn is_idle(&self) -> bool {
        let rocks = self.s.wah && self.s.motion == Motion::Beat;
        let alone = self.left.is_empty();
        // A tremolo that is held waits for keys, too.
        let still = alone || self.pattern().is_none() && !rocks && self.repeat.is_none();
        still && self.hands.queue.is_empty() && self.settle.is_none() && !self.bent && !self.moved
    }
}

/// Where the hand is on the open string for the display: 0 at the nut, 1 at the bridge.
fn from_nut(kind: Kind, s: &Settings, place: f32) -> f32 {
    1.0 - s.metres(kind, place, 0.0) / kind.scale_length() as f32
}

#[cfg(test)]
mod tests;
