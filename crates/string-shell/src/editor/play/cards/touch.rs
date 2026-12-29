//! The touch: how loud a key is by how hard it is struck, where ghosts end and where accents begin, and
//! the last strokes on it.

use super::{aside, field_at, tag, Live, MEMORY};
use crate::editor::play::styles::{manner, HAND as RIGHT_HAND};
use crate::editor::{widgets, Ctx};
use string_engine::look;
use string_engine::params::{hand, play, Values, HAND, PLAY};
use string_engine::player::settings::USUAL;
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

const STYLE: usize = PLAY.at(play::STYLE);
const TOUCH: usize = PLAY.at(play::TOUCH);
const VELOCITY: usize = PLAY.at(play::VELOCITY);
const SOFT: usize = PLAY.at(play::SOFT);
const HARD: usize = PLAY.at(play::HARD);
/// What the curve depends on.
const ASKED: [usize; 7] = [STYLE, TOUCH, VELOCITY, SOFT, HARD, HAND.at(hand::DIG), RIGHT_HAND];

/// Points of the curve; the loudest and the quietest that is drawn, in dB against a usual touch.
const POINTS: usize = 53;
const LOUD: f32 = 9.0;
const QUIET: f32 = -39.0;
/// The lever that sets how much the touch says is at this velocity.
const LEVER: f32 = 0.06;
/// Height of the words under it.
const WORDS: f32 = 32.0;

/// The curve, worked out when something it depends on has changed.
#[derive(Default)]
pub struct Curve {
    asked: Option<[f32; ASKED.len()]>,
    /// Loudness and style by velocity.
    points: Vec<look::TouchView>,
}

fn velocity(i: usize) -> f32 {
    i as f32 / (POINTS - 1) as f32
}

/// Where something of a loudness is, 0 at the bottom.
fn height(db: f32) -> f32 {
    if db.is_finite() { ((db - QUIET) / (LOUD - QUIET)).clamp(0.0, 1.0) } else { 0.0 }
}

/// How loud a touch would be without ghosts and accents, by how much the touch counts: the lever.
fn straight(velocity: f32, much: f32) -> f32 {
    33.0 * (velocity - USUAL) * much
}

/// The room of the curve in its card.
pub fn graph(card: Rect) -> Rect {
    let mut room = widgets::card_room(card);
    room.take_bottom(WORDS);
    room
}

impl Curve {
    fn ask(&mut self, ctx: &Ctx, values: &Values) {
        let asked = ASKED.map(|i| values[i]);
        if self.asked != Some(asked) {
            self.points = (0..POINTS).map(|i| look::touch(ctx.kind, values, velocity(i))).collect();
            self.asked = Some(asked);
        }
    }

    pub fn frame(&mut self, ui: &mut Ui, card: Rect, ctx: &mut Ctx, live: &Live, values: &Values) {
        self.ask(ctx, values);
        let mut room = widgets::card(ui, card, "Your touch", "");
        let on = ctx.is_on(TOUCH);
        switch(ui, ctx, card, on);
        let t = ui.theme;
        let words = room.take_bottom(WORDS);
        let graph = graph(card);
        let x = |v: f32| graph.x + graph.w * v.clamp(0.0, 1.0);
        let y = |db: f32| graph.bottom() - 4.0 - (graph.h - 8.0) * height(db);

        // The two borders, and the lever at the left end of the line.
        let lever = |ctx: &Ctx| Pos::new(x(LEVER), y(straight(LEVER, ctx.position(VELOCITY) as f32)));
        let mut it = ctx.dot(ui, "velocity", [VELOCITY], lever(ctx), |to| {
            let db = QUIET + (LOUD - QUIET) * (graph.bottom() - 4.0 - to.y) / (graph.h - 8.0);
            [db / straight(LEVER, 1.0)]
        });
        let on_lever = it.hovered || it.held;
        let half = |index: usize, ctx: &Ctx| Pos::new(x(ctx.value(index) as f32), graph.y + 0.40 * graph.h);
        let mut hot = [false; 2];
        if on {
            for (i, index) in [HARD, SOFT].into_iter().enumerate() {
                if on_lever || hot[0] {
                    break;
                }
                let at = half(index, ctx);
                let line = Rect::new(at.x - 6.0, graph.y, 12.0, graph.h);
                let area = if ui.hovers(line) { line } else { crate::editor::play::grip::around(at, widgets::GRIP) };
                it = ui.interact(crate::editor::control::param_id(index), area);
                // They never pass each other.
                let (soft, hard) = (ctx.value(SOFT) as f32, ctx.value(HARD) as f32);
                ctx.pull_dot(ui, [index], it, at, |to| {
                    let v = (to.x - graph.x) / graph.w;
                    [if index == SOFT { v.min(hard) } else { v.max(soft) }]
                });
                hot[i] = it.hovered || it.held;
            }
        }
        let (soft, hard) = (ctx.value(SOFT) as f32, ctx.value(HARD) as f32);

        ui.p.rrect(graph, 6.0, t.well);
        let (a, z) = if on { (x(soft), x(hard)) } else { (graph.x, graph.right()) };
        ui.p.rrect(Rect::new(a, graph.y, z - a, graph.h), 0.0, t.accent.alpha(0.13));
        if on {
            let m = manner(ctx, ctx.value(STYLE) as u8);
            ui.p.rrect(Rect::new(graph.x, graph.y, a - graph.x, graph.h), 6.0, t.text.alpha(if m.soft.is_some() { 0.09 } else { 0.03 }));
            ui.p.rrect(Rect::new(z, graph.y, graph.right() - z, graph.h), 6.0, t.danger.alpha(if m.hard.is_some() { 0.26 } else { 0.10 }));
        }
        // The lever goes round the touch that changes nothing.
        let pivot = Pos::new(x(USUAL), y(0.0));
        ui.p.line(lever(ctx), pivot, 1.0, t.text.alpha(if on_lever { 0.7 } else { 0.28 }));
        self.line(ui, ctx, graph, &x, &y, (soft, hard), on);
        for hit in live.hits.iter().rev() {
            // The hardest and the softest are on the edge.
            let left = (1.0 - hit.age / MEMORY).clamp(0.0, 1.0);
            let color = ctx.look.family(hit.style.min(string_engine::kind::STYLES - 1));
            let at = Pos::new(x(hit.velocity).clamp(graph.x + 5.0, graph.right() - 5.0), y(self.loudness(hit.velocity)));
            let young = (1.0 - hit.age / 0.25).clamp(0.0, 1.0);
            if young > 0.0 {
                ui.p.clipped(graph, |p| widgets::glow(p, at, 10.0 + 14.0 * young, color));
            }
            ui.p.circle(at, 1.6 + 3.6 * left + 1.5 * young, color.alpha(0.25 + 0.75 * left));
        }
        if on {
            for (i, index, color) in [(0, HARD, t.danger), (1, SOFT, t.text_dim)] {
                let at = half(index, ctx);
                ui.p.vline(at.x, graph.y, graph.bottom(), color);
                widgets::handle(ui, at, widgets::HANDLE - 1.0, hot[i]);
            }
        }
        widgets::handle(ui, lever(ctx), widgets::HANDLE - 1.5, on_lever);
        self.words(ui, words, ctx, live, (a, z), on);
        for (lit, at, index, what) in [
            (on_lever, lever(ctx), VELOCITY, "Velocity"), (hot[0], half(HARD, ctx), HARD, "Accents over"),
            (hot[1], half(SOFT, ctx), SOFT, "Ghosts under"),
        ] {
            if lit {
                tag(ui, graph, at, &format!("{what} {}", ctx.value_text(index)));
            }
            ctx.typed_over(ui, index, field_at(graph, at));
        }
        ctx.hover(ui, Rect::new(graph.x, words.y, graph.w, words.h), "Softly at the left, hard at the right. The dots are your last strokes.");
    }

    fn loudness(&self, velocity: f32) -> f32 {
        let i = (velocity.clamp(0.0, 1.0) * (POINTS - 1) as f32).round() as usize;
        self.points.get(i).map_or(0.0, |p| p.db)
    }

    /// The curve, in as many pieces as there are styles in it.
    fn line(&self, ui: &mut Ui, ctx: &Ctx, graph: Rect, x: &dyn Fn(f32) -> f32, y: &dyn Fn(f32) -> f32, (soft, hard): (f32, f32), on: bool) {
        let (t, own) = (ui.theme, ctx.value(STYLE) as u8);
        let mut from = 0;
        while from < self.points.len() {
            let style = self.points[from].style;
            let to = (from..self.points.len()).find(|i| self.points[*i].style != style).unwrap_or(self.points.len());
            let mut piece: Vec<Pos> = (from..to).map(|i| Pos::new(x(velocity(i)), y(self.points[i].db))).collect();
            // Up to the border itself.
            if on && to < self.points.len() {
                let border = if velocity(to) <= soft + 0.03 { soft } else { hard };
                piece.push(Pos::new(x(border), piece.last().map_or(graph.y, |p| p.y)));
            }
            let color = if style == own { t.text } else if velocity(from) < 0.5 { t.text_dim } else { t.danger };
            ui.p.polyline(&piece, 6.0, color.alpha(0.12));
            ui.p.polyline(&piece, 2.2, color);
            from = to;
        }
    }

    /// What plays where, and the last stroke in numbers.
    fn words(&self, ui: &mut Ui, room: Rect, ctx: &Ctx, live: &Live, (a, z): (f32, f32), on: bool) {
        let t = ui.theme;
        let styles = ctx.kind.styles();
        let own = ctx.value(STYLE) as usize;
        let m = manner(ctx, own as u8);
        let name = |i: Option<u8>| i.and_then(|i| styles.get(usize::from(i))).map(|s| s.name);
        let line = room.y + 9.0;
        let playing = live.hits.first().filter(|hit| hit.age < 0.6).map(|hit| hit.style);
        let mut parts = vec![(Some(own), styles[own.min(styles.len() - 1)].name, 0.5 * (a + z), t.text)];
        if on {
            if let Some(soft) = name(m.soft) {
                parts.push((m.soft.map(usize::from), soft, 0.5 * (room.x + a), t.text_dim));
            }
            if let Some(hard) = name(m.hard) {
                parts.push((m.hard.map(usize::from), hard, 0.5 * (z + room.right()), t.danger));
            }
        }
        for (i, (style, word, x, color)) in parts.into_iter().enumerate() {
            let text = Text { bold: playing == style, ..Text::new(11.0, if playing == style { t.accent } else { color }) };
            let half = 0.5 * ui.p.text_width(word, text);
            let mut x = x.clamp(room.x + half, room.right() - half);
            // The one in the middle stays clear of the others.
            if i == 0 {
                x = x.clamp((room.x + half + 46.0).min(room.center().x), (room.right() - half - 46.0).max(room.center().x));
            }
            ui.p.text(Pos::new(x, line), word, text.align(Align::Center));
        }
        let low = Text::new(10.0, t.text_faint);
        let line = room.bottom() - 6.0;
        ui.p.text(Pos::new(room.x, line), "softly", low);
        ui.p.text(Pos::new(room.right(), line), "hard", low.align(Align::Right));
        if let Some(hit) = live.hits.first() {
            let text = format!("last {:.0}", 127.0 * hit.velocity);
            ui.p.text(Pos::new(room.center().x, line), &text, low.align(Align::Center));
        }
    }
}

/// Whether the touch picks styles, at the right of the title.
fn switch(ui: &mut Ui, ctx: &mut Ctx, card: Rect, on: bool) {
    let t = ui.theme;
    let style = Text::new(11.0, t.text_dim);
    let word = "picks the style";
    let rect = aside(card, ui.p.text_width(word, style) + 34.0);
    let it = ui.interact(crate::editor::control::param_id(TOUCH), rect);
    if it.clicked {
        ctx.set(TOUCH, if on { 0.0 } else { 1.0 });
    }
    if it.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    ui.p.text(Pos::new(rect.x, rect.center().y), word, Text { color: if it.hovered { t.text } else { t.text_dim }, ..style });
    let track = Rect::new(rect.right() - 25.0, rect.center().y - 7.0, 25.0, 14.0);
    ui.p.rrect(track, 7.0, if on { t.accent } else if it.hovered { t.control_hover } else { t.control });
    let x = if on { track.right() - 7.0 } else { track.x + 7.0 };
    ui.p.circle(Pos::new(x, track.center().y), 4.8, if on { t.bg } else { t.text_dim });
    ctx.hint_param(ui, rect, TOUCH);
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::params::defaults;
    use string_engine::Kind;

    #[test]
    fn the_lever_stands_where_the_engine_says_the_line_is() {
        for kind in Kind::INSTRUMENTS {
            for much in [0.0, 0.5, 1.0] {
                let mut values = defaults(kind);
                (values[TOUCH], values[VELOCITY]) = (0.0, much);
                for v in [0.3, 0.5, 0.9] {
                    let engine = look::touch(kind, &values, v).db;
                    // The strings do not get louder without end.
                    assert!((engine - straight(v, much)).abs() < 3.0, "{kind:?} {much} {v}: {engine}");
                }
            }
        }
    }
}
