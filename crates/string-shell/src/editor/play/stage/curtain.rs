//! The palm as a curtain drawn in from the bridge (Mute), and the frame on the neck that says where the
//! left hand likes to be (Neck Position).

use super::board::{Board, BRIDGE, NUT};
use crate::editor::{widgets, Ctx};
use string_engine::params::{hand, play, HAND, PLAY};
use ui_kit::{Align, Interaction, MouseCursor, Pos, Rect, Shade, Text, Ui};

const MUTE: usize = HAND.at(hand::MUTE);
const NECK: usize = PLAY.at(play::NECK);

/// How far the curtain comes in at 100 %.
const WAY: f32 = 380.0;

pub struct Palm {
    x: f32,
    handle: Pos,
    it: Interaction,
}

/// The knob on top of the curtain, by Mute.
pub fn knob(b: &Board, mute: f32) -> Pos {
    Pos::new(BRIDGE - WAY * mute, b.top(BRIDGE) - 0.5 * b.gap - 12.0)
}

impl Palm {
    pub fn touch(ui: &mut Ui, b: &Board, ctx: &mut Ctx, free: bool) -> Self {
        let at = |ctx: &Ctx| knob(b, ctx.position(MUTE) as f32);
        let handle = at(ctx);
        let y = handle.y;
        let mut it = Interaction::default();
        if free {
            // The knob on top of it, or its edge.
            let knob = Rect::new(handle.x - 16.0, y - 16.0, 32.0, 32.0);
            let edge = Rect::new(handle.x - 5.0, y, 10.0, b.bottom(BRIDGE) + 0.5 * b.gap - y);
            let on = if ui.hovers(knob) || !ui.hovers(edge) { knob } else { edge };
            it = ui.interact(Ui::id("palm"), on);
            ctx.pull_dot(ui, [MUTE], it, handle, |to| [(BRIDGE - to.x) / WAY]);
        }
        Self { x: at(ctx).x, handle: at(ctx), it }
    }

    pub fn hot(&self) -> bool {
        self.it.hovered || self.it.held
    }

    /// In front of the strings: they are quieter under it.
    pub fn paint(&self, ui: &mut Ui, b: &Board, ctx: &Ctx) {
        let t = ui.theme;
        let (y0, y1) = (self.handle.y, b.bottom(BRIDGE) + 0.5 * b.gap + 6.0);
        let w = BRIDGE - self.x;
        if w > 0.5 {
            let cloth = Rect::new(self.x, y0, w, y1 - y0);
            let (a, z) = (Pos::new(self.x, 0.0), Pos::new(BRIDGE, 0.0));
            ui.p.rrect_shaded(cloth, 3.0, Shade::Along(a, z, t.accent2.alpha(0.26), t.accent2.alpha(0.12)));
            // Its folds are closer together the less it is drawn.
            let folds = 4 + (w / 9.0) as usize;
            for k in 1..folds {
                let u = k as f32 / folds as f32;
                ui.p.vline(self.x + w * u, y0, y1, t.accent2.alpha(if k % 2 == 0 { 0.34 } else { 0.16 }));
            }
        }
        if self.hot() {
            ui.p.line(Pos::new(self.x, y0), Pos::new(self.x, y1), 7.0, t.accent2.alpha(0.25));
        }
        ui.p.line(Pos::new(self.x, y0), Pos::new(self.x, y1), 2.6, t.accent2);
        widgets::handle(ui, self.handle, widgets::HANDLE, self.hot());
        let text = if ctx.position(MUTE) < 0.005 { "Palm off".to_owned() } else { format!("Palm {}", ctx.value_text(MUTE)) };
        let x = self.x.min(b.stage.right() - 40.0);
        ui.p.text(Pos::new(x, y0 - 18.0), &text, Text::new(11.5, t.accent2).align(Align::Center));
    }

    pub fn typed(&self, ui: &mut Ui, ctx: &mut Ctx) {
        ctx.typed_over(ui, MUTE, Rect::new(self.x - 45.0, self.handle.y + 14.0, 90.0, 22.0));
    }
}

/// The frame on the neck.
pub struct Frame {
    at: Rect,
    tab: Rect,
    /// The fret of the parameter, 0: the player chooses.
    fret: u8,
    it: Interaction,
    step: [Interaction; 2],
}

/// Frets the hand reaches from where it is.
const REACH: f32 = 4.0;

/// The frame of a hand at `fret`, 1 or more.
fn frame(b: &Board, fret: f32) -> Rect {
    let (x0, x1) = (b.x((fret - 1.0).max(0.0)) + 3.0, b.x(fret - 1.0 + REACH) - 3.0);
    let y0 = b.top(x1) - 0.42 * b.gap - 8.0;
    Rect::new(x0, y0, x1 - x0, 2.0 * (b.mid - y0))
}

/// The hand position whose frame begins nearest to `x`.
fn fret_for(b: &Board, x: f32) -> u8 {
    if x < NUT - 14.0 {
        return 0;
    }
    let off = |fret: &u8| (frame(b, f32::from(*fret)).x - x).abs();
    (1..=12).min_by(|p, q| off(p).total_cmp(&off(q))).unwrap_or(1)
}

/// The tab a frame is dragged by.
fn tab(at: Rect) -> Rect {
    Rect::new(at.center().x - 42.0, at.y - 21.0, 84.0, 19.0)
}

/// The same for a Neck Position of 1 or more.
pub fn tab_at(b: &Board, neck: u8) -> Rect {
    tab(frame(b, f32::from(neck)))
}

impl Frame {
    /// `hand`: where the player's fingers are now, if there are any.
    pub fn touch(ui: &mut Ui, b: &Board, ctx: &mut Ctx, hand: f32, free: bool) -> Self {
        let fret = ctx.value(NECK).clamp(0.0, 12.0) as u8;
        let at = frame(b, if fret == 0 { hand.clamp(1.0, 14.0) } else { f32::from(fret) });
        let tab = tab(at);
        let (mut it, mut step) = (Interaction::default(), [Interaction::default(); 2]);
        if free {
            for (i, side) in [Rect { w: 18.0, ..tab }, Rect { x: tab.right() - 18.0, w: 18.0, ..tab }].into_iter().enumerate() {
                step[i] = ui.interact(Ui::id_n(Ui::id("neck-step"), i), side);
                if step[i].clicked {
                    let to = if i == 0 { fret.saturating_sub(1) } else { (fret + 1).min(12) };
                    ctx.set(NECK, f64::from(to));
                }
                if step[i].hovered {
                    ui.set_cursor(MouseCursor::Hand);
                    ctx.say(if i == 0 { "The left hand a fret lower. Below the first it goes where it likes." } else { "The left hand a fret higher." });
                }
            }
            if !step.iter().any(|s| s.hovered || s.held) {
                it = ui.interact(Ui::id("neck"), tab);
                ctx.pull_dot(ui, [NECK], it, Pos::new(at.x, at.y), |to| [f32::from(fret_for(b, to.x)) / 12.0]);
            }
        }
        Self { at, tab, fret, it, step }
    }

    pub fn hot(&self) -> bool {
        self.it.hovered || self.it.held || self.step.iter().any(|s| s.hovered || s.held)
    }

    /// Behind the strings.
    pub fn paint(&self, ui: &mut Ui) {
        let t = ui.theme;
        let (set, hot) = (self.fret > 0, self.hot());
        let fill = if set { 0.13 } else { 0.045 } + if hot { 0.05 } else { 0.0 };
        ui.p.rrect_gradient(self.at, 12.0, t.accent.alpha(fill), t.accent.alpha(0.6 * fill));
        ui.p.rrect_stroke(self.at, 12.0, 1.2, t.accent.alpha(if hot { 0.8 } else if set { 0.38 } else { 0.16 }));
        ui.p.rrect(self.tab, 9.5, if hot { t.control_hover } else { t.control.alpha(if set { 0.95 } else { 0.7 }) });
        let text = if set { format!("fret {}", self.fret) } else { "by itself".to_owned() };
        let color = if set || hot { t.text } else { t.text_dim };
        ui.p.text(self.tab.center(), &text, Text::new(10.5, color).align(Align::Center));
        for (i, way) in [(0, -1.0f32), (1, 1.0)] {
            let c = Pos::new(self.tab.center().x + 32.0 * way, self.tab.center().y);
            let color = if self.step[i].hovered { t.accent } else { t.text_dim };
            ui.p.polyline(&[Pos::new(c.x - 2.0 * way, c.y - 3.5), Pos::new(c.x + 2.0 * way, c.y), Pos::new(c.x - 2.0 * way, c.y + 3.5)], 1.4, color);
        }
    }

    pub fn typed(&self, ui: &mut Ui, ctx: &mut Ctx) {
        ctx.typed_over(ui, NECK, self.tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::Kind;

    #[test]
    fn the_frame_goes_where_it_is_dragged() {
        for kind in Kind::INSTRUMENTS {
            let b = Board::new(kind, Rect::new(0.0, 52.0, 1240.0, 300.0));
            for fret in 1..=12 {
                let at = frame(&b, f32::from(fret));
                assert_eq!(fret_for(&b, at.x), fret, "{kind:?}");
                assert!(at.w > 60.0 && at.right() < BRIDGE);
            }
            assert_eq!((fret_for(&b, 0.0), fret_for(&b, 5000.0)), (0, 12), "off the end of the neck it goes by itself");
        }
    }
}
