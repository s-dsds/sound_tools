//! The left hand's keys: what they finger, and the notes and chords they strike.

use super::chords::{self, Chord};
use super::fingering::{on_string, Wish};
use super::gesture::{direction, legato, Gesture, Holder};
use super::random::Dice;
use super::settings::{KeyMode, Legato, Settings, USUAL};
use super::styles::{self, Again, Ending, Grip, Into, Manner, Means, With};
use super::voicing::{double_stop, voice, Ask, Shape};
use super::{cx, Player, ROLLED, SETTLE, TOGETHER};
use crate::kind::{Kind, MAX_STRINGS};
use crate::patch::Stroke;
use crate::telemetry::CHORD;

/// What the hand holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Holds {
    Nothing,
    /// A single note, this key.
    Note(u8),
    Chord,
}

/// The keys of the left hand, understood.
#[derive(Clone, Copy, Debug)]
pub(super) struct Grasp {
    pub holds: Holds,
    /// The harmony. With a single note on a bass, what its patterns play over.
    pub chord: Chord,
    /// The key of its root, for lines.
    pub root: u8,
    /// Guitars: where the fingers are for the chord. Kept when the keys are let go: the next one
    /// is found from there.
    pub shape: Shape,
}

impl Grasp {
    pub fn new(kind: Kind, s: &Settings) -> Self {
        Self { holds: Holds::Nothing, chord: Chord::new(9, s.quality), root: kind.tuning()[0], shape: Shape::NONE }
    }
    /// Whether a finger of a chord is on this string.
    pub fn has(&self, s: usize) -> bool {
        self.holds == Holds::Chord && self.shape.fret(s).is_some()
    }
    pub fn name(&self) -> [u8; CHORD] {
        match self.holds {
            Holds::Nothing => [0; CHORD],
            Holds::Note(key) => chords::key_name(key),
            Holds::Chord => self.chord.name(),
        }
    }
}

impl Player {
    /// The style that is asked for, touch aside.
    pub(super) fn style(&self) -> u8 {
        let held = self.style_keys.last().map(|k| k.key - self.kind.style_key());
        held.or(self.latched).unwrap_or(self.s.style)
    }

    /// The style for a key struck like this.
    pub(super) fn manner(&self, velocity: f32) -> (u8, Manner) {
        let style = self.style();
        let style = if self.s.touch { styles::touched(self.kind, style, velocity, self.s.borders) } else { style };
        (style, *styles::manner(self.kind, style))
    }

    /// `string`: the one it is to be on, if that matters and it has the key.
    pub(super) fn press_left(&mut self, key: u8, velocity: f32, string: Option<u8>) {
        let now = self.frame;
        let first = self.left.last().is_none();
        if first {
            self.begin(now);
        }
        // One note at a time has no use for that: there only keys struck as one count as one.
        let chords = self.kind.is_guitar() && self.s.keys != KeyMode::Single || self.pattern().is_some();
        let joins = !first && now - self.group <= self.frames(if chords { TOGETHER } else { 0.4 * TOGETHER });
        if !joins {
            self.group = now;
            self.stroke = None;
            self.fingers_only = self.right_used || !self.right.is_empty();
            self.right_used = false;
        }
        self.left.press(key, velocity, now);
        self.settle = None;
        let pattern = self.pattern().is_some();
        let as_played = self.kind.is_guitar() && self.s.keys == KeyMode::AsPlayed;
        // On a guitar two keys are a chord, but a line played with fingers that stick is a line.
        let line = !(joins || pattern || self.fingers_only || self.s.legato == Legato::Off) && (!as_played || self.follows(key));
        if line && self.goes_on(key, velocity, string) {
            return;
        }
        // A bass has one root at a time too, but fingers that hold a chord for a pattern come together.
        let new_root = !joins && !self.kind.is_guitar() && (pattern || self.fingers_only);
        if line && as_played || new_root {
            self.left.drop_all_but(key);
        } else if as_played || pattern {
            self.left.drop_the_chord_before(self.group);
        }
        let root = self.grasp.root;
        // What this stroke has struck already is where it is.
        let rings = if joins { self.hands.fresh(self.group) } else { Shape::NONE };
        self.regrasp_around(rings);
        if pattern {
            self.catch_up();
        } else if self.fingers_only {
            self.shift_what_rings(root);
        } else {
            self.strike_keys(key, velocity, joins, string);
        }
    }

    /// The first key after none: a phrase starts.
    fn begin(&mut self, now: u64) {
        // A hand that changes chords lets go for a moment. The pulse goes on through that.
        let short = self.let_go.is_some_and(|l| ((now - l) as f64) < self.clock.frames(1.0));
        if self.s.key_sync || !short {
            self.clock.start(now);
            if self.s.key_sync || !self.clock.running {
                self.stepper.forget();
            }
        }
    }

    /// Whether a key comes after a single other one that has been down for a while.
    fn follows(&self, key: u8) -> bool {
        let mut others = self.left.meant().filter(|k| k.key != key);
        others.next().is_some_and(|k| self.frame - k.at > self.frames(ROLLED)) && others.next().is_none()
    }

    /// An overlapping note goes on from the one that rings, if it is one and can.
    fn goes_on(&mut self, key: u8, velocity: f32, string: Option<u8>) -> bool {
        let Some((s, from)) = self.line else { return false };
        if string.is_some_and(|wanted| wanted != s) {
            return false;
        }
        // The same key again is meant to be struck again.
        let another = from != key && self.hands.courses[s as usize].holder == Holder::Key(from);
        if self.s.several || !another || !self.hands.sings(s as usize) {
            return false;
        }
        let (_, m) = self.manner(velocity);
        // Where a key means a chord it goes on as a line only if it is to be one.
        if self.kind.is_guitar() && matches!(self.s.keys, KeyMode::OneFinger | KeyMode::InKey) && !(m.line && m.into == Into::Straight) {
            return false;
        }
        let plain = m.grip == Grip::Press && m.into == Into::Straight && m.again == Again::Once && m.with == With::Nothing;
        plain && !matches!(m.means, Means::Knock) && self.take_line_to(s, key, self.s.level(velocity))
    }

    /// Hammers, pulls or slides the ringing note to another key.
    fn take_line_to(&mut self, s: u8, key: u8, level: f32) -> bool {
        let Some(fret) = on_string(self.kind, s, key) else { return false };
        let (kind, settings, hand) = (self.kind, &self.s, &self.hand);
        let how = |from: f32| legato(kind, settings, hand, from, fret, level);
        if !self.hands.go_on(&cx!(self), s as usize, fret, Holder::Key(key), how) {
            return false;
        }
        // Struck once more is not struck again and again: a tremolo was of the note before.
        self.repeat = None;
        // Neither does another string of that note, its octave, have a place under the hand now.
        if let Some((_, before)) = self.line.filter(|_| !self.s.several) {
            for other in (0..self.kind.tuning().len()).filter(|o| *o != s as usize) {
                if self.hands.courses[other].holder == Holder::Key(before) {
                    self.hands.stop(&cx!(self), other, 0.05);
                }
            }
        }
        self.hand.moved(self.kind, s, fret);
        self.line = Some((s, key));
        self.grasp.holds = Holds::Note(key);
        self.grasp.root = key;
        self.grasp.chord = Chord::new(key % 12, self.s.quality);
        true
    }

    /// Works out what the keys that are down mean.
    pub(super) fn regrasp(&mut self) {
        self.regrasp_around(Shape::NONE);
    }

    /// The same, for a hand that has fingers on ringing strings.
    fn regrasp_around(&mut self, rings: Shape) {
        let Some(last) = self.left.last().copied() else {
            self.grasp.holds = Holds::Nothing;
            return;
        };
        let (mut notes, mut low, mut high) = (0u16, u8::MAX, 0u8);
        let mut count = 0;
        for k in self.left.meant() {
            notes |= 1 << (k.key % 12);
            (low, high) = (low.min(k.key), high.max(k.key));
            count += 1;
        }
        let pattern = self.pattern().is_some();
        let several = notes.count_ones() > 1;
        if !self.kind.is_guitar() {
            let chord = if several { Chord::recognize(notes, low % 12) } else { Chord::new(last.key, self.s.quality) };
            // The root is under the lowest key, or is it; where the neck ends it is over it.
            let under = low - (low + 12 - chord.root) % 12;
            let root = if under < self.kind.range().0 { under + 12 } else { under };
            self.grasp.root = if several { root } else { last.key };
            self.grasp.chord = chord;
            let line = !pattern && !self.fingers_only && !(self.s.several && several);
            self.grasp.holds = if line { Holds::Note(last.key) } else { Holds::Chord };
            return;
        }
        let one = |chord: Chord| (chord, None, Some(last.key));
        let (chord, top, low) = match self.s.keys {
            KeyMode::InKey => one(Chord::in_key(self.s.key, self.s.scale, last.key % 12, self.kind == Kind::Wacka)),
            // An octave is two notes, though one by name. For a pattern it is a key and its chord.
            KeyMode::AsPlayed if several || count > 1 && !pattern => (Chord::recognize(notes, low % 12), Some(high), None),
            KeyMode::AsPlayed | KeyMode::Single if !pattern => {
                self.grasp.holds = Holds::Note(last.key);
                (self.grasp.chord, self.grasp.root) = (Chord::new(last.key, self.s.quality), last.key);
                return;
            }
            _ => one(Chord::new(last.key, self.s.quality)),
        };
        let ask = Ask { rings, ..self.ask(top, low) };
        let lowest = low_of(&self.left);
        let pair = match (top, count) {
            (None, _) => None,
            (_, 2) => double_stop([lowest, high], &ask),
            // The same note three times: as far apart as fingers get.
            _ if !several => double_stop([lowest, high], &ask).or_else(|| double_stop([lowest, lowest + 12], &ask)),
            _ => None,
        };
        let Some(shape) = pair.or_else(|| voice(&chord, &ask)) else { return };
        self.grasp = Grasp { holds: Holds::Chord, chord, root: low_root(self.kind, chord.root), shape };
        self.hand.holds(&shape);
    }

    pub(super) fn ask(&self, top: Option<u8>, low: Option<u8>) -> Ask {
        let last = Some(self.grasp.shape).filter(|s| s.count() > 0);
        Ask { tuning: self.kind.tuning(), strings: self.s.strings, neck: self.s.neck, last, top, low, rings: Shape::NONE }
    }

    /// The left hand's keys strike, as nobody else does.
    fn strike_keys(&mut self, key: u8, velocity: f32, joins: bool, string: Option<u8>) {
        let (style, m) = self.manner(velocity);
        let chord = self.grasp.holds == Holds::Chord && self.kind.is_guitar();
        if let Some(first) = self.stroke.as_mut().filter(|g| joins && chord && matches!(g.manner.grip, Grip::Dead(_))) {
            // The arm goes over dead strings once, however many fingers follow.
            first.shape = self.grasp.shape;
            return;
        }
        if !chord || m.line && m.into == Into::Straight {
            // A line through a chord follows its lowest key.
            let lower = |other: u8| self.left.meant().any(|k| k.key != key && k.key < other && k.at >= self.group);
            if !(joins && self.kind.is_guitar() && lower(key)) {
                self.strike_note(key, velocity, string);
            }
            return;
        }
        self.line = None;
        let holder = if self.s.keys == KeyMode::AsPlayed { Holder::Chord } else { Holder::Key(key) };
        let g = match self.stroke {
            // Keys that follow the first one within a moment strike with it, not after it.
            Some(first) if joins => Gesture { joins: first.joins.or(Some(first.at)), holder, ..first },
            _ => self.live(style, m, velocity, holder),
        };
        let g = self.over_shape(Gesture { shape: self.grasp.shape, ..g });
        self.stroke = Some(g);
        self.play(g);
    }

    /// The strings a hand goes over in a manner.
    fn across(&self, m: &Manner) -> (usize, usize) {
        if m.whole { (0, self.kind.tuning().len()) } else { self.s.strings }
    }

    /// Lets the hand go over the strings of the set, and those of a shape beside it.
    pub(super) fn over_shape(&self, mut g: Gesture) -> Gesture {
        let first = g.shape.played().next().map_or(0, |(s, _)| s);
        let last = g.shape.played().next_back().map_or(first, |(s, _)| s);
        if g.manner.line {
            // Of a rake only the top note is meant.
            let fret = g.shape.frets[last];
            g.shape = Shape::one(last as u8, fret);
            g.over = (self.s.strings.0.min(last), last + 1);
        } else if g.shape.count() <= 2 && !matches!(g.manner.grip, Grip::Dead(_)) {
            g.over = (first, last + 1);
        } else {
            let (low, high) = self.across(&g.manner);
            g.over = (low.min(first), high.max(last + 1));
        }
        g
    }

    /// A gesture that nobody knew of before now. It still has no strings.
    pub(super) fn live(&self, style: u8, mut manner: Manner, level: f32, holder: Holder) -> Gesture {
        let dice = Dice::new(self.s.seed, !i64::from(self.strokes));
        if !self.kind.is_guitar() {
            manner = self.finger(manner, self.strokes % 2 == 1);
        }
        let up = match manner.stroke {
            Stroke::Down => false,
            Stroke::Up => true,
            Stroke::Auto => self.kind.is_guitar() && direction(&self.s, self.up, self.hand_is_up()),
        };
        Gesture {
            at: self.frame,
            known: false,
            manner,
            style,
            level,
            up,
            shape: Shape::NONE,
            over: (0, 0),
            until: None,
            holder,
            keep: false,
            joins: None,
            slides: None,
            sixteenth: self.clock.frames(0.25),
            dice,
        }
    }

    /// Two fingers take turns; the second is a little weaker and a little further back.
    pub(super) fn finger(&self, manner: Manner, second: bool) -> Manner {
        if second && manner.means == Means::Pluck(super::Tool::Finger) {
            let by = self.s.human;
            Manner { strength: manner.strength * (1.0 - 0.18 * by), hardness: manner.hardness - 0.06 * by, ..manner }
        } else {
            manner
        }
    }

    /// Where a hand that keeps moving in sixteenths would be now: on its way up?
    fn hand_is_up(&self) -> bool {
        if self.clock.running {
            let sixteenth = (self.clock.beat(false, self.frame) * 4.0).round() as i64;
            return sixteenth.rem_euclid(2) == 1;
        }
        // Without a beat: after a short while the hand comes back up, after a long one it starts
        // over.
        !self.up && self.strokes > 0 && self.frame - self.struck.min(self.frame) < self.frames(0.2)
    }

    /// What a style needs around its note.
    pub(super) fn wish(&self, m: &Manner) -> Wish {
        let below = match (m.into, m.ending) {
            (Into::Slide(f) | Into::Push { frets: f, .. } | Into::Hammer { frets: f, .. }, _) => f as i8,
            (_, Ending::Fall { .. } | Ending::Dive { .. }) => 3,
            _ => 0,
        };
        let above = match (m.with, m.into) {
            (With::Octave, _) => 2,
            (_, Into::Rake { .. }) if !self.kind.is_guitar() => 1,
            _ => 0,
        };
        Wish { below, above, ..Wish::plain(self.s.neck) }
    }

    /// Strikes a single note.
    fn strike_note(&mut self, key: u8, velocity: f32, string: Option<u8>) {
        let (style, m) = self.manner(velocity);
        let mut wish = self.wish(&m);
        if self.s.several {
            // Double stops: a string for each key that is held.
            for (s, c) in self.hands.courses.iter().enumerate() {
                let held = matches!(c.holder, Holder::Key(k) if k != key && self.left.holds(k));
                wish.taken |= u8::from(held) << s;
            }
        }
        let g = self.live(style, m, velocity, Holder::Key(key));
        if self.kind.is_guitar() && self.s.keys == KeyMode::AsPlayed && !m.line {
            // It may be the first of a chord: better on a string the chord will want it on.
            let (first, last) = self.s.strings;
            wish.taken |= !(((1u16 << last) - (1u16 << first)) as u8);
        }
        if let Some(s) = string {
            // Even one that another key holds: a string has one note at a time.
            wish.taken = !(1 << s);
        }
        let found = self.hand.find(self.kind, key, wish);
        let keep = self.s.several && found.is_some();
        // More keys than strings: the new one takes over, as when there is one at a time.
        let Some((s, fret)) = found.or_else(|| self.hand.find(self.kind, key, Wish { taken: 0, ..wish })) else { return };
        if self.kind.is_guitar() && matches!(m.grip, Grip::Dead(_)) && style == self.style() {
            // Asked for by name a scratch goes across; a ghost between the notes of a line does not.
            let g = Gesture { shape: Shape::one(s, fret), over: self.across(&m), ..g };
            self.stroke = Some(g);
            self.play(g);
            return;
        }
        self.strike_at(Gesture { keep, ..g }, s, fret, key);
    }

    /// Strikes one string.
    pub(super) fn strike_at(&mut self, g: Gesture, s: u8, fret: i8, key: u8) {
        let mut g = Gesture { shape: Shape::one(s, fret), over: (s as usize, s as usize + 1), ..g };
        if g.manner.means == Means::Knock {
            // No string at all: the key chooses the spot.
            g.shape = Shape::one(0, (key % 12) as i8);
        } else {
            self.hand.moved(self.kind, s, fret);
            self.line = Some((s, key));
            if self.kind.is_guitar() && matches!(g.manner.into, Into::Rake { .. }) {
                g.over.0 = 0;
            }
        }
        self.stroke = Some(g);
        self.play(g);
    }

    /// The left hand moved while the right one has keys of its own: nothing is struck, but what
    /// rings goes with the fingers. `before`: the root until now.
    fn shift_what_rings(&mut self, before: u8) {
        if let Some(mut repeat) = self.repeat {
            repeat.first = self.over_grasp(repeat.first);
            repeat.resume(self.frame, self.frames(TOGETHER));
            self.repeat = Some(repeat);
            return;
        }
        let cx = cx!(self);
        if self.kind.is_guitar() && self.grasp.holds == Holds::Chord {
            for s in 0..self.kind.tuning().len() {
                if self.hands.sounds(s) && self.grasp.shape.fret(s).map(f32::from) != Some(self.hands.note(s)) {
                    self.hands.stop(&cx, s, 0.05);
                }
            }
            return;
        }
        let Some((s, rings)) = self.line else { return };
        let (root, holder) = (self.grasp.root, self.hands.courses[s as usize].holder);
        if rings == root || !self.hands.sings(s as usize) {
            return;
        }
        // The old root goes over into the new one. A fifth that belonged to it has no place to go.
        if rings == before && self.take_line_to(s, root, USUAL) {
            self.hands.courses[s as usize].holder = holder;
            self.regrasp();
        } else {
            self.hands.stop(&cx!(self), s as usize, 0.05);
        }
    }

    /// A tremolo, a shake or a roll goes on over what the left hand holds now.
    fn over_grasp(&mut self, g: Gesture) -> Gesture {
        if self.grasp.holds == Holds::Chord && self.kind.is_guitar() {
            return self.over_shape(Gesture { shape: self.grasp.shape, ..g });
        }
        let Some((s, fret)) = self.hand.find(self.kind, self.grasp.root, self.wish(&g.manner)) else { return g };
        self.hand.moved(self.kind, s, fret);
        self.line = Some((s, self.grasp.root));
        Gesture { shape: Shape::one(s, fret), over: (s as usize, s as usize + 1), ..g }
    }

    pub(super) fn lift_left(&mut self, key: u8) {
        let alone = self.left.meant().all(|k| k.key == key);
        if !self.left.lift(key) {
            return;
        }
        match self.left.last().copied() {
            None => {
                self.let_go = Some(self.frame);
                self.settle = None;
                self.sounds = None;
                self.regrasp();
            }
            // Back to what was held before: that is no chord on its way up.
            Some(_) if alone => self.regrasp(),
            Some(back) => {
                // The other keys of the chord may be on their way up too.
                self.settle = Some(self.frame + self.frames(SETTLE));
                let rings = self.line.filter(|(s, k)| *k == key && self.hands.sings(*s as usize));
                if let (Some((s, _)), false, None) = (rings, self.s.several, self.pattern()) {
                    if self.hands.courses[s as usize].holder == Holder::Key(key) {
                        self.take_line_to(s, back.key, USUAL);
                    }
                }
            }
        }
        self.drop_unheld();
    }

    /// Some keys of a chord were let go and the others stayed: that is what is meant now.
    pub(super) fn settled(&mut self) {
        self.settle = None;
        let held = |s: usize| (self.hands.sounds(s) && self.hands.courses[s].holder == Holder::Chord).then(|| self.hands.note(s));
        let rings = Shape { frets: std::array::from_fn(|s| held(s).map_or(Shape::OFF, |fret| fret as i8)) };
        self.regrasp_around(rings);
        if self.pattern().is_some() || !self.kind.is_guitar() || self.s.keys != KeyMode::AsPlayed {
            return;
        }
        let notes = self.left.meant().fold(0u16, |m, k| m | 1 << (k.key % 12));
        let cx = cx!(self);
        let open = |s: usize| self.kind.tuning().get(s).map(|k| i32::from(*k));
        let chord = |s: &usize| self.hands.courses[*s].holder == Holder::Chord;
        let sounds: [Option<i32>; MAX_STRINGS] =
            std::array::from_fn(|s| Some(s).filter(chord).and_then(open).map(|open| open + self.hands.note(s) as i32));
        // One key of an octave is that note and not the other. Of a chord all its octaves stay.
        let one = if let Holds::Note(k) = self.grasp.holds { Some(i32::from(k)).filter(|k| sounds.contains(&Some(*k))) } else { None };
        for (s, key) in sounds.iter().enumerate().filter_map(|(s, k)| Some((s, (*k)?))) {
            if notes & 1 << key.rem_euclid(12) == 0 || one.is_some_and(|one| one != key) {
                self.hands.release(&cx, s);
            }
        }
    }
}

fn low_of(keys: &super::keys::Keys) -> u8 {
    keys.meant().map(|k| k.key).min().unwrap_or(0)
}

/// Where lines on a guitar have their root: with the bass on Offbeat, which doubles it, and on the
/// middle strings on Wacka.
fn low_root(kind: Kind, note: u8) -> u8 {
    let from = if kind == Kind::Wacka { 47 } else { 40 };
    from + (note + 12 - from % 12) % 12
}
