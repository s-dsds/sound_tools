//! What comes in at the left and what goes out at the right: two beams as tall as the stage, each with its
//! gain on it.

use super::cast::Cast;
use super::ways::Way;
use super::{Desk, INPUT};
use crate::editor::control::param_id;
use crate::editor::rig::alive::lit;
use crate::editor::Ctx;
use crate::params::VOLUME;
use ui_kit::{Align, Color, Pos, Rect, Text, Ui};

impl Desk {
    pub(super) fn ends(&mut self, ui: &mut Ui, ctx: &mut Ctx, cast: &Cast, ways: &[Way]) {
        let quiet = |v: f32| if ctx.playing && v.is_finite() { v } else { 0.0 };
        let (into, out) = (ctx.tel.input.map(quiet), ctx.tel.peak.map(quiet));
        beam(ui, ctx, INPUT, cast.into, "In", into, !ways.iter().any(|w| w.from == string_engine::rig::End::Input(0)));
        beam(ui, ctx, VOLUME, cast.out, "Out", out, !ways.iter().any(|w| w.to == string_engine::rig::End::Output));
    }
}

/// Where the handle of an end is on its beam, at 0..=1.
pub fn handle_at(rect: Rect, position: f32) -> f32 {
    rect.bottom() - 9.0 - position.clamp(0.0, 1.0) * (rect.h - 18.0)
}

fn beam(ui: &mut Ui, ctx: &mut Ctx, index: usize, rect: Rect, name: &str, peaks: [f32; 2], alone: bool) {
    let t = ui.theme;
    ui.p.text(Pos::new(rect.center().x, rect.y - 14.0), name, Text::new(13.0, t.text).bold().align(Align::Center));
    let foot = Rect::new(rect.center().x - 34.0, rect.bottom() + 5.0, 68.0, 16.0);
    if ctx.typed_over(ui, index, foot) {
        return;
    }
    let it = ui.interact(param_id(index), rect);
    ctx.pull(ui, index, it, Pos::new(0.0, -(rect.h - 18.0)));
    let hot = it.hovered || it.held;

    // Both sides beside each other, as high as they are loud.
    ui.p.rrect(rect, 9.0, t.panel);
    let inner = rect.inset(5.0);
    for (side, peak) in peaks.into_iter().enumerate() {
        let mut half = inner.column(side, 2, 3.0);
        let full = half.h;
        let light = lit(peak);
        let h = (light * full).round();
        let loud = half.take_bottom(h);
        if h > 1.0 {
            let color = if peak >= 0.999 { t.danger } else { t.accent };
            ui.p.rrect_gradient(loud, 4.0f32.min(0.5 * h), color.mix(Color::WHITE, 0.55 * light), color.alpha(0.30));
        }
    }
    if alone {
        // Nothing is plugged in here.
        ui.p.rrect_stroke(rect.inset(0.5), 9.0, 1.0, t.text_faint.alpha(0.5));
    }
    let y = handle_at(rect, ctx.position(index) as f32);
    let zero = handle_at(rect, ctx.core.params.def(index).to_normalized(0.0) as f32);
    ui.p.hline(rect.x - 7.0, rect.x - 1.0, zero, t.text_faint);
    ui.p.hline(rect.right() + 1.0, rect.right() + 7.0, zero, t.text_faint);
    let bar = Rect::new(rect.x - 5.0, y - 5.0, rect.w + 10.0, 10.0);
    if hot {
        ui.p.rrect(bar.inset(-3.0), 8.0, t.accent.alpha(0.25));
    }
    ui.p.rrect(bar, 5.0, if hot { t.accent.mix(Color::WHITE, 0.3) } else { t.text });
    ui.p.hline(bar.x + 8.0, bar.right() - 8.0, y, t.bg);
    let text = ctx.value_text(index);
    ui.p.text_in(foot, &text, Text::new(11.0, if hot { t.text } else { t.text_dim }).align(Align::Center));
    ctx.hint_param(ui, rect, index);
}
