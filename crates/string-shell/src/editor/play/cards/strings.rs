//! The strings: how fresh they are and how long they ring as one that rings, what they are made of, and
//! seen from the side how close they lie to the frets.

use super::{field_at, tag, word_choice, Live};
use crate::editor::{widgets, Ctx};
use string_engine::params::{strings, STRINGS};
use string_engine::Kind;
use ui_kit::{Align, Pos, Rect, Text, Ui};

const KIND: usize = STRINGS.at(strings::KIND);
const BRIGHT: usize = STRINGS.at(strings::BRIGHT);
const SUSTAIN: usize = STRINGS.at(strings::SUSTAIN);
const GROWL: usize = STRINGS.at(strings::ACTION);

/// The string that rings in the field, at `u` of its way: overtones as it is fresh, fading as it is short.
fn ringing(u: f32, bright: f32, sustain: f32, phase: f32) -> f32 {
    let fade = (-u * (5.5 - 5.0 * sustain)).exp();
    let x = u * std::f32::consts::TAU;
    let highs = bright * ((-u * 2.2).exp() * 0.55 * (17.0 * x + 1.3 * phase).sin() + (-u * 5.0).exp() * 0.45 * (41.0 * x + 2.1 * phase).sin());
    fade * ((5.0 * x + phase).sin() + highs) / (1.0 + 0.6 * bright)
}

/// The field, and the string seen from the side.
fn rooms(card: Rect) -> (Rect, Rect) {
    let mut room = widgets::card_room(card);
    let side = room.take_bottom(64.0);
    (room, side)
}

/// The dot of Brightness and Sustain by their positions.
pub fn fresh_at(card: Rect, bright: f32, sustain: f32) -> Pos {
    let inner = rooms(card).0.inset(widgets::HANDLE + 3.0);
    Pos::new(inner.x + inner.w * bright, inner.bottom() - inner.h * sustain)
}

/// Room between the string and the frets, from high to nearly on them, and how high the frets are.
const HIGH: f32 = 23.0;
const LOW: f32 = 3.5;
const FRET: f32 = 6.0;

/// The dot of Growl by its position.
pub fn growl_at(card: Rect, growl: f32) -> Pos {
    let room = rooms(card).1;
    Pos::new(room.center().x, room.bottom() - 7.0 - FRET - HIGH + (HIGH - LOW) * growl)
}

pub fn frame(ui: &mut Ui, card: Rect, ctx: &mut Ctx, live: &Live) {
    widgets::card(ui, card, "Strings", "");
    word_choice(ui, ctx, card, KIND);
    field(ui, card, ctx, live);
    side(ui, card, ctx, live);
}

fn field(ui: &mut Ui, card: Rect, ctx: &mut Ctx, live: &Live) {
    let (t, room) = (ui.theme, rooms(card).0);
    let inner = room.inset(widgets::HANDLE + 3.0);
    let at = |ctx: &Ctx| fresh_at(card, ctx.position(BRIGHT) as f32, ctx.position(SUSTAIN) as f32);
    // Taken anywhere in it, the dot comes along.
    let it = ui.interact(Ui::id("strings-field"), room);
    let here = at(ctx);
    let taken = if it.pressed && here.distance(ui.input.mouse) > widgets::GRIP { ui.input.mouse } else { here };
    let to = |to: Pos| [(to.x - inner.x) / inner.w, (inner.bottom() - to.y) / inner.h];
    ctx.pull_dot(ui, [BRIGHT, SUSTAIN], it, taken, to);
    if it.pressed && !it.double && taken != here {
        for (index, position) in [BRIGHT, SUSTAIN].into_iter().zip(to(taken)) {
            ctx.drag(index, ctx.at(index, f64::from(position.clamp(0.0, 1.0))));
        }
    }
    let (at, hot) = (at(ctx), it.hovered || it.held);
    let (bright, sustain) = (ctx.position(BRIGHT) as f32, ctx.position(SUSTAIN) as f32);

    ui.p.rrect(room, 6.0, t.well);
    let mid = room.center().y;
    let swing = 0.36 * room.h * (0.72 + 0.5 * live.level);
    let wave: Vec<Pos> = (0..=170)
        .map(|k| {
            let u = k as f32 / 170.0;
            Pos::new(room.x + 1.0 + (room.w - 2.0) * u, mid - swing * ringing(u, bright, sustain, live.phase))
        })
        .collect();
    ui.p.hline(room.x, room.right(), mid, t.border.alpha(0.7));
    ui.p.polyline(&wave, 5.0, t.accent.alpha(0.07 + 0.10 * live.level));
    ui.p.polyline(&wave, 1.3, t.accent.alpha(0.34 + 0.40 * live.level));
    let words = [
        ("rings long", Pos::new(room.x + 8.0, room.y + 11.0), Align::Left), ("years old, short", Pos::new(room.x + 8.0, room.bottom() - 10.0), Align::Left),
        ("fresh", Pos::new(room.right() - 8.0, room.bottom() - 10.0), Align::Right),
    ];
    for (word, place, align) in words {
        let near = (place.x - at.x).abs() < 86.0 && (place.y - at.y).abs() < 18.0;
        if !near {
            ui.p.text(place, word, Text::new(10.5, t.text_dim).align(align));
        }
    }
    ui.p.clipped(room, |p| widgets::glow(p, at, 36.0, t.accent));
    widgets::handle(ui, at, widgets::HANDLE, hot);
    if hot {
        tag(ui, room, at, &format!("Brightness {}   Sustain {}", ctx.value_text(BRIGHT), ctx.value_text(SUSTAIN)));
    }
    for index in [BRIGHT, SUSTAIN] {
        ctx.typed_over(ui, index, field_at(room, at));
    }
}

/// The string over the frets. The lower it lies, the sooner it hits them.
fn side(ui: &mut Ui, card: Rect, ctx: &mut Ctx, live: &Live) {
    let (t, room) = (ui.theme, rooms(card).1);
    let (x0, x1) = (room.x + 4.0, room.right() - 4.0);
    let board = room.bottom() - 7.0;
    let handle = |ctx: &Ctx| growl_at(card, ctx.position(GROWL) as f32);
    let it = ctx.dot(ui, "growl", [GROWL], handle(ctx), |to| [(HIGH - (board - FRET - to.y)) / (HIGH - LOW)]);
    let (at, hot) = (handle(ctx), it.hovered || it.held);
    let value = ctx.position(GROWL) as f32;

    // It swings as far as the strings do, and where that is too far it hits the frets.
    let far = 15.0 * live.level;
    let hits = far > board - FRET - at.y;
    let end = board - FRET - HIGH - 2.0;
    let line = |by: f32| -> Vec<Pos> {
        (0..=40)
            .map(|k| {
                let u = k as f32 / 40.0;
                let rest = end + (at.y - end) * (1.0 - (2.0 * u - 1.0).powi(2)).powf(0.8);
                let y = rest + by * (std::f32::consts::PI * u).sin();
                Pos::new(x0 + (x1 - x0) * u, y.min(board - FRET))
            })
            .collect()
    };
    if far > 0.3 {
        let mut blur = line(far);
        blur.extend(line(-far).into_iter().rev());
        ui.p.polygon(&blur, t.accent.alpha(0.26));
    }
    ui.p.polyline(&line(0.0), 6.0, t.accent.alpha(0.12));
    ui.p.polyline(&line(far * live.phase.sin()), 2.2, t.accent);
    ui.p.rrect(Rect::new(x0, board, x1 - x0, 3.0), 1.5, t.text_dim.alpha(0.75));
    for k in 0..=9 {
        let x = x0 + 6.0 + (x1 - x0 - 12.0) * k as f32 / 9.0;
        let near = 1.0 - (2.0 * (x - x0) / (x1 - x0) - 1.0).abs();
        let spark = hits && near > 0.3;
        if ctx.kind != Kind::Upright {
            ui.p.line(Pos::new(x, board), Pos::new(x, board - FRET), 2.0, if spark { t.accent2 } else { t.text_dim.alpha(0.75) });
        }
        if spark {
            widgets::glow(&mut ui.p, Pos::new(x, board - FRET), 7.0 * near + 4.0 * (live.phase * 7.0 + k as f32).sin().abs(), t.accent2);
        }
    }
    let word = match value {
        v if v < 0.2 => "high: clean",
        v if v < 0.5 => "a little growl",
        v if v < 0.8 => "low: growls",
        _ => "on the frets: buzzes",
    };
    let word = if ctx.kind == Kind::Upright && value >= 0.8 { "on the board: buzzes" } else { word };
    ui.p.text(Pos::new(room.x, room.y + 9.0), "Growl", Text::new(10.5, if hot { t.text } else { t.text_dim }));
    ui.p.text(Pos::new(room.right(), room.y + 9.0), word, Text::new(10.5, t.text_dim).align(Align::Right));
    widgets::handle(ui, at, widgets::HANDLE, hot);
    if hot {
        tag(ui, Rect { y: room.y - 30.0, h: room.h + 30.0, ..room }, at, &format!("Growl {}", ctx.value_text(GROWL)));
    }
    ctx.typed_over(ui, GROWL, field_at(room, at));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dull_short_string_is_gone_at_the_end() {
        let loudest = |bright: f32, sustain: f32, from: usize| {
            (from..=100).map(|k| ringing(k as f32 / 100.0, bright, sustain, 0.0).abs()).fold(0.0, f32::max)
        };
        assert!(loudest(0.0, 0.0, 80) < 0.03 && loudest(0.0, 1.0, 80) > 0.5);
        assert!(loudest(1.0, 1.0, 0) <= 1.3);
    }
}
