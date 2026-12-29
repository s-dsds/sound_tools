//! The right hand without a hand: what strikes the strings, as a shape that is dragged along them (Place)
//! and up and down (Attack), with a ring of light around it for how deep it digs (Dig).

use super::board::Board;
use super::motion::Motion;
use crate::editor::play::grip::around;
use crate::editor::play::styles::manner;
use crate::editor::{widgets, Ctx};
use string_engine::params::{hand, HAND};
use string_engine::player::styles::Means;
use string_engine::Kind;
use ui_kit::{Align, Color, Interaction, Painter, Pos, Rect, Shade, Text, Theme, Ui};

const PLACE: usize = HAND.at(hand::PLACE);
const HARD: usize = HAND.at(hand::HARD);
const DIG: usize = HAND.at(hand::DIG);

/// Height of the thing, and points along one side of it.
const TALL: f32 = 46.0;
const PARTS: usize = 22;
/// The ring of Dig at both ends, and the way to its dot.
const RING: (f32, f32) = (33.0, 66.0);
const LEAN: (f32, f32) = (-0.8, 0.6);

/// Half the width of a thumb, a fingertip and a plectrum at `v`, 0 at the top and 1 at the tip.
fn thumb(v: f32) -> f32 {
    22.0 * (1.0 - (2.0 * v - 1.0).powi(2)).max(0.0).powf(0.42)
}
fn finger(v: f32) -> f32 {
    let round = |d: f32| (1.0 - d * d).max(0.0).sqrt();
    let top = if v < 0.16 { round(1.0 - v / 0.16).powf(0.7) } else { 1.0 };
    let tip = if v > 0.45 { round((v - 0.45) / 0.55).powf(0.9) } else { 1.0 };
    15.5 * top * tip
}
fn pick(v: f32) -> f32 {
    if v < 0.2 {
        13.0 + 11.0 * (1.0 - (1.0 - v / 0.2).powi(2)).max(0.0).sqrt()
    } else {
        24.0 * (1.0 - ((v - 0.2) / 0.8).powf(1.35)).max(0.0)
    }
}

/// The outline for an Attack of `q`, its middle at 0.
fn outline(q: f32) -> Vec<Pos> {
    let q = q.clamp(0.0, 1.0);
    let half = |v: f32| {
        if q < 0.4 {
            thumb(v) + (finger(v) - thumb(v)) * q / 0.4
        } else {
            finger(v) + (pick(v) - finger(v)) * (q - 0.4) / 0.6
        }
    };
    let point = |k: usize, side: f32| {
        let v = k as f32 / PARTS as f32;
        // Closer together where it is round.
        let v = 0.5 - 0.5 * (v * std::f32::consts::PI).cos();
        Pos::new(side * half(v), (v - 0.5) * TALL)
    };
    (0..=PARTS).map(|k| point(k, 1.0)).chain((0..=PARTS).rev().map(|k| point(k, -1.0))).collect()
}

/// What an Attack is called.
pub fn tool_name(q: f32) -> &'static str {
    match q {
        q if q < 0.16 => "Soft flesh",
        q if q < 0.42 => "Fingertip",
        q if q < 0.7 => "Nail",
        _ => "Pick",
    }
}

/// Where it strikes, in words.
pub fn place_name(place: f32) -> &'static str {
    match place {
        p if p < 0.18 => "over the neck, round",
        p if p < 0.42 => "towards the neck, warm",
        p if p < 0.6 => "in the middle",
        p if p < 0.82 => "towards the bridge, tight",
        _ => "by the bridge, thin",
    }
}

/// What strikes in the style in play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum With {
    Hand,
    Bow,
    Knock,
}

pub fn with(ctx: &Ctx) -> With {
    let style = if ctx.playing { ctx.tel.style } else { ctx.value(crate::editor::play::styles::STYLE) as u8 };
    match manner(ctx, style).means {
        Means::Bow => With::Bow,
        Means::Knock => With::Knock,
        Means::Pluck(_) => With::Hand,
    }
}

/// The hand as it stands in this frame.
pub struct Hand {
    /// Where it rests: this is what is dragged.
    pub home: Pos,
    ring: f32,
    dot: Pos,
    it: Interaction,
    dig: Interaction,
}

/// How high up the strings an Attack stands, within what is free of the outer strings.
fn height(b: &Board, x: f32) -> (f32, f32) {
    (b.bottom(x) - 0.5 * b.gap_at(x), b.top(x) + 0.5 * b.gap_at(x))
}

/// Where it rests, by Place and Attack.
pub fn rests(b: &Board, place: f32, attack: f32) -> Pos {
    let x = b.hand(place);
    let (soft, hard) = height(b, x);
    Pos::new(x, soft + (hard - soft) * attack)
}

fn home(b: &Board, ctx: &Ctx) -> Pos {
    rests(b, ctx.position(PLACE) as f32, ctx.position(HARD) as f32)
}

impl Hand {
    /// What the pointer does to it. `free`: nothing in front of it has the pointer.
    pub fn touch(ui: &mut Ui, b: &Board, ctx: &mut Ctx, free: bool) -> Self {
        let at = home(b, ctx);
        let radius = |ctx: &Ctx| RING.0 + (RING.1 - RING.0) * ctx.position(DIG) as f32;
        let ring = radius(ctx);
        let mut dot = at + Pos::new(LEAN.0 * ring, LEAN.1 * ring);
        // It stays on the stage.
        dot.y = dot.y.min(b.stage.bottom() - 10.0);
        let (mut it, mut dig) = (Interaction::default(), Interaction::default());
        if free {
            dig = ctx.dot(ui, "dig", [DIG], dot, |to| [((to - at).x.hypot((to - at).y) - RING.0) / (RING.1 - RING.0)]);
        }
        if free && !dig.hovered {
            it = ui.interact(Ui::id("hand"), around(at, 25.0));
            ctx.pull_dot(ui, [PLACE, HARD], it, at, |to| {
                let (soft, hard) = height(b, to.x);
                [b.place(to.x), (soft - to.y) / (soft - hard)]
            });
        }
        let home = home(b, ctx);
        let ring = radius(ctx);
        Self { home, ring, dot: dot + (home - at), it, dig }
    }

    pub fn hot(&self) -> bool {
        self.it.hovered || self.it.held || self.dig.hovered || self.dig.held
    }

    /// `struck`: where the last stroke was; some styles have a place of their own.
    pub fn paint(&self, ui: &mut Ui, b: &Board, m: &Motion, ctx: &Ctx, struck: f32) {
        let t = ui.theme;
        let (q, hot) = (ctx.position(HARD) as f32, self.it.hovered || self.it.held);
        let stroke = m.stroke.filter(|s| s.age < 0.4);
        let hit = stroke.map_or(0.0, |s| (1.0 - s.age / 0.3).max(0.0));
        // The line it goes along.
        let (y0, y1) = (b.top(self.home.x) - 0.62 * b.gap, b.bottom(self.home.x) + 0.62 * b.gap);
        let mut y = y0;
        while y < y1 {
            ui.p.vline(self.home.x, y, (y + 3.0).min(y1), t.text.alpha(if hot { 0.45 } else { 0.22 }));
            y += 7.0;
        }
        let color = t.accent.mix(t.text, 0.35 * hit);
        ui.p.circle_shaded(
            self.home, self.ring + 16.0, Shade::Around(self.home, (0.0, self.ring + 16.0), color.alpha(0.42 + 0.3 * hit), color.alpha(0.0)),
        );
        let lit = self.dig.hovered || self.dig.held || hot;
        ui.p.circle_stroke(self.home, self.ring, 1.2, t.accent.alpha(if lit { 0.75 } else { 0.30 }));
        // While it is in the hand it stays there; otherwise it goes where it strikes.
        let moved = stroke.filter(|_| !self.it.held).and_then(|s| s.hand(b, self.home.x));
        let at = moved.map_or(self.home, |(y, much)| {
            Pos::new(self.home.x + (struck - self.home.x) * much, self.home.y + (y - self.home.y) * much)
        });
        match with(ctx) {
            With::Bow => bow(&mut ui.p, b, m, self.home.x, t),
            With::Knock => knock(&mut ui.p, b, m, t),
            With::Hand => {}
        }
        match with(ctx) {
            With::Hand => thing(&mut ui.p, at, q, t, hot),
            // What will strike the next string waits at its place.
            With::Knock => {
                let shape: Vec<Pos> = outline(q).into_iter().map(|o| self.home + o).collect();
                ui.p.polygon(&shape, t.text.alpha(if hot { 0.5 } else { 0.22 }));
            }
            With::Bow => {}
        }
        widgets::handle(ui, self.dot, 5.0, self.dig.hovered || self.dig.held);
        self.words(ui, b, ctx, q);
    }

    /// What it is, under the strings.
    fn words(&self, ui: &mut Ui, b: &Board, ctx: &Ctx, q: f32) {
        let t = ui.theme;
        let place = ctx.position(PLACE) as f32;
        let (first, second) = if self.dig.hovered || self.dig.held {
            (format!("Dig {}", ctx.value_text(DIG)), "how hard it is pulled".to_owned())
        } else if self.it.hovered || self.it.held {
            let name = if with(ctx) == With::Bow { "Bow" } else { tool_name(q) };
            (
                format!("{name}, {}", place_name(place)),
                format!("Attack {}   Place {}", ctx.value_text(HARD), ctx.value_text(PLACE)),
            )
        } else {
            match with(ctx) {
                With::Bow => ("Bow".to_owned(), place_name(place).to_owned()),
                With::Knock => ("Knuckles".to_owned(), "on the wood".to_owned()),
                With::Hand => (tool_name(q).to_owned(), place_name(place).to_owned()),
            }
        };
        let (bold, dim) = (Text::new(12.5, t.text).bold().align(Align::Center), Text::new(10.5, t.text_dim).align(Align::Center));
        let half = 0.5 * ui.p.text_width(&first, bold).max(ui.p.text_width(&second, dim));
        let x = self.home.x.clamp(half + 8.0, b.stage.right() - half - 70.0);
        let y = b.stage.y + words_at(b);
        // The outlines of the body run through here.
        ui.p.shadow(Rect::new(x - half - 4.0, y - 8.0, 2.0 * half + 8.0, 28.0), 9.0, 7.0, t.bg.alpha(0.86));
        ui.p.text(Pos::new(x, y), &first, bold);
        ui.p.text(Pos::new(x, y + 15.0), &second, dim);
    }

    /// Where a value is typed.
    pub fn typed(&self, ui: &mut Ui, ctx: &mut Ctx) {
        let field = Rect::new(self.home.x - 45.0, self.home.y - 50.0, 90.0, 22.0);
        for index in [PLACE, HARD, DIG] {
            ctx.typed_over(ui, index, field);
        }
    }
}

/// The line of words under the strings, from the top of the stage.
pub fn words_at(b: &Board) -> f32 {
    if b.kind == Kind::Upright { 244.0 } else { 268.0 }
}

/// The thing itself.
fn thing(p: &mut Painter, at: Pos, q: f32, t: &Theme, hot: bool) {
    let shape: Vec<Pos> = outline(q).into_iter().map(|o| at + o).collect();
    let below: Vec<Pos> = shape.iter().map(|o| *o + Pos::new(2.0, 4.0)).collect();
    p.polygon(&below, Color::BLACK.alpha(0.35));
    let (light, dark) = (t.text.mix(Color::WHITE, 0.4), t.text.mix(t.accent, 0.38));
    let (a, z) = (Pos::new(at.x - 14.0, at.y - 22.0), Pos::new(at.x + 12.0, at.y + 24.0));
    p.polygon_shaded(&shape, Shade::Along(a, z, light, dark));
    let mut line = shape;
    line.push(line[0]);
    p.polyline(&line, if hot { 2.0 } else { 1.2 }, if hot { t.accent } else { Color::WHITE.alpha(0.55) });
    // A nail grows out of the fingertip and is gone again in the pick.
    let nail = (1.0 - ((q - 0.55) / 0.28).abs()).clamp(0.0, 1.0);
    if nail > 0.02 {
        let mark: Vec<Pos> = (0..=12)
            .map(|k| {
                let a = std::f32::consts::PI * (0.12 + 0.76 * k as f32 / 12.0);
                Pos::new(at.x - a.cos() * 9.0, at.y + 4.0 - a.sin() * 9.0)
            })
            .collect();
        p.polyline(&mark, 1.4, t.bg.alpha(0.5 * nail));
    }
}

/// A bow of light, drawn across the strings as far as it has gone.
fn bow(p: &mut Painter, b: &Board, m: &Motion, x: f32, t: &Theme) {
    let go = 58.0 * m.bow;
    let (y0, y1) = (b.stage.y - 46.0 + go, b.bottom(x) + 40.0 + go);
    let lean = 10.0;
    let (a, z) = (Pos::new(x + lean, y0), Pos::new(x - lean, y1));
    let room = Rect::new(b.stage.x, b.stage.y, b.stage.w, b.stage.h);
    p.clipped(room, |p| {
        p.line(a, z, 16.0, t.accent2.alpha(0.10));
        for (dx, w, alpha) in [(-3.0, 1.0, 0.9), (-1.0, 1.0, 0.8), (1.0, 1.0, 0.7)] {
            p.line(a + Pos::new(dx, 0.0), z + Pos::new(dx, 0.0), w, t.text.alpha(alpha));
        }
        let stick = [a + Pos::new(9.0, 0.0), Pos::new(x + 12.0, 0.5 * (y0 + y1)), z + Pos::new(13.0, 0.0)];
        p.polyline(&stick, 4.0, t.accent2.mix(t.bg, 0.25));
        p.rrect(Rect::new(z.x - 5.0, z.y - 16.0, 17.0, 14.0), 3.0, t.accent2.mix(t.bg, 0.45));
    });
}

/// Rings that go out from the body where it was knocked on.
fn knock(p: &mut Painter, b: &Board, m: &Motion, t: &Theme) {
    let Some(stroke) = m.stroke.filter(|s| s.age < 0.5) else { return };
    // On the shoulder, over the strings, where nothing else is.
    let at = Pos::new(b.stage.x + 900.0, b.stage.y + 30.0);
    p.clipped(b.stage, |p| {
        let glow = 74.0;
        let young = (1.0 - stroke.age / 0.3).max(0.0);
        p.circle_shaded(at, glow, Shade::Around(at, (0.0, glow), t.text.alpha(0.75 * young), t.accent.alpha(0.0)));
        for lag in [0.0, 0.06, 0.12] {
            let age = stroke.age - lag;
            if age >= 0.0 {
                p.circle_stroke(at, 12.0 + 260.0 * age, 2.4, t.accent.mix(t.text, 0.3).alpha((0.85 - 2.0 * age).max(0.0)));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thumb_is_round_and_a_pick_has_a_point() {
        let half = |q: f32, at: f32| {
            let y = (at - 0.5) * TALL;
            outline(q).iter().filter(|p| (p.y - y).abs() < 2.5).map(|p| p.x).fold(0.0, f32::max)
        };
        for q in [-1.0, 0.0, 0.3, 0.6, 1.0, 7.0] {
            let line = outline(q);
            assert!(line.iter().all(|p| p.x.is_finite() && p.x.abs() <= 25.0 && p.y.abs() <= 0.5 * TALL + 0.1), "{q}");
        }
        assert!(half(0.0, 0.85) > 1.4 * half(1.0, 0.85));
        assert!(half(1.0, 0.2) > half(1.0, 0.7));
    }

    #[test]
    fn every_place_and_tool_has_a_word() {
        let mut names: Vec<&str> = (0..=20).map(|i| tool_name(i as f32 / 20.0)).collect();
        names.dedup();
        assert_eq!(names, ["Soft flesh", "Fingertip", "Nail", "Pick"]);
        let mut places: Vec<&str> = (0..=20).map(|i| place_name(i as f32 / 20.0)).collect();
        places.dedup();
        assert_eq!(places.len(), 5);
    }
}
