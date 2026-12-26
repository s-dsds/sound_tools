//! What a box does, as a picture of its knobs and of the sound in it: one for each family of devices,
//! small on the canvas and in the shelf, and in large with dots that can be dragged.
//!
//! A family is a module with up to five functions: `small`; `large`, and for it `dots` (where there is
//! something to take hold of), `pull` (what a dot does to the knobs when it is taken to a place) and
//! sometimes `tap` (what a click does).

mod bars;
mod cloud;
mod cone;
pub(in crate::editor) mod curve;
mod drive;
mod hump;
mod reels;
pub(in crate::editor) mod repeats;
mod springs;
mod squeeze;
mod sweep;

use super::alive::{Motion, STILL};
use string_engine::rig::{Category, Model, KNOBS};
use ui_kit::{Align, Color, Painter, Pos, Rect, Text, Theme};

/// All a picture is drawn from.
pub struct Scene<'a> {
    pub t: &'a Theme,
    pub model: &'a Model,
    /// Its knobs in their own units.
    pub knobs: [f32; KNOBS],
    pub on: bool,
    pub m: &'a Motion,
    pub bpm: f32,
}

/// Something to take hold of in a large picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    pub at: Pos,
    /// What it does, in a few words.
    pub hint: &'static str,
}

/// Knobs and what they are to be, in their own units.
pub type Turned = Vec<(usize, f32)>;

impl<'a> Scene<'a> {
    /// A device as it comes out of its carton, switched on: for the shelf.
    pub fn new(t: &'a Theme, model: &'a Model) -> Self {
        let mut knobs = [0.0; KNOBS];
        knobs.iter_mut().zip(model.knobs).for_each(|(v, k)| *v = k.default);
        Self { t, model, knobs, on: true, m: &STILL, bpm: 100.0 }
    }

    /// How a knob stands; 0 if there is none of that name.
    pub fn get(&self, key: &str) -> f32 {
        self.model.knob(key).map_or(0.0, |k| self.knobs[k])
    }

    /// The same as 0..=1 of its way.
    pub fn share(&self, key: &str) -> f32 {
        self.model.knob(key).map_or(0.0, |k| self.model.knobs[k].to_normalized(self.knobs[k]))
    }

    /// The knob `key` at `value`, for a list of [`Turned`].
    pub fn turned(&self, key: &str, value: f32) -> Option<(usize, f32)> {
        self.model.knob(key).map(|k| (k, value))
    }

    /// The same at 0..=1 of its way.
    pub fn turned_to(&self, key: &str, share: f32) -> Option<(usize, f32)> {
        self.model.knob(key).map(|k| (k, self.model.knobs[k].from_normalized(share.clamp(0.0, 1.0))))
    }

    /// `color`, or a grey of it while the box is switched off.
    pub fn ink(&self, color: Color) -> Color {
        if self.on { color } else { color.mix(self.t.panel, 0.55).mix(self.t.text_faint, 0.35) }
    }

    pub fn accent(&self) -> Color {
        self.ink(self.t.accent)
    }

    pub fn second(&self) -> Color {
        self.ink(self.t.accent2)
    }

    /// How bright it is with sound coming out, 0..=1.
    pub fn light(&self) -> f32 {
        if self.on { super::alive::glow(self.m.output) } else { 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Drive,
    Cone,
    Repeats,
    Springs,
    Reels,
    Bars,
    Hump,
    Sweep,
    Squeeze,
    Cloud,
    Curve,
}

fn family(model: &Model) -> Family {
    match model.key {
        "squeeze" => Family::Squeeze,
        "wah" => Family::Hump,
        "fuzz" => Family::Drive,
        "spring" => Family::Springs,
        "tape" => Family::Reels,
        "isolator" => Family::Bars,
        _ => match model.category {
            Category::Pedals => Family::Sweep,
            Category::Amps => Family::Drive,
            Category::Speakers => Family::Cone,
            Category::Echoes => Family::Repeats,
            Category::Spaces => Family::Cloud,
            Category::Desk => Family::Curve,
        },
    }
}

/// Calls the function of that name of the family.
macro_rules! of_family {
    ($scene:expr, $what:ident($($arg:expr),*)) => {
        match family($scene.model) {
            Family::Drive => drive::$what($($arg),*),
            Family::Cone => cone::$what($($arg),*),
            Family::Repeats => repeats::$what($($arg),*),
            Family::Springs => springs::$what($($arg),*),
            Family::Reels => reels::$what($($arg),*),
            Family::Bars => bars::$what($($arg),*),
            Family::Hump => hump::$what($($arg),*),
            Family::Sweep => sweep::$what($($arg),*),
            Family::Squeeze => squeeze::$what($($arg),*),
            Family::Cloud => cloud::$what($($arg),*),
            Family::Curve => curve::$what($($arg),*),
        }
    };
}

/// On the canvas, about 100 x 44, and half of that in the shelf.
pub fn small(p: &mut Painter, rect: Rect, scene: &Scene) {
    of_family!(scene, small(p, rect, scene));
}

/// Whether there is room for one of the large pictures; without it nothing is drawn nor to be dragged.
pub fn has_room(rect: Rect) -> bool {
    rect.w >= 160.0 && rect.h >= 60.0
}

/// What can be dragged is not drawn: see [`dots`].
pub fn large(p: &mut Painter, rect: Rect, scene: &Scene) {
    if !has_room(rect) {
        return;
    }
    of_family!(scene, large(p, rect, scene));
}

pub fn dots(rect: Rect, scene: &Scene) -> Vec<Dot> {
    if !has_room(rect) {
        return Vec::new();
    }
    of_family!(scene, dots(rect, scene))
}

/// What the knobs are when dot `which` is dragged to a place.
pub fn pull(rect: Rect, scene: &Scene, which: usize, to: Pos) -> Turned {
    if !has_room(rect) || !(to.x.is_finite() && to.y.is_finite()) {
        return Vec::new();
    }
    let turned: Turned = of_family!(scene, pull(rect, scene, which, to));
    turned.into_iter().filter(|(_, v)| v.is_finite()).collect()
}

/// A switch of the box that a click at a place turns over.
pub fn tap(rect: Rect, scene: &Scene, at: Pos) -> Option<usize> {
    if family(scene.model) == Family::Bars { bars::tap(rect, scene, at) } else { None }
}

// ---- what several families draw with ----------------------------------------------------------------

/// Frequencies along a line, 20 Hz to 20 kHz, every octave as wide as the next.
#[derive(Clone, Copy)]
pub(in crate::editor) struct Scale {
    pub x: f32,
    pub w: f32,
}

pub(in crate::editor) const LOWEST: f32 = 20.0;
pub(in crate::editor) const OCTAVES: f32 = 9.966;

impl Scale {
    pub fn new(rect: Rect) -> Self {
        Self { x: rect.x, w: rect.w.max(1.0) }
    }

    pub fn x(self, hz: f32) -> f32 {
        self.x + self.w * ((hz.max(1.0) / LOWEST).log2() / OCTAVES).clamp(0.0, 1.0)
    }

    pub fn hz(self, x: f32) -> f32 {
        LOWEST * (((x - self.x) / self.w).clamp(0.0, 1.0) * OCTAVES).exp2()
    }

    /// A curve of decibels over it: `db` gives them for a frequency. 0 dB lies at `zero`, and one of them
    /// is `per` pixels high; nothing leaves `rect`.
    pub fn curve(self, rect: Rect, zero: f32, per: f32, points: usize, db: impl Fn(f32) -> f32) -> Vec<Pos> {
        (0..=points)
            .map(|i| {
                let x = self.x + self.w * i as f32 / points as f32;
                Pos::new(x, (zero - per * db(self.hz(x))).clamp(rect.y, rect.bottom()))
            })
            .collect()
    }

    /// Lines at 100 Hz, 1 kHz and 10 kHz, with a word at each where `curve` does not run through it.
    fn lines(self, p: &mut Painter, rect: Rect, t: &Theme, curve: &[Pos]) {
        for (hz, word) in [(100.0, "100"), (1000.0, "1 k"), (10_000.0, "10 k")] {
            let x = self.x(hz);
            p.vline(x, rect.y, rect.bottom(), t.border.alpha(0.6));
            let low = curve.iter().any(|at| (x - 4.0..x + 28.0).contains(&at.x) && at.y > rect.bottom() - 20.0);
            let y = if low { rect.y + 7.0 } else { rect.bottom() - 7.0 };
            p.text(Pos::new(x + 4.0, y), word, Text::new(10.0, t.text_faint));
        }
    }
}

/// Gain in decibels of a filter that lets through what is above `hz`, 12 dB per octave.
pub(in crate::editor) fn high_pass(f: f32, hz: f32) -> f32 {
    -10.0 * (1.0 + (hz / f.max(1.0)).powi(4)).log10()
}

pub(in crate::editor) fn low_pass(f: f32, hz: f32) -> f32 {
    -10.0 * (1.0 + (f / hz.max(1.0)).powi(4)).log10()
}

/// How far down a curve has come where its end is taken hold of, in dB.
const DOWN: f32 = 6.0;

/// Where the highs of a curve have gone down by [`DOWN`].
fn end_of(tone: impl Fn(f32) -> f32) -> f32 {
    let steps = 120;
    let hz = |i: f32| LOWEST * (OCTAVES * i / steps as f32).exp2();
    let Some(last) = (0..=steps).rev().find(|i| tone(hz(*i as f32)) >= -DOWN) else { return LOWEST };
    // Between that point and the next.
    let (a, b) = (tone(hz(last as f32)) + DOWN, tone(hz((last + 1) as f32)) + DOWN);
    hz((last as f32 + (a / (a - b).max(1e-6)).clamp(0.0, 1.0)).min(steps as f32))
}

/// The age that puts the end of a curve nearest to `x`.
fn age_for(end: impl Fn(f32) -> f32, x: f32) -> f32 {
    let off = |age: &f32| (end(*age) - x).abs();
    (0..=100).map(|i| 0.01 * i as f32).min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(0.0)
}

/// A hump of `db` around `hz`, about `wide` octaves to each side.
pub(in crate::editor) fn hump(f: f32, hz: f32, db: f32, wide: f32) -> f32 {
    let off = (f / hz.max(1.0)).log2() / wide;
    db * (-off * off).exp()
}

/// `db` for everything below `hz`, softly.
fn low_shelf(f: f32, hz: f32, db: f32) -> f32 {
    db / (1.0 + (f / hz).powi(2))
}

fn high_shelf(f: f32, hz: f32, db: f32) -> f32 {
    db / (1.0 + (hz / f.max(1.0)).powi(2))
}

/// The place 0..=1 at which something that only rises gets to `wanted`: for what has no simple way back.
pub(in crate::editor) fn found(wanted: f32, mut rising: impl FnMut(f32) -> f32) -> f32 {
    if rising(1.0) <= wanted {
        return 1.0;
    }
    if rising(0.0) >= wanted {
        return 0.0;
    }
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..14 {
        let middle = 0.5 * (low + high);
        if rising(middle) < wanted { low = middle } else { high = middle }
    }
    0.5 * (low + high)
}

/// A well in a large picture, with a word in its corner.
fn well(p: &mut Painter, rect: Rect, scene: &Scene, word: &str) {
    p.rrect(rect, 8.0, scene.t.well);
    if !word.is_empty() {
        p.text(Pos::new(rect.x + 10.0, rect.y + 12.0), word, Text::new(10.5, scene.t.text_dim));
    }
}

/// A picture in two wells: `share` of the width for the first.
fn halves(rect: Rect, share: f32) -> (Rect, Rect) {
    let mut left = rect;
    let right = left.take_right((rect.w * (1.0 - share) - 5.0).max(1.0));
    left.take_right(10.0);
    (left, right)
}

pub(in crate::editor) fn caption(p: &mut Painter, at: Pos, text: &str, align: Align, color: Color) {
    p.text(at, text, Text::new(10.0, color).align(align));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::rig::alive::TRACE;
    use string_engine::rig::models;

    const ROOM: Rect = Rect::new(20.0, 30.0, 480.0, 130.0);

    /// Every device, with its knobs at either end, in the middle and as delivered.
    fn every(mut look: impl FnMut(&Scene)) {
        let theme = &crate::looks::ROOTS.theme;
        let motion = Motion {
            input: 0.5, output: 3.0, held: -9.0, turn: 0.4, seconds: 0.3, reel: 2.0, shake: 1.0, trace: [-6.0; TRACE], sounds: true,
        };
        for model in models() {
            for at in [None, Some(0.0), Some(0.5), Some(1.0)] {
                let mut scene = Scene { m: &motion, ..Scene::new(theme, &model) };
                if let Some(at) = at {
                    scene.knobs.iter_mut().zip(model.knobs).for_each(|(v, k)| *v = k.from_normalized(at));
                }
                look(&scene);
            }
        }
    }

    #[test]
    fn every_dot_lies_in_its_picture_and_says_what_it_does() {
        every(|scene| {
            for dot in dots(ROOM, scene) {
                assert!(ROOM.contains(dot.at), "{}: {dot:?} with {:?}", scene.model.key, scene.knobs);
                assert!(!dot.hint.is_empty());
            }
        });
    }

    #[test]
    fn every_device_has_something_to_drag() {
        every(|scene| assert!(!dots(ROOM, scene).is_empty(), "{}", scene.model.key));
    }

    #[test]
    fn a_dot_goes_where_it_is_pulled() {
        every(|scene| {
            for (i, dot) in dots(ROOM, scene).iter().enumerate() {
                // Not moving it changes next to nothing.
                for (knob, v) in pull(ROOM, scene, i, dot.at) {
                    let spec = &scene.model.knobs[knob];
                    let off = (spec.to_normalized(v) - spec.to_normalized(scene.knobs[knob])).abs();
                    assert!(off < 0.03 || spec.is_stepped(), "{} {}: {} becomes {v}", scene.model.key, spec.key, scene.knobs[knob]);
                }
                // Pulled somewhere else it does something, and stays within the range of the knob.
                let mut moved = false;
                for to in [Pos::new(-900.0, -900.0), Pos::new(900.0, 900.0), Pos::new(200.0, 70.0), Pos::new(330.0, 110.0)] {
                    for (knob, v) in pull(ROOM, scene, i, to) {
                        let spec = &scene.model.knobs[knob];
                        assert!(v >= spec.min - 1e-3 && v <= spec.max + 1e-3, "{} {}: {v}", scene.model.key, spec.key);
                        moved |= (v - scene.knobs[knob]).abs() > 1e-3;
                    }
                }
                assert!(moved, "{}: dot {i} does nothing", scene.model.key);
            }
        });
    }

    #[test]
    fn a_picture_without_room_turns_no_knob_to_nonsense() {
        every(|scene| {
            for room in [Rect::new(0.0, 0.0, 0.0, 0.0), Rect::new(5.0, 5.0, 3.0, 2.0), Rect::new(0.0, 0.0, 160.0, 60.0)] {
                for i in 0..dots(room, scene).len().max(1) {
                    for to in [Pos::new(f32::NAN, 1.0), Pos::new(1.0, 1.0), Pos::new(-1e9, 1e9)] {
                        assert!(pull(room, scene, i, to).iter().all(|(_, v)| v.is_finite()));
                    }
                }
            }
        });
    }
}
