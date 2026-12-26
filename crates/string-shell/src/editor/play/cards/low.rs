//! The low end of a bass: what Weight adds under each note, and the box that rings with it, if it is heard.
//! Both are drawn as the engine measures them (`string_engine::look`).

use super::{field_at, tag, Live};
use crate::editor::play::sketch::LowEnd;
use crate::editor::{widgets, Ctx};
use string_engine::look;
use string_engine::params::{body, master, BODY, MASTER};
use string_engine::Kind;
use ui_kit::{Align, Interaction, Pos, Rect, Text, Ui};

const WEIGHT: usize = MASTER.at(master::WEIGHT);
const SIZE: usize = BODY.at(body::SIZE);
const AIR: usize = BODY.at(body::AIR);
const WOOD: usize = BODY.at(body::WOOD);

/// The part of the ear that is drawn, in Hz.
const FROM: f32 = 24.0;
const TO: f32 = 1200.0;
const POINTS: usize = 120;
/// Where the handle of Weight is.
const UNDER: f32 = 33.0;

/// How high the picture shows the loudest place of a box with its knobs in the middle; others go up to 1.85
/// times as high, and with a microphone right in front of it 2.8 times.
const LOUDEST: f32 = 0.36;
/// How much higher than the breath of the box its wood is, where that is drawn.
const TIMBER: f32 = 4.8;

/// What there is, and Weight, 0..=1.
#[derive(Clone, Copy)]
struct Low<'a> {
    end: &'a LowEnd,
    weight: f32,
}

fn ramp(x: f32, from: f32, to: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What is very loud comes closer to the top of the picture, and does not go through it.
fn under_the_top(level: f32) -> f32 {
    let over = (level - 0.7).max(0.0);
    level - over + 0.3 * (1.0 - (-over / 0.3).exp())
}

impl Low<'_> {
    /// The strings and what holds them, without Weight.
    fn plain(&self, hz: f32) -> f32 {
        match &self.end.body {
            // A solid one passes everything on, the bottom and the top a little less.
            None => 0.62 * hz * hz / (hz * hz + 38.0 * 38.0) * (1.0 - 0.45 * ramp(hz, 200.0, 1800.0)),
            Some(body) => under_the_top(LOUDEST * body.at(hz)),
        }
    }

    /// The fundamental of a note, filled up by Weight if it is weak.
    fn own(&self, hz: f32) -> f32 {
        let (plain, view) = (self.plain(hz), self.end.weight);
        plain + self.weight * view.lift(hz) * (view.full - plain).max(0.0)
    }

    /// The same with the quieter octave that Weight puts under the note above.
    fn at(&self, hz: f32) -> f32 {
        let above = 2.0 * hz;
        self.own(hz).hypot(self.weight * self.end.weight.under(above) * self.own(above))
    }
}

fn along(hz: f32) -> f32 {
    ((hz.max(1.0) / FROM).ln() / (TO / FROM).ln()).clamp(0.0, 1.0)
}

fn at(u: f32) -> f32 {
    FROM * (TO / FROM).powf(u)
}

fn frequencies() -> impl Iterator<Item = f32> {
    (0..=POINTS).map(|k| at(k as f32 / POINTS as f32))
}

/// The room of the curve in its card.
fn graph(card: Rect) -> Rect {
    let mut room = widgets::card_room(card);
    room.take_bottom(20.0 + 16.0);
    room
}

/// Where a level at a frequency is drawn: about as high as it is loud to an ear.
fn place(graph: Rect, upright: bool, hz: f32, level: f32) -> Pos {
    let high = if upright { 1.0 } else { 0.86 };
    Pos::new(graph.x + graph.w * along(hz), graph.bottom() - (graph.h - 14.0) * high * level.clamp(0.0, 1.0).powf(0.6))
}

/// The dot of Weight by its value, on an instrument without a box. For tests: what Weight does is measured
/// when it is asked for first, which no window is to wait for.
pub fn weight_at(card: Rect, weight: f32) -> Pos {
    let end = LowEnd { weight: look::weight(), body: None };
    place(graph(card), false, UNDER, Low { end: &end, weight }.at(UNDER))
}

/// `end`: as soon as it is known.
pub fn frame(ui: &mut Ui, card: Rect, ctx: &mut Ctx, live: &Live, end: Option<&LowEnd>) {
    let upright = ctx.kind == Kind::Upright;
    let mut room = widgets::card(ui, card, if upright { "Body and low end" } else { "Low end" }, "for big systems");
    let t = ui.theme;
    let words = room.take_bottom(20.0);
    let ticks = room.take_bottom(16.0);
    let graph = graph(card);
    let place = |hz: f32, level: f32| place(graph, upright, hz, level);
    ui.p.rrect(graph, 6.0, t.well);
    for (hz, name) in [(40.0, "40"), (80.0, "80"), (160.0, "160"), (400.0, "400"), (1000.0, "1000")] {
        let x = place(hz, 0.0).x;
        ui.p.vline(x, graph.bottom() - 3.0, graph.bottom(), t.text_dim.alpha(0.6));
        let style = Text::new(10.0, t.text_faint).align(Align::Center);
        ui.p.text(Pos::new(x.min(graph.right() - 12.0), ticks.center().y), name, style);
    }
    let Some(end) = end else { return };
    let read = |ctx: &Ctx| Low { end, weight: ctx.position(WEIGHT) as f32 };

    // Weight is pulled up from under the lowest string.
    let weight = |ctx: &Ctx| place(UNDER, read(ctx).at(UNDER));
    let [y0, y1] = [0.0, 1.0].map(|weight| place(UNDER, Low { end, weight }.at(UNDER)).y);
    let mut on = [false; 3];
    let mut it = ctx.dot(ui, "weight", [WEIGHT], weight(ctx), |to| [(y0 - to.y) / (y0 - y1).max(1.0)]);
    on[0] = it.hovered || it.held;
    // The breath of the box: across how big it is, up how much air it moves. The wood is over it.
    let deep = end.body.as_ref().map_or(UNDER, |body| body.breath);
    let breath = |ctx: &Ctx| place(deep, read(ctx).at(deep));
    let timber = |ctx: &Ctx| {
        Pos::new(place(TIMBER * deep, 0.0).x, graph.bottom() - 26.0 - 52.0 * ctx.position(WOOD) as f32)
    };
    if upright {
        if !on[0] {
            let here = breath(ctx);
            let (size, air) = (ctx.position(SIZE) as f32, ctx.position(AIR) as f32);
            it = ui.interact(Ui::id("breath"), crate::editor::play::grip::around(here, widgets::GRIP));
            // The box is small in this picture: a pull goes further than the dot.
            let pull = |to: Pos| [size - (to.x - here.x) / 110.0, air - (to.y - here.y) / 90.0];
            follow(ui, ctx, it, here, pull);
            on[1] = it.hovered || it.held;
        }
        if !on[0] && !on[1] {
            it = ctx.dot(ui, "wood", [WOOD], timber(ctx), |to| [(graph.bottom() - 26.0 - to.y) / 52.0]);
            on[2] = it.hovered || it.held;
        }
    }
    let low = read(ctx);

    let line = |low: Low| -> Vec<Pos> { frequencies().map(|hz| place(hz, low.at(hz))).collect() };
    let (bare, whole) = (line(Low { weight: 0.0, ..low }), line(low));
    ui.p.clipped(graph, |p| {
        // What Weight adds is the space between the two.
        let mut more = whole.clone();
        more.extend(bare.iter().rev());
        widgets::curve(p, &bare, graph.bottom(), t.accent);
        p.polygon(&more, t.accent2.alpha(0.42));
        p.polyline(&whole, 6.0, t.accent.alpha(0.16));
        p.polyline(&whole, 2.2, t.accent.mix(t.text, 0.15));
        // The note that sounds, and the octave under it.
        if let Some((hz, level)) = live.lowest {
            for (hz, much) in [(hz, 1.0), (0.5 * hz, low.weight)] {
                if (FROM..TO).contains(&hz) && much > 0.02 {
                    let top = place(hz, low.at(hz));
                    p.line(Pos::new(top.x, graph.bottom()), top, 7.0, t.text.alpha(0.16 * level * much));
                    p.line(Pos::new(top.x, graph.bottom()), top, 2.0, t.text.alpha(0.9 * level.sqrt() * much));
                    widgets::glow(p, top, 14.0, t.text.alpha(level.sqrt() * much));
                }
            }
        }
    });
    let text = match (on, upright) {
        ([true, ..], _) => "how much of the bottom octave is filled in",
        ([_, true, _], _) => "left: a bigger box, up: more breath",
        ([.., true], _) => "dry plywood, or old spruce that rings",
        (_, true) => "Weight, breath and wood, from left to right",
        _ => "Drag it up: more weight under each note",
    };
    widgets::text_in(&mut ui.p, words, text, Text::new(10.5, t.text_dim));
    if upright {
        let (top, foot) = (timber(ctx), graph.bottom());
        ui.p.line(Pos::new(top.x, foot), top, 1.4, t.accent.alpha(if on[2] { 0.9 } else { 0.45 }));
        widgets::handle(ui, timber(ctx), widgets::HANDLE - 1.5, on[2]);
        widgets::handle(ui, breath(ctx), widgets::HANDLE - 1.0, on[1]);
    }
    widgets::handle(ui, weight(ctx), widgets::HANDLE, on[0]);
    let of = |i: usize, ctx: &Ctx| format!("{} {}", ctx.name(i), ctx.value_text(i));
    if on[0] {
        tag(ui, graph, weight(ctx), &of(WEIGHT, ctx));
    } else if on[1] {
        tag(ui, graph, breath(ctx), &format!("{}   {}", of(SIZE, ctx), of(AIR, ctx)));
    } else if on[2] {
        tag(ui, graph, timber(ctx), &of(WOOD, ctx));
    }
    ctx.typed_over(ui, WEIGHT, field_at(graph, weight(ctx)));
    if upright {
        for index in [SIZE, AIR] {
            ctx.typed_over(ui, index, field_at(graph, breath(ctx)));
        }
        ctx.typed_over(ui, WOOD, field_at(graph, timber(ctx)));
    }
}

/// The dot goes with the note it is on, so it does not follow the pointer in all its way.
fn follow(ui: &mut Ui, ctx: &mut Ctx, it: Interaction, here: Pos, pull: impl Fn(Pos) -> [f32; 2]) {
    if it.held && !it.pressed {
        // From where it is now, by as much as the pointer went.
        ctx.off = here - (ui.input.mouse - it.delta);
    }
    ctx.pull_dot(ui, [SIZE, AIR], it, here, pull);
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::look::BoxView;
    use string_engine::params::defaults;

    #[test]
    fn weight_only_adds_and_only_below() {
        let with = |size: f32, air: f32| {
            let mut values = defaults(Kind::Upright);
            (values[SIZE], values[AIR]) = (size, air);
            BoxView::new(Kind::Upright, &values)
        };
        for body in [None, with(0.5, 0.5), with(0.0, 1.0), with(1.0, 0.0)] {
            let end = LowEnd { weight: look::weight(), body };
            let (bare, full) = (Low { end: &end, weight: 0.0 }, Low { end: &end, weight: 1.0 });
            for hz in frequencies() {
                let (bare, full) = (bare.at(hz), full.at(hz));
                assert!(bare.is_finite() && full >= bare - 1e-5, "{hz}");
                assert!(hz < 260.0 || full < bare + 0.02, "{hz}: {bare} {full}");
            }
            assert!(full.at(UNDER) > bare.at(UNDER) + 0.1, "its handle has a way to go");
        }
        assert_eq!(along(at(0.3)), along(at(0.3)).clamp(0.29, 0.31));
    }

    #[test]
    fn the_box_has_room_in_the_picture_and_its_handles_too() {
        for size in [0.0, 0.5, 1.0f32] {
            for (wood, air, near) in [(0.0, 0.0, 0.0), (0.5, 0.5, 0.0), (1.0, 1.0, 0.0), (0.0, 1.0, 0.0), (0.5, 0.5, 0.8), (0.6, 0.6, 1.0)] {
                let mut values = defaults(Kind::Upright);
                (values[SIZE], values[WOOD], values[AIR], values[BODY.at(body::NEAR)]) = (size, wood, air, near);
                let body = BoxView::new(Kind::Upright, &values).unwrap();
                let (breath, end) = (body.breath, LowEnd { weight: look::weight(), body: Some(body) });
                let most = frequencies().map(|hz| Low { end: &end, weight: 1.0 }.at(hz)).fold(0.0, f32::max);
                assert!((0.2..=1.1).contains(&most), "{size} {wood} {air} {near}: {most}");
                assert!(breath > UNDER && TIMBER * breath < TO, "{size}: {breath}");
            }
        }
    }
}
