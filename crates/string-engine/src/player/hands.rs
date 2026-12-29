//! From a gesture (strike this shape in this manner, now) to the movements of every string.
//!
//! The strings a gesture is about belong to it from its first movement on: whatever older
//! gestures still had planned for them is off. So nothing is ever planned twice, and whatever is
//! struck has either somebody holding it or an end in the queue.

use super::action::{Action, Event, Landing, Queue, Strike, Tool};
use super::gesture::{Cx, Gesture, Holder};
use super::plan::{bent, scratch, sweeps, Plan, HURRIED};
use super::settings::{Settings, USUAL};
use super::styles::{Ending, Grip, Into, Length, Manner, Means, With};
use super::voicing::Shape;
use super::wire::Wire;
use crate::kind::{Kind, MAX_STRINGS};

/// A string and what the hands mean to do with it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Course {
    /// What it does now. Only [`Hands::pop`] changes this.
    pub(super) wire: Wire,
    /// Who keeps the note going that rings or is about to be struck. Such a note has a holder or
    /// its end is in the queue.
    pub holder: Holder,
    /// The frame the hand starts to let it go, if that is planned.
    pub(super) leaves: Option<u64>,
    /// How it is let go: seconds to die, and what the style does at its end.
    pub(super) close: f32,
    pub(super) ending: Option<Ending>,
    pub(super) palm: f32,
    /// How hard the bow is drawn, when it is.
    pub(super) draw: f32,
}

/// Seconds a string takes to die that a finger leaves for another one.
const LEFT: f32 = 0.08;
/// The same for a note of a step that is to be on another chord after all.
const MISTAKEN: f32 = 0.03;
/// So long a finger rests on a node: what it damps needs a few swings to be gone.
const NODE: f32 = 0.09;
/// A slide leaves the first fret after so long, or it would not be heard as one.
pub(super) const REST: f32 = 0.012;
/// Seconds for each fret of a bend.
pub const BEND: f32 = 0.09;
/// A bend starts so long after the strike.
pub const PUSHES: f32 = 0.03;
/// From the scratch to the chop of a double, which is a sixteenth unless that is too fast or slow.
const CHKA: (f32, f32) = (0.055, 0.18);

/// How one string of a stroke is met, against the others of it.
#[derive(Clone, Copy)]
pub(super) struct Met {
    weight: f32,
    /// Added to Place, Attack and the way the pull goes.
    place: f32,
    hardness: f32,
    snap: f32,
    /// Its number, for the dice.
    which: u32,
}

impl Met {
    pub(super) const fn plain(weight: f32, which: u32) -> Self {
        Self { weight, place: 0.0, hardness: 0.0, snap: 0.0, which }
    }

    /// `u`: 0 for the first string of the stroke, 1 for the last. The arm turns around its elbow: it
    /// meets the first string with all its speed and a stiff pick, that slows it and turns the pick,
    /// and it crosses the high strings nearer to the bridge than the low ones. No two of them have
    /// the same colour, or together they ring like one piece of metal.
    fn in_passing(u: f32, string: usize, accent: f32, which: u32) -> Self {
        let first = 1.5 * (1.0 - u) * (1.0 - u) - 0.5;
        Self {
            weight: 1.0 + (0.1 + 0.35 * accent) * first,
            place: 0.025 * (string as f32 - 2.5),
            hardness: 0.1 * first,
            snap: 0.1 * (1.0 - u),
            which,
        }
    }
}

/// Seconds a hand takes from the first to the last of `n` strings: harder is faster.
pub fn across(kind: Kind, s: &Settings, m: &Manner, n: usize, level: f32) -> f32 {
    let whole = if kind.is_guitar() { s.strum * m.strum * (1.35 - 0.45 * level) } else { 0.006 };
    // Strum Time is over all strings of the set; over a part of them the hand is quicker.
    whole * ((n as f32 - 1.0).max(0.0) / (s.strings.1 - s.strings.0 - 1).max(1) as f32).min(1.0)
}

/// The part of that time after which it is at `u`, 0..=1, of its strings: an arm gets faster on its way.
pub fn on_the_way(u: f64) -> f64 {
    u * (1.25 - 0.25 * u)
}

pub struct Hands {
    strings: usize,
    pub(super) queue: Queue,
    pub courses: [Course; MAX_STRINGS],
}

/// Slapped, an octave is popped so many seconds after the thumb; and the style that pops.
const POPS: f32 = 0.012;
const POP: u8 = 5;
/// Questions for the dice.
const PULL: u32 = 20;
const SPOT: u32 = 30;
const TIME: u32 = 40;

impl Hands {
    pub fn new(strings: usize) -> Self {
        Self { strings, queue: Queue::new(), courses: [Course::default(); MAX_STRINGS] }
    }

    pub fn push(&mut self, frame: u64, action: Action) {
        self.put(frame, Event::Do(action));
    }

    pub(super) fn put(&mut self, frame: u64, event: Event) {
        if self.queue.push(frame, event) {
            return;
        }
        // Does not happen with the gestures there are. If it did, no note may hang: everything
        // still to come is given up and the hands lie down on the strings.
        self.queue.clear();
        for s in 0..self.strings {
            let _ = self.queue.push(frame, Event::Do(Action::Bow { string: s as u8, force: 0.0, speed: 0.0, place: 0.1, seconds: 0.01 }));
            let _ = self.queue.push(frame, Event::Do(Action::Damp { string: s as u8, seconds: 0.05 }));
        }
        let _ = self.queue.push(frame, Event::Do(Action::Throw { on: false }));
    }

    /// The next thing that happens before `end`.
    pub(super) fn pop(&mut self, end: u64) -> Option<(u64, Event)> {
        let (frame, event) = self.queue.pop(end)?;
        if let Event::Do(action) = event {
            if let Some(string) = action.string() {
                let s = string as usize % MAX_STRINGS;
                self.courses[s].wire.follow(frame, &action);
                if !self.sounds(s) {
                    (self.courses[s].holder, self.courses[s].leaves) = (Holder::Nobody, None);
                }
            }
        }
        Some((frame, event))
    }

    /// The string as it will be at a frame, before what happens then, if all goes as planned.
    pub(super) fn foresee(&self, s: usize, at: u64) -> Wire {
        self.courses[s].wire.after(&self.queue, s, at)
    }

    /// Where the finger on a string will be at a frame, as things are planned.
    pub fn finger(&self, s: usize, at: u64) -> f32 {
        self.foresee(s, at).fret
    }

    /// The fret of the note on a string: where its finger goes, before the end of the note takes
    /// it anywhere else. A string that is pushed up sounds like a fret further up.
    pub fn note(&self, s: usize) -> f32 {
        let wire = self.foresee(s, self.courses[s].leaves.unwrap_or(u64::MAX));
        (wire.fret + wire.pushed).round()
    }

    /// Whether a note rings on a string, or is about to be struck.
    pub fn sounds(&self, s: usize) -> bool {
        let wire = &self.courses[s].wire;
        wire.rings || self.foresee(s, u64::MAX).struck != wire.struck
    }

    /// Plays a gesture; the frame its note is struck.
    pub fn play(&mut self, cx: &Cx, g: &Gesture) -> u64 {
        let m = &g.manner;
        if m.means == Means::Knock {
            // The key chooses the spot; it came here as the fret of the shape.
            let place = f32::from(g.shape.played().next().map_or(0, |(_, f)| f)) / 11.0;
            let at = g.at.max(cx.now);
            self.push(at, Action::Knock { place: place.clamp(0.0, 1.0), strength: cx.s.level(g.level) });
            self.put(at, Event::Stroke { style: g.style, up: g.up, place: 0.0, velocity: g.level });
            return at;
        }
        let plan = Plan::new(cx, g, &self.courses);
        self.take_over(cx, &plan);
        if let Into::Rake { strings, .. } = m.into {
            self.rake(cx, &plan, usize::from(strings));
        }
        let mut at = plan.at;
        if m.into == Into::Scratch {
            let scratch = Gesture { up: false, manner: scratch(m), ..*g };
            let chord = at + cx.frames(cx.seconds(g.sixteenth as u64).clamp(CHKA.0, CHKA.1));
            // It goes over all strings of a chord, though of its keys only one or two may be there yet.
            let over = if g.shape.count() <= 2 && !g.keep { cx.s.strings } else { plan.over };
            for s in (over.0..over.1).filter(|s| !plan.struck[*s]) {
                self.call_off(s, at.max(cx.now));
            }
            // However slowly this hand strums, it has to be down before it can come up.
            self.sweep(cx, &Plan { g: &scratch, shape: Shape::NONE, over, ..plan }, at, (chord - at) * 2 / 3);
            at = chord;
        }
        if g.joins.is_none() {
            // Before its first string: what is struck from here on is part of it.
            let place = cx.s.place + m.place;
            self.put(at.max(cx.now), Event::Stroke { style: g.style, up: g.up, place, velocity: g.level });
        }
        let last = self.sweep(cx, &plan, at, u64::MAX);
        // The step of a pattern is as long as it is from its chord on, not from the scratch.
        let late = at - plan.at;
        let at = at.max(cx.now);
        self.end(cx, &plan, at, last, late);
        if g.joins.is_none() {
            self.besides(cx, g, plan.over, at);
        }
        at
    }

    /// Takes the strings from older gestures, and quietens those that are not part of this one.
    pub(super) fn take_over(&mut self, cx: &Cx, p: &Plan) {
        let (g, start, at) = (p.g, p.start.max(cx.now), p.at);
        for s in 0..cx.kind.tuning().len() {
            if g.keep && !p.struck[s] {
                continue;
            }
            if p.rings[s] {
                self.courses[s].holder = g.holder;
                // Let go of with the old keys, and wanted by the new ones.
                if let Some(l) = self.courses[s].leaves.filter(|l| *l >= cx.now) {
                    self.call_off(s, l);
                    self.touch(cx, g, s, cx.now);
                }
                continue;
            }
            // In the same place, and not on its way off the string.
            let c = self.courses[s];
            let same = p.shape.fret(s).is_some_and(|f| f32::from(f) == self.note(s)) && c.leaves.is_none_or(|l| l >= start);
            let struck = self.foresee(s, u64::MAX).struck;
            self.call_off(s, start);
            let rest = self.foresee(s, u64::MAX);
            if !rest.rings {
                (self.courses[s].holder, self.courses[s].leaves) = (Holder::Nobody, None);
                continue;
            }
            let stays = same && rest.struck == struck;
            if p.struck[s] {
                // Its finger leaves now. If the pick is not there yet, that is heard.
                if !stays && at > start + cx.frames(HURRIED) {
                    self.lift_bow(s, start);
                    self.push(start, Action::Damp { string: s as u8, seconds: LEFT });
                }
            } else if let (Some(seconds), Some(fret @ 1..), true) = (g.slides, p.shape.fret(s), rest.fret > 0.0) {
                // Not struck this time, but its finger is one of the hand that slides.
                let (string, noise) = (s as u8, 0.3 * cx.s.noise);
                self.push(at, Action::Stop { string, fret: f32::from(fret), how: Landing::Slide(seconds), noise });
                (self.courses[s].holder, self.courses[s].leaves) = (g.holder, None);
            } else if stays && g.manner.grip == Grip::Press {
                // Part of the same chord, just not struck this time.
                self.courses[s].holder = g.holder;
                if let Some(l) = c.leaves {
                    self.finish(cx, s, l.max(start));
                }
            } else {
                // Notes join up: the old one goes as the new one comes, and what was a mistake at once.
                self.quiet(s, at.max(start), if g.known && g.joins.is_some() { MISTAKEN } else { LEFT });
            }
        }
    }

    /// Nothing that was planned for a string from a frame on happens, the end of its note neither.
    pub(super) fn call_off(&mut self, s: usize, from: u64) {
        self.queue.cancel_string(s as u8, from);
        let c = &mut self.courses[s];
        c.leaves = c.leaves.filter(|l| *l < from);
    }

    /// Damps a string that has nothing to do with what comes.
    pub(super) fn quiet(&mut self, s: usize, at: u64, seconds: f32) {
        let string = s as u8;
        self.lift_bow(s, at);
        self.push(at, Action::Damp { string, seconds });
        (self.courses[s].holder, self.courses[s].leaves) = (Holder::Nobody, Some(at));
    }

    pub(super) fn lift_bow(&mut self, s: usize, at: u64) {
        if self.foresee(s, at + 1).bowed {
            self.push(at, Action::Bow { string: s as u8, force: 0.0, speed: 0.0, place: 0.1, seconds: 0.04 });
        }
    }

    /// A dead string: only the noise of being struck.
    pub(super) fn dead(&mut self, at: u64, s: usize, seconds: f32, strike: Strike) {
        let string = s as u8;
        self.lift_bow(s, at);
        self.push(at, Action::Damp { string, seconds });
        self.push(at, Action::Strike { string, strike });
        // What rang on it before is over when this happens, and not before.
        (self.courses[s].holder, self.courses[s].leaves) = (Holder::Nobody, Some(at));
    }

    /// How the right hand strikes a string that is stopped at `fret`.
    pub(super) fn strike(&self, cx: &Cx, g: &Gesture, tool: Tool, fret: f32, met: Met) -> Strike {
        let (m, s) = (&g.manner, cx.s);
        let level = s.level_of(m, g.level);
        let up = if g.up { 1.0 } else { 0.0 };
        let miss = |what: u32| g.dice.miss(what + met.which) * s.human;
        Strike {
            tool,
            place: s.metres(cx.kind, s.place + m.place + met.place + 0.06 * up + 0.05 * miss(SPOT), fret),
            hardness: s.hardness(tool, m.hardness + met.hardness + 0.05 * up, level),
            strength: (s.strength(cx.dig, level) * m.strength * met.weight * (1.0 - 0.18 * up) * (1.0 + 0.15 * miss(PULL))).clamp(0.02, 1.0),
            snap: (m.snap + met.snap).min(1.0),
            palm: (cx.mute + m.palm).clamp(0.0, 1.0),
            up: g.up,
        }
    }

    /// Dead strings on the way into the note.
    pub(super) fn rake(&mut self, cx: &Cx, p: &Plan, strings: usize) {
        let (g, start, at) = (p.g, p.start, p.at);
        let Some((to, _)) = p.shape.played().next() else { return };
        let Means::Pluck(tool) = g.manner.means else { return };
        // A pick falls from the low strings. A bass player's finger drags from the high ones down,
        // over the string itself too if there are not enough above it.
        let guitar = cx.kind.is_guitar();
        let count = if guitar { strings.min(to) } else { strings };
        let first = if guitar { to - count } else { (to + count).min(cx.kind.tuning().len() - 1) };
        for i in 0..count {
            let s = if guitar { first + i } else { first.saturating_sub(i).max(to) };
            let t = at - (at - start) * (count - i) as u64 / count as u64;
            if g.keep && self.sounds(s) || g.joins.is_some() && t < cx.now {
                continue;
            }
            self.call_off(s, t);
            let strike = self.strike(cx, g, tool, self.finger(s, t), Met::plain(0.45 + 0.1 * i as f32, 10 + i as u32));
            self.dead(t, s, 0.05, Strike { palm: strike.palm.max(0.2), ..strike });
        }
    }

    /// The hand goes over the strings and is over them within `most` frames after `at`; the frame of its last
    /// strike.
    pub(super) fn sweep(&mut self, cx: &Cx, p: &Plan, at: u64, most: u64) -> u64 {
        let (g, m, shape) = (p.g, &p.g.manner, &p.shape);
        let sweeps = sweeps(m);
        let mut strings = [0usize; MAX_STRINGS];
        let mut n = 0;
        for s in (p.over.0..p.over.1).filter(|s| sweeps || shape.fret(*s).is_some()) {
            strings[n] = s;
            n += 1;
        }
        let strings = &mut strings[..n];
        if g.up {
            strings.reverse();
        }
        let across = across(cx.kind, cx.s, m, n, cx.s.level_of(m, g.level));
        // No two are the same.
        let across = f64::from(across * (1.0 + 0.3 * cx.s.human * g.dice.miss(TIME))) * cx.sample_rate;
        // Slides and the like are of the whole hand: as far as the lowest finger can go.
        let room = shape.position() - 1;
        // A step that goes on to another chord has its other strings struck one by one, too.
        let from = if g.known && g.joins.is_some() { at.max(cx.now) } else { at };
        let mut last = at.max(cx.now);
        // But not beyond its time: a scratch that began anew would come down on the chord that follows it.
        let Some(left) = most.checked_sub(from - at) else { return last };
        let across = across.min(left as f64);
        for (i, &s) in strings.iter().enumerate() {
            let u = if n > 1 { i as f64 / (n - 1) as f64 } else { 0.0 };
            let t = from + (across * on_the_way(u)).round() as u64;
            // The pop of an octave comes after its thumb.
            let popped = i == 1 && m.with == With::Octave && m.means == Means::Pluck(Tool::Slap);
            let t = if popped { t + cx.frames(POPS) } else { t };
            let past = t < cx.now;
            let t = t.max(cx.now);
            last = last.max(t);
            let passes = n > 1 && cx.kind.is_guitar();
            let popping = Gesture { manner: *cx.s.manner(cx.kind, POP), ..*g };
            let g = if popped { &popping } else { g };
            let met = if passes { Met::in_passing(u as f32, s, cx.s.accent, i as u32) } else { Met::plain(1.0, i as u32) };
            match shape.fret(s) {
                Some(fret) if p.rings[s] => self.refinger(cx, g, s, fret, room),
                Some(fret) => self.pluck(cx, g, s, fret, room, met, at, t),
                // Went by before the keys were all there: too late for a string that only clicks.
                None if past && g.joins.is_some() => {
                    if self.sings(s) {
                        self.quiet(s, cx.now, LEFT);
                    }
                }
                None => {
                    let Means::Pluck(tool) = m.means else { continue };
                    let (weight, seconds) = match m.grip {
                        Grip::Dead(seconds) => (met.weight, seconds),
                        _ => (met.weight * 0.4, 0.03),
                    };
                    let strike = self.strike(cx, g, tool, self.finger(s, t), Met { weight, ..met });
                    self.dead(t, s, seconds, strike);
                }
            }
        }
        last
    }

    /// The finger on the node, if the manner has one.
    pub(super) fn touch(&mut self, cx: &Cx, g: &Gesture, s: usize, t: u64) {
        if let Grip::Node(node) = g.manner.grip {
            self.push(t, Action::Touch { string: s as u8, node });
            self.push(t + cx.frames(NODE), Action::Touch { string: s as u8, node: 0.0 });
        }
    }

    /// One string of the chord, or the note of a bass. `at`: the start of the stroke.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pluck(&mut self, cx: &Cx, g: &Gesture, s: usize, fret: i8, room: i8, met: Met, at: u64, t: u64) {
        let m = &g.manner;
        let string = s as u8;
        let to = f32::from(fret);
        let was = self.foresee(s, t);
        let alone = g.shape.count() == 1;
        let noise = cx.s.noise;
        // Frets below the note that are there. Of a whole hand, as many as its lowest finger has.
        let below = |frets: f32| if fret < 1 { 0.0 } else { frets.min(f32::from(room)) };
        let there = was.fret == to;
        let set = Action::Stop { string, fret: to, how: Landing::Set, noise: noise * if there { 0.1 } else { 0.3 } };
        let under = |frets: f32| Action::Stop { string, fret: to - frets, how: Landing::Set, noise: 0.3 * noise };
        let mut start = to;
        // What the finger does once the string is struck.
        let mut then: Option<(u64, Action)> = None;
        match (m.into, g.slides) {
            (_, Some(seconds)) if was.rings && was.fret > 0.0 && fret > 0 => {
                let how = Landing::Slide(seconds);
                self.push(t, Action::Stop { string, fret: to, how, noise: 0.4 * noise });
            }
            (Into::Slide(frets), _) if below(frets) >= 0.5 => {
                let frets = below(frets);
                self.push(t, under(frets));
                start = to - frets;
                // The hand goes as one, but not from a string before that is struck. Known before,
                // it is there on the beat.
                let first = at.max(cx.now) + cx.frames(REST);
                let there = if g.known { g.at } else { first + cx.frames(cx.s.slide) };
                let leaves = first.max(t + cx.frames(REST));
                let seconds = cx.seconds(there.saturating_sub(leaves)).max(0.03);
                let noise = cx.s.level(g.level) * noise;
                then = Some((leaves, Action::Stop { string, fret: to, how: Landing::Slide(seconds), noise }));
            }
            (Into::Hammer { frets, after }, _) if below(frets) >= 1.0 || alone && fret >= 1 => {
                // One finger can come down on an open string too.
                let frets = if alone { frets.min(to) } else { below(frets) };
                self.push(t, under(frets));
                start = to - frets;
                let lands = at.max(cx.now) + cx.frames(after);
                // The board gives a soft hammer more than it asked for, so it asks for less.
                let force = 0.82 * (cx.s.level(g.level) / USUAL).powf(1.9);
                let how = Landing::Hammer(force.clamp(0.03, 1.0));
                then = Some((lands.max(t + 1), Action::Stop { string, fret: to, how, noise: 0.5 * noise }));
            }
            // Nothing to slide from under the first fret but the open string.
            (Into::Slide(_), _) if fret == 1 && alone => {
                self.push(t, under(1.0));
                start = 0.0;
                let how = Landing::Hammer(0.6);
                then = Some((t + cx.frames(0.05), Action::Stop { string, fret: to, how, noise: 0.5 * noise }));
            }
            _ => {
                if let Some((frets, semitones)) = bent(g, fret, room) {
                    self.push(t, under(frets));
                    start = to - frets;
                    then = Some((t + cx.frames(PUSHES), Action::Push { string, semitones, seconds: BEND * frets }));
                } else {
                    self.push(t, set);
                }
            }
        }
        if let Grip::Dead(seconds) = m.grip {
            if let Means::Pluck(tool) = m.means {
                let strike = self.strike(cx, g, tool, to, met);
                self.dead(t, s, seconds, strike);
            }
            return;
        }
        self.touch(cx, g, s, t);
        let draw = cx.s.level(g.level);
        match m.means {
            Means::Bow => self.push(t, self.bowed(cx, string, to, draw, 0.02 + 0.14 * (1.0 - draw))),
            Means::Pluck(tool) => {
                self.lift_bow(s, t);
                let strike = self.strike(cx, g, tool, start, met);
                self.push(t, Action::Strike { string, strike });
            }
            Means::Knock => {}
        }
        if let Some((t, action)) = then {
            self.push(t, action);
        }
        self.courses[s] = Course {
            wire: self.courses[s].wire,
            holder: g.holder,
            leaves: None,
            close: cx.s.release,
            ending: Some(m.ending),
            palm: m.palm,
            draw,
        };
    }

    pub(super) fn bowed(&self, cx: &Cx, string: u8, fret: f32, level: f32, seconds: f32) -> Action {
        // A bow plays between the bridge and the fingerboard, whatever Place says of plucking.
        let place = cx.s.metres(cx.kind, 0.55 + 0.35 * cx.s.place, fret);
        let drawn = 0.5 * level + 0.5 * cx.dig;
        Action::Bow { string, force: 0.3 + 0.5 * drawn, speed: 0.18 + 0.62 * drawn, place, seconds }
    }

    /// Splash, echo, the flat hand, and vibrato.
    pub(super) fn besides(&mut self, cx: &Cx, g: &Gesture, over: (usize, usize), at: u64) {
        let level = cx.s.level(g.level);
        match g.manner.with {
            With::Splash(strength) => self.push(at, Action::Splash { strength: strength * level }),
            With::Throw => {
                self.queue.cancel(|frame, a| frame >= at && matches!(a, Action::Throw { .. }));
                self.push(at, Action::Throw { on: true });
                let off = match g.manner.ending {
                    Ending::Dive { after, seconds, .. } => after + seconds,
                    _ => 0.5,
                };
                self.push(at + cx.frames(off), Action::Throw { on: false });
            }
            With::Clack(strength) => {
                let beside = [over.0.checked_sub(1), Some(over.1)];
                for s in beside.into_iter().flatten().filter(|s| *s < cx.kind.tuning().len()) {
                    if !(g.keep && self.sounds(s)) {
                        self.call_off(s, at);
                        let strike = self.strike(cx, g, Tool::Palm, self.finger(s, at), Met::plain(strength, 9));
                        self.dead(at, s, 0.06, Strike { snap: 1.0, ..strike });
                    }
                }
            }
            _ => {}
        }
        if cx.s.vibrato > 0.0 && g.manner.grip == Grip::Press && g.manner.length == Length::Held && g.joins.is_none() {
            // A finger lands first and rocks then.
            self.queue.cancel(|frame, a| frame >= at && matches!(a, Action::Vibrato { .. }));
            let hz = cx.s.vib_rate;
            self.push(at, Action::Vibrato { semitones: cx.vibrato, hz, seconds: 0.03 });
            let semitones = cx.vibrato + VIBRATO * cx.s.vibrato;
            self.push(at + cx.frames(0.16), Action::Vibrato { semitones, hz, seconds: 0.35 });
        }
    }

    /// Wheels or knobs moved: what rings follows, and the vibrato.
    pub fn follow(&mut self, cx: &Cx) {
        for (s, c) in self.courses.into_iter().enumerate() {
            // After what a key at this very frame has done to it.
            let (string, wire) = (s as u8, self.foresee(s, cx.now + 1));
            if !wire.rings || wire.struck >= Some(cx.now) {
                continue;
            }
            self.push(cx.now, Action::Palm { string, amount: (cx.mute + c.palm).clamp(0.0, 1.0) });
            if wire.bowed {
                self.push(cx.now, self.bowed(cx, string, wire.fret, c.draw, 0.04));
            }
        }
        self.queue.cancel(|_, a| matches!(a, Action::Vibrato { .. }));
        let semitones = cx.vibrato + VIBRATO * cx.s.vibrato;
        self.push(cx.now, Action::Vibrato { semitones, hz: cx.s.vib_rate, seconds: 0.05 });
    }
}

/// Widest vibrato of the knob, and of the wheels, in semitones either way.
pub const VIBRATO: f32 = 0.45;
