//! Chords as a hand holds them on six strings.
//!
//! All shapes a hand can make near where it is are tried, four frets at a time, and the one that
//! costs least wins. (Those that cannot win any more are passed over; nothing better is missed.)
//! The costs are what a guitarist weighs: every note that matters, the melody on top, few fingers,
//! a short way from the last chord, no string left out in the middle. Nothing is looked up, so any
//! keys give something playable; that the usual chords come out as the usual shapes is what the
//! tests check.

use super::chords::Chord;
use crate::kind::MAX_STRINGS;

/// One fret for each string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// From the lowest string; [`Shape::OFF`] if the string is not played. Below 0: let down.
    pub frets: [i8; MAX_STRINGS],
}

impl Shape {
    pub const OFF: i8 = i8::MIN;
    pub const NONE: Self = Self { frets: [Self::OFF; MAX_STRINGS] };

    pub fn one(string: u8, fret: i8) -> Self {
        let mut shape = Self::NONE;
        shape.frets[string as usize % MAX_STRINGS] = fret;
        shape
    }
    pub fn fret(&self, string: usize) -> Option<i8> {
        self.frets.get(string).copied().filter(|f| *f != Self::OFF)
    }
    /// Strings that are played, and their frets, from the lowest.
    pub fn played(&self) -> impl DoubleEndedIterator<Item = (usize, i8)> + Clone + '_ {
        self.frets.iter().copied().enumerate().filter(|(_, f)| *f != Self::OFF)
    }
    pub fn count(&self) -> usize {
        self.played().count()
    }
    /// The lowest fret a finger is on, 0 if all are open.
    pub fn position(&self) -> i8 {
        self.played().map(|(_, f)| f).filter(|f| *f > 0).min().unwrap_or(0)
    }
    /// Whether open strings are part of it.
    pub fn open(&self) -> bool {
        self.played().any(|(_, f)| f == 0)
    }
    /// The same shape further up; None where the neck ends or an open string would have to move.
    pub fn moved(&self, by: i8, frets: i8) -> Option<Self> {
        let mut out = *self;
        for f in out.frets.iter_mut().filter(|f| **f != Self::OFF) {
            if *f <= 0 && by != 0 || !(1..=frets).contains(&(*f + by)) && by != 0 {
                return None;
            }
            *f += by;
        }
        Some(out)
    }

    /// What it takes to hold: None if four fingers cannot. The first finger may lie flat over the
    /// lowest fret; the others may lie flat over neighbours, which is easy unless a higher string
    /// has to ring through behind them.
    pub fn effort(&self) -> Option<f32> {
        let low = self.position();
        if low == 0 {
            return Some(0.0);
        }
        let at_low = || self.played().filter(|(_, f)| *f == low).map(|(s, _)| s);
        let (first, last) = (at_low().next()?, at_low().next_back()?);
        let barre = !self.frets[first..=last].contains(&0);
        let mut fingers = if barre { 1 } else { at_low().count() };
        let mut effort = 0.0;
        let mut s = 0;
        while s < MAX_STRINGS {
            let fret = self.frets[s];
            let run = if fret <= low { 1 } else { self.frets[s..].iter().take_while(|f| **f == fret).count() };
            if fret > low {
                let behind = self.frets[s + run..].iter().any(|f| *f != Self::OFF && *f < fret);
                match run {
                    1 => fingers += 1,
                    _ if !behind => fingers += 1,
                    2 if fingers < 3 => fingers += 2,
                    // The joint bends back, as in an A shape barre.
                    _ => {
                        fingers += 1;
                        effort += cost::BENT;
                    }
                }
            }
            s += run;
        }
        if fingers > 4 {
            return None;
        }
        // The first finger in the middle and the others spread out on both sides of it.
        let far = |f: &i8| *f >= low + 2;
        if self.frets[..first].iter().any(far) && self.frets[last..].iter().any(far) {
            effort += cost::SPLAYED;
        }
        let highest = self.frets.iter().copied().max().unwrap_or(low);
        Some(effort + fingers as f32 * cost::FINGER + cost::STRETCH[(highest - low).clamp(0, SPAN) as usize])
    }
}

/// What a chord is asked for with.
#[derive(Clone, Copy, Debug)]
pub struct Ask {
    /// Keys of the open strings.
    pub tuning: &'static [u8],
    /// The strings to use: the first, and the one after the last.
    pub strings: (usize, usize),
    /// Where on the neck the hand likes to be.
    pub neck: i8,
    /// The shape held before, if it is still in the fingers.
    pub last: Option<Shape>,
    /// The key to hear on top.
    pub top: Option<u8>,
    /// About where the lowest note should be.
    pub low: Option<u8>,
    /// What rings already and should stay as it is, if it can.
    pub rings: Shape,
}

/// Frets a hand spans, less one: four frets wide.
pub const SPAN: i8 = 3;
/// Highest position of a chord; its highest fret may be [`SPAN`] further up.
const HIGHEST: i8 = 15;

/// Cost of...
mod cost {
    /// a melody note that is not on top, and each semitone the top is away from it
    pub const TOP: f32 = 4.0;
    pub const TOP_STEP: f32 = 0.4;
    /// each semitone the lowest note is away from where the key says
    pub const LOW_STEP: f32 = 0.35;
    /// each fret from where the hand likes to be, and from where it was
    pub const NECK: f32 = 0.3;
    pub const MOVE: f32 = 0.2;
    /// each finger that has to go to another fret of its string
    pub const REFINGER: f32 = 0.12;
    /// each string that rings already and would have to stop, or go to another fret
    pub const RINGS: f32 = 0.8;
    /// each finger; a stretch over so many frets; a finger flat on some strings and off the next;
    /// fingers spread out on both sides of the first
    pub const FINGER: f32 = 0.35;
    pub const STRETCH: [f32; 4] = [0.0, 0.25, 0.7, 2.0];
    pub const BENT: f32 = 0.4;
    pub const SPLAYED: f32 = 2.5;
    /// a string of the set not played: at the low edge (less where there are six), at the high
    /// edge, inside
    pub const LOW_OFF: f32 = 1.2;
    pub const LOW_OFF_SIX: f32 = 0.7;
    pub const HIGH_OFF: f32 = 1.8;
    pub const INNER_OFF: f32 = 5.0;
    /// an open string, and more for each fret the hand likes to be further up: it cannot be
    /// choked by letting go
    pub const OPEN: f32 = 0.3;
    pub const OPEN_UP: f32 = 0.9;
    /// the same note twice at the same pitch
    pub const UNISON: f32 = 3.0;
    /// the root not in the bass, where there is a bass to speak of
    pub const BASS: f32 = 4.0;
    /// notes a semitone apart; a step apart down where that is only mud
    pub const CLASH: f32 = 1.0;
    pub const MUD: f32 = 2.0;
}

/// Different notes a chord is searched with at most: there are no more strings. Who puts a forearm
/// on the keys means none of them in particular, and gets those that leave each other the most room.
const MOST: usize = MAX_STRINGS;
/// Steps of the search after which the best so far will do. More than anything takes, but the audio
/// must not wait, whatever comes.
const ENOUGH: u32 = 1600;
/// Under this key steps are mud.
const LOW: u8 = 50;

struct Search<'a> {
    ask: &'a Ask,
    bass: u8,
    /// Every note of the chord, and what it costs to leave it out and to have it twice. Sets of
    /// notes are bits in this order.
    notes: [Note; MOST],
    count: usize,
    /// Which of them a pitch class is, or none.
    which: [u8; 12],
    /// What it costs at least not to play a string, and what if it is above all others.
    low_off: f32,
    high_off: f32,
    position: i8,
    /// What each string can play at this position.
    places: [Places; MAX_STRINGS],
    /// The lowest strings that can play the bass note, and the fret of the position itself.
    bass_from: usize,
    held_from: usize,
    /// What the strings below one cost at least, with the notes that are missing at the end, if it
    /// and the ones above have a set of notes: their best choice as if a hand could hold anything.
    ahead: [[f32; 1 << MOST]; MAX_STRINGS + 1],
    shape: Shape,
    best: f32,
    found: Shape,
    tried: u32,
}

#[derive(Clone, Copy, Default)]
struct Note {
    need: f32,
    twice: f32,
}

/// The places on a string where a note of the chord is.
#[derive(Clone, Copy, Default)]
struct Places {
    list: [Spot; SPAN as usize + 2],
    len: usize,
    /// Cost of not playing the string, whatever the others do.
    off: f32,
}

#[derive(Clone, Copy, Default)]
struct Spot {
    fret: i8,
    pitch: u8,
    /// Which note of the chord this is.
    note: u8,
    /// Whatever the other strings do.
    cost: f32,
}

/// What is known of a shape while its strings are gone through from the highest down.
#[derive(Clone, Copy, Default)]
struct Soft {
    cost: f32,
    /// Notes it has.
    have: u8,
    /// Pitch of the string above it, the lowest so far.
    lowest: Option<u8>,
    /// Strings left out since the last one played, and before that.
    gap: u8,
    holes: u8,
    /// How often a finger or a group of neighbours starts on each fret from the position up: a byte
    /// for each fret, the position lowest.
    groups: u32,
    /// Fret of the string just above, and the highest one.
    above: i8,
    highest: i8,
    open: bool,
}

/// The best way to hold `chord`. None only if no note of it is on the strings asked for.
pub fn voice(chord: &Chord, ask: &Ask) -> Option<Shape> {
    let s = search(chord, ask);
    s.best.is_finite().then_some(s.found)
}

fn search<'a>(chord: &Chord, ask: &'a Ask) -> Search<'a> {
    let six = ask.strings.0 == 0 && ask.strings.1 == MAX_STRINGS;
    let mut s = Search {
        ask,
        bass: chord.bass,
        notes: Default::default(),
        count: 0,
        which: [u8::MAX; 12],
        low_off: if six { cost::LOW_OFF_SIX } else { cost::LOW_OFF },
        // Two notes are no less for being only two strings.
        high_off: if chord.notes.count_ones() < 3 { cost::LOW_OFF } else { cost::HIGH_OFF },
        position: 0,
        places: Default::default(),
        bass_from: MAX_STRINGS,
        held_from: MAX_STRINGS,
        ahead: [[0.0; 1 << MOST]; MAX_STRINGS + 1],
        shape: Shape::NONE,
        best: f32::INFINITY,
        found: Shape::NONE,
        tried: 0,
    };
    let notes = thinned(chord.notes, 1 << chord.bass | ask.top.map_or(0, |t| 1 << (t % 12)));
    for class in (0..12u8).filter(|n| notes & 1 << n != 0) {
        // Doubled roots and fifths are strong, thirds and sevenths stick out.
        let twice = match (class + 12 - chord.root) % 12 {
            0 => 0.0,
            7 => 0.1,
            3 | 4 => 1.0,
            _ => 2.5,
        };
        s.notes[s.count] = Note { need: chord.need(class), twice };
        s.which[class as usize] = s.count as u8;
        s.count += 1;
    }
    // Below the lowest string nothing comes any more: notes that are missing then are lost.
    let lost = &mut s.ahead[ask.strings.0];
    for have in (0..(1usize << s.count) - 1).rev() {
        let missing = have.trailing_ones() as usize;
        lost[have] = lost[have | 1 << missing] + s.notes[missing].need;
    }
    // From where the hand is outwards, so good shapes are found early and rule out the others.
    let home = ask.neck.clamp(1, HIGHEST);
    for distance in 0..HIGHEST {
        for position in [home + distance, home - distance] {
            if (1..=HIGHEST).contains(&position) && (distance != 0 || position == home) {
                s.at(position);
            }
            if distance == 0 {
                break;
            }
        }
    }
    s
}

/// Leaves out notes between two others until there are few enough. `keep` are not touched.
fn thinned(mut notes: u16, keep: u16) -> u16 {
    let has = |notes: u16, n: u32| notes & 1 << (n % 12) != 0;
    for crowd in [true, false] {
        for n in 0..12 {
            let between = has(notes, n + 11) && has(notes, n + 1);
            if notes.count_ones() as usize > MOST && has(notes, n) && !has(keep, n) && (between || !crowd) {
                notes &= !(1 << n);
            }
        }
    }
    notes
}

impl Search<'_> {
    /// Tries every shape at a position.
    fn at(&mut self, position: i8) {
        let from = |p: i8| f32::from((position - p).abs());
        let moved = self.ask.last.map_or(0.0, |l| from(l.position().max(1)) * cost::MOVE);
        let start = Soft { cost: from(self.ask.neck.max(1)) * cost::NECK + moved, ..Soft::default() };
        // At least one finger, but for open strings alone.
        if start.cost + if position > 1 { cost::FINGER } else { 0.0 } >= self.best {
            return;
        }
        self.position = position;
        self.shape = Shape::NONE;
        self.look();
        let above = self.ask.strings.1.min(self.ask.tuning.len());
        if self.least(above, &start) < self.best {
            self.string(above, start);
        }
    }

    /// Finds what each string can play at this position.
    fn look(&mut self) {
        let ask = self.ask;
        let nut = if self.position <= 3 { Some(0) } else { None };
        (self.bass_from, self.held_from) = (MAX_STRINGS, MAX_STRINGS);
        for s in ask.strings.0..ask.strings.1.min(ask.tuning.len()) {
            let mut places = Places { off: disturbs(ask, s, Shape::OFF), ..Places::default() };
            for fret in (self.position..=self.position + SPAN).chain(nut) {
                let pitch = ask.tuning[s] + fret as u8;
                let note = self.which[pitch as usize % 12];
                if note as usize >= self.count {
                    continue;
                }
                if pitch % 12 == self.bass {
                    self.bass_from = self.bass_from.min(s);
                }
                if fret == self.position {
                    self.held_from = self.held_from.min(s);
                }
                let mut cost = disturbs(ask, s, fret);
                if fret == 0 {
                    cost += cost::OPEN + cost::OPEN_UP * f32::from(ask.neck.max(0));
                }
                if ask.last.and_then(|l| l.fret(s)).is_some_and(|was| was != fret) {
                    cost += cost::REFINGER;
                }
                places.list[places.len] = Spot { fret, pitch, note, cost };
                places.len += 1;
            }
            self.places[s] = places;
        }
        self.look_ahead();
    }

    /// What it costs that the lowest note is not the root, or not the key held lowest.
    fn no_bass(&self) -> f32 {
        // From the A string down there is a bass note to be right or wrong.
        cost::BASS * [1.0, 0.5, 0.05, 0.0][self.ask.strings.0.min(3)]
    }

    /// Fills `ahead` for this position, from the lowest string up.
    fn look_ahead(&mut self) {
        let sets = 1 << self.count;
        for s in self.ask.strings.0..self.ask.strings.1.min(self.ask.tuning.len()) {
            let (below, here) = self.ahead.split_at_mut(s + 1);
            let (below, here) = (&below[s][..sets], &mut here[0][..sets]);
            let places = &self.places[s];
            for (h, b) in here.iter_mut().zip(below) {
                *h = places.off + self.low_off + b;
            }
            for spot in &places.list[..places.len] {
                let bit = 1 << spot.note;
                let twice = spot.cost + self.notes[spot.note as usize].twice;
                for (h, b) in here.chunks_exact_mut(2 * bit).zip(below.chunks_exact(2 * bit)) {
                    let (new, had) = h.split_at_mut(bit);
                    for ((new, had), b) in new.iter_mut().zip(had).zip(&b[bit..]) {
                        *new = new.min(spot.cost + b);
                        *had = had.min(twice + b);
                    }
                }
            }
        }
    }

    /// What a shape costs at least, whatever the strings below `above` do: the fingers it takes
    /// and their stretch, the strings skipped, which are at the edge at best, and a lowest note that
    /// is too low, or wrong with no string left to put it right. Infinite if no hand can hold it.
    fn least(&self, above: usize, soft: &Soft) -> f32 {
        let mut cost = soft.cost + f32::from(soft.gap) * self.low_off;
        // Only at the nut a shape may do without a finger at the position itself.
        if self.position > 1 && soft.groups & 0xFF == 0 && above <= self.held_from {
            return f32::INFINITY;
        }
        let groups = if self.position > 1 { soft.groups | 1 } else { soft.groups };
        if groups != 0 {
            let (first, last) = (groups.trailing_zeros() / 8, groups.ilog2() / 8);
            // One finger can lie over all of the lowest fret, and over neighbours further up.
            let further = (groups >> (8 * first)) & !0xFF;
            let fingers = 1 + (further.wrapping_mul(0x0101_0101) >> 24);
            if fingers > 4 {
                return f32::INFINITY;
            }
            cost += fingers as f32 * cost::FINGER + cost::STRETCH[(last - first) as usize];
        }
        if let Some(lowest) = soft.lowest {
            cost += f32::from(self.ask.low.unwrap_or(0).saturating_sub(lowest)) * cost::LOW_STEP;
            if lowest % 12 != self.bass && above <= self.bass_from {
                cost += self.no_bass();
            }
        }
        cost + self.ahead[above][soft.have as usize]
    }

    /// Tries everything for the string below `above`, and all strings under it.
    fn string(&mut self, above: usize, soft: Soft) {
        self.tried += 1;
        if above <= self.ask.strings.0 {
            return self.done(soft);
        }
        let s = above - 1;
        let places = self.places[s];
        // The most promising first.
        let mut ways = [(f32::INFINITY, Shape::OFF, soft); SPAN as usize + 3];
        let mut count = 0;
        for i in 0..=places.len {
            let way = if i < places.len { self.with(&places.list[i], soft) } else { Some((Shape::OFF, self.without(&places, soft))) };
            let Some((fret, soft)) = way else { continue };
            let least = self.least(s, &soft);
            if least >= self.best {
                continue;
            }
            let at = ways[..count].partition_point(|w| w.0 <= least);
            ways.copy_within(at..count, at + 1);
            ways[at] = (least, fret, soft);
            count += 1;
        }
        for (least, fret, soft) in &ways[..count] {
            // Something has to sound, so until there is a first shape it goes on.
            if *least >= self.best || self.tried >= ENOUGH && self.best.is_finite() {
                break;
            }
            self.shape.frets[s] = *fret;
            self.string(s, *soft);
        }
    }

    fn without(&self, places: &Places, mut soft: Soft) -> Soft {
        match soft.lowest {
            None => soft.cost += self.high_off,
            Some(_) => soft.gap += 1,
        }
        soft.above = Shape::OFF;
        soft.cost += places.off;
        soft
    }

    /// The shape with one more place; None if it is none any more.
    fn with(&self, spot: &Spot, mut soft: Soft) -> Option<(i8, Soft)> {
        let Spot { fret, pitch, note, cost } = *spot;
        soft.holes += soft.gap;
        if soft.holes > 1 {
            // More than one string to keep quiet in the middle is more than a finger can lean on.
            return None;
        }
        soft.cost += cost + f32::from(soft.gap) * cost::INNER_OFF;
        soft.gap = 0;
        if soft.have & 1 << note != 0 {
            soft.cost += self.notes[note as usize].twice;
        }
        soft.have |= 1 << note;
        match soft.lowest {
            None => {
                if let Some(top) = self.ask.top {
                    let off = f32::from(pitch.abs_diff(top)) * cost::TOP_STEP;
                    soft.cost += off + if top % 12 == pitch % 12 { 0.0 } else { cost::TOP };
                }
            }
            Some(l) => match l as i8 - pitch as i8 {
                0 => soft.cost += cost::UNISON,
                1 => soft.cost += cost::CLASH,
                // A string that sounds above the next one: only seconds, and not for nothing.
                d if d < 0 => soft.cost += cost::CLASH,
                2 if pitch < LOW => soft.cost += cost::MUD,
                _ => {}
            },
        }
        soft.lowest = Some(soft.lowest.map_or(pitch, |l| l.min(pitch)));
        if fret > 0 && fret != soft.above {
            soft.groups += 1 << (8 * (fret - self.position));
        }
        (soft.above, soft.highest, soft.open) = (fret, soft.highest.max(fret), soft.open || fret == 0);
        if soft.open && soft.highest > SPAN + 1 {
            // Open strings go with a hand at the nut.
            return None;
        }
        Some((fret, soft))
    }

    fn done(&mut self, soft: Soft) {
        // Shapes without a finger at the position are tried where they belong; all open ones once.
        let Some(lowest) = soft.lowest.filter(|_| soft.groups & 0xFF != 0 || self.position == 1) else { return };
        let mut cost = soft.cost + f32::from(soft.gap) * self.low_off + self.ahead[self.ask.strings.0][soft.have as usize];
        if let Some(low) = self.ask.low {
            cost += f32::from(lowest.abs_diff(low)) * cost::LOW_STEP;
        }
        if lowest % 12 != self.bass {
            cost += self.no_bass();
        }
        if cost >= self.best {
            return;
        }
        let Some(effort) = self.shape.effort() else { return };
        cost += effort;
        if cost < self.best {
            self.best = cost;
            self.found = self.shape;
        }
    }
}

/// What it costs to do that to a string that rings.
fn disturbs(ask: &Ask, s: usize, fret: i8) -> f32 {
    if ask.rings.fret(s).is_some_and(|f| f != fret) { cost::RINGS } else { 0.0 }
}

/// Two keys as they are, on two strings close together; None if no hand can. A double stop is a
/// melody in two voices, so unlike in a chord nothing is added and nothing moves an octave.
pub fn double_stop(keys: [u8; 2], ask: &Ask) -> Option<Shape> {
    let (low, high) = (keys[0].min(keys[1]), keys[0].max(keys[1]));
    let mut best = (f32::INFINITY, Shape::NONE);
    for (i, a) in ask.tuning.iter().enumerate() {
        for (j, b) in ask.tuning.iter().enumerate().skip(i + 1).take(3) {
            let (Some(f), Some(g)) = (low.checked_sub(*a), high.checked_sub(*b)) else { continue };
            let (f, g) = (f as i8, g as i8);
            let open = f == 0 || g == 0;
            if f.max(g) > if open { SPAN + 1 } else { HIGHEST + SPAN } || !open && (f - g).abs() > SPAN {
                continue;
            }
            let position = if open { f.max(g) } else { f.min(g) };
            let mut shape = Shape::NONE;
            (shape.frets[i], shape.frets[j]) = (f, g);
            let outside = |s: usize| if (ask.strings.0..ask.strings.1).contains(&s) { 0.0 } else { 0.8 };
            let from = |p: i8| f32::from((position - p).abs());
            let cost = from(ask.neck.max(1)) * cost::NECK
                + ask.last.map_or(0.0, |l| from(l.position().max(1)) * cost::MOVE)
                + outside(i)
                + outside(j)
                + (j - i - 1) as f32 * 0.8
                + (0..ask.tuning.len()).map(|s| disturbs(ask, s, shape.frets[s])).sum::<f32>()
                + if open { cost::OPEN_UP * f32::from(ask.neck.max(0)) } else { cost::STRETCH[(f - g).unsigned_abs() as usize] };
            if cost < best.0 {
                best = (cost, shape);
            }
        }
    }
    best.0.is_finite().then_some(best.1)
}

#[cfg(test)]
#[path = "tests/voicing.rs"]
mod tests;
