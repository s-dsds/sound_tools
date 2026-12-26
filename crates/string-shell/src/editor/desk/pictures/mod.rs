//! The boxes on the stage: large, alive, and the control of themselves. The families of the Rig page that are
//! played in a mix have pictures of their own here ([`echo`], [`cut`], [`coils`], [`space`]); the others are
//! the ones from there, without their frames.

mod coils;
mod cut;
mod echo;
mod space;

use super::cast::{sort, Sort};
use super::past::{Of, Past, Round};
use crate::editor::rig::alive::lit;
use crate::editor::rig::pictures::{self as rig, caption, Scene, Turned};
pub use crate::editor::rig::pictures::Dot;
use string_engine::rig::{Gesture, Model, KNOBS};
use ui_kit::{Align, Color, Painter, Pos, Rect, Text, Theme};

/// All a picture is drawn from.
pub struct Act<'a> {
    /// As it is now, with the hands on its knobs.
    pub s: Scene<'a>,
    /// The knobs as they are set: where the dots are.
    pub set: [f32; KNOBS],
    pub past: &'a Past,
    pub place: usize,
    /// How far the echoes are held, 0..=1, and the tape of this one if it goes round.
    pub hold: f32,
    pub round: Option<&'a Round>,
}

impl<'a> Act<'a> {
    fn sort(&self) -> Sort {
        sort(self.s.model)
    }

    /// The box as it is set.
    pub fn at_rest(&self) -> Scene<'a> {
        Scene { knobs: self.set, ..self.s }
    }

    /// 0..=1 for what went into it so many seconds ago, `share` of it.
    fn heard(&self, ago: f32, share: f32) -> f32 {
        if self.s.on { lit(self.past.at(Of::Into(self.place), ago) * share) } else { 0.0 }
    }
}

/// The colours without a ground of their own, where the pictures of the Rig page stand in wells, and all in
/// the one colour that light has here.
pub fn bare(t: &Theme) -> Theme {
    Theme { well: t.bg.alpha(0.0), accent2: t.accent, ..*t }
}

macro_rules! of_sort {
    ($act:expr, $what:ident($($arg:expr),*), $else:expr) => {
        match $act.sort() {
            Sort::Echo => echo::$what($($arg),*),
            Sort::Springs => coils::$what($($arg),*),
            Sort::Cut => cut::$what($($arg),*),
            Sort::Space => space::$what($($arg),*),
            Sort::Sweep | Sort::Other => $else,
        }
    };
}

/// Whether there is room for more than a sign of what it is. Some pictures of the Rig page are two side by side.
fn is_large(rect: Rect, model: &Model) -> bool {
    rig::has_room(rect) && rect.h >= 90.0 && (is_single(model) || rect.w >= 300.0)
}

fn is_single(model: &Model) -> bool {
    sort(model) == Sort::Sweep || matches!(model.key, "console" | "wah")
}

/// What a picture takes of the room there is: some look stretched if they are higher than wide.
pub fn room(rect: Rect, model: &Model) -> Rect {
    match sort(model) {
        Sort::Sweep | Sort::Other if is_large(rect, model) => rect.centered(rect.w, rect.h.min(if is_single(model) { 0.85 } else { 0.45 } * rect.w)),
        Sort::Sweep | Sort::Other => {
            let w = rect.w.min(2.3 * rect.h);
            rect.centered(w, (w / 2.3).max(20.0).min(rect.h))
        }
        _ => rect,
    }
}

pub fn draw(p: &mut Painter, rect: Rect, act: &Act) {
    of_sort!(act, draw(p, rect, act), {
        if is_large(rect, act.s.model) {
            rig::large(p, rect, &act.s);
        } else {
            rig::small(p, rect, &act.s);
        }
    });
}

pub fn dots(rect: Rect, act: &Act) -> Vec<Dot> {
    of_sort!(act, dots(rect, act), if is_large(rect, act.s.model) { rig::dots(rect, &act.at_rest()) } else { Vec::new() })
}

/// What the knobs are to be when dot `which` is pulled to a place.
pub fn pull(rect: Rect, act: &Act, which: usize, to: Pos) -> Turned {
    if !(to.x.is_finite() && to.y.is_finite()) {
        return Vec::new();
    }
    let turned = of_sort!(act, pull(rect, act, which, to), rig::pull(rect, &act.at_rest(), which, to));
    let fits = |(knob, v): &(usize, f32)| v.is_finite() && act.s.model.knobs.get(*knob).is_some();
    turned.into_iter().filter(fits).collect()
}

/// A switch of the box that a click at a place turns over.
pub fn tap(rect: Rect, act: &Act, at: Pos) -> Option<usize> {
    if act.sort() == Sort::Cut { cut::tap(rect, act, at) } else { None }
}

/// The knob that a small picture is pulled up and down for: what one would reach for first.
pub fn first(model: &Model) -> Option<usize> {
    ["amount", "drive", "gain", "mic", "level"].into_iter().find_map(|key| model.knob(key)).or(if model.knobs.is_empty() { None } else { Some(0) })
}

/// Whether a press on the picture is a boot against it.
pub fn is_kicked(act: &Act) -> bool {
    act.sort() == Sort::Springs && act.s.model.wants(Gesture::Kick)
}

/// What is to be read beside the name, as it is set.
pub fn words(act: &Act, text: impl Fn(usize) -> String) -> String {
    let model = act.s.model;
    let of = |key: &str| model.knob(key).map(&text);
    let free = |time: &str, free: &str| of(time).and_then(|v| if v == "Free" { of(free) } else { Some(v) });
    let two = match act.sort() {
        Sort::Echo => [free("time", "free"), of("feedback")],
        Sort::Springs | Sort::Space => [of("decay"), None],
        Sort::Cut => [of("highpass").filter(|v| v != "Off"), None],
        Sort::Sweep => [free("time", "hz").or_else(|| of("rate")), None],
        Sort::Other => [None, None],
    };
    two.into_iter().flatten().collect::<Vec<_>>().join("  \u{b7}  ")
}

/// Light on a thing that is not lit at all to one that is as bright as it gets.
fn shining(color: Color, light: f32) -> Color {
    color.mix(Color::WHITE, 0.55 * light.clamp(0.0, 1.0)).alpha(0.30 + 0.70 * light.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::rig::alive::{Motion, TRACE};
    use string_engine::rig::models;

    const ROOM: Rect = Rect::new(300.0, 120.0, 380.0, 320.0);

    /// Every device, with its knobs at either end, in the middle and as delivered.
    fn every(mut look: impl FnMut(&Act)) {
        let theme = &crate::looks::DUBWISE.theme;
        let motion = Motion {
            input: 0.5, output: 3.0, held: -9.0, turn: 0.4, seconds: 0.3, reel: 2.0, shake: 1.0, trace: [-6.0; TRACE], sounds: true,
        };
        let past = Past::default();
        for model in models() {
            for at in [None, Some(0.0), Some(0.5), Some(1.0)] {
                let mut s = Scene { m: &motion, ..Scene::new(theme, &model) };
                if let Some(at) = at {
                    s.knobs.iter_mut().zip(model.knobs).for_each(|(v, k)| *v = k.from_normalized(at));
                }
                look(&Act { set: s.knobs, s, past: &past, place: 0, hold: 0.0, round: None });
            }
        }
    }

    #[test]
    fn every_dot_lies_in_its_picture_and_says_what_it_does() {
        every(|act| {
            for room in [ROOM, Rect::new(0.0, 0.0, 130.0, 240.0), Rect::new(0.0, 0.0, 900.0, 420.0)] {
                for dot in dots(room, act) {
                    assert!(room.contains(dot.at), "{}: {dot:?} in {room:?} with {:?}", act.s.model.key, act.set);
                    assert!(!dot.hint.is_empty());
                }
            }
        });
    }

    #[test]
    fn a_dot_goes_where_it_is_pulled() {
        every(|act| {
            for (i, dot) in dots(ROOM, act).iter().enumerate() {
                for (knob, v) in pull(ROOM, act, i, dot.at) {
                    let spec = &act.s.model.knobs[knob];
                    let off = (spec.to_normalized(v) - spec.to_normalized(act.set[knob])).abs();
                    assert!(off < 0.03 || spec.is_stepped(), "{} {}: {} becomes {v}", act.s.model.key, spec.key, act.set[knob]);
                }
                let mut moved = false;
                for to in [Pos::new(-900.0, -900.0), Pos::new(1900.0, 1900.0), Pos::new(400.0, 200.0), Pos::new(600.0, 380.0)] {
                    for (knob, v) in pull(ROOM, act, i, to) {
                        let spec = &act.s.model.knobs[knob];
                        assert!(v >= spec.min - 1e-3 && v <= spec.max + 1e-3, "{} {}: {v}", act.s.model.key, spec.key);
                        moved |= (v - act.set[knob]).abs() > 1e-3;
                    }
                }
                assert!(moved, "{}: dot {i} does nothing", act.s.model.key);
            }
        });
    }

    #[test]
    fn a_picture_without_room_turns_no_knob_to_nonsense() {
        every(|act| {
            for room in [Rect::new(0.0, 0.0, 0.0, 0.0), Rect::new(5.0, 5.0, 3.0, 2.0), Rect::new(0.0, 0.0, 60.0, 60.0)] {
                for i in 0..dots(room, act).len().max(1) {
                    for to in [Pos::new(f32::NAN, 1.0), Pos::new(1.0, 1.0), Pos::new(-1e9, 1e9)] {
                        assert!(pull(room, act, i, to).iter().all(|(_, v)| v.is_finite()));
                    }
                }
            }
        });
    }

    #[test]
    fn what_is_shown_large_has_the_room_it_needs() {
        for model in models() {
            for w in 60..400 {
                let rect = Rect::new(0.0, 0.0, w as f32, 300.0);
                let taken = room(rect, &model);
                assert!(!is_large(taken, &model) || rig::has_room(taken), "{} at {w}", model.key);
                assert!(rect.contains(taken.center()) && taken.w <= rect.w);
            }
        }
    }

    #[test]
    fn what_is_small_has_a_knob_to_pull() {
        every(|act| assert!(first(act.s.model).is_some(), "{}", act.s.model.key));
    }
}
