//! The twelve ways of playing a note, as a row of chips. The one chosen is outlined, the one in play
//! lit; a bar in the colour of its family says what sort of note it is.

use crate::editor::{widgets, Ctx};
use dsp_kit::spec::note_name;
use string_engine::kind::STYLES;
use string_engine::params::{play, PLAY};
use string_engine::player::styles::{by_hand, Manner};
use string_engine::Kind;
use ui_kit::{MouseCursor, Pos, Rect, Text, Ui};

pub const STYLE: usize = PLAY.at(play::STYLE);
pub const HAND: usize = PLAY.at(play::HAND);

/// What a style means for the right hand that is chosen.
pub fn manner(ctx: &Ctx, style: u8) -> &'static Manner {
    let on = |index: usize| ctx.kind == Kind::Roots && ctx.value(index) >= 0.5;
    by_hand(ctx.kind, style, on(HAND), on(PLAY.at(play::PICK)))
}

pub fn chip(area: Rect, i: usize) -> Rect {
    area.column(i, STYLES, 5.0)
}

pub fn chips(ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
    let t = ui.theme;
    let chosen = ctx.value(STYLE) as usize;
    let playing = ctx.playing.then_some(usize::from(ctx.tel.style));
    for (i, style) in ctx.kind.styles().iter().enumerate() {
        let rect = chip(area, i);
        let it = ui.interact(Ui::id_n(Ui::id("style"), i), rect);
        let (on, lit) = (chosen == i, playing == Some(i));
        ui.p.rrect(rect, t.radius, if lit { t.accent } else if it.hovered { t.control } else { t.panel });
        if on && !lit {
            ui.p.rrect_stroke(rect, t.radius, 1.5, t.accent);
        }
        let ink = if lit { ctx.look.ink } else { t.text };
        let family = if lit { ink } else { ctx.look.family(i) };
        ui.p.rrect(Rect::new(rect.x + 8.0, rect.center().y - 5.5, 3.0, 11.0), 1.5, family);
        let name = Rect::new(rect.x + 17.0, rect.y + 3.0, rect.w - 20.0, 16.0);
        widgets::text_in(&mut ui.p, name, style.name, Text { bold: on || lit, ..Text::new(12.0, ink) });
        let key = note_name(ctx.kind.style_key() + i as u8);
        let dim = if lit { ink } else { t.text_dim };
        ui.p.text(Pos::new(name.x, rect.bottom() - 9.0), &key, Text::new(10.0, dim));
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.clicked {
            ctx.set(STYLE, i as f64);
        }
        ctx.hover(ui, rect, &format!("{}  \u{b7}  {}  Hold {key} to play it just for a moment.", style.name, style.hint));
    }
}
