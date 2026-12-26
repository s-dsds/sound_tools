//! The two hands: ribbons under a thumb each. A finger on one takes what the hand holds to where it is.

use super::{Desk, HAND};
use crate::editor::control::param_id;
use crate::editor::rig::grips;
use crate::editor::{widgets, Ctx};
use string_engine::rig::{names, End, Handle};
use ui_kit::{Align, Color, MouseCursor, Rect, Text, Ui};

/// The ribbon itself, under its two lines of text.
pub fn ribbon(rect: Rect) -> Rect {
    let mut ribbon = rect;
    ribbon.take_top(34.0);
    ribbon
}

/// What a hand moves, in two short lines: the thing, and what of it.
fn moves(ctx: &Ctx, hand: usize) -> Option<(String, String)> {
    let rig = &ctx.doc.rig;
    match rig.hands[hand]?.on {
        Handle::Knob { place, knob } => {
            let model = rig.device(place.into())?;
            Some((names::box_name(rig, place.into())?, model.knobs.get(usize::from(knob))?.name.to_owned()))
        }
        Handle::Cable(i) => {
            let c = rig.cables.get(usize::from(i)).copied().flatten()?;
            // What it opens is the way into something, or out of it.
            Some(match c.to {
                End::Output if matches!(c.from, End::Input(_)) => ("Dry".to_owned(), "level".to_owned()),
                End::Output => (ctx.end_name(c.from), "out".to_owned()),
                to => {
                    let ways_in = rig.cables.iter().flatten().filter(|other| other.to == to).count();
                    let of = if ways_in > 1 { format!("from {}", ctx.end_name(c.from)) } else { "in".to_owned() };
                    (ctx.end_name(to), of)
                }
            })
        }
    }
}

impl Desk {
    pub(super) fn hands(&mut self, ui: &mut Ui, ctx: &mut Ctx, rects: &[Rect; 2]) {
        for (hand, rect) in rects.iter().copied().enumerate() {
            let t = ui.theme;
            let index = HAND[hand];
            let moves = moves(ctx, hand);
            let bar = ribbon(rect);
            let (what, of) = moves.clone().unwrap_or_else(|| (grips::name(ctx, hand).to_owned(), "holds nothing".to_owned()));
            let (strong, dim) = if moves.is_some() { (t.text, t.text_dim) } else { (t.text_faint, t.text_faint) };
            widgets::text_in(&mut ui.p, Rect::new(rect.x, rect.y - 2.0, rect.w, 16.0), &what, Text::new(12.0, strong).bold().align(Align::Center));
            widgets::text_in(&mut ui.p, Rect::new(rect.x, rect.y + 13.0, rect.w, 14.0), &of, Text::new(11.0, dim).align(Align::Center));
            if ctx.typed_over(ui, index, bar) {
                continue;
            }
            let it = ui.interact(param_id(index), bar);
            if it.right_pressed {
                ctx.type_value(ui, index);
            }
            if it.pressed {
                ctx.grab(index);
            }
            let room = bar.inset_xy(0.0, 16.0);
            if it.held {
                // Where the finger is; a second click lets it go back.
                let to = if it.double { 0.0 } else { (room.bottom() - ui.input.mouse.y) / room.h.max(1.0) };
                ctx.drag(index, f64::from(to.clamp(0.0, 1.0)));
            }
            if it.released {
                ctx.let_go();
            }
            if it.hovered && !it.held && ui.input.wheel.y != 0.0 {
                ctx.set(index, (ctx.value(index) + 0.04 * f64::from(ui.input.wheel.y)).clamp(0.0, 1.0));
            }
            let (at, hot) = (ctx.value(index).clamp(0.0, 1.0) as f32, it.hovered || it.held);
            ui.p.rrect(bar, 14.0, if hot && moves.is_some() { t.control } else { t.panel });
            let y = room.bottom() - at * room.h;
            if moves.is_some() {
                let full = Rect::new(bar.x, y - 16.0, bar.w, bar.bottom() - y + 16.0);
                ui.p.rrect_gradient(full, 14.0, t.accent.alpha(0.30 + 0.45 * at), t.accent.alpha(0.06));
                for i in 1..5 {
                    let y = room.bottom() - room.h * 0.2 * i as f32;
                    ui.p.hline(bar.center().x - 7.0, bar.center().x + 7.0, y, t.text_faint.alpha(0.5));
                }
                let thumb = Rect::new(bar.x + 5.0, y - 9.0, bar.w - 10.0, 18.0);
                ui.p.rrect(thumb, 9.0, if hot { t.accent.mix(Color::WHITE, 0.3) } else { t.accent });
                let style = Text::new(11.0, ctx.look.ink).bold().align(Align::Center);
                ui.p.text_in(thumb, &format!("{:.0}", 100.0 * at), style);
            } else {
                ui.p.rrect_stroke(bar.inset(0.7), 13.5, 1.4, t.border);
            }
            if hot {
                ui.set_cursor(MouseCursor::NsResize);
                let far = ctx.doc.rig.hands[hand].map(|grip| grips::far(ctx, grip));
                ctx.say(match (grips::moved(ctx, hand), far) {
                    (Some(what), Some(far)) => format!(
                        "Hand {} takes {what} to {far}  \u{b7}  Now {:.0} %  \u{b7}  Double click: lets go  \u{b7}  Right click: type a value",
                        hand + 1, 100.0 * at
                    ),
                    _ => format!("Hand {} holds nothing yet: on the Rig page, drag its handle onto a slider or a cable", hand + 1),
                });
            }
        }
    }
}
